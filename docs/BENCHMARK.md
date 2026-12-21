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

## How to run
```
bench/setup.sh                                   # once: yush binary, Remotion skills (pinned), blank Remotion project
node bench/run.mjs --prompts p01,p05,p12 --runs 1  # a pilot
node bench/run.mjs --all --runs 3                # the full benchmark (120 sessions)
```
- Each job is a fresh `claude -p` session in its own folder under `bench/runs/<stamp>/` (git-ignored). It loads project settings only, no MCP servers, and saves no session. Built-in tools and skills load the same in both arms, about 19.6k cached input tokens before the prompt.
- **Yush arm:** the folder holds `.claude/skills/yush/SKILL.md` and `bin/yush` on PATH.
- **Remotion arm:** the folder holds a blank Remotion 4.0.550 project with dependencies and the headless browser installed (hard-linked), plus all official Remotion agent skills at a pinned commit. Neither arm spends tokens or time installing anything.
- Prompt = the task from `bench/prompts.jsonl` + "Make it a 15–25 second vertical video (1080×1920) with sound, and save the final file as out.mp4 in the current folder. Work without asking questions and don't open a preview." + one line naming the tool.
- Every job appends a row to `bench/results.csv`:
  - tokens: input, cache write, cache read, output, and thinking (`output_tokens_details.thinking_tokens`, part of output);
  - cost, turns, tool calls, wall time;
  - `yush check` and render runs, with how many failed (= repair rounds);
  - the MP4: exists, duration, audio stream, 1080×1920, valid.
- Defaults: `--model sonnet`, `--budget 3` (USD cap per session), `--timeout 30` (minutes).
