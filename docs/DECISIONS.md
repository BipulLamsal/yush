# Decisions log

Add an entry for every decision that changes architecture, the script language, or a dependency. Newest first.

Format:
```
## YYYY-MM-DD — <title>
Decision: …
Why: …
Alternatives considered: …
Consequences / follow-ups: …
```

---

## 2026-12-21 — No background drone
Decision: the mood drone is removed everywhere: the prototype, the timeline (no `drone` cues; cues no longer carry a mood) and `yush-audio`. A video's sound is only the event cues (whoosh, pop, tick, thump, swell, click, thunk, buzz, chime). Set-target automation, used only by the drone, is gone from the mixer. Prototype audio and timeline goldens and the Rust timeline goldens were regenerated; frames are unchanged.
Why: the product owner found the constant drone unpleasant and doesn't want background sound in videos.
Test change: with nothing under it, the flicker buzz's random silent gaps (different on each side) and quiet decay tails show as larger level differences, so the 90th-percentile limit in the envelope test rises from 1.6 dB to 2.5 dB. Clean mixes now measure correlation 0.976-0.9987, median 0.22-0.36 dB, 90th percentile up to 2.2 dB, energy within 0-2.4%.
Consequences / follow-ups: if videos need music later, it comes back as the reserved `music <style>` command, not as an always-on drone.

## 2026-12-21 — Audio synthesis and MP4 export
Decision:
- `yush-audio` ports the prototype's Web Audio graphs to an offline 48 kHz mixer. It follows Web Audio's definitions where they matter:
  - exponential ramps and set-target curves for parameters;
  - the Audio EQ Cookbook biquads, with Q in dB for low and high pass;
  - waves defined as sine series, so the triangle and sawtooth start at 0 and rise. Matching this phase lifted envelope correlation from 0.87 to 0.97+.
  Square and sawtooth use PolyBLEP against aliasing. Noise and the flicker buzz are seeded.
- (Superseded: the drone was removed, see above.) The drone fades out over the last 0.5 s, and the file ends with a 20 ms fade, so a video never stops mid-tone. The prototype instead stops when playback ends.
- Window clicks need the world's windows, so `Scene::cues()` adds them to the timeline's cues. Its list matches the prototype's cue for cue in all five stories.
- `tests/golden/prototype/<story>/audio.json` is the prototype's sound rendered offline (`OfflineAudioContext`, `Math.random` seeded, every cue fired at its time), stored as a 10 ms RMS envelope. The Rust mix must reach correlation >= 0.965, a median level difference <= 0.5 dB, a 90th percentile <= 1.6 dB, and an energy ratio of 0.98-1.025. Clean mixes measure 0.970-0.9985, 0.00-0.08 dB, up to 1.2 dB and 0.4-1.3%. Making pops 36% louder fails every story. Capture `--verify` compares envelopes within 1e-5, because Chromium's audio thread can flip the last digit.
- `yush-export` streams RGBA frames to ffmpeg's stdin from a writer thread, so rendering and encoding overlap. The sound is a temporary WAV input, and the output is H.264 (libx264 `veryfast`, CRF 18, yuv420p tagged BT.709) plus AAC 192k with `+faststart`. A story has round(duration x fps) frames, and the sound is cut to the same length.
Why: matching the browser's graphs keeps the editor preview and the exported video sounding the same. `veryfast` encodes 2.2x faster than `medium`. On a laptop iGPU that took export from 1.0x to 1.6x real time (18.6 s story in 11.5 s, 1080x1920 at 30 fps), and the quality loss on flat cut-paper graphics is not visible.
Alternatives considered: running Web Audio headless for export (needs a browser on the server); `medium` preset (smaller files, slower than real time on laptops); hardware encoders (`h264_nvenc`, `vaapi`, `qsv`; fast but different per machine, so they would make output depend on the host).
Consequences / follow-ups: the browser editor will play the same cues through Web Audio live. The offline mixer is for export.

## 2026-12-21 — Text: rustybuzz shaping, glyphs drawn as vector paths
Decision:
- Words are shaped with `rustybuzz` (a HarfBuzz port) from the bundled Anek instances, compiled into `yush-scene`. Glyph outlines become ordinary scene paths, cached once per glyph, and are filled through the same pipeline as the worlds. Stretching, the paper back layer, drop shadows and line clips need nothing text-specific in the renderer.
- Widths copy Chromium's canvas exactly. Kerning is on, as canvas does by default. Font sizes are truncated to 1/64 px, FreeType's 26.6 fixed point: a 193.2 px line measures and draws at 193.1875. Each word width is rounded to f32, the type `measureText` returns. With these three, every word in the five stories lands at the prototype's size, line and position to 0.001 px (`crates/yush-scene/tests/text_layout.rs`, against `layText` output saved in each golden `timeline.json`).
- Layout, reveal and odometer motion are ports of `layText`, `drawText` and `drawCount`. Text layout happens in `yush-scene` when a story loads, so the timeline stays font-free.
- Render goldens now include the `full` variant (with text). Chromium anti-aliases glyph edges a little differently, a 1 px rim around each letter, so text frames get looser pixel-share limits: 2.5% of pixels off by more than 8 per frame, 3% off by more than 4 on average. Clean renders measure 1.84% and 2.26%. A back layer moved 4 px fails the test.
Why: `cosmic-text` + `glyphon` rasterise glyphs into a texture atlas. That fights the per-word horizontal stretch, the canvas-style shadows and the clip masks, and it can't match the prototype's line breaks without the same measuring rules. Vector glyphs keep one drawing path and stay exact at any size.
Alternatives considered: cosmic-text + glyphon (atlas, layout engine we would have to override); signed-distance-field text (soft corners at the 560 px count size).
Consequences / follow-ups: non-Latin scripts need fonts with those glyphs (Anek has Latin only). Shaping is per word, so ligatures across words don't apply, as on canvas.

## 2026-12-20 — Scene port and renderer: how frames are drawn and checked
Decision:
- `yush-scene` ports the prototype's worlds line for line: the same seeded RNG (mulberry32, `hash`, `vnoise`), the same call order, and canvas rules where they matter (arc end-angle adjustment, colour channels truncated by `css()`, `(120+x)|0` truncating toward zero). `Scene::frame(t, opts)` returns a `DrawList` (fills, strokes, clips, one grain op) and holds no per-frame state.
- `tests/golden/prototype/lights.json` lists every window and bulb per world as the prototype builds them. The Rust worlds must match it to 1e-9, which catches any drift in RNG call order.
- `yush-render` draws with lyon + wgpu: 4x MSAA, premultiplied alpha blended in sRGB space (Rgba8Unorm, like a 2D canvas), static paths tessellated once and cached. A canvas drop shadow is the fill drawn into a slot of a half-resolution shadow atlas, blurred with a separable Gaussian (sigma = shadowBlur / 2, the canvas definition), then composited in the shadow colour at the offset, untransformed as canvas does. All of a frame's masks are drawn in one pass and blurred in two (per-slot sigma; gaps wider than any blur radius), and everything else is one main pass that composites each shadow just before its fill. Going from four passes per shadow to this cut a valley frame from 23 to 18 ms on an Intel iGPU. Clips use the stencil buffer with one id per clip, so the stencil never needs clearing mid-pass. Grain is a W3C soft-light pass of the 256-px tile in canvas pixels.
- The render golden test compares every `scene` golden (45 frames) and the grain golden. Per frame: SSIM on luma >= 0.98, and at most 1.5% of pixels off by more than 8 levels. Across all frames: on average at most 2.5% of pixels off by more than 4. Clean renders reach SSIM 0.9966 at worst, with 0.9% and 1.6% on the two pixel limits, on an Intel iGPU (GL) and on llvmpipe alike.
- CI installs Mesa lavapipe (`mesa-vulkan-drivers`) and runs the render tests with `WGPU_BACKEND=vulkan`. The 50 ms budget is checked only with `YUSH_PERF=1` because software rasterizers take about 0.8 s per frame. On an Intel Iris Xe a full 1080x1920 frame, with scene, render and readback, takes about 20 ms.
Why: SSIM alone missed a shadow drawn 12 px off (0.9967 fell only to 0.9922). With the pixel-share limits that mutation fails on both counts, while clean renders pass with margin.
Consequences / follow-ups: window light switch times come from `Scene::lights()` for audio clicks.

## 2026-12-20 — Vector renderer: lyon + our own wgpu pipeline (not vello)
Decision: tessellate paths with `lyon` and draw them with a small wgpu pipeline (MSAA 4× by default), plus our own passes for paper shadows (Gaussian blur), clipping (stencil) and the grain blend.
Spike (`spikes/renderer/`, same scene of sky gradient, radial glow and 10 paths, 1080×1920, Intel Iris Xe on the wgpu GL backend because no Vulkan driver is installed):
| | median frame | setup | notes |
|---|---|---|---|
| lyon, MSAA 4× | 5.0 ms | 6 ms | |
| lyon, MSAA 8× | 4.3 ms | <1 ms | |
| vello 0.12 (area AA) | 2.0–5.2 ms | 185 ms (8.2 s on first run) | crashed once on first launch ("a scoped thread panicked") |
Anti-aliasing quality was indistinguishable at 2× zoom on our large flat shapes.
Why: both are far inside the 50 ms budget. lyon output is plain triangles, so it runs on every backend, including WebGL2, which the browser editor needs as a fallback; vello needs compute shaders (WebGPU only). The effects this look depends on (blurred layer shadows, soft-light grain, clips) are custom passes either way, and they're simpler in a pipeline we own. Fewer moving parts, no first-launch crash.
Alternatives considered: vello (analytic AA, built-in blend modes and clip layers; no general blur; no WebGL2); vello_cpu/tiny-skia (CPU only, contradicts the wgpu decision).
Consequences / follow-ups: MSAA anti-aliasing differs slightly between GPU vendors, so render goldens compare with SSIM, not bytes. CI renders on lavapipe (Mesa's software Vulkan).

## 2026-12-20 — Rust parser, timeline and CLI (`check`, `timeline`)
Decision:
- `yush-script` parses strictly, as the spec says, where the prototype was lenient: unquoted `say` text, extra words after a keyword, unclosed quotes, `world` off the first line and empty scripts are errors. Every error lists what's allowed. All errors in a file are reported together.
- `yush-timeline` repeats the prototype's arithmetic in the same order. All five test stories match the prototype within 1 ms (in practice to the last float bit), tested in `crates/yush-timeline/tests/golden.rs`. Rust's own output is snapshotted in `tests/golden/timeline/` (`UPDATE_GOLDEN=1` to regenerate on purpose).
- Clicks for `lights on/off` are not timeline cues. They follow each window's switch time, which comes from world geometry, and the timeline must not depend on the scene. The scene/audio stage adds them, which also keeps a click in sync with its window. Flicker clicks and the off `thunk` don't depend on windows, so they stay in the timeline.
- The say character count uses Unicode scalar values (the prototype counts UTF-16 units; they agree for Latin text and differ for some emoji and rare scripts).
- Timeline JSON uses snake_case fields; the last text block's `t_end` is `null`.
- New dependency: `serde` (derive) in `yush-timeline`. The CLI parses arguments by hand (two commands don't justify an argument-parser dependency yet).
Why: exact, loud errors are what lets agents fix scripts in one pass; parity with the prototype keeps the look we approved.
Consequences / follow-ups: the scene crate must expose window switch times so audio can make the clicks.

## 2026-12-20 — Cut-paper redesign of the prototype; `world` command
Decision:
- The reference look is now cut paper: paper-band skies, wobbly cut edges (seeded noise), soft layer shadows, fibre grain, spot-ink palettes per mood. Replaces the flat-vector valley.
- Four worlds: `valley` (Himalayan town), `city` (Kathmandu rooftops: water tanks, wires, birds, string lights), `lake` (Pokhara: reflections, boats), `studio` (abstract shapes for products). Selected with a new command, `world <name>`: optional, first line, once, default `valley`. It was already reserved in the spec; the `seed N` option stays reserved.
- Display type is Anek Latin (Ek Type, OFL) instead of Poppins. Canvas 2D can't set variable axes, so `tools/fonts/build.py` cuts ExtraBold at widths 75–100 (5 steps) plus SemiBold, subset to Latin; the prototype loads them from `reference/fonts.js`. Words stretch from condensed to normal as they land. The Devanagari sibling (Anek Devanagari) is the path to Nepali and Hindi.
- Say text is left-aligned, larger, masked per line, and drawn as two paper layers (a contrasting back layer under the ink) so it stays legible on any world and mood. Layout shrinks to fit height as well as width, which fixes the old overflow.
- Count is an odometer: per-column roll with carries, not a blurred integer.
- Timing rules and audio cues are unchanged, so timelines keep the same shape (plus a `world` field).
- Test scripts are five real stories, one or more per world, which together still cover every command and argument.
Why: the first prototype looked like a generic flat explainer template, had one scene, and its type ignored the scene. Cut paper gives one distinctive, ownable look that suits local, handmade stories, and it renders deterministically.
Alternatives considered: type-first graphic poster style; polished faux-3D explainer style.
Consequences / follow-ups: the renderer needs layer drop shadows (blur) and a grain overlay, and both should be weighed in the vello vs lyon spike. Moods blend in OKLCh (lightness and chroma lerp, hue takes the short arc) so complementary moods don't pass through grey; `ink` flips across the middle 20% of a blend so type stays readable.

## 2026-12-20 — Workspace, test scripts, prototype goldens
Decision:
- Cargo workspace on stable Rust (pinned by `rust-toolchain.toml`), edition 2024. Crates are empty stubs with no inter-crate links yet; each phase adds the dependencies it uses (cargo warns on unused ones). The intended graph stays in `ARCHITECTURE.md`.
- Golden capture: `tools/golden/capture.mjs` (playwright-core + system Chromium, no browser download). It forces the prototype canvas to 1080×1920 at scale 1 with injected CSS. It runs offline with the fonts bundled in the repo, and every network request is blocked. Two runs give byte-identical PNGs (`node capture.mjs --verify`).
- Frames are taken at t = 0 and 8 evenly spaced times up to the script's duration (9 per script). Times and durations are listed in `tests/golden/prototype/manifest.json`. Each time is stored twice, `full` (with text) and `scene` (without text, for renderer work before text lands), at half size (540×960) with the paper grain off. One extra frame (`hackathon/grain/`) has the grain on. Full-size frames with grain were 2.3 MB each, 109 MB in total; now 17 MB.
- The capture also saves `window.__yush.TL` per script as `timeline.json`, the reference for the Rust timeline ±1 ms check.
- `serde_json` is a dev-dependency of `yush-cli` (fixture test). `yush timeline` will need it anyway.
Why: goldens must depend only on files in the repo, not the network or the machine's fonts.
Consequences / follow-ups: Goldens come from one Chromium build (version recorded in the manifest). Re-capturing on a different Chromium may change anti-aliasing slightly; Rust comparisons use SSIM, not exact bytes.

## 2026-12-20 — Rust + wgpu engine, browser-first product
Decision: Engine in Rust with wgpu. Browser editor uses the engine via wasm (WebGPU, WebGL2 fallback). Servers render headless for MP4 export.
Why: one codebase for browser, server and later desktop; performance; the engine is the product.
Alternatives considered: TypeScript-only engine (faster to iterate, weaker for server rendering); Manim backend (great math look, wrong style and slow); Remotion (licensing, AI writes code each time).
Consequences: keep the browser prototype as the visual reference until Rust reaches parity.

## 2026-12-20 — Script is the single source of truth; plain-word language
Decision: projects are stored as `.yush` scripts; UI and AI edits both modify the script. Language stays plain words with no expressions.
Why: editability, tiny AI output, and research showing unfamiliar programming-like formats increase model reasoning cost.

## Open questions
- Spec vs prototype: the prototype accepts `wait` with no number (defaults to 1) and reports problems as warnings. The spec says these are errors. The Rust parser follows the spec. Timeline goldens are only generated from valid scripts, so they are unaffected.
- Aspect ratios beyond 9:16: layout rules per pack?
- Sun left up at night: `sun rise` followed later by `mood night` with no `sun set` draws the sun next to the moon (seen in the benchmark pilot, p12). The script is valid, so the engine should resolve it, for example by setting the sun automatically when the mood turns night. That changes the prototype and goldens, so it needs a deliberate change to both.
