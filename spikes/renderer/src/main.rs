//! Renderer spike: the same test scene (sky gradient, sun glow, 10 filled
//! paths) drawn with vello and with lyon + a plain wgpu pipeline, headless at
//! 1080x1920. Prints adapter, timings and writes PNGs.
//!
//!   cargo run --release -- vello|lyon [frames]

use std::time::Instant;
use vello::kurbo::{Affine, BezPath, Circle, PathEl, Point, Rect, Shape};
use vello::peniko::{Color, Fill, Gradient};

const W: u32 = 1080;
const H: u32 = 1920;

/// The test scene: a vertical sky gradient, a radial sun glow and 10 paths.
fn scene_paths() -> Vec<(BezPath, [u8; 4])> {
    let mut out = Vec::new();
    // 4 ridges of jagged peaks with curved feet
    let cols = [[58, 66, 134, 255], [42, 47, 107, 255], [29, 33, 82, 255], [18, 20, 58, 255]];
    for (k, col) in cols.iter().enumerate() {
        let base = 1250.0 + k as f64 * 140.0;
        let mut p = BezPath::new();
        p.move_to((-50.0, 2000.0));
        p.line_to((-50.0, base));
        let mut x = -50.0;
        let mut i = 0;
        while x < 1130.0 {
            let h = 180.0 + ((i * 37 + k * 11) % 7) as f64 * 40.0;
            p.line_to((x + 60.0, base - h));
            p.quad_to((x + 110.0, base - h * 0.4), (x + 150.0, base - 30.0));
            x += 150.0;
            i += 1;
        }
        p.line_to((1130.0, 2000.0));
        p.close_path();
        out.push((p, *col));
    }
    // moon, 3 clouds, 2 buildings
    out.push((Circle::new((830.0, 250.0), 54.0).to_path(0.1), [240, 236, 226, 255]));
    for (i, (x, y)) in [(150.0, 330.0), (700.0, 220.0), (450.0, 620.0)].iter().enumerate() {
        let mut p = BezPath::new();
        p.move_to((x - 60.0, *y));
        p.curve_to((x - 60.0, y - 70.0), (x + 40.0, y - 110.0), (x + 90.0, y - 40.0));
        p.curve_to((x + 160.0, y - 70.0), (x + 200.0, y - 10.0), (x + 180.0, *y));
        p.close_path();
        out.push((p, [200, 190, 230, 230 - i as u8 * 30]));
    }
    for (x, w, h) in [(200.0, 160.0, 420.0), (420.0, 120.0, 560.0)] {
        out.push((Rect::new(x, 1800.0 - h, x + w, 1920.0).to_path(0.1), [12, 14, 40, 255]));
    }
    out
}

fn device() -> (wgpu::Device, wgpu::Queue, String) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("no GPU adapter");
    let info = adapter.get_info();
    let name = format!("{} ({:?}, {})", info.name, info.backend, info.driver);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: None,
        required_features: wgpu::Features::empty(),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("device");
    (device, queue, name)
}

fn target(device: &wgpu::Device, format: wgpu::TextureFormat, usage: wgpu::TextureUsages, samples: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture) -> Vec<u8> {
    let row = (W * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * H) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
        wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buf.slice(..).get_mapped_range().unwrap();
    let mut out = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        let s = (y * row) as usize;
        out.extend_from_slice(&data[s..s + (W * 4) as usize]);
    }
    out
}

fn write_png(path: &str, rgba: &[u8]) {
    let f = std::fs::File::create(path).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), W, H);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(rgba).unwrap();
}

fn run_vello(device: &wgpu::Device, queue: &wgpu::Queue, frames: usize) -> (Vec<u8>, f64, f64) {
    let t0 = Instant::now();
    let mut renderer = vello::Renderer::new(device, vello::RendererOptions::default()).expect("vello renderer");
    let setup = t0.elapsed().as_secs_f64() * 1000.0;
    let tex = target(device, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC, 1);
    let view = tex.create_view(&Default::default());
    let mut times = Vec::new();
    for f in 0..frames {
        let t = Instant::now();
        let mut scene = vello::Scene::new();
        let sky = Gradient::new_linear((0.0, 0.0), (0.0, 1500.0))
            .with_stops([Color::from_rgba8(16, 19, 56, 255), Color::from_rgba8(44, 52, 119, 255)]);
        scene.fill(Fill::NonZero, Affine::IDENTITY, &sky, None, &Rect::new(0.0, 0.0, W as f64, H as f64));
        let glow = Gradient::new_radial(Point::new(300.0, 400.0), 330.0)
            .with_stops([Color::from_rgba8(255, 240, 194, 140), Color::from_rgba8(255, 240, 194, 0)]);
        scene.fill(Fill::NonZero, Affine::IDENTITY, &glow, None, &Circle::new((300.0, 400.0), 330.0));
        let dx = f as f64 * 0.5;
        for (p, c) in scene_paths() {
            scene.fill(Fill::NonZero, Affine::translate((dx, 0.0)), Color::from_rgba8(c[0], c[1], c[2], c[3]), None, &p);
        }
        renderer
            .render_to_texture(device, queue, &scene, &view, &vello::RenderParams {
                base_color: Color::BLACK,
                width: W,
                height: H,
                antialiasing_method: vello::AaConfig::Area,
            })
            .expect("render");
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    (read_back(device, queue, &tex), setup, median(&mut times[1..].to_vec()))
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    pos: [f32; 2],
    color: [f32; 4],
}

const SHADER: &str = r#"
struct V { @builtin(position) pos: vec4f, @location(0) color: vec4f };
@vertex fn vs(@location(0) p: vec2f, @location(1) c: vec4f) -> V {
  var o: V; o.pos = vec4f(p.x / 540.0 - 1.0, 1.0 - p.y / 960.0, 0.0, 1.0); o.color = c; return o;
}
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(v.color.rgb * v.color.a, v.color.a); }
"#;

fn rgba(c: [u8; 4]) -> [f32; 4] {
    // sRGB-encoded values passed through: the target is Rgba8Unorm, like a canvas.
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]
}

fn to_lyon(p: &BezPath) -> lyon::path::Path {
    use lyon::math::point;
    let mut b = lyon::path::Path::builder();
    let mut open = false;
    for el in p.elements() {
        match *el {
            PathEl::MoveTo(a) => {
                if open { b.end(false); }
                b.begin(point(a.x as f32, a.y as f32));
                open = true;
            }
            PathEl::LineTo(a) => { b.line_to(point(a.x as f32, a.y as f32)); }
            PathEl::QuadTo(c, a) => { b.quadratic_bezier_to(point(c.x as f32, c.y as f32), point(a.x as f32, a.y as f32)); }
            PathEl::CurveTo(c1, c2, a) => { b.cubic_bezier_to(point(c1.x as f32, c1.y as f32), point(c2.x as f32, c2.y as f32), point(a.x as f32, a.y as f32)); }
            PathEl::ClosePath => { b.end(true); open = false; }
        }
    }
    if open { b.end(false); }
    b.build()
}

fn run_lyon(device: &wgpu::Device, queue: &wgpu::Queue, frames: usize, samples: u32) -> (Vec<u8>, f64, f64) {
    use lyon::tessellation::{BuffersBuilder, FillOptions, FillTessellator, FillVertex, VertexBuffers};
    use wgpu::util::DeviceExt;
    let t0 = Instant::now();
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
        multiview_mask: None,
        cache: None,
    });
    let setup = t0.elapsed().as_secs_f64() * 1000.0;
    let msaa = target(device, format, wgpu::TextureUsages::RENDER_ATTACHMENT, samples);
    let resolve = target(device, format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, 1);
    let (mv, rv) = (msaa.create_view(&Default::default()), resolve.create_view(&Default::default()));
    let mut tess = FillTessellator::new();
    let mut times = Vec::new();
    for f in 0..frames {
        let t = Instant::now();
        let mut vb: VertexBuffers<Vertex, u32> = VertexBuffers::new();
        let push_quad = |vb: &mut VertexBuffers<Vertex, u32>, a: [f32; 2], b: [f32; 2], ca: [f32; 4], cb: [f32; 4]| {
            let i = vb.vertices.len() as u32;
            vb.vertices.extend([
                Vertex { pos: [a[0], a[1]], color: ca }, Vertex { pos: [b[0], a[1]], color: ca },
                Vertex { pos: [b[0], b[1]], color: cb }, Vertex { pos: [a[0], b[1]], color: cb },
            ]);
            vb.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        };
        // sky: vertical 2-stop gradient as vertex colours, then flat below 1500
        let (top, bot) = (rgba([16, 19, 56, 255]), rgba([44, 52, 119, 255]));
        push_quad(&mut vb, [0.0, 0.0], [W as f32, 1500.0], top, bot);
        push_quad(&mut vb, [0.0, 1500.0], [W as f32, H as f32], bot, bot);
        // glow: rings with alpha falling off, like a 2-stop radial gradient
        let (cx, cy, r) = (300.0f32, 400.0f32, 330.0f32);
        let rings = 24;
        let seg = 96;
        for k in 0..rings {
            let (r0, r1) = (r * k as f32 / rings as f32, r * (k + 1) as f32 / rings as f32);
            let (a0, a1) = (140.0 / 255.0 * (1.0 - k as f32 / rings as f32), 140.0 / 255.0 * (1.0 - (k + 1) as f32 / rings as f32));
            let c = |a: f32| [1.0, 240.0 / 255.0, 194.0 / 255.0, a];
            for s in 0..seg {
                let (t0, t1) = (s as f32 / seg as f32 * std::f32::consts::TAU, (s + 1) as f32 / seg as f32 * std::f32::consts::TAU);
                let i = vb.vertices.len() as u32;
                vb.vertices.extend([
                    Vertex { pos: [cx + r0 * t0.cos(), cy + r0 * t0.sin()], color: c(a0) },
                    Vertex { pos: [cx + r0 * t1.cos(), cy + r0 * t1.sin()], color: c(a0) },
                    Vertex { pos: [cx + r1 * t1.cos(), cy + r1 * t1.sin()], color: c(a1) },
                    Vertex { pos: [cx + r1 * t0.cos(), cy + r1 * t0.sin()], color: c(a1) },
                ]);
                vb.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
            }
        }
        let dx = f as f32 * 0.5;
        for (p, c) in scene_paths() {
            let col = rgba(c);
            tess.tessellate_path(&to_lyon(&p), &FillOptions::tolerance(0.1), &mut BuffersBuilder::new(&mut vb, |v: FillVertex| Vertex { pos: [v.position().x + dx, v.position().y], color: col }))
                .unwrap();
        }
        let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&vb.vertices), usage: wgpu::BufferUsages::VERTEX });
        let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&vb.indices), usage: wgpu::BufferUsages::INDEX });
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: if samples > 1 { &mv } else { &rv },
                    depth_slice: None,
                    resolve_target: if samples > 1 { Some(&rv) } else { None },
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&pipeline);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..vb.indices.len() as u32, 0, 0..1);
        }
        queue.submit([enc.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    (read_back(device, queue, &resolve), setup, median(&mut times[1..].to_vec()))
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let which = args.get(1).map(String::as_str).unwrap_or("lyon");
    let frames: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(30);
    let (device, queue, name) = device();
    let (px, setup, ms) = match which {
        "vello" => run_vello(&device, &queue, frames),
        "lyon" => run_lyon(&device, &queue, frames, 4),
        "lyon8" => run_lyon(&device, &queue, frames, 8),
        other => panic!("unknown renderer {other}"),
    };
    let out = format!("out-{which}.png");
    write_png(&out, &px);
    println!("{which}: adapter {name}; setup {setup:.0} ms; median frame {ms:.2} ms over {frames}; wrote {out}");
}
