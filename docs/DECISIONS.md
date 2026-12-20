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

## 2026-12-20 — Phase 0: workspace, test scripts, prototype goldens
Decision:
- Cargo workspace on stable Rust (pinned by `rust-toolchain.toml`), edition 2024. Crates are empty stubs with no inter-crate links yet; each phase adds the dependencies it uses (cargo warns on unused ones). The intended graph stays in `ARCHITECTURE.md`.
- Golden capture: `tools/golden/capture.mjs` (playwright-core + system Chromium, no browser download). It forces the prototype canvas to 1080×1920 at scale 1 with injected CSS, so the prototype file is unchanged. It runs offline: the Google Fonts request is answered with bundled `assets/fonts/Poppins-{SemiBold,ExtraBold}.ttf` (OFL, licence alongside), and other network requests are blocked. Two runs give byte-identical PNGs (`node capture.mjs --verify`).
- Frames are taken at t = 0 and 8 evenly spaced times up to the script's duration (9 per script). Times and durations are listed in `tests/golden/prototype/manifest.json`.
- The capture also saves `window.__yush.TL` per script as `timeline.json`, the reference for Phase 1's ±1 ms check.
- `serde_json` is a dev-dependency of `yush-cli` (fixture test). Phase 1 will need it for `yush timeline` output anyway.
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
- Text height overflow: the prototype's shrink-to-fit checks line width only, so a long `say` (see `tests/scripts/long-text.yush`) wraps to 7 lines and runs off the top of the frame. Phase 3 should also shrink to fit a maximum block height. Phase 1 should consider a validation warning or error for very long `say` text. The goldens keep the prototype's current behaviour.
- Spec vs prototype: the prototype accepts `wait` with no number (defaults to 1) and reports problems as warnings. The spec says these are errors. Phase 1 follows the spec. Timeline goldens are only generated from valid scripts, so they are unaffected.
- vello vs lyon (Phase 2 spike)
- Licence for the display font if we move off Poppins (OFL)
- Aspect ratios beyond 9:16: layout rules per pack?
