# Build plan

Work one phase at a time. Each phase ends with its acceptance checks passing and a short note in `docs/DECISIONS.md` (what was decided, what's still open).

---

## Phase 0 — Repo and reference (½ day)
**Goal:** a workspace where "correct" is measurable.
- Cargo workspace with the crates in `ARCHITECTURE.md` (empty stubs are fine).
- `tests/scripts/`: the sample script from `SCRIPT_SPEC.md` plus 4 more covering every command and every mood.
- Golden frames from the prototype: a small headless-browser script (Playwright is fine) that opens `reference/yush-prototype.html`, loads each test script with `window.__yush.load(src)`, calls `window.__yush.seek(t)` at fixed times, and saves PNGs to `tests/golden/prototype/`.
- CI: `cargo test`, `cargo fmt --check`, `cargo clippy -D warnings`.

**Done when:** `cargo test` runs green and golden PNGs exist for every test script at ≥6 times each.

---

## Phase 1 — Script + timeline (1–2 days)
**Goal:** scripts compile to exactly the timeline the prototype produces.
- `yush-script`: tokenizer, parser, AST, validation, error messages per spec.
- `yush-timeline`: events, text blocks, audio cues, total duration (rules in `SCRIPT_SPEC.md`).
- `yush-cli check` and `yush-cli timeline` (JSON output).

**Done when:**
- Every command and error case has a test; error messages match the spec format.
- Timeline durations and event times match the prototype within 1 ms for all test scripts (export the prototype's compiled timeline via `window.__yush.TL` for comparison).

**Out of scope:** rendering, audio synthesis.

---

## Phase 2 — Renderer spike, then the four worlds (4–6 days)
**Goal:** render every world at any `t` headlessly with wgpu.
1. **Spike (time-boxed, 1 day):** render 10 filled paths + a gradient + a radial glow headless to PNG with (a) `vello` and (b) `lyon` + a simple wgpu pipeline. Compare quality (anti-aliasing), speed for 1080×1920, wasm support. Write the decision.
2. `yush-scene`: palettes and colour roles, mood blending, layers with parallax, paper-band sky, cut-paper edges, layer shadows and grain, and the four worlds from the prototype (valley, city, lake, studio) with sun, moon, stars, clouds and lights. Port geometry from the prototype; keep the seeded RNG.
3. `yush-render`: draw list → GPU → PNG. `yush-cli frame`.

**Done when:** frames for every test script match prototype goldens with a perceptual diff under an agreed threshold (start with SSIM ≥ 0.92; text excluded until Phase 3), and one frame renders in < 50 ms on a laptop GPU.

---

## Phase 3 — Kinetic type (2–4 days)
**Goal:** text that looks and moves like the prototype.
- Font loading: Anek Latin ExtraBold at five widths plus SemiBold (`assets/fonts/`, OFL; built by `tools/fonts/build.py`). The engine may use the variable font directly.
- `say` layout (left-aligned, wrap at 920 px, shrink to fit width and height), masked rise with width stretch, two-layer paper letters, exit lift.
- `count` odometer with per-column roll, smear at speed, landing bump; label in front.

**Done when:** golden comparisons pass with text included; no visible shimmer when scrubbing frame by frame.

---

## Phase 4 — Audio + MP4 export (2–3 days)
**Goal:** `yush render story.yush -o out.mp4` produces the full scored video.
- `yush-audio`: synthesize each SFX type and the mood drone (port the Web Audio graphs from the prototype), mix cues offline to 48 kHz WAV.
- `yush-export`: render frames at 30 and 60 fps, pipe to ffmpeg with the WAV, H.264 + AAC.

**Done when:** the sample script renders to an 18 s MP4 with sound in sync (a click lands within one frame of its window lighting), and rendering is faster than real time on a laptop.

---

## Phase 5 — Claude Code integration + benchmark (2–3 days)
**Goal:** coding agents can make Yush videos, and we can measure the token claim.
- `skills/yush/SKILL.md`: short guide for agents (commands table, 2 examples, `yush check` before `yush render`). Keep it under ~400 tokens; every token in it is paid on every request unless cached.
- Run the benchmark in `docs/BENCHMARK.md`.

**Done when:** the benchmark table is filled in with real numbers, including reasoning tokens and repairs.

---

## Phase 6 — Browser editor (4–7 days)
**Goal:** the prototype experience, powered by the Rust engine.
- `yush-wasm`: render at t to a WebGPU canvas (WebGL2 fallback), live audio via Web Audio from the same cue list.
- TypeScript UI: script editor with inline errors, timeline scrubber, play/pause, mute, AI box ("write new" / "edit current").
- Re-compile on edit and replay from the edited block.

**Done when:** editing a line updates the preview in < 200 ms, 60 fps playback on a mid-range laptop.

---

## Phase 7 — Asset system (1–2 weeks)
**Goal:** worlds and props as data, not code. See `docs/ASSETS.md`.
- Pack format (`pack.json`, generators, role-coloured SVG props via `usvg`).
- Move the four prototype worlds into packs (`packs/valley/`, `packs/city/`, `packs/lake/`, `packs/studio/`) with no world-specific engine code.
- New commands: `world`, `prop` (log in DECISIONS).

**Done when:** the same script renders in two different worlds with no engine code changes.

---

## Phase 8 — AI art director + asset pipeline (ongoing)
- Art director prompt: story → world settings, palette, list of needed props.
- Library lookup by tags; on a miss, generate (LLM-written SVG for simple props; image model → `vtracer` or OmniSVG for complex) → style normalizer → save with licence and tags.
- Log every script, edit and render as training data for a small fine-tuned script model.
