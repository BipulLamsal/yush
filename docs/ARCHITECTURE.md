# Architecture

## Data flow
```
story.yush (script)          ← written by AI or user; single source of truth
   │  yush-script: parse + validate (line-precise errors)
   ▼
Script AST
   │  yush-timeline: compile to absolute times
   ▼
Timeline  { events[], text_blocks[], audio_cues[], duration }
   │  yush-scene: resolve world/pack, layout, palettes, props
   ▼
Scene (static geometry + time-dependent state functions)
   │  yush-render: state_at(t) → draw list → wgpu
   ▼
Frame(t)  ─────────────┐
                       │  yush-export: frames + yush-audio mix → ffmpeg → MP4
Audio cues → yush-audio (offline mix to WAV, or live in browser)
```

## Crates (Cargo workspace)
| Crate | Responsibility | Depends on |
|---|---|---|
| `yush-script` | Tokenizer, parser, validator, AST, error messages | — |
| `yush-timeline` | Turns AST into timed events, text blocks and audio cues using the timing rules in `SCRIPT_SPEC.md` | script |
| `yush-scene` | World packs, colour roles and palettes, layout (text slots, number slot), procedural generators, state functions (`palette_at`, `sun_at`, `window_light_at`…) | timeline |
| `yush-render` | Draw list → GPU. Vector fill, gradients, text, blur pass. Offscreen/headless and surface targets | scene, wgpu |
| `yush-audio` | SFX synthesis (pop, whoosh, tick, thump, click, buzz, chime, swell) + mood drone; offline mix to WAV | timeline |
| `yush-export` | Frame loop, PNG/MP4 output via ffmpeg | render, audio |
| `yush-cli` | `check`, `timeline`, `frame`, `render` commands | all |
| `yush-wasm` (Phase 6) | Browser bindings: load script, render at t, play/scrub, audio via Web Audio | render, audio |

## Core rules
- **Pure time function.** Every visual property is computed from `t` and the compiled timeline. The prototype does this (`palAt(t)`, `sunAt(t)`, `winAt(w,t)`); keep that design.
- **Mood blending is sequential.** Start from the first mood; for each mood event with `t0 <= t`, blend toward it by `ease((t - t0) / len)`. This makes overlapping changes behave. Colours blend in OKLCh (short hue arc); the `ink` role flips over the middle 20% of a blend.
- **Layers and parallax.** Each layer has a depth factor (sky 0, stars .05, sun/moon .1, clouds .2, big number .25, far .35, mid .5, near .65–.8, front 1, foreground 1.15–1.3, text 0 = fixed to screen; each world lists its own layers). Camera drift and push scale/offset layers by their factor.
- **Canvas space.** Logical canvas 1080×1920 (9:16). Other aspect ratios come later via layout rules, not by stretching.
- **Seeded randomness.** Scene generation and window/flicker patterns use a seed (from the script or a hash of it) so the same script always renders the same video.
- **Draw list as the render boundary.** Scene produces a list of primitives (fill path, gradient rect, text run, blur group). The renderer knows nothing about moods or stories. This keeps renderers swappable (wgpu now, others later) and makes golden tests easy.

## Draw primitives (v0)
- `Path { points|curves, fill: Color | LinearGradient | RadialGradient, opacity }`
- `Rect { x, y, w, h, fill, opacity }`
- `Text { string, font, size, x, y, align, color, opacity, scale, blur }`
- `Group { transform, opacity, blur, children }` — blur is a post pass for the group
All colours resolved from roles before reaching the renderer.

## Testing strategy
- Parser: table tests per command, plus error-message snapshots.
- Timeline: golden JSON for the sample scripts in `tests/scripts/`.
- Render: golden PNGs at fixed times, compared with a perceptual tolerance. First goldens come from the browser prototype (Phase 0) so the Rust engine is measured against the look we already like.
- Audio: the full cue list (window clicks included) matches the prototype's. The mix's 10 ms loudness envelope is compared with the prototype's own Web Audio graphs rendered offline in Chromium (`audio.json` per story): correlation, level difference and energy. It is not compared sample by sample, because the noise is seeded differently on each side.
- Export: an end-to-end MP4 test checks the streams and frame count, decodes the sound, and finds a window click within one frame of its cue.
