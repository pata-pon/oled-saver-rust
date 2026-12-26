# OLED Saver — Logo Concept Candidates

Six original logo/icon candidates for **OLED Saver**, drawn in a Bauhaus / Dessau geometric language and using only colours from the app's dark and light palettes.

> **Status: candidates pending user selection.** None of these marks is final. Nothing in this folder replaces or modifies the existing app icon (`assets/OledSaverPixIcon.*`), the in-app header mark, or the existing assets under `assets/bauhaus/`.
>
> All artwork in this folder is **original project work**, created as flat geometric primitives on a 512 × 512 grid. There are no gradients, outlines, filters, embedded rasters, external assets or baked-in text in any mark. Every SVG is hand-readable with comments.

![OLED Saver logo candidates — contact sheet](logo-contact-sheet.png)

## Review files

| File | What it is |
| --- | --- |
| `logo-contact-sheet.png` | 2000 × 1500 review board. All six concepts labelled 01–06 and shown at **220 px** and at **actual 32 px**, each on the dark ground `#1A1D22` and the light ground `#F2EFE6`. |
| `concept-N-<name>.svg` | 512 × 512 vector master (`viewBox="0 0 512 512"`). |
| `concept-N-<name>.png` | 512 × 512 preview of the SVG on its intended ground, RGBA with transparent outside corners. |
| `concept-N-<name>-small.png` | Small-size proof strip showing the mark at actual **16, 24, 32, 48 and 64 px** on dark and light grounds. |

## Concepts

| # | Concept | Idea / rationale | Palette (exact hex values and roles) | How it reads at 16–32 px | Files |
| --- | --- | --- | --- | --- | --- |
| 01 | **Low Dial** | A rotary dimmer turned down to 25% light: one yellow quarter on a blue dial with a red needle resting in the dim zone. Names the core dimming action directly and gives it a human, mechanical feel. | Tile `#1A1D22` · Unlit dial `#356987` · Lit quarter `#D59B3A` · Needle `#C74A3E` · Hub `#E9E2D5` | **16 px:** blue disc, yellow quarter, cream hub and a red tick for the needle all survive. **24–32 px:** clearly a quarter-lit dial with its needle at 4:30. | `concept-1-low-dial.svg`<br>`concept-1-low-dial.png`<br>`concept-1-low-dial-small.png` |
| 02 | **Eclipse** | A solar eclipse for the pitch-black overlay: the ink disc swallows almost all of the yellow sun, leaving a warm crescent; one red square is the last pixel still lit. Puts the set's dark idea on a light ground for contrast. | Tile `#EBE7DC` · Sun `#D59B3A` · Eclipse disc `#24262A` · Accent square `#C74A3E` | **16 px:** the ink disc and yellow crescent read at once; the red square becomes a small accent. **24–32 px:** eclipse and rounded tile are crisp. | `concept-2-eclipse.svg`<br>`concept-2-eclipse.png`<br>`concept-2-eclipse-small.png` |
| 03 | **Iris** | A calm geometric eye on a circular blue badge: a cream lens built from two radius-256 arcs, a yellow iris, ink pupil and one red square glint. Stands for watching over the display / eye comfort, and offers a friendlier, less technical note. | Badge `#356987` · Lens `#F8F5ED` · Iris `#D59B3A` · Pupil `#24262A` · Glint `#C74A3E` | **16 px:** blue badge, cream eye slit and yellow/ink bullseye hold together. **24–32 px:** the eye silhouette opens cleanly with its red glint. | `concept-3-iris.svg`<br>`concept-3-iris.png`<br>`concept-3-iris-small.png` |
| 04 | **Rest Peak** | A cream sun slipping behind a bold ink peak on a warm yellow tile — the screensaver as a two-shape landscape. Triangle plus circle is the most classical Dessau pairing, carried by the distinctive warm tile. | Tile `#D59B3A` · Sun `#F8F5ED` · Peak `#24262A` | **16 px:** the strongest silhouette of the six — yellow tile, cream dome and dark triangle. **24–32 px:** the landscape reads instantly. | `concept-4-rest-peak.svg`<br>`concept-4-rest-peak.png`<br>`concept-4-rest-peak-small.png` |
| 05 | **Guard** | A two-tone shield built from a square-topped block and a triangular point, holding one red pixel. Speaks to burn-in protection and panel care through a heraldic silhouette made only from straight edges. | Tile `#356987` · Shield top `#F8F5ED` · Shield point `#D59B3A` · Protected pixel `#C74A3E` | **16 px:** blue tile, cream shield face, red pixel and yellow point all survive. **24–32 px:** the shield silhouette and two-tone point are clear. | `concept-5-guard.svg`<br>`concept-5-guard.png`<br>`concept-5-guard-small.png` |
| 06 | **Quiet Pixels** | A 3 × 3 matrix of square OLED pixels powering down along the diagonal: cream → yellow → red → one dim blue pixel. Literally pixels going quiet; a systematic, pattern-like mark among the icons. | Tile `#1A1D22` · Cream `#E9E2D5` ×3 · Yellow `#D59B3A` ×3 · Red `#C74A3E` ×2 · Blue `#356987` ×1 | **16 px:** all nine squares resolve as a 3 × 3 mosaic; the final blue square is the quietest and merges most on very dark trays. **24–32 px:** the diagonal fade reads cleanly and gutters stay open. | `concept-6-quiet-pixels.svg`<br>`concept-6-quiet-pixels.png`<br>`concept-6-quiet-pixels-small.png` |

## Design notes

- **Shared geometry.** Concepts 01, 02, 04, 05 and 06 use a 512 × 512 rounded tile with corner radius 116; concept 03 uses a full-bleed circular badge of radius 256. Corners outside those shapes are transparent in both SVG and PNG, so each mark sits on its intended ground.
- **Palette discipline.** Every fill comes from the supplied dark/light tokens. Concept 04 uses only three colours; Concepts 02 and 05 use four; Concepts 01, 03 and 06 use five. The marks are flat fills only: no strokes, gradients, opacity tricks, filters or typography.
- **Tiny-size intent.** The 220 px stage shows craft at review size; the 32 px swatches and the `-small.png` strips show the real tray question. At 16–32 px the aim is a single clear silhouette plus one warm accent (yellow/cream) and one sharp accent (red), not fine detail. The 16–32 px proofs are Lanczos-downsampled from the 512 px masters: they demonstrate silhouette legibility but are not hand-hinted pixel icons.
- **What is deliberately not here.** No favicon/ICO build, no light/dark tray-state variants and no wordmark lockups are included; those would follow only after a concept is chosen. A final pick would need a proper multi-size `.ico` export and tray QA at 100%, 125%, 150% and 200% DPI.

## Technical provenance

- **SVG:** hand-authored geometric primitives (`rect`, `circle`, `path` only), 512 × 512 `viewBox`, no linked resources.
- **512 px PNGs:** rendered 1:1 from the SVG masters with Microsoft Edge headless (transparent page background) so the PNGs and SVGs match exactly.
- **Review boards:** `logo-contact-sheet.png` and the six `-small.png` strips were composed from those PNGs with Pillow; the label typography uses the repo's existing Inter files (`assets/fonts/inter/`) for the sheet only — no fonts are embedded in the logos.
- **Scope:** only new files under `assets/logos/` were added. No application source, existing icons or existing assets were changed.
