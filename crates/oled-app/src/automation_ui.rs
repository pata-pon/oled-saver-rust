//! Custom-drawn Bauhaus Automation & Panel Care dialog (GDI+), matching the
//! reference dark/light mockups: idle/schedule/break card, process profiles card,
//! panel care card, global hotkeys card and screensaver card, all with custom
//! inputs, checkboxes, dropdowns, list rows and buttons.

use super::form::{
    self, Event, Form, C_BLUE, C_INK, C_MUTED, F_BODY, F_BOLD, F_DISPLAY, F_ROUND,
    ID_CLOSE, ID_MIN, WM_CAPTURECHANGED_MSG, WM_CHAR_MSG, WM_KILLFOCUS_MSG, WM_LBUTTONDOWN_MSG,
    WM_MOUSEMOVE_MSG, WM_MOUSEWHEEL_MSG, WM_MOUSELEAVE_MSG, WM_NCHITTEST_MSG, WM_SETCURSOR_MSG,
};
use super::*;
use std::cell::RefCell;

const W: f32 = 1160.0;
const H: f32 = 904.0;
const TIMER_ANIM: usize = 1;
const NOTE_PROFILE: &str = "Select a profile to edit/delete; Blackout shows a black overlay on its display.";
const NOTE_SAVER: &str = "Patterns cycle across displays in order; keep at least one selected.";

struct Ui {
    form: Form,
    tracking: bool,
    profile_status: String,
    hotkey_status: String,
    saver_status: String,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui {
        form: Form::new(),
        tracking: false,
        profile_status: String::new(),
        hotkey_status: String::new(),
        saver_status: String::new(),
    });
}

fn parse_u32(text: &str, fallback: u32) -> u32 {
    text.trim().parse::<u32>().unwrap_or(fallback)
}

fn trimmed(text: &str) -> String {
    text.trim().to_string()
}

unsafe fn today_string() -> String {
    let mut st = SystemTimeRaw { year: 0, month: 0, dow: 0, day: 0, hour: 0, minute: 0, second: 0, ms: 0 };
    GetLocalTime(&mut st);
    format!("{:04}-{:02}-{:02}", st.year, st.month, st.day)
}

fn action_to_index(action: &str) -> usize {
    if action.eq_ignore_ascii_case("suspend") {
        1
    } else if action.eq_ignore_ascii_case("forceLevel") {
        2
    } else if action.eq_ignore_ascii_case("blackout") {
        3
    } else {
        0
    }
}

fn index_to_action(idx: usize) -> &'static str {
    match idx {
        1 => "suspend",
        2 => "forceLevel",
        3 => "blackout",
        _ => "default",
    }
}

unsafe fn summary_text() -> String {
    let today = today_string();
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return String::new(); };
        let summary = state.panel_care.summary(&state.settings.panel_care, &state.settings.static_care, &today);
        state.panel_care.save();
        let last = if summary.last_refresh_date.is_empty() {
            "Never".to_string()
        } else {
            summary.last_refresh_date.clone()
        };
        format!(
            "Week {:.1} h  |  Static {:.0} m  |  Score {} ({})  |  Refresh: {}",
            summary.active_hours_this_week, summary.longest_static_minutes, summary.care_score, summary.score_label, last
        )
    })
}

fn profile_items(settings: &AppSettings) -> Vec<String> {
    settings
        .process_profiles
        .iter()
        .map(|p| format!("{}  ·  {}  ·  {}%", p.process_name, p.action, p.level_percent))
        .collect()
}

unsafe fn build(
    form: &mut Form,
    s: &AppSettings,
    _dark: bool,
    summary: &str,
    profile_status: &str,
    hotkey_status: &str,
    saver_status: &str,
) {
    form.clear();
    form.set_size(W, H);
    form.chrome(W);

    // Header.
    form.label(0, 46.0, 24.0, 460.0, 56.0, "OLED SAVER", F_DISPLAY, 46.0, C_INK, 0);
    form.label(0, 48.0, 80.0, 520.0, 26.0, "AUTOMATION & PANEL CARE", F_BODY, 19.0, C_INK, 0);
    form.logo(W - 150.0, 38.0, 52.0);

    // Card titles / accents.
    form.card(40.0, 118.0, 480.0, 400.0, 1, "IDLE, SCHEDULE & BREAK REMINDERS");
    form.card(40.0, 532.0, 480.0, 304.0, 2, "PROCESS PROFILES");
    form.card(540.0, 118.0, 580.0, 286.0, 3, "PANEL CARE (BURN-IN PROTECTION)");
    form.card(540.0, 418.0, 580.0, 200.0, 2, "GLOBAL HOTKEYS");
    form.card(540.0, 632.0, 580.0, 182.0, 3, "SCREENSAVER (PATTERNS & MATRIX)");

    // ---------------- Card A: idle, schedule & break reminders ----------------
    let ax = 64.0;
    let ay = 118.0;
    form.check(1100, ax, ay + 44.0, 320.0, 24.0, "IDLE DIM AFTER INACTIVITY", s.idle_dim.enabled);
    form.label(0, ax, ay + 72.0, 88.0, 20.0, "IDLE MINUTES", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1101, ax + 92.0, ay + 68.0, 44.0, 28.0, &s.idle_dim.idle_minutes.to_string(), "");
    form.label(0, ax + 150.0, ay + 72.0, 86.0, 20.0, "EXTRA DIM %", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1102, ax + 238.0, ay + 68.0, 44.0, 28.0, &s.idle_dim.extra_dim_percent.to_string(), "");
    form.check(1103, ax, ay + 96.0, 380.0, 24.0, "SCHEDULE DIMMING BY TIME OF DAY", s.schedule.enabled);
    form.label(0, ax, ay + 124.0, 38.0, 20.0, "START", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1104, ax + 40.0, ay + 120.0, 62.0, 28.0, &s.schedule.start_time, "HH:MM");
    form.label(0, ax + 114.0, ay + 124.0, 28.0, 20.0, "END", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1105, ax + 144.0, ay + 120.0, 62.0, 28.0, &s.schedule.end_time, "HH:MM");
    form.label(0, ax + 218.0, ay + 124.0, 48.0, 20.0, "LEVEL %", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1106, ax + 268.0, ay + 120.0, 52.0, 28.0, &s.schedule.level_percent.to_string(), "");
    form.label(0, ax, ay + 152.0, 36.0, 20.0, "MODE", F_BOLD, 10.8, C_INK, 0);
    let mode_sel = if s.schedule.mode.eq_ignore_ascii_case("sunset") { 1 } else { 0 };
    form.combo(1111, ax + 40.0, ay + 148.0, 124.0, 28.0, &["FIXED", "SUNSET"], mode_sel);
    form.label(0, ax + 178.0, ay + 152.0, 68.0, 20.0, "TRANSITION", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1112, ax + 250.0, ay + 148.0, 50.0, 28.0, &s.schedule.transition_minutes.to_string(), "");
    form.label(0, ax + 304.0, ay + 152.0, 28.0, 20.0, "MIN", F_BOLD, 10.8, C_MUTED, 0);
    form.check(1113, ax, ay + 176.0, 136.0, 28.0, "WARM COLOUR", s.schedule.warmth_enabled);
    form.text_field(1114, ax + 140.0, ay + 176.0, 52.0, 28.0, &s.schedule.warmth_k.to_string(), "");
    form.label(0, ax + 198.0, ay + 180.0, 20.0, 20.0, "K", F_BOLD, 10.8, C_MUTED, 0);
    form.check(1107, ax, ay + 204.0, 340.0, 24.0, "PAUSE FOR FULLSCREEN WINDOWS", s.fullscreen_dim_pause_enabled);
    form.rule(ax, ay + 236.0, ax + 432.0, ay + 236.0);
    form.label(0, ax, ay + 241.0, 432.0, 20.0, "20-20-20 BREAK REMINDERS", F_ROUND, 10.8, C_INK, 0);
    form.check(1108, ax, ay + 264.0, 122.0, 28.0, "REMIND EVERY", s.break_reminders.enabled);
    form.text_field(1109, ax + 126.0, ay + 264.0, 48.0, 28.0, &s.break_reminders.minutes.to_string(), "");
    form.label(0, ax + 180.0, ay + 268.0, 32.0, 20.0, "MIN", F_BOLD, 10.8, C_MUTED, 0);
    form.check(1115, ax, ay + 292.0, 196.0, 24.0, "CAPTURE-AWARE PAUSE", s.capture_aware_pause.enabled);
    form.check(1116, ax + 206.0, ay + 292.0, 226.0, 24.0, "PAUSE ON CAPTURE APPS", s.capture_aware_pause.pause_on_recording_apps);
    form.check(1117, ax, ay + 316.0, 200.0, 28.0, "AMBIENT LIGHT DIMMING", s.ambient_light.enabled);
    form.label(0, ax + 212.0, ay + 320.0, 70.0, 20.0, "SENSITIVITY", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1118, ax + 286.0, ay + 316.0, 48.0, 28.0, &((s.ambient_light.sensitivity * 10.0).round() as u32).to_string(), "");
    form.button(1110, ax, ay + 346.0, 196.0, 36.0, "APPLY AUTOMATION", true, 0);

    // ---------------- Card B: process profiles ----------------
    let bx = 64.0;
    let by = 532.0;
    form.label(0, bx, by + 51.0, 56.0, 20.0, "PROCESS", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1120, bx + 60.0, by + 46.0, 190.0, 32.0, "", "notepad.exe");
    form.button(1124, bx + 260.0, by + 46.0, 172.0, 32.0, "CAPTURE APP", true, 0);
    form.label(0, bx, by + 91.0, 46.0, 20.0, "ACTION", F_BOLD, 10.8, C_INK, 0);
    form.combo(
        1121,
        bx + 50.0,
        by + 86.0,
        142.0,
        32.0,
        &["DEFAULT", "SUSPEND DIMMING", "FORCE LEVEL", "BLACKOUT ELIGIBLE"],
        0,
    );
    form.label(0, bx + 204.0, by + 91.0, 74.0, 20.0, "FORCE LEVEL", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1122, bx + 282.0, by + 86.0, 52.0, 32.0, "50", "");
    form.label(0, bx + 340.0, by + 91.0, 16.0, 20.0, "%", F_BOLD, 10.8, C_MUTED, 0);
    form.check(1123, bx, by + 126.0, 260.0, 24.0, "APPLY TO ALL DISPLAYS", false);
    let items = profile_items(s);
    form.list(1127, bx, by + 156.0, 296.0, 108.0, items, usize::MAX, 25.0, 12.0);
    form.button(1125, bx + 306.0, by + 156.0, 126.0, 32.0, "SAVE PROFILE", true, 0);
    form.button(1126, bx + 306.0, by + 194.0, 126.0, 32.0, "DELETE", false, 0);
    form.label(1128, bx, by + 274.0, 432.0, 22.0, profile_status, F_BODY, 10.8, C_MUTED, 0);

    // ---------------- Card C: panel care ----------------
    let cx = 564.0;
    let cy = 118.0;
    let sc = &s.static_care;
    let pc = &s.panel_care;
    form.check(1130, cx, cy + 44.0, 252.0, 24.0, "STATIC-CARE OVERLAY AFTER IDLE", sc.enabled);
    form.check(1134, cx + 270.0, cy + 44.0, 228.0, 24.0, "LOCALIZED REGION CARE", sc.region_enabled);
    form.label(0, cx, cy + 74.0, 58.0, 20.0, "IDLE MIN", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1131, cx + 62.0, cy + 70.0, 44.0, 28.0, &sc.idle_minutes.to_string(), "");
    form.label(0, cx + 118.0, cy + 74.0, 72.0, 20.0, "DURATION S", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1132, cx + 192.0, cy + 70.0, 44.0, 28.0, &sc.duration_seconds.to_string(), "");
    form.label(0, cx + 248.0, cy + 74.0, 66.0, 20.0, "OPACITY %", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1133, cx + 316.0, cy + 70.0, 44.0, 28.0, &((sc.opacity * 100.0).round() as u32).to_string(), "");
    form.label(0, cx + 372.0, cy + 74.0, 110.0, 20.0, "REGION OPACITY %", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1138, cx + 486.0, cy + 70.0, 44.0, 28.0, &((sc.region_opacity * 100.0).round() as u32).to_string(), "");
    form.label(0, cx, cy + 102.0, 42.0, 20.0, "R IDLE", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1135, cx + 46.0, cy + 98.0, 44.0, 28.0, &sc.region_idle_minutes.to_string(), "");
    form.label(0, cx + 104.0, cy + 102.0, 42.0, 20.0, "R DUR", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1136, cx + 148.0, cy + 98.0, 44.0, 28.0, &sc.region_duration_seconds.to_string(), "");
    form.label(0, cx + 206.0, cy + 102.0, 68.0, 20.0, "COOLDOWN", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1137, cx + 278.0, cy + 98.0, 44.0, 28.0, &sc.region_cooldown_minutes.to_string(), "");
    form.check(1139, cx, cy + 126.0, 206.0, 24.0, "STATIC SESSION REMINDER", pc.static_session_reminder_enabled);
    form.label(0, cx + 212.0, cy + 128.0, 38.0, 20.0, "EVERY", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1140, cx + 252.0, cy + 124.0, 44.0, 28.0, &pc.static_session_reminder_minutes.to_string(), "");
    form.label(0, cx + 302.0, cy + 128.0, 30.0, 20.0, "MIN", F_BOLD, 10.8, C_MUTED, 0);
    form.check(1141, cx, cy + 156.0, 140.0, 28.0, "DAILY REFRESH", pc.refresh_enabled);
    form.label(0, cx + 148.0, cy + 160.0, 28.0, 20.0, "TIME", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1142, cx + 178.0, cy + 156.0, 58.0, 28.0, &pc.refresh_time, "HH:MM");
    form.label(0, cx + 248.0, cy + 160.0, 64.0, 20.0, "DURATION S", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1143, cx + 316.0, cy + 156.0, 46.0, 28.0, &pc.refresh_duration_seconds.to_string(), "");
    form.note_box(cx, cy + 192.0, 532.0, 34.0);
    form.label(1145, cx + 12.0, cy + 192.0, 508.0, 34.0, summary, F_BODY, 11.5, C_INK, 0);
    form.button(1144, cx, cy + 236.0, 144.0, 34.0, "START REFRESH", true, 0);
    form.button(1147, cx + 152.0, cy + 236.0, 168.0, 34.0, "APPLY PANEL CARE", false, C_BLUE);
    form.button(1146, cx + 376.0, cy + 236.0, 156.0, 34.0, "REFRESH SUMMARY", false, 0);

    // ---------------- Card D: global hotkeys ----------------
    let dx = 564.0;
    let dy = 418.0;
    let hk = &s.hotkeys;
    form.check(1200, dx, dy + 46.0, 260.0, 24.0, "ENABLE GLOBAL HOTKEYS", hk.enabled);
    form.label(0, dx, dy + 80.0, 64.0, 20.0, "DIM DOWN", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1201, dx + 68.0, dy + 74.0, 186.0, 32.0, &hk.dim_down, "Ctrl+Alt+Down");
    form.label(0, dx + 272.0, dy + 80.0, 52.0, 20.0, "DIM UP", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1202, dx + 328.0, dy + 74.0, 190.0, 32.0, &hk.dim_up, "Ctrl+Alt+Up");
    form.label(0, dx, dy + 118.0, 48.0, 20.0, "TOGGLE", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1203, dx + 52.0, dy + 112.0, 186.0, 32.0, &hk.toggle, "Ctrl+Alt+D");
    form.label(0, dx + 256.0, dy + 118.0, 44.0, 20.0, "RESET", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1204, dx + 304.0, dy + 112.0, 190.0, 32.0, &hk.reset, "Ctrl+Alt+Shift+R");
    form.button(1205, dx, dy + 150.0, 140.0, 34.0, "APPLY HOTKEYS", true, 0);
    form.button(1206, dx + 148.0, dy + 150.0, 130.0, 34.0, "RESTORE KEYS", false, 0);
    form.label(1207, dx + 292.0, dy + 150.0, 240.0, 34.0, hotkey_status, F_BODY, 11.0, C_MUTED, 0);

    // ---------------- Card E: screensaver ----------------
    let ex = 564.0;
    let ey = 632.0;
    let ss = &s.screensaver;
    form.check(1300, ex, ey + 44.0, 196.0, 24.0, "ENABLE SCREENSAVER", ss.enabled);
    form.label(0, ex, ey + 74.0, 46.0, 20.0, "IDLE MIN", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1301, ex + 48.0, ey + 70.0, 44.0, 28.0, &ss.idle_minutes.to_string(), "");
    form.label(0, ex + 108.0, ey + 74.0, 56.0, 20.0, "OPACITY %", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1302, ex + 172.0, ey + 70.0, 46.0, 28.0, &((ss.opacity * 100.0).round() as u32).to_string(), "");
    form.label(0, ex + 236.0, ey + 74.0, 60.0, 20.0, "SPEED x10", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1303, ex + 302.0, ey + 70.0, 44.0, 28.0, &((ss.speed * 10.0).round() as u32).to_string(), "");
    form.label(0, ex + 364.0, ey + 74.0, 72.0, 20.0, "DENSITY x10", F_BOLD, 10.8, C_INK, 0);
    form.text_field(1304, ex + 442.0, ey + 70.0, 44.0, 28.0, &((ss.density * 10.0).round() as u32).to_string(), "");
    let has = |id: &str| ss.pattern_ids.iter().any(|p| p.eq_ignore_ascii_case(id));
    form.check(1310, ex, ey + 104.0, 112.0, 24.0, "GLYPH RAIN", has("glyphRain"));
    form.check(1311, ex + 118.0, ey + 104.0, 98.0, 24.0, "FIREFLIES", has("fireflies"));
    form.check(1312, ex + 222.0, ey + 104.0, 104.0, 24.0, "AQUARIUM", has("aquarium"));
    form.check(1313, ex + 332.0, ey + 104.0, 94.0, 24.0, "MASCOT", has("mascot"));
    form.label(1321, ex, ey + 134.0, 360.0, 32.0, saver_status, F_BODY, 10.8, C_MUTED, 0);
    form.button(1320, ex + 368.0, ey + 132.0, 164.0, 34.0, "APPLY SCREENSAVER", true, 0);

    // Footer.
    form.label(
        0,
        40.0,
        860.0,
        760.0,
        20.0,
        "CREDITS: FREDOKA (DISPLAY) • INTER (TEXT) • COMFORTAA (LABELS) • ICONS: LUCIDE, PHOSPHOR, TABLER, ICONOIR • PRESENTMON (MIT)",
        F_BODY,
        10.5,
        C_MUTED,
        0,
    );
    form.shapes(856.0, 828.0, 0.72);
    form.button(1148, 1016.0, 850.0, 104.0, 36.0, "CLOSE", false, 0);
}

unsafe fn fill(hwnd: Hwnd, reset_status: bool) {
    let (settings, dark) = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| (s.settings.clone(), s.settings.dark_mode))
            .unwrap_or_else(|| (AppSettings::default(), true))
    });
    let summary = summary_text();
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        if reset_status {
            ui.profile_status = NOTE_PROFILE.to_string();
            ui.hotkey_status.clear();
            ui.saver_status = NOTE_SAVER.to_string();
        }
        let p = ui.profile_status.clone();
        let h = ui.hotkey_status.clone();
        let sv = ui.saver_status.clone();
        build(&mut ui.form, &settings, dark, &summary, &p, &h, &sv);
    });
    if hwnd != 0 {
        form::redraw(hwnd);
    }
}

pub unsafe fn refresh_theme() {
    let hwnd = APP.with(|c| c.borrow().as_ref().map(|s| s.automation_hwnd).unwrap_or(0));
    if hwnd == 0 {
        return;
    }
    let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
    form::apply_titlebar(hwnd, dark);
    form::redraw(hwnd);
}

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

struct AutomationVals {
    idle_on: bool,
    idle_min: u32,
    extra_dim: u32,
    sched_on: bool,
    start: String,
    end: String,
    level: u32,
    mode_sel: usize,
    transition: u32,
    warm_on: bool,
    warmth: u32,
    pause_full: bool,
    breaks_on: bool,
    break_min: u32,
    capture_on: bool,
    capture_apps: bool,
    ambient_on: bool,
    sensitivity: u32,
}

fn read_automation(f: &Form) -> AutomationVals {
    AutomationVals {
        idle_on: f.checked(1100),
        idle_min: parse_u32(&f.text_value(1101), 10),
        extra_dim: parse_u32(&f.text_value(1102), 0),
        sched_on: f.checked(1103),
        start: trimmed(&f.text_value(1104)),
        end: trimmed(&f.text_value(1105)),
        level: parse_u32(&f.text_value(1106), 80),
        mode_sel: f.sel(1111),
        transition: parse_u32(&f.text_value(1112), 45),
        warm_on: f.checked(1113),
        warmth: parse_u32(&f.text_value(1114), 3000),
        pause_full: f.checked(1107),
        breaks_on: f.checked(1108),
        break_min: parse_u32(&f.text_value(1109), 20),
        capture_on: f.checked(1115),
        capture_apps: f.checked(1116),
        ambient_on: f.checked(1117),
        sensitivity: parse_u32(&f.text_value(1118), 10),
    }
}

unsafe fn apply_automation(hwnd: Hwnd) {
    let snapshot = snapshot_clone();
    let v = UI.with(|u| read_automation(&u.borrow().form));
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        state.settings.idle_dim.enabled = v.idle_on;
        state.settings.idle_dim.idle_minutes = v.idle_min;
        state.settings.idle_dim.extra_dim_percent = v.extra_dim.min(100) as u8;
        state.settings.schedule.enabled = v.sched_on;
        if !v.start.is_empty() {
            state.settings.schedule.start_time = v.start;
        }
        if !v.end.is_empty() {
            state.settings.schedule.end_time = v.end;
        }
        state.settings.schedule.level_percent = v.level.min(100) as u8;
        state.settings.fullscreen_dim_pause_enabled = v.pause_full;
        state.settings.break_reminders.enabled = v.breaks_on;
        state.settings.break_reminders.minutes = v.break_min;
        state.settings.schedule.mode = if v.mode_sel == 1 { "sunset".into() } else { "fixed".into() };
        state.settings.schedule.transition_minutes = v.transition;
        state.settings.schedule.warmth_enabled = v.warm_on;
        state.settings.schedule.warmth_k = v.warmth;
        state.settings.capture_aware_pause.enabled = v.capture_on;
        state.settings.capture_aware_pause.pause_on_recording_apps = v.capture_apps;
        state.settings.ambient_light.enabled = v.ambient_on;
        state.settings.ambient_light.sensitivity = (v.sensitivity.clamp(3, 40) as f64) / 10.0;
        state.settings.normalize();
        save_settings(state);
        apply_dimming(state, &snapshot);
    });
    fill(hwnd, true);
    osd::show("Automation settings applied");
}

unsafe fn apply_panel_care(hwnd: Hwnd) {
    let v = UI.with(|u| {
        let f = &u.borrow().form;
        (
            f.checked(1130),
            parse_u32(&f.text_value(1131), 10),
            parse_u32(&f.text_value(1132), 20),
            parse_u32(&f.text_value(1133), 8),
            f.checked(1134),
            parse_u32(&f.text_value(1135), 15),
            parse_u32(&f.text_value(1136), 8),
            parse_u32(&f.text_value(1137), 30),
            parse_u32(&f.text_value(1138), 4),
            f.checked(1139),
            parse_u32(&f.text_value(1140), 60),
            f.checked(1141),
            trimmed(&f.text_value(1142)),
            parse_u32(&f.text_value(1143), 60),
        )
    });
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        {
            let sc = &mut state.settings.static_care;
            sc.enabled = v.0;
            sc.idle_minutes = v.1;
            sc.duration_seconds = v.2;
            sc.opacity = (v.3.clamp(1, 30) as f64) / 100.0;
            sc.region_enabled = v.4;
            sc.region_idle_minutes = v.5;
            sc.region_duration_seconds = v.6;
            sc.region_cooldown_minutes = v.7;
            sc.region_opacity = (v.8.clamp(1, 30) as f64) / 100.0;
        }
        {
            let pc = &mut state.settings.panel_care;
            pc.static_session_reminder_enabled = v.9;
            pc.static_session_reminder_minutes = v.10;
            pc.refresh_enabled = v.11;
            if !v.12.is_empty() {
                pc.refresh_time = v.12;
            }
            pc.refresh_duration_seconds = v.13;
        }
        state.settings.normalize();
        save_settings(state);
    });
    fill(hwnd, true);
    osd::show("Panel care settings applied");
}

unsafe fn set_profile_status(text: &str) {
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.form.set_text(1128, text);
        ui.profile_status = text.to_string();
    });
}

unsafe fn set_hotkey_status(text: &str) {
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.form.set_text(1207, text);
        ui.hotkey_status = text.to_string();
    });
}

unsafe fn set_saver_status(text: &str) {
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.form.set_text(1321, text);
        ui.saver_status = text.to_string();
    });
}

unsafe fn capture_foreground(hwnd: Hwnd) {
    let fg = snapshot_clone().game.foreground_process.clone();
    if fg.is_empty() {
        set_profile_status("No foreground process captured");
        form::redraw(hwnd);
        osd::show("No foreground process captured");
    } else {
        let msg = format!("Captured foreground process: {fg}");
        UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.form.set_text(1120, &fg);
            ui.form.set_text(1128, &msg);
            ui.profile_status = msg;
        });
        form::redraw(hwnd);
    }
}

unsafe fn reload_profiles() {
    let items = APP.with(|cell| cell.borrow().as_ref().map(|s| profile_items(&s.settings)).unwrap_or_default());
    UI.with(|u| {
        u.borrow_mut().form.set_list(1127, items, usize::MAX);
    });
}

unsafe fn select_profile(hwnd: Hwnd, row: usize) {
    let profile = APP.with(|cell| cell.borrow().as_ref().and_then(|s| s.settings.process_profiles.get(row).cloned()));
    if let Some(p) = profile {
        UI.with(|u| {
            let mut ui = u.borrow_mut();
            ui.form.set_text(1120, &p.process_name);
            ui.form.set_text(1122, &p.level_percent.to_string());
            ui.form.set_checked(1123, p.apply_to_all_displays);
            ui.form.set_sel(1121, action_to_index(&p.action));
        });
        form::redraw(hwnd);
    }
}

unsafe fn save_profile(hwnd: Hwnd) {
    let mut name = UI.with(|u| u.borrow().form.text_value(1120).trim().to_ascii_lowercase());
    if let Some(stripped) = name.strip_suffix(".exe") {
        name = stripped.to_string();
    }
    if name.is_empty() {
        set_profile_status("Enter a process name first (or capture foreground).");
        form::redraw(hwnd);
        return;
    }
    let (sel, level, all) = UI.with(|u| {
        let f = &u.borrow().form;
        (f.sel(1121), parse_u32(&f.text_value(1122), 50).min(100) as u8, f.checked(1123))
    });
    let action = index_to_action(sel).to_string();
    let message = APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return String::new(); };
        if let Some(existing) = state.settings.process_profiles.iter_mut().find(|p| p.process_name.eq_ignore_ascii_case(&name)) {
            existing.action = action.clone();
            existing.level_percent = level;
            existing.apply_to_all_displays = all;
        } else {
            state.settings.process_profiles.push(oled_core::ProcessProfile {
                process_name: name.clone(),
                action: action.clone(),
                level_percent: level,
                apply_to_all_displays: all,
            });
        }
        save_settings(state);
        format!("Saved profile {name} -> {action} {level}%")
    });
    reload_profiles();
    set_profile_status(&message);
    form::redraw(hwnd);
}

unsafe fn delete_profile(hwnd: Hwnd) {
    let row = UI.with(|u| u.borrow().form.sel(1127));
    let len = APP.with(|cell| cell.borrow().as_ref().map(|s| s.settings.process_profiles.len()).unwrap_or(0));
    if row == usize::MAX || row >= len {
        set_profile_status("Select a saved profile to delete.");
        form::redraw(hwnd);
        return;
    }
    let removed = APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return String::new(); };
        if row < state.settings.process_profiles.len() {
            let removed = state.settings.process_profiles.remove(row);
            save_settings(state);
            removed.process_name
        } else {
            String::new()
        }
    });
    reload_profiles();
    let msg = if removed.is_empty() {
        "Select a saved profile to delete.".to_string()
    } else {
        format!("Deleted profile {removed}")
    };
    set_profile_status(&msg);
    form::redraw(hwnd);
}

unsafe fn refresh_summary_label(hwnd: Hwnd) {
    let summary = summary_text();
    UI.with(|u| {
        u.borrow_mut().form.set_text(1145, &summary);
    });
    form::redraw(hwnd);
}

unsafe fn start_refresh_now() {
    let mut started = false;
    APP.with(|cell| {
        let mut cell_ref = cell.borrow_mut();
        let Some(state) = cell_ref.as_mut() else { return; };
        let opacity = (state.settings.static_care.opacity * 2.0).clamp(0.05, 0.3);
        let duration = state.settings.panel_care.refresh_duration_seconds.max(10);
        let ids = state.settings.static_care.display_ids.clone();
        if state.care.start_fullscreen_on(opacity, duration, &ids) {
            let today = today_string();
            state.panel_care.record_refresh(&today);
            state.panel_care.save();
            started = true;
        }
    });
    if started {
        osd::show("Panel refresh routine started");
    } else {
        osd::show("Panel refresh routine already running");
    }
}

unsafe fn apply_hotkeys(hwnd: Hwnd) {
    let (enabled, down, up, toggle_key, reset_key) = UI.with(|u| {
        let f = &u.borrow().form;
        (
            f.checked(1200),
            trimmed(&f.text_value(1201)),
            trimmed(&f.text_value(1202)),
            trimmed(&f.text_value(1203)),
            trimmed(&f.text_value(1204)),
        )
    });
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        state.settings.hotkeys.enabled = enabled;
        state.settings.hotkeys.dim_down = down;
        state.settings.hotkeys.dim_up = up;
        state.settings.hotkeys.toggle = toggle_key;
        state.settings.hotkeys.reset = reset_key;
        state.settings.hotkeys.normalize();
        save_settings(state);
    });
    let status = match reapply_hotkeys() {
        Ok(()) => {
            osd::show("Global hotkeys applied");
            if enabled { "Hotkeys saved.".to_string() } else { "Hotkeys disabled.".to_string() }
        }
        Err(err) => format!("Saved, but: {err}"),
    };
    set_hotkey_status(&status);
    form::redraw(hwnd);
}

unsafe fn restore_hotkey_defaults(hwnd: Hwnd) {
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        state.settings.hotkeys = oled_core::HotkeySettings::default();
        save_settings(state);
    });
    let _ = reapply_hotkeys();
    fill(hwnd, true);
    set_hotkey_status("Hotkey defaults restored");
    form::redraw(hwnd);
}

unsafe fn apply_screensaver(hwnd: Hwnd) {
    let v = UI.with(|u| {
        let f = &u.borrow().form;
        (
            f.checked(1300),
            parse_u32(&f.text_value(1301), 10),
            parse_u32(&f.text_value(1302), 100),
            parse_u32(&f.text_value(1303), 10),
            parse_u32(&f.text_value(1304), 10),
            f.checked(1310),
            f.checked(1311),
            f.checked(1312),
            f.checked(1313),
        )
    });
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        let sc = &mut state.settings.screensaver;
        sc.enabled = v.0;
        sc.idle_minutes = v.1;
        sc.opacity = (v.2.clamp(10, 100) as f64) / 100.0;
        sc.speed = (v.3.clamp(3, 40) as f64) / 10.0;
        sc.density = (v.4.clamp(3, 40) as f64) / 10.0;
        let mut patterns = Vec::new();
        if v.5 {
            patterns.push("glyphRain".to_string());
        }
        if v.6 {
            patterns.push("fireflies".to_string());
        }
        if v.7 {
            patterns.push("aquarium".to_string());
        }
        if v.8 {
            patterns.push("mascot".to_string());
        }
        sc.pattern_ids = patterns;
        state.settings.normalize();
        save_settings(state);
    });
    fill(hwnd, true);
    set_saver_status("Screensaver settings applied (applies next start)");
    form::redraw(hwnd);
    osd::show("Screensaver settings applied");
}

unsafe fn handle_event(hwnd: Hwnd, ev: Event) {
    match ev {
        Event::Click(ID_MIN) => {
            let _ = ShowWindow(hwnd, 6);
        }
        Event::Click(ID_CLOSE) | Event::Click(1148) => {
            DestroyWindow(hwnd);
        }
        Event::Click(1110) => apply_automation(hwnd),
        Event::Click(1124) => capture_foreground(hwnd),
        Event::Click(1125) => save_profile(hwnd),
        Event::Click(1126) => delete_profile(hwnd),
        Event::Click(1144) => {
            start_refresh_now();
            refresh_summary_label(hwnd);
        }
        Event::Click(1146) => refresh_summary_label(hwnd),
        Event::Click(1147) => apply_panel_care(hwnd),
        Event::Click(1205) => apply_hotkeys(hwnd),
        Event::Click(1206) => restore_hotkey_defaults(hwnd),
        Event::Click(1320) => apply_screensaver(hwnd),
        Event::List(1127, row) => select_profile(hwnd, row),
        _ => {}
    }
}

pub unsafe fn open() {
    let existing = APP.with(|cell| cell.borrow().as_ref().map(|s| s.automation_hwnd).unwrap_or(0));
    if existing != 0 {
        ShowWindow(existing, 9);
        SetForegroundWindow(existing);
        fill(existing, true);
        return;
    }
    let sw = GetSystemMetrics(0);
    let sh = GetSystemMetrics(1);
    let x = ((sw - W as i32) / 2).max(8);
    let y = ((sh - H as i32) / 2).max(8);
    let class = wide("OledSaverRustAutomation");
    let title = wide("OLED Saver Automation & Panel Care");
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        x,
        y,
        W as i32,
        H as i32,
        0,
        0,
        GetModuleHandleW(ptr::null()),
        ptr::null_mut(),
    );
    if hwnd == 0 {
        return;
    }
    APP.with(|cell| {
        if let Some(state) = cell.borrow_mut().as_mut() {
            state.automation_hwnd = hwnd;
        }
    });
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.tracking = false;
        ui.form.clear();
    });
    let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
    form::apply_titlebar(hwnd, dark);
    fill(hwnd, true);
    ShowWindow(hwnd, 5);
    SetForegroundWindow(hwnd);
    let _ = SetTimer(hwnd, TIMER_ANIM, 90, 0);
}

pub unsafe extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_MOUSEMOVE_MSG => {
            let (x, y) = form::mouse_xy(lparam);
            let changed = UI.with(|u| {
                let mut ui = u.borrow_mut();
                if !ui.tracking {
                    ui.tracking = true;
                    form::track_leave(hwnd);
                }
                ui.form.on_mouse_move(x, y)
            });
            if changed {
                form::redraw(hwnd);
            }
            0
        }
        WM_MOUSELEAVE_MSG => {
            let changed = UI.with(|u| {
                let mut ui = u.borrow_mut();
                ui.tracking = false;
                ui.form.on_mouse_leave()
            });
            if changed {
                form::redraw(hwnd);
            }
            0
        }
        WM_LBUTTONDOWN_MSG => {
            let (x, y) = form::mouse_xy(lparam);
            form::capture_mouse(hwnd);
            let ev = UI.with(|u| u.borrow_mut().form.on_mouse_down(x, y));
            if let Some(ev) = ev {
                handle_event(hwnd, ev);
            }
            form::redraw(hwnd);
            0
        }
        WM_LBUTTONUP_MSG => {
            let (x, y) = form::mouse_xy(lparam);
            let ev = UI.with(|u| u.borrow_mut().form.on_mouse_up(x, y));
            form::release_mouse();
            if let Some(ev) = ev {
                handle_event(hwnd, ev);
            }
            form::redraw(hwnd);
            0
        }
        WM_CAPTURECHANGED_MSG => {
            let changed = UI.with(|u| u.borrow_mut().form.on_capture_lost());
            if changed {
                form::redraw(hwnd);
            }
            0
        }
        WM_MOUSEWHEEL_MSG => {
            let (x, y) = form::cursor_xy(hwnd);
            let delta = form::wheel_delta(wparam);
            let changed = UI.with(|u| u.borrow_mut().form.on_wheel(x, y, delta));
            if changed {
                form::redraw(hwnd);
            }
            0
        }
        WM_CHAR_MSG => {
            let changed = UI.with(|u| u.borrow_mut().form.on_char(wparam as u16));
            if changed {
                form::redraw(hwnd);
            }
            0
        }
        WM_KEYDOWN_MSG => {
            if wparam as u32 == 0x1B {
                DestroyWindow(hwnd);
                return 0;
            }
            let ctrl = form::ctrl_down();
            let changed = UI.with(|u| u.borrow_mut().form.on_key(wparam as u32, ctrl));
            if changed {
                form::redraw(hwnd);
            }
            0
        }
        WM_KILLFOCUS_MSG => {
            let changed = UI.with(|u| u.borrow_mut().form.on_blur());
            if changed {
                form::redraw(hwnd);
            }
            0
        }
        WM_SETCURSOR_MSG => {
            if (lparam & 0xffff) as u32 == 1 {
                UI.with(|u| {
                    let ui = u.borrow();
                    form::update_cursor(&ui.form, hwnd);
                });
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCHITTEST_MSG => {
            let res = UI.with(|u| form::hit_test(&u.borrow().form, hwnd, lparam));
            if let Some(r) = res {
                return r;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER_MSG if wparam == TIMER_ANIM => {
            if !form::is_minimized(hwnd) {
                form::redraw(hwnd);
            }
            0
        }
        WM_ERASEBKGND_MSG => 1,
        WM_PAINT_MSG => {
            let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
            UI.with(|u| {
                let ui = u.borrow();
                ui.form.paint(hwnd, dark);
            });
            0
        }
        WM_CLOSE_MSG => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY_MSG => {
            let _ = KillTimer(hwnd, TIMER_ANIM);
            APP.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    if state.automation_hwnd == hwnd {
                        state.automation_hwnd = 0;
                    }
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
