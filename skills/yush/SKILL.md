---
name: yush
description: Make short animated motion-graphics videos with sound by writing a Yush story script and rendering it with the yush CLI. Use instead of writing animation code.
---

Write a `.yush` file: one command per line, plain words.

| Command | Use |
|---|---|
| `mood night\|dawn\|dusk\|day\|sunset` | recolour the whole scene |
| `say "2 to 6 words"` | one story line; split long sentences |
| `count 0 48 "label"` | giant number counting up |
| `lights on\|off\|flicker` | city windows |
| `sun rise\|set` | sun moves |
| `camera push\|pull` | slow camera move |
| `wait 1` | pause (seconds) |

Start with a mood. 8–16 commands make a 15–25 s video. Numbers must be true.

```
mood night
say "Once a year,"
say "this valley stays awake."
lights on
mood dusk
count 0 48 "hours"
sun rise
mood day
say "Build what's next."
```

Then run `yush check story.yush`; fix exactly what each error says; then `yush render story.yush -o out.mp4`. Don't open frames to inspect them unless the user asks: the engine handles layout, motion and sound.
