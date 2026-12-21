# Yush — notes for coding agents

Yush is an AI-native motion graphics engine. A short story script (~60 tokens) becomes a polished, scored, animated vertical video. The AI writes only the script; the engine owns art, motion, timing, sound and rendering.

Read these before writing code:
- `docs/VISION.md` — what we're building and why (2 min read)
- `docs/ARCHITECTURE.md` — crates, data flow, core rules
- `docs/SCRIPT_SPEC.md` — the Yush script language v0 (source of truth for parsing and timing)
- `docs/PHASES.md` — the build plan; work on the current phase only
- `reference/yush-prototype.html` — working browser prototype. It is the **visual and timing reference**. Open it in a browser. When unsure how something should look, move or sound, match the prototype.

## Stack
- Rust (stable), Cargo workspace under `crates/`
- Rendering: `wgpu` (WebGPU in browser via wasm, native/headless on servers)
- Vector shapes: `lyon` tessellation + our own wgpu pipeline (see `docs/DECISIONS.md`)
- Text: `rustybuzz` shaping, glyphs drawn as vector paths through the same pipeline (see `docs/DECISIONS.md`)
- Audio: synthesized SFX only (no background drone), mixed offline to WAV for export
- Video: `ffmpeg` (external binary) to mux frames + audio into MP4
- Browser editor UI (Phase 6+): TypeScript, engine loaded as wasm

## Non-negotiable rules
1. **Rendering is a pure function of time.** `render(scene, t) -> frame`. No hidden per-frame state; scrubbing, parallel rendering and tests depend on this. Randomness uses seeded RNG only.
2. **The script is the single source of truth.** UI edits and AI edits both change the script. Nothing else holds project state.
3. **The AI never places pixels.** Script commands describe meaning ("mood dusk", "count 0 48"). Layout, colour, motion and sound are engine decisions.
4. **Errors are loud and precise.** Every parse or validation error names the line, the problem, and the allowed values. Agents fix scripts from these messages, so they must be exact. Never silently ignore input.
5. **Keep the language plain.** No expressions, loops, variables or symbols with special meaning. A model must be able to write it with no training. Any addition to the language needs a note in `docs/DECISIONS.md`.
6. **Assets use colour roles, never fixed colours** (see `docs/ASSETS.md`).
7. **Determinism is tested.** Golden frames (PNG at fixed times) and golden timelines (JSON) live in `tests/golden/`. A change that alters them must update them on purpose and say why in the commit.

## Commands (once Phase 1 lands)
```
cargo test --workspace            # all tests
cargo run -p yush-cli -- check story.yush
cargo run -p yush-cli -- timeline story.yush      # prints compiled timeline JSON
cargo run -p yush-cli -- frame story.yush --t 8.6 -o frame.png
cargo run -p yush-cli -- render story.yush -o out.mp4
```

## Working style
- Small PRs, one phase task each. Tests with every change.
- Don't start a later phase's work early. If a later-phase need blocks you, write it in `docs/DECISIONS.md` under "Open questions" and continue.
- Prefer clear code over clever code; this engine will be read by many agents.
- When a spike is required, build the smallest thing that answers the question, write the answer down, then delete or isolate the spike code.
