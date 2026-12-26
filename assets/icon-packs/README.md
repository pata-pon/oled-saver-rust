# Bundled icon packs (license notices)

The application embeds **31 pre-rasterized 64×64 monochrome icon masks**
(`assets/rendered-icons/*.bgra`) tinted at runtime by the UI. Each mask is a
derivative of one glyph from these open-source packs:

| Pack | Version | License | Source | License file |
| --- | --- | --- | --- | --- |
| Lucide | 1.96.0 (`lucide-static`) | ISC (plus Feather-derived icons under MIT) | https://lucide.dev · https://github.com/lucide-icons/lucide | `lucide/LICENSE` |
| Tabler Icons | 3.62.0 (`@tabler/icons`) | MIT | https://tabler.io/icons · https://github.com/tabler/tabler-icons | `tabler/LICENSE` |
| Phosphor Icons | 2.1.1 (`@phosphor-icons/core`) | MIT | https://phosphoricons.com · https://github.com/phosphor-icons/core | `phosphor/LICENSE` |
| Iconoir | 7.12.2 (`iconoir`) | MIT | https://iconoir.com · https://github.com/iconoir-icons/iconoir | `iconoir/LICENSE` |

Used glyphs (as listed in `crates/oled-app/src/icon_masks.rs`):

- **Lucide (8):** `cpu`, `gpu`, `memory-stick`, `fan`, `circuit-board`, `gauge`, `monitor`, `activity`. `monitor` is Feather-derived, so both the Lucide ISC notice and the Feather MIT notice in `lucide/LICENSE` apply.
- **Phosphor (8):** `cpu`, `graphics-card`, `memory`, `fan`, `gauge`, `speedometer`, `monitor`, `hard-drives`.
- **Tabler (7):** `cpu`, `gpu`, `memory`, `device-desktop`, `temperature`, `activity`, `server`.
- **Iconoir (8):** `cpu`, `electronics-chip`, `computer`, `server`, `temperature-high`, `activity`, `pc-check`, `electronics-transistor`.

The upstream SVG source sets are **not** committed to this repository; only
the rasterized masks needed by the app plus these original license files are
kept. If you redistribute the app or its binaries, ship the four `LICENSE`
files from this folder alongside the executable (the release zips include
them under `licenses/`).
