//! Custom-drawn Bauhaus tray menu (GDI+), replacing the native popup menu with
//! the same rounded cards, palette, typography and controls as the Quick Panel
//! and Settings/Automation dialogs. Selecting a row posts the matching
//! WM_COMMAND id to the tray window, which owns all behaviour.

use super::form::{
    self, Event, Form, C_BLUE, C_INK, C_MUTED, C_RED, C_YELLOW, F_BOLD, F_DISPLAY, F_ROUND,
    WM_CHAR_MSG, WM_KILLFOCUS_MSG, WM_LBUTTONDOWN_MSG, WM_MOUSEMOVE_MSG, WM_MOUSELEAVE_MSG,
};
use super::*;
use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};

const W: f32 = 332.0;
const H: f32 = 588.0;
const TIMER_ANIM: usize = 1;
const WM_ACTIVATE_MSG: u32 = 0x0006;
const WM_CAPTURECHANGED_MSG: u32 = 0x0215;

static MENU_HWND: AtomicIsize = AtomicIsize::new(0);

struct Ui {
    form: Form,
    tracking: bool,
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui { form: Form::new(), tracking: false });
}

unsafe fn fill(form: &mut Form, dark: bool) {
    let (enabled, paused, blackout, autostart, scr) = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| (s.monitor_enabled, s.paused, s.secondary_blackout, s.settings.start_with_windows, screensaver::is_active()))
            .unwrap_or((false, false, false, false, false))
    });
    form.clear();
    form.set_size(W, H);

    // Header.
    form.label(0, 22.0, 18.0, 240.0, 30.0, "OLED SAVER", F_DISPLAY, 23.0, C_INK, 0);
    form.label(0, 22.0, 44.0, 240.0, 16.0, "TRAY MENU", F_ROUND, 8.8, C_MUTED, 0);
    form.logo(W - 58.0, 16.0, 32.0);

    // Card.
    form.card(14.0, 68.0, W - 28.0, 506.0, 0, "");

    // Toggles.
    form.check(MENU_TOGGLE_MONITOR as i32, 26.0, 80.0, 276.0, 30.0, "HARDWARE MONITOR", enabled);
    form.check(MENU_BLACKOUT as i32, 26.0, 116.0, 276.0, 30.0, "SECONDARY BLACKOUT", blackout);
    form.check(MENU_SCREENSAVER as i32, 26.0, 152.0, 276.0, 30.0, "SCREENSAVER", scr);
    form.rule(26.0, 194.0, W - 26.0, 194.0);
    form.label(0, 26.0, 198.0, 220.0, 18.0, "DIMMING", F_ROUND, 9.2, C_MUTED, 0);

    // Presets row.
    let pw = 62.0;
    for (i, label) in ["0%", "25%", "50%", "75%"].iter().enumerate() {
        let id = (MENU_PRESET_BASE + i) as i32;
        let x = 26.0 + i as f32 * (pw + 6.0);
        form.button(id, x, 220.0, pw, 30.0, label, false, 0);
        form.set_font(id, F_BOLD, 11.5);
    }
    form.button(MENU_PAUSE as i32, 26.0, 258.0, 276.0, 32.0, if paused { "RESUME DIMMING" } else { "PAUSE DIMMING" }, false, C_YELLOW);
    form.button(MENU_RESET as i32, 26.0, 296.0, 276.0, 32.0, "RESET ALL DIMMING", false, C_RED);
    form.check(MENU_AUTOSTART as i32, 26.0, 338.0, 276.0, 28.0, "START WITH WINDOWS", autostart);
    form.rule(26.0, 376.0, W - 26.0, 376.0);
    form.label(0, 26.0, 380.0, 240.0, 18.0, "PANELS & WINDOWS", F_ROUND, 9.2, C_MUTED, 0);
    form.button(MENU_OPEN_PANEL as i32, 26.0, 402.0, 276.0, 32.0, "OPEN QUICK PANEL", false, 0);
    form.button(MENU_OPEN_SETTINGS as i32, 26.0, 438.0, 276.0, 32.0, "SETTINGS", false, C_YELLOW);
    form.button(MENU_OPEN_AUTOMATION as i32, 26.0, 474.0, 276.0, 32.0, "AUTOMATION & PANEL CARE", false, C_BLUE);
    form.button(MENU_TOGGLE_THEME as i32, 26.0, 510.0, 276.0, 32.0, if dark { "THEME: DARK" } else { "THEME: LIGHT" }, false, 0);
    form.button(MENU_EXIT as i32, 26.0, 546.0, 276.0, 32.0, "EXIT", false, C_RED);

    // Left-aligned rows (presets keep centred labels).
    for id in [
        MENU_PAUSE, MENU_RESET, MENU_OPEN_PANEL, MENU_OPEN_SETTINGS, MENU_OPEN_AUTOMATION, MENU_TOGGLE_THEME, MENU_EXIT,
    ] {
        form.set_align(id as i32, 0);
    }
    for id in [
        MENU_PAUSE, MENU_RESET, MENU_OPEN_PANEL, MENU_OPEN_SETTINGS, MENU_OPEN_AUTOMATION, MENU_TOGGLE_THEME, MENU_EXIT,
    ] {
        form.set_font(id as i32, F_BOLD, 11.8);
    }
}

unsafe fn handle_event(hwnd: Hwnd, ev: Event) {
    if let Event::Click(id) = ev {
        let tray = APP.with(|c| c.borrow().as_ref().map(|s| s.tray_hwnd).unwrap_or(0));
        DestroyWindow(hwnd);
        if tray != 0 {
            PostMessageW(tray, WM_COMMAND_MSG, id as usize, 0);
        }
    }
}

pub unsafe fn show() {
    let old = MENU_HWND.swap(0, Ordering::Relaxed);
    if old != 0 {
        let _ = DestroyWindow(old);
    }
    let dark = APP.with(|c| c.borrow().as_ref().map(|s| s.settings.dark_mode).unwrap_or(true));
    let mut pt = Point { x: 0, y: 0 };
    let _ = GetCursorPos(&mut pt);
    let sw = GetSystemMetrics(0);
    let sh = GetSystemMetrics(1);
    let x = (pt.x - W as i32 + 12).clamp(8, (sw - W as i32 - 8).max(8));
    let y = (pt.y - H as i32 - 6).clamp(8, (sh - H as i32 - 8).max(8));
    let class = wide("OledSaverRustTrayMenu");
    let title = wide("OLED Saver");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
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
    MENU_HWND.store(hwnd, Ordering::Relaxed);
    UI.with(|u| {
        let mut ui = u.borrow_mut();
        ui.tracking = false;
        fill(&mut ui.form, dark);
    });
    form::apply_titlebar(hwnd, dark);
    let s = H as i32;
    form::clip_round_window(hwnd, W as i32, s, 16);
    let _ = ShowWindow(hwnd, 5);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetTimer(hwnd, TIMER_ANIM, 110, 0);
    form::redraw(hwnd);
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
            UI.with(|u| u.borrow_mut().form.on_capture_lost());
            0
        }
        WM_CHAR_MSG => 0,
        WM_KEYDOWN_MSG => {
            if wparam as u32 == 0x1B {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_KILLFOCUS_MSG => {
            DestroyWindow(hwnd);
            0
        }
        WM_ACTIVATE_MSG => {
            if (wparam & 0xffff) as u32 == 0 {
                DestroyWindow(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER_MSG if wparam == TIMER_ANIM => {
            form::redraw(hwnd);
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
            if MENU_HWND.load(Ordering::Relaxed) == hwnd {
                MENU_HWND.store(0, Ordering::Relaxed);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
