# Token benchmark

## Question
For the same short motion graphics videos, how many tokens (and dollars, and minutes) does Yush need compared with an AI writing animation code, at comparable quality?

## Arms
1. **Yush** — Claude Code with the Yush skill; writes a `.yush` script, runs `yush check`, then `yush render`.
2. **Remotion** — Claude Code with the official Remotion skill; writes React/Remotion code and renders.
Same model, same effort setting, fresh session per job, same prompt wording apart from the tool.

## Tasks
20 prompts for 15–25 s vertical reels: event teasers, product launches, "did you know" facts, countdowns, announcements. Each must include at least one number and one change of mood/time. Store prompts in `bench/prompts.jsonl`.

## Measure per job
- Input tokens (split: cached vs uncached), output tokens, **reasoning tokens**, repair rounds, total cost at list prices
- Wall time to final MP4
- Valid on first try? Valid after repairs?
- Quality: 5 blind raters score 1–5 on look, motion smoothness, readability, sound; plus pass/fail on "matches the prompt"

Run each (task, arm) 3 times. Report medians and the per-task ratio Yush/Remotion.

## Rules
- Count **everything** the session spends, including the skill text and reasoning. Recent research found compact formats can raise reasoning enough to erase savings (see `RESEARCH.md`), so answer length alone proves nothing.
- Report results whatever they show. If Yush loses on some task types, that's a roadmap item, not something to hide.
- Re-run after major script-language changes and after fine-tuning a small model.

## Output
`bench/results.csv` and a short `bench/REPORT.md` with the table, 3 side-by-side example videos, and caveats.
