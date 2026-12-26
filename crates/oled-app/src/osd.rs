//! Themed, anti-aliased GDI+ OSD toast (bottom-centre of the primary display).
//! Matches the Bauhaus card language: rounded card, four-colour top strip,
//! Inter Bold text and a soft drop shadow-friendly dark/light palette.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use crate::form::{self, F_BOLD};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, KillTimer, RegisterClassExW,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, HWND_TOPMOST, LWA_ALPHA,
    SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
    WNDCLASSEXW, WM_PAINT, WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const OSD_CLASS: &str = "OledSaverRustOsd";
const OSD_TIMER: usize = 1;
const OSD_DURATION_MS: u32 = 1600;
const OSD_HEIGHT: i32 = 50;

static OSD_HWND: AtomicIsize = AtomicIsize::new(0);
static OSD_TEXT: Mutex<String> = Mutex::new(String::new());

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn theme_dark() -> bool {
    crate::APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| s.settings.dark_mode)
            .unwrap_or(true)
    })
}

unsafe fn create_osd_window() -> isize {
    let module = GetModuleHandleW(None).unwrap_or_default();
    let class_name = wide(OSD_CLASS);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(osd_wnd_proc),
        hInstance: module.into(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    let _ = RegisterClassExW(&wc);
    let title = wide("OLED Saver");
    let hwnd = match CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        PCWSTR(class_name.as_ptr()),
        PCWSTR(title.as_ptr()),
        WS_POPUP,
        0,
        0,
        260,
        OSD_HEIGHT,
        None,
        None,
        module,
        None,
    ) {
        Ok(h) => h,
        Err(_) => return 0,
    };
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 242, LWA_ALPHA);
    let raw = hwnd.0 as isize;
    OSD_HWND.store(raw, Ordering::Relaxed);
    raw
}

unsafe extern "system" fn osd_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let raw = hwnd.0 as isize;
            let dark = theme_dark();
            let text = OSD_TEXT.lock().map(|t| t.clone()).unwrap_or_default();
            form::paint_window(raw, |g, ctx, w, h| {
                let pal = form::palette(dark);
                form::gp_fill(g, 0.0, 0.0, w, h, pal.bg, 255);
                // Four-colour top strip (dark theme: last quarter merges with the card).
                let bars = [pal.red, pal.yellow, pal.blue, if dark { pal.card } else { pal.cream }];
                for (i, c) in bars.iter().enumerate() {
                    let x0 = w * i as f32 / 4.0;
                    let x1 = w * (i + 1) as f32 / 4.0;
                    form::gp_fill(g, x0, 0.0, x1 - x0 + 0.5, 6.0, *c, 255);
                }
                form::gp_fill_round(g, 0.0, 4.0, w, h - 4.0, 0.0, pal.card, 255);
                // Side accent marks: red bar at left, small yellow dot + blue rule at right.
                form::gp_fill_round(g, 14.0, 18.0, 4.0, h - 32.0, 2.0, pal.red, 255);
                form::gp_fill_round(g, w - 20.0, 18.0, 4.0, h - 32.0, 2.0, pal.blue, 255);
                form::gp_stroke_round(g, 0.5, 0.5, w - 1.0, h - 1.0, 0.0, pal.border, 1.0, 255);
                form::gp_text(g, ctx, F_BOLD, 15.0, pal.ink, 255, &text, 28.0, 8.0, w - 56.0, h - 8.0, 1, true);
            });
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == OSD_TIMER => {
            let _ = KillTimer(hwnd, OSD_TIMER);
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Shows a brief, click-through, non-activating text overlay near the bottom of
/// the primary display. Runs on the UI thread and reuses one hidden window.
pub unsafe fn show(text: &str) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let mut hwnd_raw = OSD_HWND.load(Ordering::Relaxed);
    if hwnd_raw == 0 {
        hwnd_raw = create_osd_window();
        if hwnd_raw == 0 {
            return;
        }
    }
    if let Ok(mut guard) = OSD_TEXT.lock() {
        *guard = trimmed.to_string();
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let text_w = form::measure_text(F_BOLD, 15.0, trimmed);
    let width = (text_w + 84.0).ceil().clamp(230.0, 940.0) as i32;
    let screen_w = GetSystemMetrics(SM_CXSCREEN);
    let screen_h = GetSystemMetrics(SM_CYSCREEN);
    let x = (screen_w - width) / 2;
    let y = screen_h - 142;
    let _ = KillTimer(hwnd, OSD_TIMER);
    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, OSD_HEIGHT, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    form::clip_round_window(hwnd_raw, width, OSD_HEIGHT, 16);
    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
    let _ = SetTimer(hwnd, OSD_TIMER, OSD_DURATION_MS, None);
}

/// Destroys the overlay window (used on shutdown).
pub unsafe fn hide() {
    let raw = OSD_HWND.swap(0, Ordering::Relaxed);
    if raw != 0 {
        let hwnd = HWND(raw as *mut c_void);
        let _ = KillTimer(hwnd, OSD_TIMER);
        let _ = DestroyWindow(hwnd);
    }
}
