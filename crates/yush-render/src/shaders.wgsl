// Shaders for the Yush renderer. The prelude (up to the first SECTION) is
// shared; each SECTION becomes its own shader module.
// Colours are sRGB values blended in sRGB
// space (Rgba8Unorm targets), exactly like a 2D canvas.

struct Frame { size: vec2f, _pad: vec2f };
@group(0) @binding(0) var<uniform> frame: Frame;

fn to_ndc(p: vec2f) -> vec4f {
  return vec4f(p.x / frame.size.x * 2.0 - 1.0, 1.0 - p.y / frame.size.y * 2.0, 0.0, 1.0);
}

// A triangle that covers the whole target.
struct Full { @builtin(position) pos: vec4f };
@vertex fn full_vs(@builtin(vertex_index) i: u32) -> Full {
  let xy = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  var o: Full; o.pos = vec4f(xy * 2.0 - 1.0, 0.0, 1.0); return o;
}

//!SECTION fill
// ---- fills, strokes, clip stencil, shadow masks ----
struct FillOut { @builtin(position) pos: vec4f, @location(0) color: vec4f };

@vertex fn fill_vs(@location(0) p: vec2f, @location(1) c: vec4f) -> FillOut {
  var o: FillOut; o.pos = to_ndc(p); o.color = c; return o;
}
// Colours arrive premultiplied.
@fragment fn fill_fs(v: FillOut) -> @location(0) vec4f { return v.color; }
// Shadow mask: coverage only; the shadow colour is applied when compositing.
@fragment fn mask_fs(v: FillOut) -> @location(0) vec4f { return vec4f(1.0); }

//!SECTION blur
// ---- separable Gaussian blur over the shadow atlas ----
// One quad per shadow slot, each with its own sigma; slots are separated
// by empty gaps wider than any blur radius, so they never bleed together.
struct Blur { dir: vec2f, _pad: vec2f };
@group(1) @binding(0) var<uniform> blur: Blur;
@group(1) @binding(1) var src: texture_2d<f32>;

struct BlurOut { @builtin(position) pos: vec4f, @location(0) @interpolate(flat) sigma: f32 };
@vertex fn blur_vs(@location(0) p: vec2f, @location(1) sigma: f32) -> BlurOut {
  var o: BlurOut; o.pos = to_ndc(p); o.sigma = sigma; return o;
}
@fragment fn blur_fs(v: BlurOut) -> @location(0) vec4f {
  let size = vec2i(textureDimensions(src));
  let p = vec2i(v.pos.xy);
  let r = i32(ceil(v.sigma * 3.0));
  var sum = 0.0;
  var wsum = 0.0;
  for (var k = -r; k <= r; k++) {
    let w = exp(-f32(k * k) / (2.0 * v.sigma * v.sigma));
    let q = clamp(p + vec2i(blur.dir) * k, vec2i(0), size - 1);
    sum += textureLoad(src, q, 0).r * w;
    wsum += w;
  }
  return vec4f(sum / wsum);
}

//!SECTION composite
// ---- shadow composite: shadow colour × blurred mask ----
@group(1) @binding(0) var mask: texture_2d<f32>;
@group(1) @binding(1) var lin: sampler;
struct CompOut { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) color: vec4f };
@vertex fn comp_vs(@location(0) p: vec2f, @location(1) uv: vec2f, @location(2) c: vec4f) -> CompOut {
  var o: CompOut; o.pos = to_ndc(p); o.uv = uv; o.color = c; return o;
}
@fragment fn comp_fs(v: CompOut) -> @location(0) vec4f {
  return v.color * textureSample(mask, lin, v.uv).r;
}

//!SECTION grain
// ---- paper grain: W3C soft-light of a grey tile over the frame ----
struct Grain { alpha: f32, scale: f32, _pad: vec2f };
@group(1) @binding(0) var<uniform> grain: Grain;
@group(1) @binding(1) var scene_tex: texture_2d<f32>;
@group(1) @binding(2) var tile: texture_2d<f32>;

fn soft_light(cb: f32, cs: f32) -> f32 {
  if (cs <= 0.5) { return cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb); }
  var d = sqrt(cb);
  if (cb <= 0.25) { d = ((16.0 * cb - 12.0) * cb + 4.0) * cb; }
  return cb + (2.0 * cs - 1.0) * (d - cb);
}
@fragment fn grain_fs(v: Full) -> @location(0) vec4f {
  let p = vec2i(v.pos.xy);
  let base = textureLoad(scene_tex, p, 0);
  // The tile repeats every 256 canvas pixels.
  let tp = vec2i(floor(v.pos.xy / grain.scale)) % vec2i(256);
  let s = textureLoad(tile, tp, 0).r;
  let blended = vec3f(soft_light(base.r, s), soft_light(base.g, s), soft_light(base.b, s));
  return vec4f(mix(base.rgb, blended, grain.alpha), 1.0);
}
