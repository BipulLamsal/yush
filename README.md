# Yush

A short story script becomes a scored, animated vertical video. The AI writes only the script; the engine owns the art, motion, timing, sound and rendering.

![Frames from the four worlds: valley, city, lake and studio](docs/images/worlds.jpg)

```
world valley
mood night
say "Once a year,"
say "this valley stays up all night."
lights on
mood dusk
count 0 48 "hours"
sun rise
mood day
say "Build what's next."
```

That is the whole input: about 60 tokens for an 18-second 1080×1920 video with sound. The language is plain words with no syntax to learn ([`docs/SCRIPT_SPEC.md`](docs/SCRIPT_SPEC.md)). Every error names the line, what's wrong and what's allowed, so an agent can fix a script on its own.

## Use it

Needs stable Rust, a GPU driver (Vulkan, Metal, DX12 or GL; Mesa's lavapipe works without a GPU) and, for video, `ffmpeg` on PATH.

```
cargo run --release -p yush-cli -- check story.yush               # validate; prints every error
cargo run --release -p yush-cli -- timeline story.yush            # compiled timeline as JSON
cargo run --release -p yush-cli -- frame story.yush --t 8.6 -o frame.png
cargo run --release -p yush-cli -- render story.yush -o story.mp4 # add --fps 60 or --width 720
```

For coding agents, [`skills/yush/SKILL.md`](skills/yush/SKILL.md) is the whole manual (under 400 tokens).

## How it works

`script → timeline → scene → frames + sound → MP4`, with each stage a crate under `crates/`:

| Crate | Does |
|---|---|
| `yush-script` | parses and validates the script |
| `yush-timeline` | turns it into timed events, text blocks and sound cues |
| `yush-scene` | the four worlds, mood palettes, kinetic type; a pure function of time |
| `yush-render` | lyon + wgpu: cut-paper fills, soft shadows, grain |
| `yush-audio` | synthesized sound effects and mood drone, mixed offline |
| `yush-export` | streams frames and sound through ffmpeg |
| `yush-cli` | the `yush` command |

The browser prototype in [`reference/yush-prototype.html`](reference/yush-prototype.html) is the visual and timing reference. Tests hold the Rust engine to it:
- frame-by-frame image similarity on 90 golden frames;
- word positions to 0.001 px;
- the full sound-cue list;
- the sound's loudness envelope, rendered from the prototype's own Web Audio graphs.

## Docs

[Vision](docs/VISION.md) · [Architecture](docs/ARCHITECTURE.md) · [Script spec](docs/SCRIPT_SPEC.md) · [Build plan](docs/PHASES.md) · [Decisions](docs/DECISIONS.md) · [Token benchmark](docs/BENCHMARK.md)
