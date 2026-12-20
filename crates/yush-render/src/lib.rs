//! Turns a draw list into pixels with wgpu (headless). Knows nothing about
//! moods or stories: it draws filled and stroked paths, canvas-style drop
//! shadows, clips and the paper grain.
//!
//! How a frame is drawn:
//! - Paths are tessellated with lyon (static paths are cached) and drawn
//!   into a 4× MSAA target with premultiplied-alpha blending in sRGB space,
//!   like a 2D canvas.
//! - A fill with a shadow first draws its shape into a half-resolution mask,
//!   blurs it (separable Gaussian, sigma = shadowBlur / 2), and composites
//!   the shadow colour through it at the shadow offset, then draws the fill.
//! - A clip is written to the stencil buffer; clipped draws test it.
//! - The grain is a final soft-light pass over the resolved frame.

use bytemuck::{Pod, Zeroable};
use lyon::tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, LineJoin, StrokeOptions,
    StrokeTessellator, StrokeVertex, VertexBuffers,
};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use yush_scene::color::Rgba;
use yush_scene::path::{Cmd, Path};
use yush_scene::{Affine, DrawList, FillRule, Op};

const SAMPLES: u32 = 4;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const STENCIL: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
const MASK: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
/// Flattening tolerance in canvas pixels.
const TOLERANCE: f32 = 0.1;
const LOGICAL_WIDTH: f64 = 1080.0;

#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CompVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [f32; 4],
}

/// Uniform blocks are padded to 256 bytes so one buffer can hold many.
const UNIFORM_STRIDE: u64 = 256;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlurParams {
    dir: [f32; 2],
    sigma: f32,
    _pad: f32,
}

/// A tessellated path in its own coordinates.
#[derive(Default)]
struct Mesh {
    verts: Vec<[f32; 2]>,
    idx: Vec<u32>,
}

struct Targets {
    width: u32,
    height: u32,
    msaa: wgpu::TextureView,
    stencil: wgpu::TextureView,
    resolve: wgpu::Texture,
    resolve_view: wgpu::TextureView,
    output: wgpu::Texture,
    output_view: wgpu::TextureView,
    mask_a: wgpu::TextureView,
    mask_b: wgpu::TextureView,
    mask_size: (u32, u32),
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_name: String,
    frame_bgl: wgpu::BindGroupLayout,
    blur_bgl: wgpu::BindGroupLayout,
    comp_bgl: wgpu::BindGroupLayout,
    grain_bgl: wgpu::BindGroupLayout,
    fill: wgpu::RenderPipeline,
    fill_clipped: wgpu::RenderPipeline,
    clip_write: wgpu::RenderPipeline,
    mask: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    comp: wgpu::RenderPipeline,
    comp_clipped: wgpu::RenderPipeline,
    grain: wgpu::RenderPipeline,
    linear: wgpu::Sampler,
    grain_tile: wgpu::TextureView,
    targets: Option<Targets>,
    cache: HashMap<usize, (Arc<Path>, Mesh)>,
}

fn shader_source(section: &str) -> String {
    let all = include_str!("shaders.wgsl");
    let mut parts = all.split("//!SECTION ");
    let prelude = parts.next().unwrap();
    let body = parts
        .find(|p| p.starts_with(section))
        .unwrap_or_else(|| panic!("shader section {section}"));
    format!("{prelude}\n{}", &body[section.len()..])
}

impl Renderer {
    /// Opens a headless GPU device. Set `WGPU_BACKEND` (vulkan, gl, metal,
    /// dx12) to choose a backend.
    pub fn new() -> Result<Renderer, Error> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| Error(format!("no GPU adapter found ({e}). Install a Vulkan driver (for example Mesa's lavapipe: mesa-vulkan-drivers / vulkan-swrast) or set WGPU_BACKEND=gl.")))?;
        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("yush"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| {
            Error(format!(
                "could not open the GPU device on {adapter_name}: {e}."
            ))
        })?;

        let module = |s: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(s),
                source: wgpu::ShaderSource::Wgsl(shader_source(s).into()),
            })
        };
        let (fill_mod, blur_mod, comp_mod, grain_mod) = (
            module("fill"),
            module("blur"),
            module("composite"),
            module("grain"),
        );

        let uniform = |binding, dynamic| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: None,
            },
            count: None,
        };
        let texture = |binding, filterable| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let bgl = |entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries,
            })
        };
        let frame_bgl = bgl(&[uniform(0, false)]);
        let blur_bgl = bgl(&[uniform(0, true), texture(1, false)]);
        let comp_bgl = bgl(&[
            texture(0, true),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ]);
        let grain_bgl = bgl(&[uniform(0, false), texture(1, false), texture(2, false)]);
        let layout = |extra: Option<&wgpu::BindGroupLayout>| {
            let groups: Vec<Option<&wgpu::BindGroupLayout>> = match extra {
                Some(e) => vec![Some(&frame_bgl), Some(e)],
                None => vec![Some(&frame_bgl)],
            };
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &groups,
                immediate_size: 0,
            })
        };

        let fill_layout = layout(None);
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
        };
        let comp_vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<CompVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4],
        };
        let stencil_state = |compare, pass_op, write_mask| wgpu::DepthStencilState {
            format: STENCIL,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState {
                front: wgpu::StencilFaceState {
                    compare,
                    fail_op: wgpu::StencilOperation::Keep,
                    depth_fail_op: wgpu::StencilOperation::Keep,
                    pass_op,
                },
                back: wgpu::StencilFaceState {
                    compare,
                    fail_op: wgpu::StencilOperation::Keep,
                    depth_fail_op: wgpu::StencilOperation::Keep,
                    pass_op,
                },
                read_mask: 0xff,
                write_mask,
            },
            bias: Default::default(),
        };
        let blend = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        #[allow(clippy::too_many_arguments)]
        let pipeline = |label: &str,
                        layout: &wgpu::PipelineLayout,
                        module: &wgpu::ShaderModule,
                        vs: &str,
                        fs: &str,
                        buffers: &[Option<wgpu::VertexBufferLayout>],
                        format: wgpu::TextureFormat,
                        blend: Option<wgpu::BlendState>,
                        write: wgpu::ColorWrites,
                        stencil: Option<wgpu::DepthStencilState>,
                        samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vs),
                    buffers,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: write,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: Default::default(),
                depth_stencil: stencil,
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::CompareFunction as C;
        use wgpu::StencilOperation as S;
        let all = wgpu::ColorWrites::ALL;
        let fill = pipeline(
            "fill",
            &fill_layout,
            &fill_mod,
            "fill_vs",
            "fill_fs",
            &[Some(vertex_layout.clone())],
            COLOR,
            blend,
            all,
            Some(stencil_state(C::Always, S::Keep, 0)),
            SAMPLES,
        );
        let fill_clipped = pipeline(
            "fill clipped",
            &fill_layout,
            &fill_mod,
            "fill_vs",
            "fill_fs",
            &[Some(vertex_layout.clone())],
            COLOR,
            blend,
            all,
            Some(stencil_state(C::Equal, S::Keep, 0)),
            SAMPLES,
        );
        let clip_write = pipeline(
            "clip",
            &fill_layout,
            &fill_mod,
            "fill_vs",
            "fill_fs",
            &[Some(vertex_layout.clone())],
            COLOR,
            None,
            wgpu::ColorWrites::empty(),
            Some(stencil_state(C::Always, S::Replace, 0xff)),
            SAMPLES,
        );
        let mask = pipeline(
            "mask",
            &fill_layout,
            &fill_mod,
            "fill_vs",
            "mask_fs",
            &[Some(vertex_layout)],
            MASK,
            None,
            all,
            None,
            1,
        );
        let blur = pipeline(
            "blur",
            &layout(Some(&blur_bgl)),
            &blur_mod,
            "full_vs",
            "blur_fs",
            &[],
            MASK,
            None,
            all,
            None,
            1,
        );
        let comp_layout = layout(Some(&comp_bgl));
        let comp = pipeline(
            "shadow",
            &comp_layout,
            &comp_mod,
            "comp_vs",
            "comp_fs",
            &[Some(comp_vertex_layout.clone())],
            COLOR,
            blend,
            all,
            Some(stencil_state(C::Always, S::Keep, 0)),
            SAMPLES,
        );
        let comp_clipped = pipeline(
            "shadow clipped",
            &comp_layout,
            &comp_mod,
            "comp_vs",
            "comp_fs",
            &[Some(comp_vertex_layout)],
            COLOR,
            blend,
            all,
            Some(stencil_state(C::Equal, S::Keep, 0)),
            SAMPLES,
        );
        let grain = pipeline(
            "grain",
            &layout(Some(&grain_bgl)),
            &grain_mod,
            "full_vs",
            "grain_fs",
            &[],
            COLOR,
            None,
            all,
            None,
            1,
        );

        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let tile = device.create_texture_with_data(
            &queue,
            &wgpu::TextureDescriptor {
                label: Some("grain"),
                size: wgpu::Extent3d {
                    width: 256,
                    height: 256,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MASK,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &yush_scene::grain_tile(),
        );
        Ok(Renderer {
            device,
            queue,
            adapter_name,
            frame_bgl,
            blur_bgl,
            comp_bgl,
            grain_bgl,
            fill,
            fill_clipped,
            clip_write,
            mask,
            blur,
            comp,
            comp_clipped,
            grain,
            linear,
            grain_tile: tile.create_view(&Default::default()),
            targets: None,
            cache: HashMap::new(),
        })
    }

    /// The GPU this renderer runs on, for logs.
    pub fn adapter(&self) -> &str {
        &self.adapter_name
    }

    fn targets(&mut self, width: u32, height: u32) {
        if self
            .targets
            .as_ref()
            .is_some_and(|t| t.width == width && t.height == height)
        {
            return;
        }
        let tex = |w, h, format, usage, samples| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        use wgpu::TextureUsages as U;
        let mask_size = (width.div_ceil(2), height.div_ceil(2));
        let resolve = tex(
            width,
            height,
            COLOR,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC,
            1,
        );
        let output = tex(width, height, COLOR, U::RENDER_ATTACHMENT | U::COPY_SRC, 1);
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        self.targets = Some(Targets {
            width,
            height,
            msaa: view(&tex(width, height, COLOR, U::RENDER_ATTACHMENT, SAMPLES)),
            stencil: view(&tex(width, height, STENCIL, U::RENDER_ATTACHMENT, SAMPLES)),
            resolve_view: view(&resolve),
            resolve,
            output_view: view(&output),
            output,
            mask_a: view(&tex(
                mask_size.0,
                mask_size.1,
                MASK,
                U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
                1,
            )),
            mask_b: view(&tex(
                mask_size.0,
                mask_size.1,
                MASK,
                U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
                1,
            )),
            mask_size,
        });
    }

    fn mesh(&mut self, path: &Arc<Path>, stroke: Option<f32>) -> Mesh {
        let key = Arc::as_ptr(path) as usize;
        // Paths the scene keeps (shared Arcs) are cached; per-frame paths are not.
        let cacheable = stroke.is_none() && Arc::strong_count(path) > 1;
        if cacheable && let Some((_, m)) = self.cache.get(&key) {
            return Mesh {
                verts: m.verts.clone(),
                idx: m.idx.clone(),
            };
        }
        let m = tessellate(path, stroke, FillRule::NonZero);
        if cacheable {
            self.cache.insert(
                key,
                (
                    path.clone(),
                    Mesh {
                        verts: m.verts.clone(),
                        idx: m.idx.clone(),
                    },
                ),
            );
        }
        m
    }

    /// Renders a frame to RGBA8 pixels (`width` x `height`, row-major). The
    /// 1080x1920 canvas is scaled to fit `width`.
    pub fn render(&mut self, list: &DrawList, width: u32, height: u32) -> Vec<u8> {
        self.targets(width, height);
        let scale = (width as f64 / LOGICAL_WIDTH) as f32;
        let xf_dev = |xf: &Affine, p: [f32; 2]| {
            let q = xf.apply([p[0] as f64, p[1] as f64]);
            [q[0] as f32 * scale, q[1] as f32 * scale]
        };

        // Build all geometry on the CPU first.
        let mut verts: Vec<Vertex> = Vec::new();
        let mut idx: Vec<u32> = Vec::new();
        let mut comp: Vec<CompVertex> = Vec::new();
        let mut blurs: Vec<BlurParams> = Vec::new();
        enum Step {
            Draw {
                range: std::ops::Range<u32>,
                clip: Option<usize>,
            },
            SetClip {
                range: std::ops::Range<u32>,
            },
            Shadow {
                mask: std::ops::Range<u32>,
                scissor: [u32; 4],
                blur: u32,
                comp: std::ops::Range<u32>,
                clip: Option<usize>,
            },
        }
        let mut steps: Vec<Step> = Vec::new();
        let push_mesh = |m: &Mesh,
                         xf: &Affine,
                         color: [f32; 4],
                         verts: &mut Vec<Vertex>,
                         idx: &mut Vec<u32>| {
            let base = verts.len() as u32;
            let start = idx.len() as u32;
            verts.extend(m.verts.iter().map(|&p| Vertex {
                pos: xf_dev(xf, p),
                color,
            }));
            idx.extend(m.idx.iter().map(|i| i + base));
            start..idx.len() as u32
        };
        let mut grain = None;
        let mut active_clip: Option<usize> = None;
        let (fw, fh) = (width as f32, height as f32);
        let mask_size = self.targets.as_ref().unwrap().mask_size;
        for op in &list.ops {
            let clip = match op {
                Op::Fill { clip, .. } | Op::Stroke { clip, .. } => *clip,
                Op::Grain { .. } => None,
            };
            if let Some(c) = clip
                && active_clip != Some(c)
            {
                let cl = &list.clips[c];
                let m = tessellate(&cl.path, None, cl.rule);
                let range = push_mesh(&m, &cl.xf, [0.0; 4], &mut verts, &mut idx);
                steps.push(Step::SetClip { range });
                active_clip = Some(c);
            }
            match op {
                Op::Fill {
                    path,
                    xf,
                    color,
                    rule,
                    shadow,
                    clip,
                } => {
                    let m = if *rule == FillRule::NonZero {
                        self.mesh(path, None)
                    } else {
                        tessellate(path, None, *rule)
                    };
                    let range = push_mesh(&m, xf, premul(*color), &mut verts, &mut idx);
                    if let Some(s) = shadow
                        && let Some(b) = path.bounds()
                    {
                        let sigma = s.blur / 2.0 * scale;
                        let pad = (sigma * 3.0).ceil() + 2.0;
                        let corners = [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]]
                            .map(|p| xf_dev(xf, [p[0] as f32, p[1] as f32]));
                        let (dx, dy) = (s.dx * scale, s.dy * scale);
                        let x0 = corners.iter().map(|p| p[0]).fold(f32::MAX, f32::min) - pad;
                        let y0 = corners.iter().map(|p| p[1]).fold(f32::MAX, f32::min) - pad;
                        let x1 = corners.iter().map(|p| p[0]).fold(f32::MIN, f32::max) + pad;
                        let y1 = corners.iter().map(|p| p[1]).fold(f32::MIN, f32::max) + pad;
                        // Mask region (unshifted), clamped to the frame, in half-res pixels.
                        let (cx0, cy0, cx1, cy1) =
                            (x0.max(0.0), y0.max(0.0), x1.min(fw), y1.min(fh));
                        if cx1 > cx0 && cy1 > cy0 {
                            let sc = [
                                (cx0 / 2.0).floor() as u32,
                                (cy0 / 2.0).floor() as u32,
                                ((cx1 / 2.0).ceil() as u32).min(mask_size.0),
                                ((cy1 / 2.0).ceil() as u32).min(mask_size.1),
                            ];
                            let mask = push_mesh(&m, xf, [1.0; 4], &mut verts, &mut idx);
                            let bi = blurs.len() as u32;
                            blurs.push(BlurParams {
                                dir: [1.0, 0.0],
                                sigma: (sigma / 2.0).max(0.5),
                                _pad: 0.0,
                            });
                            blurs.push(BlurParams {
                                dir: [0.0, 1.0],
                                sigma: (sigma / 2.0).max(0.5),
                                _pad: 0.0,
                            });
                            // The shadow quad: the mask region moved by the offset.
                            let c0 = comp.len() as u32;
                            let col = premul(s.color);
                            let q = |x: f32, y: f32| CompVertex {
                                pos: [x + dx, y + dy],
                                uv: [x / fw, y / fh],
                                color: col,
                            };
                            comp.extend([
                                q(cx0, cy0),
                                q(cx1, cy0),
                                q(cx1, cy1),
                                q(cx0, cy0),
                                q(cx1, cy1),
                                q(cx0, cy1),
                            ]);
                            steps.push(Step::Shadow {
                                mask,
                                scissor: sc,
                                blur: bi,
                                comp: c0..comp.len() as u32,
                                clip: *clip,
                            });
                        }
                    }
                    steps.push(Step::Draw { range, clip: *clip });
                }
                Op::Stroke {
                    path,
                    xf,
                    color,
                    width,
                    clip,
                } => {
                    let m = self.mesh(path, Some(*width));
                    let range = push_mesh(&m, xf, premul(*color), &mut verts, &mut idx);
                    steps.push(Step::Draw { range, clip: *clip });
                }
                Op::Grain { alpha } => grain = Some(*alpha),
            }
        }

        let dev = &self.device;
        let tg = self.targets.as_ref().unwrap();
        let frame_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[fw, fh, 0.0, 0.0]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let frame_bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.frame_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_buf.as_entire_binding(),
            }],
        });
        let vbuf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(nonempty(&verts)),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ibuf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(nonempty(&idx)),
            usage: wgpu::BufferUsages::INDEX,
        });
        let cbuf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(nonempty(&comp)),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let mut blur_bytes = vec![0u8; (blurs.len().max(1) as u64 * UNIFORM_STRIDE) as usize];
        for (i, b) in blurs.iter().enumerate() {
            let o = i * UNIFORM_STRIDE as usize;
            blur_bytes[o..o + 16].copy_from_slice(bytemuck::bytes_of(b));
        }
        let blur_buf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &blur_bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let blur_bg = |src: &wgpu::TextureView| {
            dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.blur_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &blur_buf,
                            offset: 0,
                            size: wgpu::BufferSize::new(16),
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(src),
                    },
                ],
            })
        };
        let (blur_from_a, blur_from_b) = (blur_bg(&tg.mask_a), blur_bg(&tg.mask_b));
        let comp_bg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.comp_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&tg.mask_a),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.linear),
                },
            ],
        });

        let mut enc = dev.create_command_encoder(&Default::default());
        let mut first = true;
        let main_pass = |enc: &mut wgpu::CommandEncoder, first: &mut bool, clear_stencil: bool| {
            let color_load = if *first {
                wgpu::LoadOp::Clear(wgpu::Color::BLACK)
            } else {
                wgpu::LoadOp::Load
            };
            let stencil_load = if *first || clear_stencil {
                wgpu::LoadOp::Clear(0)
            } else {
                wgpu::LoadOp::Load
            };
            *first = false;
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &tg.msaa,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: color_load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &tg.stencil,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: stencil_load,
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                ..Default::default()
            })
            .forget_lifetime()
        };
        let mask_pass = |enc: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, clear: bool| {
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mask"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if clear {
                            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime()
        };

        let mut i = 0;
        while i < steps.len() {
            match &steps[i] {
                Step::Shadow {
                    mask,
                    scissor,
                    blur,
                    comp: crange,
                    clip,
                } => {
                    let [x0, y0, x1, y1] = *scissor;
                    {
                        let mut p = mask_pass(&mut enc, &tg.mask_a, true);
                        p.set_pipeline(&self.mask);
                        p.set_bind_group(0, &frame_bg, &[]);
                        p.set_vertex_buffer(0, vbuf.slice(..));
                        p.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        p.draw_indexed(mask.clone(), 0, 0..1);
                    }
                    for (k, (dst, src_bg)) in
                        [(&tg.mask_b, &blur_from_a), (&tg.mask_a, &blur_from_b)]
                            .into_iter()
                            .enumerate()
                    {
                        let mut p = mask_pass(&mut enc, dst, k == 0);
                        p.set_pipeline(&self.blur);
                        p.set_bind_group(0, &frame_bg, &[]);
                        p.set_bind_group(
                            1,
                            src_bg,
                            &[((*blur as u64 + k as u64) * UNIFORM_STRIDE) as u32],
                        );
                        p.set_scissor_rect(x0, y0, x1 - x0, y1 - y0);
                        p.draw(0..3, 0..1);
                    }
                    let mut p = main_pass(&mut enc, &mut first, false);
                    p.set_pipeline(if clip.is_some() {
                        &self.comp_clipped
                    } else {
                        &self.comp
                    });
                    p.set_stencil_reference(1);
                    p.set_bind_group(0, &frame_bg, &[]);
                    p.set_bind_group(1, &comp_bg, &[]);
                    p.set_vertex_buffer(0, cbuf.slice(..));
                    p.draw(crange.clone(), 0..1);
                    i += 1;
                }
                _ => {
                    // A run of plain draws (and clip changes) shares one pass.
                    let clear = matches!(steps[i], Step::SetClip { .. });
                    let mut p = main_pass(&mut enc, &mut first, clear);
                    p.set_bind_group(0, &frame_bg, &[]);
                    p.set_vertex_buffer(0, vbuf.slice(..));
                    p.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    p.set_stencil_reference(1);
                    let mut j = i;
                    while j < steps.len() {
                        match &steps[j] {
                            Step::Draw { range, clip } => {
                                p.set_pipeline(if clip.is_some() {
                                    &self.fill_clipped
                                } else {
                                    &self.fill
                                });
                                p.draw_indexed(range.clone(), 0, 0..1);
                            }
                            Step::SetClip { range } if j == i => {
                                p.set_pipeline(&self.clip_write);
                                p.draw_indexed(range.clone(), 0, 0..1);
                            }
                            _ => break,
                        }
                        j += 1;
                    }
                    i = j;
                }
            }
        }
        if first {
            drop(main_pass(&mut enc, &mut first, false));
        }
        // Resolve the MSAA target once, at the end.
        drop(enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &tg.msaa,
                depth_slice: None,
                resolve_target: Some(&tg.resolve_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
                },
            })],
            ..Default::default()
        }));
        let out_tex = if let Some(alpha) = grain {
            let gbuf = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&[alpha, scale, 0.0, 0.0]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let gbg = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.grain_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: gbuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&tg.resolve_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&self.grain_tile),
                    },
                ],
            });
            let mut p = mask_pass(&mut enc, &tg.output_view, true);
            p.set_pipeline(&self.grain);
            p.set_bind_group(0, &frame_bg, &[]);
            p.set_bind_group(1, &gbg, &[]);
            p.draw(0..3, 0..1);
            drop(p);
            &tg.output
        } else {
            &tg.resolve
        };
        let row = (width * 4).div_ceil(256) * 256;
        let read = dev.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            out_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([enc.finish()]);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map readback buffer"));
        dev.poll(wgpu::PollType::wait_indefinitely())
            .expect("GPU poll");
        let data = read.slice(..).get_mapped_range().expect("read back frame");
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            let s = (y * row) as usize;
            out.extend_from_slice(&data[s..s + (width * 4) as usize]);
        }
        out
    }
}

fn nonempty<T: Pod + Zeroable>(v: &[T]) -> &[T] {
    const { assert!(std::mem::size_of::<T>() > 0) };
    if v.is_empty() {
        bytemuck::cast_slice(&[0u8; 64][..std::mem::size_of::<T>()])
    } else {
        v
    }
}

fn premul(c: Rgba) -> [f32; 4] {
    let a = c.a;
    [
        c.r as f32 / 255.0 * a,
        c.g as f32 / 255.0 * a,
        c.b as f32 / 255.0 * a,
        a,
    ]
}

/// Converts to a lyon path with canvas semantics: an edge with no current
/// point starts a subpath there, and an edge after `close` continues from
/// the closed subpath's start.
fn to_lyon(p: &Path) -> lyon::path::Path {
    use lyon::math::point;
    let mut b = lyon::path::Path::builder();
    let mut open = false;
    let mut start: Option<[f64; 2]> = None;
    let pt = |q: [f64; 2]| point(q[0] as f32, q[1] as f32);
    let ensure = |b: &mut lyon::path::path::Builder,
                  open: &mut bool,
                  start: &mut Option<[f64; 2]>,
                  q: [f64; 2]| {
        if !*open {
            let s = start.unwrap_or(q);
            b.begin(pt(s));
            *start = Some(s);
            *open = true;
        }
    };
    for c in &p.cmds {
        match *c {
            Cmd::MoveTo(q) => {
                if open {
                    b.end(false);
                }
                b.begin(pt(q));
                start = Some(q);
                open = true;
            }
            Cmd::LineTo(q) => {
                ensure(&mut b, &mut open, &mut start, q);
                b.line_to(pt(q));
            }
            Cmd::QuadTo(c1, q) => {
                ensure(&mut b, &mut open, &mut start, c1);
                b.quadratic_bezier_to(pt(c1), pt(q));
            }
            Cmd::CubicTo(c1, c2, q) => {
                ensure(&mut b, &mut open, &mut start, c1);
                b.cubic_bezier_to(pt(c1), pt(c2), pt(q));
            }
            Cmd::Close => {
                if open {
                    b.end(true);
                    open = false;
                }
            }
        }
    }
    if open {
        b.end(false);
    }
    b.build()
}

fn tessellate(path: &Path, stroke: Option<f32>, rule: FillRule) -> Mesh {
    let lp = to_lyon(path);
    let mut vb: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    match stroke {
        None => {
            let rule = match rule {
                FillRule::NonZero => lyon::tessellation::FillRule::NonZero,
                FillRule::EvenOdd => lyon::tessellation::FillRule::EvenOdd,
            };
            let _ = FillTessellator::new().tessellate_path(
                &lp,
                &FillOptions::tolerance(TOLERANCE).with_fill_rule(rule),
                &mut BuffersBuilder::new(&mut vb, |v: FillVertex| v.position().to_array()),
            );
        }
        Some(w) => {
            let opts = StrokeOptions::tolerance(TOLERANCE)
                .with_line_width(w)
                .with_line_join(LineJoin::Miter)
                .with_miter_limit(10.0);
            let _ = StrokeTessellator::new().tessellate_path(
                &lp,
                &opts,
                &mut BuffersBuilder::new(&mut vb, |v: StrokeVertex| v.position().to_array()),
            );
        }
    }
    Mesh {
        verts: vb.vertices,
        idx: vb.indices,
    }
}
