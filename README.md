# OLED Saver — Rust / Win32 · Bauhaus Edition

<p>
  <img src="assets/OledSaverPixIcon.png" width="96" align="right" alt="OLED Saver icon">
</p>

**OLED Saver** is a tray-first Windows tool that dims displays, protects OLED
panels from burn-in and adds a pitch-black hardware-monitor overlay — built as
a fresh **Rust + Win32 + Direct3D 11 / Direct2D** rewrite with a custom
**Bauhaus** interface. No runtime, no GC, no installer admin rights and no
telemetry. The only outbound request is an optional **weekly update check**
against the public GitHub Releases API (one anonymous GET with a
`User-Agent: OLED-Saver/<version>` header; it can be turned off in Settings),
plus localhost calls to OBS Studio when you already have OBS running.

[**Download the latest release**](https://github.com/pata-pon/oled-saver-rust/releases/latest) ·
[Portable zip](#downloads) · [Installer](#downloads) · [Build from source](#build--test--run)

---

## Screenshots

| Quick Panel — dark | Quick Panel — light |
| :---: | :---: |
| ![Quick Panel dark](docs/screenshots/quick-panel-dark.png) | ![Quick Panel light](docs/screenshots/quick-panel-light.png) |
| **Settings — dark** | **Settings — light** |
| ![Settings dark](docs/screenshots/settings-dark.png) | ![Settings light](docs/screenshots/settings-light.png) |
| **Automation & Panel Care** | **Tray menu** |
| ![Automation](docs/screenshots/automation-dark.png) | ![Tray menu](docs/screenshots/tray-menu-dark.png) |

**Hardware-monitor overlay** (pitch-black background, Bauhaus floating objects
and live CPU/GPU `TEMP` lines; the OBS and FPS badges orbit the ring while OBS
or a game is active):

![Hardware monitor overlay](docs/screenshots/hw-monitor.png)

**Multi-monitor tiling** — the Quick Panel draws one card per active monitor and
tiles 3+ monitors into a grid that resizes with the work area (simulated 6- and
12-monitor test layouts):

| 6 monitors (2 × 3) | 12 monitors (3 × 4) |
| :---: | :---: |
| ![6 tiled monitor cards](docs/screenshots/multi-monitor-6.png) | ![12 tiled monitor cards](docs/screenshots/multi-monitor-12.png) |

Logo concepts being considered are in [`assets/logos/`](assets/logos/README.md).

---

## Downloads

All release artifacts are on the
[Releases page](https://github.com/pata-pon/oled-saver-rust/releases/latest):

| File | Size | What it is |
| --- | --- | --- |
| `oled-saver-2.2.1-windows-x64-portable.zip` | ~1.36 MB | Extract anywhere and run `oled-saver.exe`. Includes `tools/PresentMon.exe`, README, license notices. |
| `OledSaver-Setup-2.2.1.exe` | ~3.07 MB | Per-user Inno Setup installer (no administrator rights). Installs to `%LOCALAPPDATA%\Programs\OLED Saver` with Start Menu entry and optional desktop shortcut. |

- **Requirements:** Windows 10/11 x64 (developed and tested on Windows 11).
- **No admin rights** are needed at runtime. Settings live in
  `%APPDATA%\OledSaver\settings.json`; autostart is a normal `HKCU\...\Run`
  entry that the app manages itself.
- **Settings carry over across updates:** everything is stored outside the
  install directory (`%APPDATA%\OledSaver` for settings + panel-care history,
  `%LOCALAPPDATA%\OledSaver` for logs/recovery), so installing a newer release
  over an older one (or reinstalling) keeps your setup; upgrades never run the
  data-removal path. The app also migrates older settings schemas (e.g.
  v2.0.0 → v2.0.1 fullscreen-pause default) and rolls back to
  `settings.json.bak` if the main file is ever damaged or missing.
- **Uninstall choice:** uninstalling asks whether to delete your stored OLED
  Saver settings, panel-care history, recovery data and logs. **No** is the
  default (keep them for a future install); **Yes** removes both
  `%APPDATA%\OledSaver` and `%LOCALAPPDATA%\OledSaver`. Silent uninstall keeps
  the data unless `/REMOVESETTINGS=1` is passed. The per-user autostart entry
  is always removed on uninstall, and a running OLED Saver is closed
  gracefully by Setup during upgrades.
- **Update notifications:** once a week the app checks GitHub Releases and
  shows an OSD toast + a "GET UPDATE" button in Settings when a newer version
  is available; automatic checks can be switched off with the
  `AUTO-CHECK FOR UPDATES (WEEKLY)` checkbox in Settings (manual checks still
  work). See [Update checks](#update-checks).
- **Unsigned build:** the executables are not code-signed, so Windows Smart
  Screen / Smart App Control may warn on first launch. Use "Run anyway" or
  build from source.
- **Uninstall:** use Apps & Features (or the Start Menu entry).

---

## Bauhaus design system

- **Palette (Light):** background `#F2EFE6`, card `#EBE7DC`, input `#F7F4EC`,
  border `#D2CCBF`, ink `#24262A`, muted `#8A8478`, red `#C74A3E`, yellow
  `#D59B3A`, blue `#3B6F8F`, cream `#F8F5ED`.
- **Palette (Dark):** background `#1A1D22`, card `#242931`, input `#1B1F25`,
  border `#3A404B`, ink `#EDE7DA`, muted `#8F939D`, red `#C74A3E`, yellow
  `#D59B3A`, blue `#356987`, cream `#E9E2D5`.
- **Shared palette source:** `crates/oled-app/src/form.rs` (`palette()`), used
  by Settings, Automation, Quick Panel, the tray menu, OSD, Identify/Inspect
  and the Bauhaus hardware-monitor overlay. The HW overlay always uses the dark
  palette content on pure `#000000` so it stays readable in both themes.
- **Buttons:** rounded flat-fill buttons; primary buttons are filled red in the
  dark theme, outline buttons use a coloured rounded vertical accent bar on the
  left for red / yellow / blue actions in both themes. (The light-theme corner
  triangles/flags that used to sit on accent buttons were removed so light and
  dark buttons match.)
- **App icon / exe resource:** `crates/oled-app/build.rs` compiles
  `assets/OledSaverPixIcon.ico` (plus version info) with the Windows SDK
  `rc.exe` and links it into `oled-saver.exe` as a Win32 icon/version resource.
  That makes Windows 11 taskbar buttons, hover thumbnails, Alt-Tab, Explorer
  and Start Menu shortcuts show the Bauhaus icon; at runtime the same ICO
  supplies the tray icon (32 px) and the window classes' big/small icons
  (32/16 px, used for title bars and preview headers). If `rc.exe` is missing
  during a build the app still builds and runs using the runtime icons only.
- **Artwork:** original Bauhaus composition — rounded cards, 4-colour top
  strip with a slow sliding notch, geometric logo clusters (red square, blue
  square, yellow quarter-disc, cream dot), dot grids, flat colour accents,
  circular icon badges with thick section-colour rings. App icon:
  `assets/OledSaverPixIcon.ico` (generated by `tools/make-icon.ps1`).

### Typography — fonts actually used

Only **three font families** are embedded (all SIL OFL 1.1, unmodified);
details in [`assets/fonts/README.md`](assets/fonts/README.md):

| Family | Files | Used for |
| --- | --- | --- |
| **Fredoka Bold** (static) | `assets/fonts/fredoka/Fredoka-Bold.ttf` | Display titles: `OLED SAVER` Quick Panel title, Quick Panel Pause/Resume ring label, `OLED SAVER SETTINGS`, Automation header, Identify monitor name. |
| **Inter** Regular + Bold | `assets/fonts/inter/Inter-Regular.ttf`, `Inter-Bold.ttf` | All body/UI text: labels, inputs, lists, buttons, checkboxes, credits, card headings, presets, OSD, inspector pill, tray menu. |
| **Comfortaa Bold** | `assets/fonts/comfortaa/Comfortaa-Bold.ttf` | Small rounded eyebrow labels (`TRAY MENU`, `DIMMING`, `PANELS & WINDOWS`, `20-20-20 BREAK REMINDERS`, `IDENTIFY DISPLAY`, inspector eyebrow). |

The DirectWrite overlay uses the built-in Windows **Segoe UI** face for its
data readouts (no font file embedded for that). All GDI+ surfaces use private
memory font collections; the in-app credits line reads
`FREDOKA (DISPLAY) • INTER (TEXT) • COMFORTAA (LABELS) • …`.

**Removed from the tree:** the earlier prototype's proprietary **Bauhaus 93**,
the personal-use Nikolic **Bauhaus** set, **Genty**, unused **Alte Haas
Grotesk** / **Qaz** / extra weights, and all font source zips are no longer in
`assets/`, not embedded and not credited. Fredoka Bold replaced Bauhaus 93 as
the display face (it is wider, so the Quick Panel header now measures the title
and places the logo to its right, centred on the text).

### Custom surfaces

- **Quick Panel** (`quick_panel.rs`, borderless 920×704): custom top colour
  bar, large `OLED SAVER` title with the geometric logo beside it, custom
  minimise/close glyphs, drag-by-header; top-right animated theme switch
  (sun / sliding knob / moon) with a Settings gear-icon button beneath it.
  Left card: circular **Pause/Resume** ring, **HW Monitor** + **Blackout**
  buttons, a large **Screen Saver** button with monitor icon and yellow flag,
  0/25/50/75 % presets, and the separate **Start with Windows** card. Right
  display cards: friendly monitor name, mode dropdown (Auto / Hardware DDC /
  Gamma / Overlay / Off), sliders with tick dots and colour fill, **USE**
  toggle, **Identify** / **Inspect** buttons. One card per detected monitor;
  1–2 monitors use the classic single column (920×704), 3+ monitors tile into
  a grid (2 columns for up to 4–8 monitors depending on work-area height, 3+
  columns for larger counts) and the panel resizes/repositions automatically
  inside the primary work area when the monitor count changes. Opens
  automatically on launch.
- **Settings** (`settings_ui.rs`, 1000×760): hardware-monitor appearance card
  (4 colours with swatches + hex fields, checkboxes for grid / particles /
  floating objects / motion / Bauhaus skin, `MAX FLOATING OBJECTS` 0–32 default
  12, display-mode note), icon section + searchable icon list (31 embedded
  glyphs), updates row (`AUTO-CHECK FOR UPDATES (WEEKLY)` checkbox,
  `CHECK FOR UPDATES` / `GET UPDATE vX.Y.Z` button and status label), Apply /
  Reset defaults / Automation & Care / Theme / Close, credits.
- **Automation & Panel Care** (`automation_ui.rs`, 1160×904): idle/schedule/
  break reminders, process profiles, panel care (static/region care, session
  reminders, daily refresh, live tracker, Start refresh / Apply / Refresh),
  global hotkeys, screensaver options.
- **Custom tray menu** (`tray_menu.rs`, 332×588): themed toggles for Hardware
  Monitor, Secondary Blackout, Screensaver, dimming presets, Pause/Resume,
  Reset, Start with Windows, Open Quick Panel, Settings, Automation & Panel
  Care, Theme, Exit.
- **OSD, Identify, Inspect** (`osd.rs`, `display_tools.rs`): Bauhaus toast,
  blue Identify card with monitor model, fullscreen Inspect cycling ink / cream
  / red / blue with step-dot pill.

---

## Features

### Multi-monitor & hot-plug

- **Displays are re-enumerated dynamically** (every dimming tick, when the
  Quick Panel opens/repaints, and once per second while the hardware monitor
  is active) instead of snapshotting monitors only at startup. A monitor that
  was powered off, plugged in, rotated or resized *after* the app started is
  picked up automatically: its runtime is added, saved per-monitor settings
  (dim level, mode, enabled) apply to it, a Quick Panel card appears, and the
  HW overlay / secondary blackout windows are created for it. Removed monitors
  have their gamma/DDC state restored and their overlay/blackout windows torn
  down. A transient empty enumeration never clears the current displays.
- **Flexible tiling:** the Quick Panel renders one card per monitor and tiles
  additional monitors into columns/rows based on the primary work area
  (1–2 monitors keep the classic 920×704 panel; 3–4 tile 2×2 at 1398×704;
  5–8 tile 2 columns with extra rows; 12 monitors use 3×4 at 1916×1120 on a
  2560×1440 desktop, and 1080p work areas switch to 3 columns sooner). Card
  width shrinks to fit (min 360 px) and the borderless panel resizes itself
  and stays clamped inside the work area when the count changes while open.
- The hardware-monitor overlay windows and secondary-blackout windows sync
  with the live secondary-display list each second, so hot-plugged or
  re-arranged monitors are covered without toggling anything.

### Update checks

- **Weekly check:** once every **7 days** (checked at startup and while running)
  the app requests
  `https://api.github.com/repos/pata-pon/oled-saver-rust/releases/latest` over
  HTTPS with WinHTTP (4–6 s timeouts, one anonymous GET, `User-Agent:
  OLED-Saver/<version>`, no identifiers/telemetry). The timestamp of the last
  successful check (`lastUpdateCheck`) and any found release
  (`availableUpdate`, `availableUpdateUrl`) are stored in `settings.json`.
  Failed checks retry after 6 hours; successful up-to-date checks wait a full
  week.
- **Notification:** when a newer version exists, an **OSD toast** appears
  (`Update available: vX.Y.Z — open Settings to get it`) and Settings shows
  `UPDATE AVAILABLE: vX.Y.Z` with a yellow **GET UPDATE vX.Y.Z** button that
  opens the GitHub release page in the default browser. The available version
  persists across restarts until a newer check clears it.
- **Opt-out & manual check:** Settings has an
  `AUTO-CHECK FOR UPDATES (WEEKLY)` checkbox (default **on**) saved by Apply;
  turning it off stops all automatic checks. The adjacent button runs a manual
  check immediately regardless of the weekly timer or the opt-out, showing
  `CHECKING FOR UPDATES…`, `UP TO DATE (vX.Y.Z)`, `UPDATE AVAILABLE: vX.Y.Z`
  or `CHECK FAILED (OFFLINE?)` next to it. A successful manual check also
  records `lastUpdateCheck`.
- Update checks happen on a background thread, so the tray, dimming and UI
  never block while GitHub is contacted.

### Hardware monitor overlay (Bauhaus skin + optional neon skin)

- `--hw-monitor` starts enabled; tray left-click toggles it, Esc hides it.
- **Bauhaus HW skin (default):** **pitch-black background** (`#000000`) with a
  diagonally scrolling 72 px grid, rotating quarter-circle stripe fan
  (top-left), wave-animated dot grid (top-centre), and a configurable
  population of **floating Bauhaus objects** (default max **12**, 0–32 via
  `MAX FLOATING OBJECTS`; checkbox `SHOW FLOATING OBJECTS`). Eight shape types
  (dot, ring, square, frame, triangle, quarter-circle fan, dome, capsule) in
  red/yellow/blue/ink/muted drift across the plane, fade at the edges and are
  replaced so the count never exceeds the limit; motion can be frozen with
  `ANIMATE MOTION`.
- Sections: CPU (red), GPU (blue), Memory (yellow), GPU Memory (ink) with
  animated 3D extruded chart arcs, centre clock/date/uptime, circular
  component-icon badges with thick section-colour rings, and average/max
  readouts.
- **Temperatures:** the CPU and GPU sections show a live `TEMP 54°C` line under
  the average/max readout (`TEMP --` when that sensor is unavailable). **GPU**
  temperature is read natively without extra software: AMD GPUs through the
  Display Library PMLog interface (`atiadlxx.dll`, discrete GPU `Edge` sensor
  preferred, APU `GFX`/`SoC` fallback) and NVIDIA GPUs through NVML
  (`nvml.dll`). On AMD Ryzen systems with Radeon Software / Adrenalin installed,
  **CPU** temperature is also read natively from the AMD CPU Metrics Server
  (`CPUMetricsServer.exe`, the Ryzen Master SDK helper that ships with the
  graphics driver): OLED Saver opens its per-session shared-memory block,
  signals its sampling event and reads the temperature field, all as a normal
  user with no extra tool or admin rights. When that helper is absent,
  **CPU** temperature falls back to `root\LibreHardwareMonitor` or
  `root\OpenHardwareMonitor` WMI while LibreHardwareMonitor /
  OpenHardwareMonitor is running, then to the ACPI thermal zone
  (`MSAcpi_ThermalZoneTemperature`); many desktop boards expose no ACPI thermal
  zone, so CPU temperature shows `TEMP --` there if neither the AMD helper nor
  one of those tools is available. GPU sampling is a sub-millisecond vendor
  call each second in the worker; CPU sampling runs on a separate background
  thread (AMD shared-memory sample or WMI/ACPI, refreshed every ~4 s, failed
  sources retried once a minute) so the worker and overlay never block on WMI
  or the metrics server.
- **OBS badge:** a round badge with the OBS pinwheel orbits the main ring
  clockwise (9°/s from lower-left) **only while OBS Studio is open/running**.
  Its ring shows the state: **red** (pulsing) recording, **yellow** paused,
  **gray** open but not recording. State comes from OBS WebSocket v5
  (`GetRecordStatus`, port/password auto-read from OBS's own config when its
  server is enabled) with a fallback that tails OBS's live session log
  (`%APPDATA%\obs-studio\logs\*.txt`); no configuration or shortcuts needed.
- **FPS badge:** a same-size round badge showing `FPS` and the average FPS
  (or `--` when no provider is active). It orbits at the same radius/speed and
  stays diametrically opposite the OBS badge. **It is only shown while a game
  is active** in the foreground (a Steam library game or a fullscreen,
  non-ignored application); with no game active the badge is hidden. Ring is
  blue when FPS data is available, gray otherwise.
- **Neon skin** remains selectable by unchecking `BAUHAUS HW SKIN (NEON OFF)`.
- Overlay windows use `WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE`;
  they never appear in Alt+Tab and never steal focus.

### Dimming, comfort and automation

- Per-display dimming (`dimming.rs`): gamma ramps (`SetDeviceGammaRamp`),
  layered black overlays and true **DDC/CI hardware brightness** (`ddc.rs`;
  `dxva2.dll` monitor handles, VCP 0x10, verified readback). Modes: Auto /
  Hardware DDC / Gamma / Overlay / Off. Unsupported displays fall back from
  Hardware → Gamma → Overlay automatically. Hardware baselines and last-written
  values are stored in `recovery.json` and restored on pause/exit or after an
  unclean shutdown.
- **Schedule:** fixed window or sunrise/sunset (NOAA-style solar calculation
  with latitude/longitude/UTC offset), transition minutes, level % and optional
  warm colour (1500–6500 K). If the driver rejects combined dim+warm ramps the
  engine falls back to warm-only gamma + dim overlay.
- **Idle dim**, **fullscreen pause** (opt-in, **off by default**; pauses only the
  display that shows the fullscreen window, so other displays stay dimmed),
  **capture-aware pause** (OBS, Camtasia, Snipping Tool, Zoom, Teams, Discord,
  ScreenSketch, ScreenRec, Bandicam, Fraps; configurable).
  Extra dimming stays applied after the Quick Panel is closed and while
  fullscreen apps (games/videos/browsers) are in the foreground. Settings from
  v2.0.0 are migrated automatically (schema 1 → 2) so the old default
  fullscreen-pause no longer silently switches dimming off.
  When a display driver rejects very dark gamma ramps, the failed ramp is
  rolled back and the dim level falls back to a translucent overlay without
  compounding with stale gamma dimming.
- **Ambient light:** optional Windows ACPI sensor (`root\WMI`,
  `MSAcpi_LightSensor`), sensitivity 0.25–4.0; silently no-ops if absent.
- **Process profiles:** Default / Suspend dimming / Force level / Blackout per
  process or foreground display; add/update/delete in Automation editor.
- **Break reminders:** 20-20-20 OSD every 5–180 minutes.
- **Panel care / burn-in protection:** static-care glyph overlay, localized
  region care, daily scheduled refresh, static-session reminders, and a
  panel-care tracker (`%APPDATA%\OledSaver\panelcare.json`: active seconds/day/
  display, longest static session, last refresh, 7-day hours, score 0–100,
  90-day prune).
- **Screensaver:** glyph rain / fireflies / aquarium / mascot patterns with
  opacity, speed, density; idle auto-start; non-activating windows on
  secondary displays; Esc dismisses. The pointer stays visible over the app and
  is hidden only while directly over a screensaver surface (`WM_SETCURSOR`).
- **Identify / Inspect display tools**, **secondary blackout**, **OSD**,
  **global hotkeys** (defaults `Ctrl+Alt+Down` / `Up` / `D` /
  `Ctrl+Alt+Shift+R` for -5 %, +5 %, toggle, reset; editable and validated),
  **Start with Windows**.

### Telemetry and FPS

- CPU (`GetSystemTimes`), memory (`GlobalMemoryStatusEx`), GPU load and
  dedicated memory via native PDH counters (`\GPU Engine(*)` and
  `\GPU Adapter Memory(*)`, refreshed at 0.5 Hz to keep idle overhead low),
  plus CPU/GPU temperatures (see the overlay section above).
- Worker samples metrics/FPS/OBS only while the hardware monitor is active; in
  tray-only mode it only tracks the foreground window once per second.
- **FPS providers:** RTSS shared memory (`RTSSSharedMemoryV2`) when available;
  **PresentMon** CLI ETW fallback (`tools/PresentMon.exe`, optional, bounded
  captures, auto-disabled after an empty capture, temp cleanup). Accepts
  `--hw-monitor` on the command line.
- Settings persist to `%APPDATA%\OledSaver\settings.json` (with a rolling
  `settings.json.bak` backup and automatic schema migration across updates);
  autostart via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

---

## Performance (measured before / after optimization)

Measured on the development machine (Windows 11, 24 logical cores, dual
display, OBS Studio running). `% of one core` is process CPU time divided by
wall time; idle scenarios use fresh settings (`{"darkMode":true}`) over
12–20 s windows after startup settles.

| Scenario | Metric | Before optimization | After optimization |
| --- | --- | --- | --- |
| **Quick Panel open, idle** | CPU | **23.54 %** of one core | **1.72 %** of one core (≈13.7× lower; 0.072 % of all cores) |
| | Working set / Private | 24.7 / 8.3 MB | 24.9 / 9.2 MB |
| | Handles / Threads | 304 / 7 | 235 / 7 |
| | GDI / USER objects | 23 / 25 | 27 / 25 |
| | GPU | 0 % | 0 % |
| **Tray only, idle** | CPU | ≈0 % of one core | **0–0.08 %** of one core (no measurable work in most 10–20 s windows) |
| | Working set / Private | 24.8 / 8.3 MB | 24.8 / 8.9 MB |
| | Handles / Threads | 304 / 7 | 235 / 7 |
| **HW overlay active, idle** | CPU | **4.73 %** of one core | **1.47 %** of one core (≈3.2× lower; 0.061 % of all cores) |
| (motion on, OBS running) | GPU max engine | 0.81 % | **0.65 %** |
| | GPU dedicated memory | 51.8 MB | 51.6 MB |
| | Working set / Private | 54–55 / 52.6 MB | 53.4 / 55.2 MB |
| | Handles / Threads | 1194 / 36 | 1105 / 33 |
| **Release binary** | Size | 2,151,424 bytes | 2,264,064 bytes (+5.2 %; embedded icon/version resource, WinHTTP update checker, temperature sensors) |

What produced the improvement:

- **Quick Panel** no longer repaints the whole 920×704 canvas at 16 Hz. A 60 ms
  timer draws only the tiny animated top strip; a full repaint happens on
  interaction/state changes and once per second for external sync. GDI+
  brushes, pens, paths and fonts are cached and the backbuffer is shared.
- **Overlay renderer** tick lowered from 24 Hz (41 ms) to 16 Hz (62 ms); when
  motion is frozen it skips the redraw until the snapshot generation changes;
  PDH GPU wildcard sampling runs at 0.5 Hz and formats counter arrays in place
  without per-instance string allocations. Network counters and the unused
  sensor pipeline were removed.
- **Snapshot sharing:** the worker publishes `Arc<LiveSnapshot>`; render code
  clones the arc instead of deep-cloning the 120-sample history every frame.
- **Game detection:** display enumeration is cached (10 s) and performed once
  instead of twice per sample.
- **Dead code / assets removed:** unused platform APIs, unused `windows` crate
  features, duplicate icon mask assets, alternate/unlicensed fonts and 20k
  source SVGs; the splash-free binary stays around 2 MB.

---

## Build / test / run

Requirements: Rust stable (MSVC toolchain) with the Windows 10/11 SDK.

```powershell
cd "C:\Dev\Oled Saver Rust"
cargo test --workspace
cargo build --release
.\target\release\oled-saver.exe --hw-monitor
```

**Tests:** 34 pass — 2 in `oled-app` (Quick Panel grid tiling for 1–20 monitors
on 1440p/1080p work areas, card containment & overlap checks), 14 in
`oled-core` (settings normalization, fullscreen-pause default + schema 1 → 2
migration, update-check settings default/roundtrip, settings backup recovery
for corrupted/missing main file, dimming / schedule / sunset transitions, warm
ramps, panel-care tracker/score, reminder timing, hotkey parsing, FPS
accumulator/history) and 19 in `oled-platform` (DDC/CI capabilities + safe VCP
probe, ambient sample no-op, gamma dim/warm ramp, display enumeration, display
runtime add / geometry-update / transient-empty sync, FPS PresentMon parsing,
OBS SHA-1/base64 vectors, WebSocket config + log-state parsing, Steam VDF
parsing + exe matching, update version parsing/comparison, GitHub release JSON
parsing, stored-update detection, temperature plausibility + ACPI conversion,
AMD CPU Metrics shared-memory temperature decoding,
LibreHardwareMonitor/OpenHardwareMonitor CPU/GPU sensor selection, AMD ADL
PMLog sensor selection).

**Packaging** (`tools/package.ps1`): builds the portable zip in `dist/` and,
when Inno Setup 6 is installed, `dist/OledSaver-Setup-2.2.1.exe` from
`packaging/oled-saver.iss`. `tools/make-icon.ps1` regenerates the app icon;
`crates/oled-app/build.rs` embeds it into the exe resource (requires the
Windows SDK `rc.exe`, which ships with the MSVC toolchain).

**Dimming verification:** a 31-check end-to-end matrix was run against the
release binary (two displays, fullscreen foreground app, gamma + overlay
drivers): preset 0/25/50/75 % with the Quick Panel open and closed, deep-dim
gamma rejection → overlay fallback with gamma rollback, opt-in per-display
fullscreen pause (fullscreen on DISPLAY1 vs DISPLAY2, and window no longer
fullscreen), explicit Pause/Resume, graceful exit restore, forced-kill
recovery on next launch, overlay-mode displays, and schema 1 → 2 migration.

**Hot-plug / multi-monitor verification:** with a test build that hides
DISPLAY2 for the first 2.6 s of process life (simulating a monitor powered on
after the app starts), the panel first showed one card and dimming applied only
to DISPLAY1; once the second monitor appeared, dimming (50 %) was applied to
both displays with the panel closed and reopening the panel showed both cards.
Simulated 6- and 12-monitor runs tiled the panel to 1398×910 (2×3) and
1916×1120 (3×4) with all controls inside their cards; the temporary test
hooks were removed before the release build.

**Update-check verification:** live checks against the GitHub API (isolated
test `APPDATA`): a fresh profile checked on startup and recorded
`lastUpdateCheck` as up to date with `availableUpdate` empty; a profile with the
old default `lastUpdateCheck` 8 days old checked immediately while one checked
1 day ago waited for the week; with auto-check off no startup request was made
and the manual `CHECK FOR UPDATES` button completed the check and updated the
status; toggling the checkbox + Apply flipped `autoUpdateCheck` in
`settings.json`; and a build reporting itself as an older version detected the
published newer release from live GitHub, showed the `Update available` OSD
toast, stored `availableUpdate`/`availableUpdateUrl`, and displayed the yellow
`GET UPDATE` button in Settings.

**Temperature verification:** live on the AMD Radeon RX 9070 XT / Ryzen 9 7900
test machine, `TemperatureService` reports GPU `52–54 °C` from ADL PMLog in
~0.6 ms per sample (Edge sensor preferred over the APUs' GFX/SoC readings) and
CPU `~30–50 °C` (idle) / `~52–61 °C` (load) from the CPU Metrics Server shared
memory; the overlay renders both `TEMP` lines with live values (CPU refreshed
on the `oled-temp` background thread every ~4 s, each Radeon shared-memory
sample taking ~0.4–0.6 s while the helper collects the reading). The WMI COM
path was smoke-tested against `ROOT\CIMV2` (`Win32_Processor` name + numeric
fields) after fixing WMI's ~1 s blocking return; it remains the fallback on
systems without the AMD helper. Unit tests cover ACPI Kelvin conversion,
plausibility bounds, AMD shared-memory temperature decoding, ODM CPU/GPU
sensor ranking and ADL PMLog sensor selection.

**Upgrade / uninstall verification:** the installed 2.0.1 copy in
`%LOCALAPPDATA%\Programs\OLED Saver` was upgraded in place to 2.0.2 and then
to a running 2.0.3 (Setup closed the running app gracefully, restoring gamma),
each time with an identical `settings.json` hash and a working 23 % / 76 %
two-display setup; the uninstall entry tracked the new version and the
autostart entry was rewritten to the installed exe. A temp install was
uninstalled interactively: choosing **No** kept `%APPDATA%\OledSaver` and
`%LOCALAPPDATA%\OledSaver`, choosing **Yes** removed both; silent uninstall
kept the data by default and removed it with `/REMOVESETTINGS=1`.

---

## Workspace layout

| Path | Role |
| --- | --- |
| `crates/oled-core/src/lib.rs` | Settings models/store, schedule/sunset/warmth helpers, pattern normalization, panel-care tracker, hotkey parser, hardware history, game sessions, FPS accumulator |
| `crates/oled-platform/src/dimming.rs` | Gamma/warm ramps, overlay/blackout engine, hardware DDC mode, recovery, modifiers, dynamic display runtime sync (hot-plug add/remove/geometry) |
| `crates/oled-platform/src/ddc.rs` | DDC/CI physical monitor probe, VCP 0x10 get/set, readback, restore |
| `crates/oled-platform/src/ambient.rs` | Optional ACPI ambient light sensor WMI service |
| `crates/oled-platform/src/hardware.rs` | CPU / RAM / PDH GPU sampling + temperature metrics |
| `crates/oled-platform/src/temperatures.rs` | GPU temperatures (AMD ADL PMLog, NVIDIA NVML) and CPU temperatures (AMD Radeon CPU Metrics shared memory, LibreHardwareMonitor/OpenHardwareMonitor WMI, ACPI thermal zone) on a background thread |
| `crates/oled-platform/src/game.rs` | Steam discovery, foreground game / fullscreen detection |
| `crates/oled-platform/src/display.rs` | Monitor enumeration, friendly model names, refresh rate |
| `crates/oled-platform/src/fps.rs` | RTSS shared-memory + PresentMon providers |
| `crates/oled-platform/src/obs.rs` | OBS process detection, WebSocket v5 `GetRecordStatus`, session-log fallback |
| `crates/oled-platform/src/startup.rs` | HKCU Run autostart |
| `crates/oled-platform/src/update.rs` | Weekly GitHub release check over WinHTTP, version comparison, release JSON parsing |
| `crates/oled-platform/src/lib.rs` | `LiveSnapshot` shared between worker and UI |
| `crates/oled-app/build.rs` | Embeds the app icon + version info into `oled-saver.exe` as a Win32 resource via Windows SDK `rc.exe` |
| `crates/oled-app/src/main.rs` | Tray, message loop, worker thread, hotkeys, display/dimming orchestration |
| `crates/oled-app/src/form.rs` | Reusable GDI+ Bauhaus form toolkit (palette, cards, inputs, checkboxes, dropdowns, lists, buttons, chrome) |
| `crates/oled-app/src/settings_ui.rs` | Custom Settings dialog (hardware-monitor appearance, icon selection, weekly update check toggle/button) |
| `crates/oled-app/src/automation_ui.rs` | Custom Automation, profiles, panel care, hotkeys and screensaver editor |
| `crates/oled-app/src/quick_panel.rs` | Borderless GDI+ Quick Panel (Pause ring, actions, presets, display cards with work-area grid tiling for 1–N monitors, Identify/Inspect) |
| `crates/oled-app/src/tray_menu.rs` | Custom GDI+ tray menu |
| `crates/oled-app/src/render.rs` | D3D11 / D2D / DirectWrite renderer with Bauhaus and neon skins |
| `crates/oled-app/src/care.rs` | Static-care / region-care / refresh glyph overlays |
| `crates/oled-app/src/screensaver.rs` | Matrix-fall + multi-pattern screensaver windows |
| `crates/oled-app/src/display_tools.rs` | Identify card and Inspection windows |
| `crates/oled-app/src/osd.rs` | Custom GDI+ non-activating OSD toast |
| `crates/oled-app/src/icon_masks.rs` | Embedded 64×64 tinted icon masks + catalog (31 icons) |
| `assets/fonts/` | **Only** the three used OFL families: `fredoka/`, `inter/`, `comfortaa/` + license texts; see `assets/fonts/README.md` |
| `assets/rendered-icons/` | 31 embedded rasterized icon masks (sources removed) |
| `assets/icon-packs/` | Original Lucide / Tabler / Phosphor / Iconoir license files + used-glyph list |
| `assets/bauhaus/` | Original CC0 SVG design-reference pack + tokens + credits |
| `assets/logos/` | Bauhaus logo redesign candidates for review (`README.md` inside) |
| `assets/OledSaverPixIcon.{ico,png}` | App / README icon (generated by `tools/make-icon.ps1`) |
| `docs/screenshots/` | Screenshots used in this README |
| `tools/PresentMon.exe` + `PresentMon-README.txt` + `PresentMon-LICENSE.txt` | Optional MIT ETW FPS helper (v2.6.1) |
| `tools/make-icon.ps1`, `tools/package.ps1`, `packaging/oled-saver.iss` | Icon generation, portable zip + installer scripts |
| `LICENSE`, `THIRD-PARTY-NOTICES.md` | Project MIT license and third-party notices |

---

## Known limitations

- GDI+ dialogs draw their own text, dropdowns and lists, so screen readers /
  UI Automation cannot enumerate individual fields; interaction is
  mouse/keyboard on the custom canvas.
- The overlay's data readouts use the system Segoe UI face; colours and
  geometry follow the shared Bauhaus palette.
- Hardware DDC/CI brightness depends on monitor/firmware support; unsupported
  displays fall back to Gamma/Overlay.
- Ambient-light dimming depends on firmware exposing `MSAcpi_LightSensor`;
  most desktops do not, so it no-ops.
- PresentMon ETW needs elevation to capture other processes; without it (and
  without RTSS) the FPS badge shows `--` while a game is active.
- Steam has no public FPS API; FPS relies on the passive providers above.
- GPU temperatures need the AMD ADL (`atiadlxx.dll`) or NVIDIA NVML
  (`nvml.dll`) DLL that ships with the graphics driver; Intel GPUs and systems
  without either show `TEMP --`. CPU temperatures are native on AMD Ryzen
  systems when Radeon Software / Adrenalin's `CPUMetricsServer.exe` helper is
  running (installed with the graphics driver; no admin rights or extra tool
  needed); otherwise they need LibreHardwareMonitor/OpenHardwareMonitor
  running (WMI) or an ACPI thermal zone. Many desktop boards expose no ACPI
  thermal zone, so on non-AMD systems (or without that helper) `TEMP --` is
  expected unless one of those tools is running (reading Ryzen/Intel CPU
  package sensors directly would require a kernel driver and admin rights,
  which this app deliberately avoids).
- OBS integration reads OBS's own WebSocket server config or latest session
  log; it never modifies OBS settings.

---

## Credits / licenses

Project code is **MIT** (`LICENSE`). Full third-party notices are in
[`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md); release archives include a
`licenses/` folder with all required texts.

- **Fredoka Bold** — Copyright 2016 The Fredoka Project Authors
  (https://github.com/hafontia/Fredoka-One), SIL Open Font License 1.1
  (`assets/fonts/fredoka/OFL.txt`). Display titles.
- **Inter** Regular/Bold — Copyright 2020 The Inter Project Authors
  (https://github.com/rsms/inter), SIL OFL 1.1 (`assets/fonts/inter/OFL.txt`).
  All UI/body text.
- **Comfortaa Bold** — Copyright 2011 The Comfortaa Project Authors
  (aajohan@gmail.com), Reserved Font Name "Comfortaa", SIL OFL 1.1
  (`assets/fonts/comfortaa/OFL.txt`). Small eyebrow labels.
- **Icons:** Lucide (ISC + Feather MIT), Tabler Icons (MIT), Phosphor Icons
  (MIT), Iconoir (MIT) — original license files in `assets/icon-packs/`; only
  31 derived masks are embedded, sources removed.
- **PresentMon 2.6.1** — Copyright (C) 2017–2024 Intel Corporation, MIT
  (`tools/PresentMon-LICENSE.txt`); optional external tool.
- **Bauhaus design-reference SVGs** — original project work, CC0-1.0
  (`assets/bauhaus/CREDITS.md`).
- **Rust crates:** `windows`, `serde`, `serde_json` and transitive crates
  (MIT / Apache-2.0 / ISC / Unlicense — see `THIRD-PARTY-NOTICES.md`).
- Fonts and assets not listed here (including the previously trialled
  Bauhaus 93, Nikolic Bauhaus set, Genty, Alte Haas Grotesk and Qaz) were
  removed from the repository and are not embedded, shipped or credited.
