# Token benchmark: pilot

**Status:** pilot only, 3 prompts × 2 arms × 1 run, Claude Sonnet, 2026-12-21. Not yet the full benchmark (20 × 2 × 3) and no blind quality ratings yet. Treat the numbers as direction, not proof.

## Results

| | Yush | Remotion | Remotion ÷ Yush |
|---|---|---|---|
| Valid MP4 (15–25 s, 1080×1920, sound) | 3 / 3 | 3 / 3 | |
| Cost per video (mean) | $0.046 | $0.134 | 2.9× |
| Output tokens (mean) | 547 | 4,419 | 8.1× |
| of which thinking | 26 | 276 | 10.6× |
| Model time (API, mean) | 5.6 s | 31.2 s | 5.6× |
| Wall time (mean) | 25 s | 84 s¹ | 3.4× |
| Turns / tool calls (mean) | 4 / 2 | 6.7 / 5 | |
| Repair rounds | 0 | 0 | |
| Cache read + write tokens (mean) | 69.2k | 118.3k | 1.7× |

¹ p01-remotion's wall time (9,264 s) is left out: its API time was 37 s and its render finished hours later, most likely because the machine slept during the run. The other two Remotion jobs took 77 s and 92 s.

Per-job rows are in [`results.csv`](results.csv).

## What it shows
- **Output tokens drop by 8×, and reasoning does not eat the saving.** Thinking tokens fell 10×, which is the risk named in `docs/BENCHMARK.md`.
- **Cost falls only 3×** because most of every session's bill is fixed: Claude Code's own system prompt and tools, about 20k cached tokens, re-read on each turn. Yush needs fewer turns (4 against 6–7), so that overhead shrinks too, but it still dominates. With a smaller harness (the API directly, a fine-tuned small model), the gap should widen toward the output-token ratio.
- **No repairs in either arm.** Every Yush script passed `yush check` first time, and every Remotion project rendered first time. Both arms are reliable on these prompts.

## Looks (first impressions, not ratings)

![Yush and Remotion frames for p05 (Everest) and p12 (solar lamp)](images/pilot-p05-p12.jpg)

Rows from top: p05 Yush, p05 Remotion, p12 Yush, p12 Remotion.
- Remotion's videos were built from scratch each time: a different design per prompt, plain fonts, small type, and a custom drawing where it mattered (the lamp in p12).
- Yush's look is consistent and finished, with large type and a lit city. But in p12 the script says `sun rise` and later `mood night`, and **the sun stays up in the night sky next to the moon**. The engine should handle that combination, not the script writer. This is now an engine to-do: open question in `docs/DECISIONS.md`.

## Caveats
- 3 prompts, 1 run each: no variance estimate.
- The Remotion arm loads all 15 official Remotion skills, as `npx remotion skills add` would. That is realistic, but it adds to Remotion's fixed context.
- Both arms also load the built-in Claude Code skills installed on the test machine, the same for both.
- Quality has not been rated. A cheaper video only counts if people like it as much.

## Next
1. Fix the sun-at-night flaw, then re-run the pilot.
2. Full run: `node bench/run.mjs --all --runs 3` (120 sessions; at pilot prices, about $11).
3. Blind ratings by 5 people, on randomized pairs.
