# Vision

## One line
Type a story idea, get a polished motion graphics video with sound — unique every time, fully editable, and made with a tiny fraction of the AI tokens other tools use.

## The problem
Today there are three ways to get an animated video from AI, and each is weak:
1. **AI writes animation code** (e.g. Claude Code + Remotion, or Manim). Thousands of tokens per video, written fresh every time, frequent bugs and repair loops, inconsistent look.
2. **AI generates video pixels** (Sora-style models). Expensive, slow, can't edit one detail, struggles with text and numbers.
3. **Template tools** (slides and social templates). Cheap but generic and mostly static.

## Our approach
Split the work by what each side is good at:
- **The AI is the writer and art director.** It writes a short story script and picks assets. That's all it pays tokens for.
- **The engine is the animator, designer, editor and sound designer.** Layered scenes, colour moods, kinetic typography, motion timing, sound on every beat, rendering and export — written once by us, reused for every video.

Example script (≈60 tokens) that produces an 18-second scored video:
```
world valley
mood night
say "Once a year,"
say "this valley stays up all night."
lights on
lights flicker
mood dusk
count 0 48 "hours"
sun rise
mood day
camera push
say "of building what"
say "Nepal needs next."
```

## The look we're aiming for
Cut paper in motion: every world is built from layered paper shapes with soft shadows, fibre grain and a few spot-ink colours per mood, so a mood change (night → dusk → day) re-inks the whole scene. Four worlds to start (Himalayan valley, Kathmandu rooftops, Pokhara lake, an abstract studio for products). Big left-aligned type rises from behind a paper edge and stretches from condensed to full width as it lands; numbers roll like an odometer; small living details (prayer flags, birds on wires, boats, windows) keep every frame alive; every beat has a sound. "Butter smooth." See `reference/yush-prototype.html`.

## What makes it defensible
The architecture can be copied; these can't, quickly:
1. **Guaranteed quality** — the engine's taste in motion, timing and sound.
2. **Asset library flywheel** — every generated or imported asset is normalized, tagged and reused; videos get cheaper and richer over time.
3. **Usage data** — script→video pairs and user edits train our own small model that writes scripts at near-zero cost, possibly on-device.
4. **Cost-sensitive use cases** — huge free tiers, bulk generation, many languages, real-time, South Asian markets.
5. **Instant editing** — change one line, not regenerate everything.

## The claim we must prove
"Roughly 100× fewer tokens per video than AI-writes-code approaches, at equal or better quality." Research shows compact formats can make models *reason more*, cancelling savings (see `docs/RESEARCH.md`). So the claim counts **all** tokens — instructions, reasoning, output and repairs — and is only made publicly after the benchmark in `docs/BENCHMARK.md`.

## Who it's for first
Creators and small teams who need short promo/explainer reels (events, hackathons, product launches, local businesses), and developers using coding agents who currently make videos with Remotion.
