# Embedded fonts

Only the **three font families actually used** by the UI are kept in the
repository and compiled into the executable. All are SIL Open Font License 1.1
and their license texts travel with the files.

| Family | File | Role in the UI | Copyright | License |
| --- | --- | --- | --- | --- |
| **Fredoka Bold** (static) | `fredoka/Fredoka-Bold.ttf` | Display titles: `OLED SAVER` / Quick Panel title, `OLED SAVER SETTINGS`, `OLED SAVER` Automation header, Pause/Resume ring label, Identify monitor model name | © 2016 The Fredoka Project Authors (https://github.com/hafontia/Fredoka-One) | `fredoka/OFL.txt` |
| **Inter** Regular + Bold | `inter/Inter-Regular.ttf`, `inter/Inter-Bold.ttf` | All body / UI text: labels, inputs, lists, buttons, checkbox labels, credits, display-card headings, presets, OSD, Identify sub-line, inspector pill, tray menu items | © 2020 The Inter Project Authors (https://github.com/rsms/inter) | `inter/OFL.txt` |
| **Comfortaa Bold** | `comfortaa/Comfortaa-Bold.ttf` | Small rounded eyebrow labels: `TRAY MENU`, `DIMMING`, `PANELS & WINDOWS`, `20-20-20 BREAK REMINDERS`, `IDENTIFY DISPLAY`, inspector eyebrow | © 2011 The Comfortaa Project Authors (aajohan@gmail.com), Reserved Font Name "Comfortaa" | `comfortaa/OFL.txt` (+ `FONTLOG.txt`) |

The DirectWrite overlay uses the built-in Windows **Segoe UI** face for its
small data readouts/clock, so no extra font file is embedded for it.

## Removed from the tree

An earlier prototype used other fonts that were either proprietary
(Bauhaus 93), personal-use only (the Nikolic "Bauhaus" set, Genty), or simply
unused (Alte Haas Grotesk, Qaz, extra Inter/Comfortaa weights, font source
zips). They have been **removed from `assets/` and are not embedded, credited
or redistributed**. Fredoka Bold replaced Bauhaus 93 as the display face.
