# Assets

## Principle: generate first, store everything
Three asset kinds, cheapest first:
1. **Procedural generators** — code that builds terrain, skylines, forests, water, clouds from parameters and a seed. Zero cost per video, infinite variety. Most worlds should be generators.
2. **Props** — specific objects (bus, phone, person, stupa) as SVG with colour roles. From: our illustrators, CC0 packs, LLM-written SVG, or image model → vectorizer.
3. **Sound sets** — SFX per event type and mood beds. v0 is fully synthesized; recorded sets can be added per pack.

## Colour roles (never fixed colours)
Assets reference roles; the active mood palette supplies colours (spot inks, 3–4 dominant per mood). v0 roles (from the prototype), shared by every world:
`skyA, skyB` (sky paper bands, top to horizon) · `far, mid, near, front` (depth planes, back to front) · `snow` · `accent, accent2` (boats, shapes, the count numerals) · `light` (lit windows and bulbs) · `ink` (type) · `sun` · plus scalars `stars, moon, lit` (0–1 visibility/brightness). Derived tones (lit faces, shadows, water, the paper behind letters) are mixes of these, computed by the engine.
Planned generic roles for props: `silhouette, lit, shadow, accent, glow, ink`.

In SVG props, fills use `fill="role:lit"` style tokens (resolved at load), or a CSS class `r-lit`; the importer rejects literal colours unless the prop is marked `fixed_colors: true` (e.g. prayer flags, flags of countries) — those are still tinted toward the scene by a pack-level factor.

## Pack layout
```
packs/himalaya/
  pack.json        name, layers (+ parallax depth), roles, palettes, slots, generators, props, sounds, licence
  generators/      parameters + code references (peaks, hills, city, flags)
  props/*.svg      role-coloured
  sounds/          optional recorded SFX overriding synthesized ones
```
`slots` name the places text and props can go (`text_main`, `number_behind`, `label_front`, `ground_left`, `ground_right`, `sky_left`…), so scripts never specify coordinates.

## Asset pipeline (Phase 8)
```
need "tea plant" → library lookup (tags) → hit: use
                                         → miss: generate
   simple → LLM writes SVG with roles
   complex → image model (flat style) → vtracer / OmniSVG → SVG
→ style normalizer: simplify paths, merge to 2–3 tones, map to roles, strip outlines/gradients
→ save with tags, source, licence, cost → available to all future videos
```

## Licensing rules
- Every asset stores `source`, `licence`, `author` in its metadata.
- Import only from sources with explicit licences (our own work, CC0, CC-BY with attribution recorded, paid stock with a valid licence). No scraping arbitrary images.
- Fonts ship with their licence file.
