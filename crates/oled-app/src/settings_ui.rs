//! Custom-drawn Bauhaus Settings dialog (GDI+), matching the dark/light mockups:
//! hardware monitor appearance card, icon assignment card with searchable icon
//! list, theme / settings / automation buttons, credits and animated backdrop.

use super::form::{
    self, Event, Form, C_BLUE, C_INK, C_MUTED, C_YELLOW, F_BODY, F_BOLD, F_DISPLAY, ID_CLOSE, ID_MIN,
    WM_CAPTURECHANGED_MSG, WM_CHAR_MSG, WM_KILLFOCUS_MSG, WM_LBUTTONDOWN_MSG, WM_MOUSEMOVE_MSG,
    WM_MOUSEWHEEL_MSG, WM_MOUSELEAVE_MSG, WM_NCHITTEST_MSG, WM_SETCURSOR_MSG,
};
use super::*;
use std::cell::RefCell;

const W: f32 = 1000.0;
const H: f32 = 760.0;
const TIMER_ANIM: usize = 1;

struct Ui {
    form: Form,
    tracking: bool,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui { form: Form::new(), tracking: false });
}

fn list_items(query: &str) -> Vec<String> {
    filtered_catalog(query).iter().map(|k| k.to_uppercase()).collect()
}

fn default_status(count: usize) -> String {
    format!("{count} ICONS AVAILABLE. PICK A SECTION, THEN CLICK AN ICON TO ASSIGN IT.")
}

unsafe fn build(
    form: &mut Form,
    hw: &oled_core::HardwareMonitorSettings,
    dark: bool,
    status: &str,
    auto_update: bool,
    update_status: &str,
    update_available: Option<&str>,
) {
    form.clear();
    form.set_size(W, H);
    form.chrome(W);

    // Header.
    form.label(0, 46.0, 38.0, 790.0, 58.0, "OLED SAVER SETTINGS", F_DISPLAY, 46.0, C_INK, 0);
    form.logo(W - 132.0, 40.0, 52.0);

    // Cards.
    form.card(42.0, 128.0, 438.0, 464.0, 1, "HARDWARE MONITOR APPEARANCE");
    form.card(500.0, 128.0, 458.0, 464.0, 2, "ICON SECTION & SELECTION");

    // Hardware colours.
    let labels = ["CPU COLOR", "GPU COLOR", "MEMORY COLOR", "GPU MEM COLOR"];
    let colors = [&hw.cpu_color, &hw.gpu_color, &hw.memory_color, &hw.gpu_memory_color];
    for i in 0..4 {
        let y = 192.0 + i as f32 * 42.0;
        form.label(0, 68.0, y + 3.0, 112.0, 26.0, labels[i], F_BOLD, 11.8, C_INK, 0);
        form.swatch(184.0, y, 38.0, 32.0, 800 + i as i32);
        form.text_field(800 + i as i32, 232.0, y, 222.0, 32.0, colors[i], "#RRGGBB");
    }

    // Checkboxes.
    let checks = [
        ("SHOW BACKGROUND GRID", 810, hw.show_background_grid),
        ("SHOW PARTICLES", 811, hw.show_particles),
        ("SHOW FLOATING OBJECTS", 812, hw.show_stars),
        ("ANIMATE MOTION", 813, hw.motion_enabled),
        ("BAUHAUS HW SKIN (NEON OFF)", 814, !hw.skin.eq_ignore_ascii_case("neon")),
    ];
    for (i, (label, id, value)) in checks.iter().enumerate() {
        form.check(*id, 68.0, 356.0 + i as f32 * 27.0, 380.0, 24.0, label, *value);
    }
    // Floating object budget (0-32, default 12).
    form.label(0, 68.0, 500.0, 146.0, 22.0, "MAX FLOATING OBJECTS", F_BOLD, 10.5, C_INK, 0);
    form.text_field(815, 218.0, 496.0, 52.0, 28.0, &hw.max_floating_objects.to_string(), "12");
    form.label(0, 278.0, 500.0, 80.0, 22.0, "0 – 32", F_BODY, 10.0, C_MUTED, 0);

    // Display modes note.
    form.note_box(68.0, 534.0, 386.0, 48.0);
    form.label(0, 80.0, 538.0, 362.0, 18.0, "DISPLAY MODES: QUICK PANEL", F_BOLD, 10.8, C_INK, 0);
    form.label(
        0,
        80.0,
        556.0,
        362.0,
        18.0,
        "Hardware DDC = real monitor brightness; gamma / overlay fallback.",
        F_BODY,
        10.5,
        C_MUTED,
        0,
    );

    // Icon section + search.
    form.label(0, 526.0, 188.0, 180.0, 18.0, "ICON SECTION", F_BOLD, 11.5, C_INK, 0);
    form.combo(820, 526.0, 210.0, 156.0, 32.0, &["CPU", "GPU", "MEMORY", "GPU MEMORY"], 0);
    form.text_field(822, 694.0, 210.0, 148.0, 32.0, "", "Search icons...");
    form.button(823, 852.0, 210.0, 80.0, 32.0, "SEARCH", false, 0);

    let items = list_items("");
    form.list_icons(824, 526.0, 252.0, 406.0, 280.0, items, usize::MAX, 22.6, 12.0);
    form.label(830, 526.0, 540.0, 406.0, 28.0, status, F_BODY, 10.5, C_MUTED, 0);

    // Updates: weekly automatic check toggle + manual check / get-update action.
    form.check(846, 42.0, 610.0, 372.0, 26.0, "AUTO-CHECK FOR UPDATES (WEEKLY)", auto_update);
    let update_label = match update_available {
        Some(v) => format!("GET UPDATE v{v}"),
        None => "CHECK FOR UPDATES".to_string(),
    };
    form.button(
        845,
        434.0,
        602.0,
        196.0,
        38.0,
        &update_label,
        false,
        if update_available.is_some() { C_YELLOW } else { C_BLUE },
    );
    form.set_font(845, F_BOLD, 12.0);
    form.label(847, 644.0, 608.0, 312.0, 28.0, update_status, F_BODY, 10.5, C_MUTED, 0);

    // Action buttons.
    form.button(840, 42.0, 660.0, 96.0, 38.0, "APPLY", true, 0);
    form.button(841, 150.0, 660.0, 168.0, 38.0, "RESET DEFAULTS", false, C_YELLOW);
    form.button(843, 330.0, 660.0, 196.0, 38.0, "AUTOMATION / CARE", false, C_BLUE);
    let theme = if dark { "THEME: DARK" } else { "THEME: LIGHT" };
    form.button(844, 538.0, 660.0, 148.0, 38.0, theme, false, 0);
    form.button(842, 698.0, 660.0, 104.0, 38.0, "CLOSE", false, 0);
    for id in [840, 841, 843, 844, 842] {
        form.set_font(id, F_BOLD, 13.0);
    }

    // Credits + decorative cluster.
    form.label(
        0,
        42.0,
        712.0,
        800.0,
        20.0,
        "CREDITS: FREDOKA (DISPLAY) • INTER (TEXT) • COMFORTAA (LABELS) • ICONS: LUCIDE, PHOSPHOR, TABLER, ICONOIR • PRESENTMON (MIT)",
        F_BODY,
        10.8,
        C_MUTED,
        0,
    );
    form.shapes(W - 148.0, 648.0, 0.78);
}

pub unsafe fn fill(hwnd: Hwnd, status: Option<&str>) {
    let (hw, dark, auto_update, update_status, update_latest) = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| {
                (
                    s.settings.hardware_monitor.clone(),
                    s.settings.dark_mode,
                    s.settings.auto_update_check,
                    s.update_status.clone(),
                    s.update_available.as_ref().map(|u| u.latest.clone()),
                )
            })
            .unwrap_or_else(|| {
                (
                    oled_core::HardwareMonitorSettings::default(),
                    true,
                    true,
                    "NOT CHECKED YET".to_string(),
                    None,
                )
            })
    });
    let text = status
        .map(|s| s.to_string())
        .unwrap_or_else(|| default_status(filtered_catalog("").len()));
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        build(
            &mut ui.form,
            &hw,
            dark,
            &text,
            auto_update,
            &update_status,
            update_latest.as_deref(),
        );
    });
    if hwnd != 0 {
        form::redraw(hwnd);
    }
}

/// Refreshes the update status label and action button text in an open
/// Settings window without rebuilding the form (keeps in-progress edits).
pub unsafe fn refresh_update_ui() {
    let hwnd = APP.with(|c| c.borrow().as_ref().map(|s| s.settings_hwnd).unwrap_or(0));
    if hwnd == 0 {
        return;
    }
    let (status, button) = APP.with(|c| {
        c.borrow()
            .as_ref()
            .map(|s| {
                (
                    s.update_status.clone(),
                    match &s.update_available {
                        Some(info) => format!("GET UPDATE v{}", info.latest),
                        None => "CHECK FOR UPDATES".to_string(),
                    },
                )
            })
            .unwrap_or_else(|| ("NOT CHECKED YET".into(), "CHECK FOR UPDATES".into()))
    });
    let changed = UI.with(|u| {
        let mut ui = u.borrow_mut();
        let a = ui.form.set_text(847, &status);
        let b = ui.form.set_text(845, &button);
        a || b
    });
    if changed {
        form::redraw(hwnd);
    }
}

pub unsafe fn refresh_theme() {
    let hwnd = APP.with(|c| c.borrow().as_ref().map(|s| s.settings_hwnd).unwrap_or(0));
    if hwnd == 0 {
        return;
    }
    let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
    form::apply_titlebar(hwnd, dark);
    let label = if dark { "THEME: DARK" } else { "THEME: LIGHT" };
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.form.set_text(844, label);
    });
    form::redraw(hwnd);
}

unsafe fn apply_settings(hwnd: Hwnd, reset: bool) {
    let mut restart = false;
    if reset {
        APP.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else { return; };
            state.settings.hardware_monitor = oled_core::HardwareMonitorSettings::default();
            save_settings(state);
            restart = state.monitor_enabled;
        });
        fill(hwnd, Some("Hardware monitor defaults restored."));
    } else {
        let vals = UI.with(|u| {
            let ui = u.borrow();
            let f = &ui.form;
            let colors = [f.text_value(800), f.text_value(801), f.text_value(802), f.text_value(803)];
            let checks = [f.checked(810), f.checked(811), f.checked(812), f.checked(813), f.checked(814)];
            (colors, checks, f.text_value(815), f.checked(846))
        });
        APP.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let Some(state) = borrow.as_mut() else { return; };
            {
                let hw = &mut state.settings.hardware_monitor;
                hw.cpu_color = oled_core::normalize_color(&vals.0[0], oled_core::DEFAULT_CPU_COLOR);
                hw.gpu_color = oled_core::normalize_color(&vals.0[1], oled_core::DEFAULT_GPU_COLOR);
                hw.memory_color = oled_core::normalize_color(&vals.0[2], oled_core::DEFAULT_MEMORY_COLOR);
                hw.gpu_memory_color = oled_core::normalize_color(&vals.0[3], oled_core::DEFAULT_GPU_MEMORY_COLOR);
                hw.show_background_grid = vals.1[0];
                hw.show_particles = vals.1[1];
                hw.show_stars = vals.1[2];
                hw.motion_enabled = vals.1[3];
                hw.skin = if vals.1[4] { "bauhaus".into() } else { "neon".into() };
                hw.max_floating_objects = vals.2.trim().parse::<u32>().unwrap_or(12).min(32);
            }
            state.settings.auto_update_check = vals.3;
            save_settings(state);
            restart = state.monitor_enabled;
        });
        fill(hwnd, Some("Settings applied."));
    }
    if restart {
        restart_hw_if_active();
    }
    super::maybe_auto_update_check();
}

unsafe fn assign_icon(row: usize) {
    let key = UI.with(|u| {
        let f = &u.borrow().form;
        let query = f.text_value(822);
        filtered_catalog(&query).get(row).copied().unwrap_or("")
    });
    if key.is_empty() {
        return;
    }
    let section = UI.with(|u| u.borrow().form.sel(820));
    let mut restart = false;
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        {
            let hw = &mut state.settings.hardware_monitor;
            match section {
                1 => hw.gpu_icon = key.into(),
                2 => hw.memory_icon = key.into(),
                3 => hw.gpu_memory_icon = key.into(),
                _ => hw.cpu_icon = key.into(),
            }
        }
        save_settings(state);
        restart = state.monitor_enabled;
    });
    let hwnd = APP.with(|c| c.borrow().as_ref().map(|s| s.settings_hwnd).unwrap_or(0));
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.form.set_sel(824, row);
        ui.form.set_text(830, &format!("Assigned {key}"));
    });
    if hwnd != 0 {
        form::redraw(hwnd);
    }
    if restart {
        restart_hw_if_active();
    }
}

unsafe fn run_search(hwnd: Hwnd) {
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        let q = ui.form.text_value(822);
        let items = list_items(&q);
        let n = items.len();
        ui.form.set_list(824, items, usize::MAX);
        if n == 0 {
            ui.form.set_text(830, "NO ICONS MATCH THAT SEARCH.");
        } else {
            ui.form.set_text(830, &format!("{n} ICONS FOUND. CLICK AN ICON TO ASSIGN IT."));
        }
    });
    form::redraw(hwnd);
}

unsafe fn handle_event(hwnd: Hwnd, ev: Event) {
    match ev {
        Event::Click(ID_MIN) => {
            let _ = ShowWindow(hwnd, 6); // SW_MINIMIZE
        }
        Event::Click(ID_CLOSE) | Event::Click(842) => {
            DestroyWindow(hwnd);
        }
        Event::Click(823) => run_search(hwnd),
        Event::Click(840) => apply_settings(hwnd, false),
        Event::Click(841) => apply_settings(hwnd, true),
        Event::Click(843) => {
            automation_ui::open();
        }
        Event::Click(844) => {
            toggle_theme();
        }
        Event::Click(845) => {
            // "CHECK FOR UPDATES" (or "GET UPDATE vX.Y.Z" when one is known).
            let available = APP.with(|c| c.borrow().as_ref().and_then(|s| s.update_available.clone()));
            if let Some(info) = available {
                super::open_url(&info.url);
            } else if begin_update_check() {
                refresh_update_ui();
            }
        }
        Event::List(824, row) => assign_icon(row),
        _ => {}
    }
}

pub unsafe fn open() {
    let existing = APP.with(|cell| cell.borrow().as_ref().map(|s| s.settings_hwnd).unwrap_or(0));
    if existing != 0 {
        ShowWindow(existing, 9);
        SetForegroundWindow(existing);
        fill(existing, None);
        return;
    }
    let sw = GetSystemMetrics(0);
    let sh = GetSystemMetrics(1);
    let x = ((sw - W as i32) / 2).max(8);
    let y = ((sh - H as i32) / 2).max(8);
    let class = wide("OledSaverRustSettings");
    let title = wide("OLED Saver Settings");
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
            state.settings_hwnd = hwnd;
        }
    });
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.tracking = false;
        ui.form.clear();
    });
    let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
    form::apply_titlebar(hwnd, dark);
    fill(hwnd, None);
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
                    if state.settings_hwnd == hwnd {
                        state.settings_hwnd = 0;
                    }
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
