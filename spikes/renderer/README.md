# Renderer spike (vello vs lyon)

Isolated from the workspace. Draws the same test scene (sky gradient, radial
glow, 10 filled paths) at 1080x1920 headless with each renderer and prints
timings. The result is recorded in `docs/DECISIONS.md`.

    cargo run --release -- lyon|lyon8|vello [frames]
