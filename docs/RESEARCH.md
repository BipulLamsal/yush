# Research notes (December 2026)

## Most important: "Shorter Is Not Cheaper" (Huang, Oct 2026)
arXiv 2610.32129. Compared a declarative animation spec (JSON timeline + fixed runtime) with free-form HTML/JS for LLM-generated explanations, 20 tasks, Claude Opus/Sonnet/Haiku and Qwen3-14B.
- Spec answers were 25–48% shorter, but models reasoned far more before writing specs, so total output tokens were roughly equal; with repair rounds the spec arm cost slightly more for all three Claude models.
- First-try validity was lower for specs (Claude 85–95% vs 100% for HTML; Qwen 13% vs 85%).
- Author's advice: judge by total generation cost including reasoning; prefer formats models already know or fine-tune on the format; cache static format docs; avoid field-dependent syntax markers; surface errors loudly.

**What we take from it:** keep Yush's language far simpler than a programming format (story beats, no expressions); keep the skill text short and cacheable; measure reasoning tokens; fine-tune a small model early.

## LLMs animating directly are weak
MotionGraphicsBench (Figma AI, Nov 2026, arXiv 2611.10592): 100 tasks animating a given SVG from a prompt; of 32 LLMs, only three exceeded 50% pass@1. Supports letting the engine own motion.

## Vector animation and SVG generation models (asset pipeline candidates)
- OmniLottie (CVPR 2026): open weights, text/image/video → Lottie animation; reported ~97% success for text-to-Lottie.
- LottieGPT (CVPR 2026): tokenized Lottie generation; 660K animation dataset.
- OmniSVG (open weights, 3B/4B/7B) and StarVector: text/image → SVG.
- vtracer: open-source raster → vector tracer written in Rust.

## Baseline competitor workflow
Claude Code + Remotion Agent Skills: the agent writes React video code per video and renders it. Remotion is source-available and needs a paid licence for companies.

## Earlier context
- LLM → Manim pipelines (Manimator; LLM2Manim, Apr 2026) show animated explanations can beat slides for learning, but LLM-written Manim code frequently has overlap and "visual-logic drift" (ManiBench; OmniManim).
- AI slide tools (Gamma, Prezi AI) are a crowded market; motion-first, sound-designed reels are not.
