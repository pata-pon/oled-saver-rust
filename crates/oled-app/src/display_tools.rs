//! Display tools: the Bauhaus-styled Identify card and the fullscreen panel
//! inspection cycle. Both are custom-drawn on the shared GDI+ canvas so their
//! typography (Fredoka / Inter / Comfortaa) and palette match the settings
//! and Quick Panel surfaces.

use crate::form::{self, F_BOLD, F_DISPLAY, F_ROUND};
use oled_platform::display::DisplayInfo;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, KillTimer, RegisterClassExW,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, HWND_TOPMOST, LWA_ALPHA,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WM_LBUTTONDOWN, WM_PAINT, WM_TIMER,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const IDENTIFY_CLASS: &str = "OledSaverRustIdentify";
const INSPECTOR_CLASS: &str = "OledSaverRustInspector";
const IDENTIFY_TIMER: usize = 1;
const INSPECT_TIMER: usize = 1;
const IDENTIFY_W: i32 = 392;
const IDENTIFY_H: i32 = 106;
const INSPECT_COLORS: [u32; 4] = [0x1A1D22, 0xF2EFE6, 0xC74A3E, 0x3B6F8F];

static IDENTIFY_REGISTERED: AtomicBool = AtomicBool::new(false);
static INSPECTOR_REGISTERED: AtomicBool = AtomicBool::new(false);
static INSPECT_HWND: AtomicIsize = AtomicIsize::new(0);
static INSPECT_INDEX: AtomicIsize = AtomicIsize::new(0);
static IDENTIFY_NAME: Mutex<String> = Mutex::new(String::new());

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn inspecting() -> bool {
    INSPECT_HWND.load(Ordering::Relaxed) != 0
}

pub unsafe fn close_inspection() {
    let raw = INSPECT_HWND.swap(0, Ordering::Relaxed);
    if raw != 0 {
        let _ = DestroyWindow(HWND(raw as *mut c_void));
    }
}

unsafe fn ensure_identify_class() -> bool {
    if IDENTIFY_REGISTERED.load(Ordering::Relaxed) {
        return true;
    }
    let class = wide(IDENTIFY_CLASS);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(identify_proc),
        hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    };
    if RegisterClassExW(&wc) == 0 {
        return false;
    }
    IDENTIFY_REGISTERED.store(true, Ordering::Relaxed);
    true
}

unsafe fn ensure_inspector_class() -> bool {
    if INSPECTOR_REGISTERED.load(Ordering::Relaxed) {
        return true;
    }
    let class = wide(INSPECTOR_CLASS);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(inspector_proc),
        hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    };
    if RegisterClassExW(&wc) == 0 {
        return false;
    }
    INSPECTOR_REGISTERED.store(true, Ordering::Relaxed);
    true
}

/// Shows a brief Bauhaus-style identification card on the display.
pub unsafe fn identify(display: &DisplayInfo) {
    if display.width < 120 || display.height < 80 || !ensure_identify_class() {
        return;
    }
    let class = wide(IDENTIFY_CLASS);
    let text = wide(display.display_name());
    let x = display.left + (display.width - IDENTIFY_W) / 2;
    let y = display.top + 48;
    let hwnd = match CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE,
        PCWSTR(class.as_ptr()),
        PCWSTR(text.as_ptr()),
        WS_POPUP,
        x,
        y,
        IDENTIFY_W,
        IDENTIFY_H,
        None,
        None,
        GetModuleHandleW(None).unwrap_or_default(),
        None,
    ) {
        Ok(h) => h,
        Err(_) => return,
    };
    if let Ok(mut guard) = IDENTIFY_NAME.lock() {
        *guard = display.display_name().to_string();
    }
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 244, LWA_ALPHA);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, IDENTIFY_W, IDENTIFY_H, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    form::clip_round_window(hwnd.0 as isize, IDENTIFY_W, IDENTIFY_H, 22);
    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
    let _ = SetTimer(hwnd, IDENTIFY_TIMER, 1400, None);
}

unsafe fn paint_identify(raw: isize) {
    let pal = form::palette(true);
    let name = IDENTIFY_NAME.lock().map(|n| n.clone()).unwrap_or_default();
    let name = name.to_uppercase();
    form::paint_window(raw, |g, ctx, w, h| {
        // Bauhaus blue card with the shared four-colour top strip.
        form::gp_fill(g, 0.0, 0.0, w, h, pal.bg, 255);
        form::gp_fill(g, 0.0, 6.0, w, h - 6.0, pal.blue, 255);
        let bars = [pal.red, pal.yellow, pal.cream, pal.blue];
        for (i, c) in bars.iter().enumerate() {
            let x0 = w * i as f32 / 4.0;
            let x1 = w * (i + 1) as f32 / 4.0;
            form::gp_fill(g, x0, 0.0, x1 - x0 + 0.5, 6.0, *c, 255);
        }
        // Geometric logo cluster on the right.
        let bx = w - 82.0;
        form::gp_fill_round(g, bx, 28.0, 26.0, 26.0, 2.0, pal.red, 255);
        form::gp_circle(g, bx + 10.0, 70.0, 10.0, pal.yellow, 255);
        form::gp_pie(g, bx + 40.0, 70.0, 15.0, 270.0, 90.0, pal.cream, 235);
        form::gp_fill_round(g, bx + 26.0, 26.0, 24.0, 24.0, 12.0, pal.cream, 235);
        // Copy: Comfortaa eyebrow + Fredoka monitor model.
        form::gp_text(g, ctx, F_ROUND, 10.5, pal.cream, 235, "IDENTIFY DISPLAY", 24.0, 18.0, 260.0, 18.0, 0, false);
        form::gp_text(g, ctx, F_BOLD, 11.0, pal.cream, 215, "WHAT YOU SEE IS THIS SCREEN", 24.0, 38.0, 290.0, 18.0, 0, false);
        form::gp_text(g, ctx, F_DISPLAY, 25.0, pal.cream, 255, &name, 24.0, 56.0, w - 120.0, 42.0, 0, true);
        form::gp_stroke_round(g, 0.5, 0.5, w - 1.0, h - 1.0, 0.0, pal.border, 1.0, 160);
    });
}

unsafe extern "system" fn identify_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_identify(hwnd.0 as isize);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == IDENTIFY_TIMER => {
            let _ = KillTimer(hwnd, IDENTIFY_TIMER);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Shows a fullscreen 4-colour panel inspection window on the chosen display.
pub unsafe fn inspect(display: &DisplayInfo) {
    close_inspection();
    if display.width < 100 || display.height < 100 || !ensure_inspector_class() {
        return;
    }
    INSPECT_INDEX.store(0, Ordering::Relaxed);
    let class = wide(INSPECTOR_CLASS);
    let title = wide("OLED Saver Panel Inspection");
    let hwnd = match CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        PCWSTR(class.as_ptr()),
        PCWSTR(title.as_ptr()),
        WS_POPUP,
        display.left,
        display.top,
        display.width,
        display.height,
        None,
        None,
        GetModuleHandleW(None).unwrap_or_default(),
        None,
    ) {
        Ok(h) => h,
        Err(_) => return,
    };
    INSPECT_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = SetWindowPos(hwnd, HWND_TOPMOST, display.left, display.top, display.width, display.height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
    let _ = SetTimer(hwnd, INSPECT_TIMER, 3000, None);
}

unsafe fn paint_inspector(raw: isize) {
    let pal = form::palette(true);
    let idx = INSPECT_INDEX.load(Ordering::Relaxed).rem_euclid(INSPECT_COLORS.len() as isize) as usize;
    let bg = INSPECT_COLORS[idx];
    form::paint_window(raw, |g, ctx, w, h| {
        form::gp_fill(g, 0.0, 0.0, w, h, bg, 255);
        // Bottom information pill: step dots + Inter guidance text.
        let pill_w = 540.0f32.min(w - 40.0).max(280.0);
        let pill_h = 76.0f32;
        let px = (w - pill_w) * 0.5;
        let py = h - pill_h - 42.0;
        form::gp_fill_round(g, px + 1.0, py + 4.0, pill_w, pill_h, 16.0, 0x000000, 70);
        form::gp_fill_round(g, px, py, pill_w, pill_h, 16.0, pal.bg, 242);
        form::gp_stroke_round(g, px + 0.5, py + 0.5, pill_w - 1.0, pill_h - 1.0, 16.0, pal.border, 1.0, 255);
        // Four-colour micro strip at the top edge of the pill.
        let bars = [pal.red, pal.yellow, pal.blue, pal.cream];
        for (i, c) in bars.iter().enumerate() {
            let x0 = px + pill_w * i as f32 / 4.0;
            let x1 = px + pill_w * (i + 1) as f32 / 4.0;
            form::gp_fill(g, x0 + if i == 0 { 14.0 } else { 0.0 }, py, (x1 - x0) - if i == 0 { 14.0 } else { 0.0 }, 5.0, *c, 255);
        }
        // Step dots.
        let dots_w = 3.0 * 18.0 + 8.0;
        let dx_start = (w - dots_w) * 0.5;
        for k in 0..4 {
            let cx = dx_start + k as f32 * 18.0;
            let cy = py + 24.0;
            if k == idx {
                form::gp_circle(g, cx, cy, 4.5, pal.red, 255);
                form::gp_circle(g, cx, cy, 7.5, pal.red, 60);
            } else {
                form::gp_circle(g, cx, cy, 3.0, pal.muted, 200);
            }
        }
        let label = format!("PANEL INSPECTION  {} / {}   —   ESC OR CLICK TO CLOSE", idx + 1, INSPECT_COLORS.len());
        form::gp_text(g, ctx, F_BOLD, 13.0, pal.ink, 255, &label, px + 18.0, py + 34.0, pill_w - 36.0, 30.0, 1, true);
        // Brand eyebrow at the corner of the screen.
        let text_col = if idx == 0 || idx == 3 { pal.cream } else { pal.ink };
        form::gp_text(g, ctx, F_ROUND, 12.0, text_col, 210, "OLED SAVER  /  DISPLAY INSPECTION", 34.0, 26.0, 420.0, 24.0, 0, false);
        form::gp_text(g, ctx, F_BOLD, 12.0, text_col, 200, "CYCLE: INK  ·  CREAM  ·  RED  ·  BLUE", 34.0, 50.0, 420.0, 20.0, 0, false);
    });
}

unsafe extern "system" fn inspector_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_inspector(hwnd.0 as isize);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == INSPECT_TIMER => {
            let idx = (INSPECT_INDEX.load(Ordering::Relaxed) + 1) % INSPECT_COLORS.len() as isize;
            INSPECT_INDEX.store(idx, Ordering::Relaxed);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_DESTROY => {
            let _ = KillTimer(hwnd, INSPECT_TIMER);
            let raw = hwnd.0 as isize;
            if INSPECT_HWND.load(Ordering::Relaxed) == raw {
                INSPECT_HWND.store(0, Ordering::Relaxed);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
