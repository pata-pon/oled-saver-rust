# Bauhaus design asset pack - credits and license

All files in `assets/bauhaus/` are **original project work**, authored by hand for OLED Saver as SVG vector geometry and CSS. They are released under **CC0 1.0 Universal (CC0-1.0)** - public domain dedication. No attribution is required. No third-party images, icon packs, fonts, text outlines, or downloaded vectors were used, and nothing here is derived from attribution-encumbered material.

The visual language is an original interpretation of 1920s Bauhaus / Dessau principles: strict grids, primary colours, circles, squares, triangles, quarter-circle fans, stripes and dot grids. The letterforms in the monogram are drawn from arcs and rings, so the pack has **no font dependency**.

## Palette tokens

| Token | Light theme | Dark theme |
| --- | --- | --- |
| `--bh-bg` | `#F3F0EA` off-white | `#121212` |
| `--bh-ink` | `#1C1B19` ink | `#F3F0EA` off-white |
| `--bh-red` | `#E63326` | `#FF4438` |
| `--bh-yellow` | `#F4C430` | `#FFD23F` |
| `--bh-blue` | `#1E4FD8` | `#4D7CFF` |

## Files

| File | ViewBox | Default ground | Description |
| --- | --- | --- | --- |
| `bauhaus-mark.svg` | `0 0 128 128` | light | "OS" monogram: a yellow pixel-halo disc behind an ink O ring, a geometric two-arc S in ink, a red quarter fan in the top-right corner and a blue triangle in the bottom-left corner. |
| `bg-motif.svg` | `0 0 480 320` | light | Decorative Dessau tile: striped red/off-white/yellow quarter-circle fan (top-left), big blue circle, 4 x 3 ink dot grid, 45-degree ink diagonal stripes clipped to the lower-left 160 px square, a yellow triangle overlapping the blue circle, and a split ink/red square (bottom-right). Interior elements stay inside the tile, so it repeats cleanly as a background motif. |
| `checkbox-off.svg` | `0 0 32 32` | light | Unchecked checkbox: off-white tile with a heavy 3 px ink square outline, sharp mitred corners. |
| `checkbox-on.svg` | `0 0 32 32` | light | Checked checkbox: blue tile, ink square outline and a square-capped yellow geometric tick. |
| `pattern-glyphrain.svg` | `0 0 320 200` | dark | Preview art for the `glyphRain` screensaver: eight columns of falling geometric glyphs (squares, rings, triangles, quarter discs, diamonds, plus signs, half discs, dots) with ink/blue trails and yellow or red leading glyphs. |
| `pattern-fireflies.svg` | `0 0 320 200` | dark | Preview art for the `fireflies` screensaver: concentric-ring lantern orbs in yellow, red and blue drifting along dotted flight trails, with geometric plus/diamond sparkles and star dust. |
| `pattern-aquarium.svg` | `0 0 320 200` | dark | Preview art for the `aquarium` screensaver: five half-disc fish with triangle tails and fins, ring bubbles, capsule seaweed, pebbles, a blue seabed strip and a red/yellow striped quarter-circle coral fan in the bottom-right corner. |
| `pattern-mascot.svg` | `0 0 320 200` | dark | Preview art for the `mascot` screensaver: a geometric owl (arch body, circle head, triangle ear tufts, half-disc wings, concentric eyes, kite beak, dotted belly panel), a yellow crescent moon, sparkles, a blue dot grid and a red corner quarter disc. |
| `theme-light.svg` | `0 0 120 80` | light | Light theme swatch card: rising yellow sun with five red butt-capped rays over a blue mountain and ink horizon, plus four palette swatches (ink, red, yellow, blue). |
| `theme-dark.svg` | `0 0 120 80` | dark | Dark theme swatch card: yellow crescent moon and geometric stars over a blue mountain and ink horizon, plus the four dark-palette swatches. |
| `bauhaus-tokens.css` | - | both | Shared token sheet: light/dark custom properties, wrapper classes `.bh-theme-light` / `.bh-theme-dark` (and `data-bh-theme`) that flip inlined SVGs, and the shared `.bh-*` fill / `.bh-stroke-*` stroke palette classes. |

## Colour swapping

Every SVG is self-contained and works in two modes:

1. **Standalone rendering** (`<img>`, WebView2, resvg, native rasterisers): each element carries literal `fill` / `stroke` attributes for its default palette, so no CSS support is needed and the artwork always renders with the intended light or dark colours.
2. **Inline / themed rendering** (HTML, WebView2, any CSS-capable SVG host): each file embeds its own `<style>` block with default tokens scoped to `svg.bh-svg.bh-on-light` (light defaults) or `svg.bh-svg.bh-on-dark` (dark defaults), plus palette classes:
   - fills: `.bh-bg`, `.bh-ink`, `.bh-red`, `.bh-yellow`, `.bh-blue`
   - strokes: `.bh-stroke-bg`, `.bh-stroke-ink`, `.bh-stroke-red`, `.bh-stroke-yellow`, `.bh-stroke-blue`

   Override the five custom properties (`--bh-bg`, `--bh-ink`, `--bh-red`, `--bh-yellow`, `--bh-blue`) to re-skin an asset. Ways to override:

   - Include `bauhaus-tokens.css` and wrap inlined SVGs in `.bh-theme-light` or `.bh-theme-dark` to flip their palette (for example, a dark-ground pattern preview inside a light panel).
   - Add a rule with specificity `0,3,1` or higher, e.g. `.my-surface svg.bh-svg.bh-on-light { --bh-red: #C81E1E; }`.
   - Set `style="--bh-red: #C81E1E"` directly on the inline `<svg>` element.

The pattern previews (`pattern-*.svg`) and `theme-dark.svg` default to the **dark** palette because they depict dark screensaver scenes; all other assets default to the **light** palette.

## License

**CC0 1.0 Universal (CC0-1.0) - Public Domain Dedication**

To the extent possible under law, the OLED Saver project has waived all copyright and related or neighboring rights to the files in `assets/bauhaus/`. You can copy, modify, distribute and perform the work, even for commercial purposes, all without asking permission and without attribution. The work is provided "as is" without warranties of any kind. Full text: <https://creativecommons.org/publicdomain/zero/1.0/legalcode>
