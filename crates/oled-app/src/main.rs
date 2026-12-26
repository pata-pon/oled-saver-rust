#![windows_subsystem = "windows"]

mod automation_ui;
mod care;
mod display_tools;
mod form;
mod icon_masks;
mod osd;
mod quick_panel;
mod render;
mod screensaver;
mod settings_ui;
mod tray_menu;

use oled_core::{AppSettings, DisplaySettings, FpsSnapshot, HardwareMetrics, HardwareMonitorHistory, SettingsStore};
use oled_platform::dimming::{DimModifiers, DisplayManager};
use oled_platform::display::{secondary_displays, DisplayInfo};
use oled_platform::startup;
use oled_platform::fps::FpsService;
use oled_platform::game::GameDetector;
use oled_platform::hardware::HardwareMonitorService;
use oled_platform::LiveSnapshot;
use render::OverlayRenderer;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};

type Hwnd = isize;
type Hmenu = isize;
type Hinstance = isize;
type Hicon = isize;

const WM_APP: u32 = 0x8000;
const WM_TRAY: u32 = WM_APP + 1;
const WM_ESCAPE_EXIT: u32 = WM_APP + 2;
const WM_KEYDOWN_MSG: u32 = 0x0100;
const WH_KEYBOARD_LL: i32 = 13;
const VK_ESCAPE: u32 = 0x1B;
const WM_TIMER_MSG: u32 = 0x0113;
const WM_COMMAND_MSG: u32 = 0x0111;
const WM_DESTROY_MSG: u32 = 0x0002;
const WM_CLOSE_MSG: u32 = 0x0010;
const WM_PAINT_MSG: u32 = 0x000F;
const WM_ERASEBKGND_MSG: u32 = 0x0014;
const WM_LBUTTONUP_MSG: u32 = 0x0202;
const WM_RBUTTONUP_MSG: u32 = 0x0205;
const WM_CONTEXTMENU_MSG: u32 = 0x007B;
const WM_HOTKEY_MSG: u32 = 0x0312;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const SW_SHOWNOACTIVATE: i32 = 4;
const HWND_TOPMOST: isize = -1;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;

const TIMER_RENDER: usize = 1;
const TIMER_MONITOR: usize = 2;
const MENU_TOGGLE_MONITOR: usize = 1001;
const MENU_EXIT: usize = 1002;
const MENU_PAUSE: usize = 1003;
const MENU_BLACKOUT: usize = 1004;
const MENU_RESET: usize = 1005;
const MENU_AUTOSTART: usize = 1006;
const MENU_OPEN_PANEL: usize = 1007;
const MENU_OPEN_SETTINGS: usize = 1008;
const MENU_SCREENSAVER: usize = 1009;
const MENU_OPEN_AUTOMATION: usize = 1010;
const MENU_TOGGLE_THEME: usize = 1011;

const MENU_PRESET_BASE: usize = 2000;

const ERROR_ALREADY_EXISTS: u32 = 183;
const IDC_ARROW: usize = 32512;
const IDI_APPLICATION: usize = 32512;

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: usize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: Hinstance,
    h_icon: Hicon,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: Hicon,
}

#[repr(C)]
struct LastInputInfo { cb_size: u32, dw_time: u32 }

#[repr(C)]
struct SystemTimeRaw { year: u16, month: u16, dow: u16, day: u16, hour: u16, minute: u16, second: u16, ms: u16 }

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
    l_private: u32,
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: Hwnd,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        directory: *const u16,
        show_cmd: i32,
    ) -> isize;
}

unsafe fn open_url(url: &str) {
    if url.trim().is_empty() {
        return;
    }
    let op = wide("open");
    let file = wide(url);
    let _ = ShellExecuteW(0, op.as_ptr(), file.as_ptr(), ptr::null(), ptr::null(), 1);
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(class: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Hmenu,
        instance: Hinstance,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn PostMessageW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn SetWindowPos(
        hwnd: Hwnd,
        insert_after: isize,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn SetTimer(hwnd: Hwnd, id: usize, elapse: u32, func: usize) -> usize;
    fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
    fn LoadCursorW(instance: Hinstance, name: *const u16) -> isize;
    fn LoadIconW(instance: Hinstance, name: *const u16) -> Hicon;
    fn CreateIconFromResourceEx(
        res_bits: *const u8,
        res_size: u32,
        icon: i32,
        ver: u32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> Hicon;
    fn DestroyIcon(icon: Hicon) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn ValidateRect(hwnd: Hwnd, rect: *const c_void) -> i32;
    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn SystemParametersInfoW(action: u32, param: u32, pv: *mut c_void, win_ini: u32) -> i32;
    fn RegisterHotKey(hwnd: Hwnd, id: i32, modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: Hwnd, id: i32) -> i32;
    fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    fn SetWindowsHookExW(idhook: i32, lpfn: usize, hmod: isize, thread_id: u32) -> isize;
    fn UnhookWindowsHookEx(hook: isize) -> i32;
    fn CallNextHookEx(hook: isize, ncode: i32, wparam: usize, lparam: isize) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn CreateMutexW(attrs: *const c_void, initial_owner: i32, name: *const u16) -> isize;
    fn CloseHandle(handle: isize) -> i32;
    fn GetLastError() -> u32;
    fn GetStockObject(index: i32) -> isize;
    fn GetLocalTime(st: *mut SystemTimeRaw);
    fn GetTickCount64() -> u64;
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *const c_void, coinit: u32) -> i32;
    fn CoUninitialize();
}

fn log_line(message: &str) {
    use std::io::Write;
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let dir = base.join("OledSaver").join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("rust-app.log"))
    {
        let _ = writeln!(file, "{message}");
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn icon_from_ico(size: u32) -> Option<Hicon> {
    const ICO: &[u8] = include_bytes!("../../../assets/OledSaverPixIcon.ico");
    if ICO.len() >= 6 {
        let count = u16::from_le_bytes([ICO[4], ICO[5]]) as usize;
        let mut best: Option<(u32, usize, usize)> = None;
        for i in 0..count {
            let off = 6 + i * 16;
            if off + 16 > ICO.len() {
                break;
            }
            let w = ICO[off] as u32;
            let h = ICO[off + 1] as u32;
            let bytes = u32::from_le_bytes([ICO[off + 8], ICO[off + 9], ICO[off + 10], ICO[off + 11]]) as usize;
            let data_off = u32::from_le_bytes([ICO[off + 12], ICO[off + 13], ICO[off + 14], ICO[off + 15]]) as usize;
            if data_off + bytes <= ICO.len() && (w == size || w == 0) && (h == size || h == 0) {
                best = Some((w, data_off, bytes));
                if w == size {
                    break;
                }
            }
        }
        if let Some((_, off, bytes)) = best {
            let icon = CreateIconFromResourceEx(
                ICO[off..].as_ptr(),
                bytes as u32,
                1,
                0x0003_0000,
                size as i32,
                size as i32,
                0,
            );
            if icon != 0 {
                return Some(icon);
            }
        }
    }
    None
}

fn load_app_icon() -> Hicon {
    unsafe {
        icon_from_ico(32).unwrap_or_else(|| {
            let fallback = LoadIconW(0, IDI_APPLICATION as *const u16);
            if fallback != 0 {
                fallback
            } else {
                0
            }
        })
    }
}

#[repr(C)]
struct KeyboardHookData {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}

static TRAY_HWND_GLOBAL: AtomicIsize = AtomicIsize::new(0);
static MONITOR_ACTIVE: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn keyboard_hook_proc(ncode: i32, wparam: usize, lparam: isize) -> isize {
    if ncode >= 0 && wparam as u32 == WM_KEYDOWN_MSG {
        let data = &*(lparam as *const KeyboardHookData);
        if data.vk_code == VK_ESCAPE
            && (MONITOR_ACTIVE.load(Ordering::Relaxed) || screensaver::is_active() || display_tools::inspecting())
        {
            let hwnd = TRAY_HWND_GLOBAL.load(Ordering::Relaxed);
            if hwnd != 0 {
                PostMessageW(hwnd, WM_ESCAPE_EXIT, 0, 0);
            }
            // Consume Esc while the monitor or screensaver is visible so the game does not open a menu.
            return 1;
        }
    }
    CallNextHookEx(0, ncode, wparam, lparam)
}
struct OverlayWin {
    hwnd: Hwnd,
    renderer: OverlayRenderer,
    display: DisplayInfo,
}

struct AppState {
    tray_hwnd: Hwnd,
    tray_icon: Hicon,
    tray_custom_icon: bool,
    icon_small: Hicon,
    icon_small_custom: bool,
    keyboard_hook: isize,
    overlays: Vec<OverlayWin>,
    monitor_enabled: bool,
    settings: AppSettings,
    shared: Arc<Mutex<Arc<LiveSnapshot>>>,
    stop: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    store: SettingsStore,
    dim_manager: DisplayManager,
    paused: bool,
    secondary_blackout: bool,
    blackout_hwnds: Vec<(Hwnd, DisplayInfo)>,
    toggle_memory: HashMap<String, u8>,
    panel_hwnd: Hwnd,
    settings_hwnd: Hwnd,
    automation_hwnd: Hwnd,
    screensaver_idle_armed: bool,
    screensaver_idle_started: bool,
    care: care::CareManager,
    panel_care: oled_core::PanelCareTracker,
    last_care_tick: Instant,
    static_care_next_allowed: Option<Instant>,
    region_states: HashMap<String, RegionState>,
    break_elapsed_secs: u64,
    ambient: oled_platform::ambient::AmbientLightService,
    ambient_lux: Option<f32>,
    ambient_extra_dim: u8,
    ambient_last_poll: Option<Instant>,
    static_session_elapsed_secs: u64,
    static_session_key: String,
    care_save_ticks: u32,
    update_check_rx: Option<std::sync::mpsc::Receiver<Result<Option<oled_platform::update::UpdateInfo>, String>>>,
    update_checking: bool,
    update_available: Option<oled_platform::update::UpdateInfo>,
    update_status: String,
    update_retry_at: Option<Instant>,
}

struct RegionState {
    process: String,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    stable_since: Instant,
    last_care: Option<Instant>,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

unsafe fn create_overlay_window(display: &DisplayInfo, hw_settings: &oled_core::HardwareMonitorSettings, dark: bool) -> Option<OverlayWin> {
    let class = wide("OledSaverRustOverlay");
    let title = wide("OLED Saver Rust HW Monitor");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP,
        display.left,
        display.top,
        display.width,
        display.height,
        0,
        0,
        GetModuleHandleW(ptr::null()),
        ptr::null_mut(),
    );
    if hwnd == 0 {
        return None;
    }
    log_line(&format!("overlay window created hwnd={hwnd} size={}x{}", display.width, display.height));
    let renderer = match OverlayRenderer::new(
        HWND(hwnd as *mut c_void),
        display.width.max(1) as u32,
        display.height.max(1) as u32,
        hw_settings,
        dark,
    ) {
        Ok(r) => r,
        Err(err) => {
            log_line(&format!("OverlayRenderer::new failed: {err:?}"));
            DestroyWindow(hwnd);
            return None;
        }
    };
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        display.left,
        display.top,
        display.width,
        display.height,
        SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    Some(OverlayWin { hwnd, renderer, display: display.clone() })
}

/// Keeps the hardware-monitor overlay windows in sync with the current
/// secondary displays so a monitor powered on / plugged in while the overlay
/// is active gets its overlay (and removed or resized monitors are updated).
unsafe fn sync_overlays(state: &mut AppState) {
    if !state.monitor_enabled {
        return;
    }
    let current = secondary_displays();
    let mut i = 0;
    while i < state.overlays.len() {
        let ov = &state.overlays[i];
        let keep = current.iter().any(|d| {
            d.device_name.eq_ignore_ascii_case(&ov.display.device_name)
                && d.left == ov.display.left
                && d.top == ov.display.top
                && d.width == ov.display.width
                && d.height == ov.display.height
        });
        if keep {
            i += 1;
        } else {
            let ov = state.overlays.remove(i);
            DestroyWindow(ov.hwnd);
        }
    }
    let mut added = false;
    for display in current {
        if !state
            .overlays
            .iter()
            .any(|o| o.display.device_name.eq_ignore_ascii_case(&display.device_name))
        {
            if let Some(overlay) =
                create_overlay_window(&display, &state.settings.hardware_monitor, state.settings.dark_mode)
            {
                state.overlays.push(overlay);
                added = true;
            }
        }
    }
    if added {
        SetTimer(state.tray_hwnd, TIMER_RENDER, 62, 0);
    }
    if state.overlays.is_empty() {
        KillTimer(state.tray_hwnd, TIMER_RENDER);
    }
}

unsafe fn set_monitor_enabled(enable: bool) {
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        if state.monitor_enabled == enable {
            return;
        }
        state.monitor_enabled = enable;
        state.active.store(enable, Ordering::Relaxed);
        MONITOR_ACTIVE.store(enable, Ordering::Relaxed);
        if enable {
            screensaver::stop();
            let displays = secondary_displays();
            let hw_settings = state.settings.hardware_monitor.clone();
            let dark = state.settings.dark_mode;
            log_line(&format!("secondary displays: {}", displays.len()));
            for display in displays {
                if let Some(overlay) = create_overlay_window(&display, &hw_settings, dark) {
                    state.overlays.push(overlay);
                }
            }
            log_line(&format!("overlays created: {}", state.overlays.len()));
            if !state.overlays.is_empty() {
                SetTimer(state.tray_hwnd, TIMER_RENDER, 62, 0);
            }
        } else {
            KillTimer(state.tray_hwnd, TIMER_RENDER);
            for overlay in state.overlays.drain(..) {
                DestroyWindow(overlay.hwnd);
            }
        }
        update_blackout_windows(state);
    });
}

unsafe fn set_screensaver_enabled(enable: bool) {
    if enable {
        if screensaver::is_active() {
            return;
        }
        if secondary_displays().is_empty() {
            log_line("screensaver not started: no secondary display");
            APP.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    state.screensaver_idle_armed = false;
                    state.screensaver_idle_started = false;
                }
            });
            return;
        }
        let monitor_on = APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|s| s.monitor_enabled)
                .unwrap_or(false)
        });
        if monitor_on {
            set_monitor_enabled(false);
        }
        let screensaver_settings = APP.with(|cell| {
            cell.borrow().as_ref().map(|s| s.settings.screensaver.clone()).unwrap_or_default()
        });
        let started = screensaver::start_with(&screensaver_settings);
        APP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.screensaver_idle_armed = false;
                state.screensaver_idle_started = false;
            }
        });
        log_line(if started {
            "screensaver started"
        } else {
            "screensaver start failed"
        });
    } else {
        screensaver::stop();
        APP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.screensaver_idle_armed = false;
                state.screensaver_idle_started = false;
            }
        });
    }
}

unsafe fn check_screensaver_idle() {
    let threshold = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| s.settings.screensaver.idle_minutes.max(1) as u64 * 60)
            .unwrap_or(600)
    });
    let mut li = LastInputInfo {
        cb_size: std::mem::size_of::<LastInputInfo>() as u32,
        dw_time: 0,
    };
    let idle_secs = if GetLastInputInfo(&mut li) != 0 {
        (GetTickCount64() as u32).wrapping_sub(li.dw_time) as u64 / 1000
    } else {
        0
    };
    if screensaver::is_active() {
        let idle_started = APP.with(|cell| {
            cell.borrow()
                .as_ref()
                .map(|s| s.screensaver_idle_started)
                .unwrap_or(false)
        });
        if idle_started && idle_secs < threshold {
            set_screensaver_enabled(false);
        }
        return;
    }
    let should_start = APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return false;
        };
        if idle_secs < threshold {
            state.screensaver_idle_armed = true;
            return false;
        }
        state.settings.screensaver.enabled && state.screensaver_idle_armed
    });
    if should_start {
        set_screensaver_enabled(true);
        APP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                if screensaver::is_active() {
                    state.screensaver_idle_started = true;
                }
            }
        });
    }
}

fn filtered_catalog(query: &str) -> Vec<&'static str> {
    let q = query.trim().to_ascii_lowercase();
    crate::icon_masks::CATALOG
        .iter()
        .map(|(k, _)| *k)
        .filter(|k| q.is_empty() || k.to_ascii_lowercase().contains(&q))
        .collect()
}

unsafe fn restart_hw_if_active() {
    let active = APP.with(|cell| cell.borrow().as_ref().map(|s| s.monitor_enabled).unwrap_or(false));
    if active {
        set_monitor_enabled(false);
        set_monitor_enabled(true);
    }
}


unsafe fn show_tray_menu(_hwnd: Hwnd) {
    tray_menu::show();
}
unsafe fn tray_add(state: &mut AppState) {
    let mut nid = NOTIFYICONDATAW::default();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = HWND(state.tray_hwnd as *mut c_void);
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = HICON(state.tray_icon as *mut c_void);
    let tip: Vec<u16> = "OLED Saver Rust".encode_utf16().take(127).collect();
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn tray_remove(state: &AppState) {
    let mut nid = NOTIFYICONDATAW::default();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = HWND(state.tray_hwnd as *mut c_void);
    nid.uID = 1;
    let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn reapply_hotkeys() -> Result<(), String> {
    let (tray_hwnd, hk) = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| (s.tray_hwnd, s.settings.hotkeys.clone()))
            .unwrap_or((0, oled_core::HotkeySettings::default()))
    });
    if tray_hwnd == 0 {
        return Ok(());
    }
    for id in 1..=4 {
        UnregisterHotKey(tray_hwnd, id);
    }
    if !hk.enabled {
        return Ok(());
    }
    let mut errors = Vec::new();
    let entries = [
        (1, "Dim down", hk.dim_down.as_str()),
        (2, "Dim up", hk.dim_up.as_str()),
        (3, "Toggle dimming", hk.toggle.as_str()),
        (4, "Reset dimming", hk.reset.as_str()),
    ];
    for (id, label, text) in entries {
        match oled_core::parse_hotkey(text) {
            Some((mods, vk)) => {
                if RegisterHotKey(tray_hwnd, id, mods | 0x4000, vk) == 0 {
                    errors.push(format!("{label} ({text}) unavailable"));
                }
            }
            None => errors.push(format!("{label} ({text}) invalid")),
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
unsafe fn snapshot_clone() -> Arc<LiveSnapshot> {
    APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|s| s.shared.lock().ok().map(|g| Arc::clone(&g)))
            .unwrap_or_else(|| Arc::new(LiveSnapshot::default()))
    })
}

unsafe extern "system" fn tray_wnd_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_TIMER_MSG if wparam == TIMER_RENDER => {
            let snapshot = snapshot_clone();
            APP.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    let settings = state.settings.hardware_monitor.clone();
                    let dark = state.settings.dark_mode;
                    for overlay in &mut state.overlays {
                        let _ = overlay.renderer.render(&snapshot, &settings, dark);
                    }
                }
            });
            0
        }
        WM_TIMER_MSG if wparam == TIMER_MONITOR => {
            let snapshot = snapshot_clone();
            let mut update_notify: Option<String> = None;
            let mut update_changed = false;
            APP.with(|cell| {
                if let Some(state) = cell.borrow_mut().as_mut() {
                    poll_ambient(state);
                    apply_dimming(state, &snapshot);
                    run_care_tick(state, &snapshot);
                    // Follow hot-plugged / powered-on monitors for overlays and blackout.
                    sync_overlays(state);
                    update_blackout_windows(state);
                    let (msg, changed) = poll_update_result(state);
                    update_notify = msg;
                    update_changed = changed;
                }
            });
            if update_changed {
                settings_ui::refresh_update_ui();
            }
            if let Some(msg) = update_notify {
                osd::show(&msg);
            }
            maybe_auto_update_check();
            check_screensaver_idle();
            0
        }
        WM_ESCAPE_EXIT => {
            if display_tools::inspecting() {
                display_tools::close_inspection();
            } else if screensaver::is_active() {
                set_screensaver_enabled(false);
            } else {
                set_monitor_enabled(false);
            }
            0
        }
        WM_TRAY => {
            let event = (lparam & 0xffff) as u32;
            if event == WM_RBUTTONUP_MSG || event == WM_CONTEXTMENU_MSG {
                show_tray_menu(hwnd);
            } else if event == WM_LBUTTONUP_MSG {
                let enabled = APP.with(|cell| cell.borrow().as_ref().map(|s| s.monitor_enabled).unwrap_or(false));
                set_monitor_enabled(!enabled);
            }
            0
        }
        WM_HOTKEY_MSG => {
            let snapshot = snapshot_clone();
            handle_hotkey(wparam, &snapshot);
            0
        }
        WM_COMMAND_MSG => {
            let id = wparam & 0xffff;
            let snapshot = snapshot_clone();
            if id == MENU_TOGGLE_MONITOR {
                let enabled = APP.with(|cell| cell.borrow().as_ref().map(|s| s.monitor_enabled).unwrap_or(false));
                set_monitor_enabled(!enabled);
            } else if id == MENU_SCREENSAVER {
                set_screensaver_enabled(!screensaver::is_active());
            } else if id == MENU_EXIT {
                DestroyWindow(hwnd);
            } else if id == MENU_OPEN_PANEL {
                quick_panel::open();
            } else if id == MENU_OPEN_SETTINGS {
                settings_ui::open();
            } else if id == MENU_OPEN_AUTOMATION {
                automation_ui::open();
            } else if id == MENU_TOGGLE_THEME {
                toggle_theme();
            } else {
                APP.with(|cell| {
                    if let Some(state) = cell.borrow_mut().as_mut() {
                        match id {
                            MENU_PAUSE => {
                                state.paused = !state.paused;
                                let paused = state.paused;
                                apply_dimming(state, &snapshot);
                                osd::show(if paused { "Dimming paused" } else { "Dimming resumed" });
                            }
                            MENU_BLACKOUT => {
                                state.secondary_blackout = !state.secondary_blackout;
                                let on = state.secondary_blackout;
                                update_blackout_windows(state);
                                osd::show(if on { "Secondary blackout ON" } else { "Secondary blackout OFF" });
                            }
                            MENU_RESET => {
                                for d in &mut state.settings.displays { d.extra_dim_percent = 0; }
                                state.toggle_memory.clear();
                                save_settings(state);
                                apply_dimming(state, &snapshot);
                                osd::show("Dimming reset");
                            }
                            MENU_AUTOSTART => {
                                let enable = !state.settings.start_with_windows;
                                let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                                if startup::set_enabled(enable, &exe) {
                                    state.settings.start_with_windows = enable;
                                    save_settings(state);
                                    osd::show(if enable { "Start with Windows ON" } else { "Start with Windows OFF" });
                                }
                            }
                            x if x >= MENU_PRESET_BASE && x < MENU_PRESET_BASE + 4 => {
                                let level = [0u8, 25, 50, 75][x - MENU_PRESET_BASE];
                                let displays = state.dim_manager.displays();
                                if displays.is_empty() { return; }
                                for display in displays {
                                    ensure_display_setting(state, &display.device_name).extra_dim_percent = level;
                                }
                                save_settings(state);
                                apply_dimming(state, &snapshot);
                                osd::show(&format!("Dimming set to {level}%"));
                            }
                            _ => {}
                        }
                    }
                });
            }
            0
        }
        WM_CLOSE_MSG | WM_DESTROY_MSG => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
unsafe extern "system" fn overlay_wnd_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_ERASEBKGND_MSG => 1,
        WM_PAINT_MSG => {
            ValidateRect(hwnd, ptr::null());
            0
        }
        WM_DESTROY_MSG => 0,
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn update_check_due(settings: &AppSettings) -> bool {
    settings.auto_update_check
        && (settings.last_update_check == 0
            || unix_now().saturating_sub(settings.last_update_check)
                >= oled_platform::update::CHECK_INTERVAL_SECS)
}

/// Starts an update check on a background thread. Used for the weekly
/// automatic check (`maybe_auto_update_check`) and the manual Settings button.
unsafe fn begin_update_check() -> bool {
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return false; };
        if state.update_checking {
            return false;
        }
        state.update_checking = true;
        state.update_status = "CHECKING FOR UPDATES…".into();
        let (tx, rx) = std::sync::mpsc::channel();
        state.update_check_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(oled_platform::update::check_for_update());
        });
        true
    })
}

/// Runs the weekly (7-day) automatic GitHub check when enabled and due.
/// Failed checks retry after 6 hours instead of hammering the network.
unsafe fn maybe_auto_update_check() {
    let should = APP.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|s| {
                !s.update_checking
                    && update_check_due(&s.settings)
                    && s.update_retry_at.map(|t| Instant::now() >= t).unwrap_or(true)
            })
            .unwrap_or(false)
    });
    if should && begin_update_check() {
        settings_ui::refresh_update_ui();
    }
}

/// Polls the background update thread; returns (optional OSD message, changed).
unsafe fn poll_update_result(state: &mut AppState) -> (Option<String>, bool) {
    let result = match state.update_check_rx.as_ref() {
        Some(rx) => match rx.try_recv() {
            Ok(r) => Some(r),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Some(Err("Update check stopped unexpectedly".to_string()))
            }
        },
        None => None,
    };
    let Some(result) = result else { return (None, false); };
    state.update_check_rx = None;
    state.update_checking = false;
    match result {
        Ok(Some(info)) => {
            state.update_status = format!("UPDATE AVAILABLE: v{}", info.latest);
            state.update_available = Some(info.clone());
            state.update_retry_at = None;
            state.settings.last_update_check = unix_now();
            state.settings.available_update = info.latest.clone();
            state.settings.available_update_url = info.url.clone();
            save_settings(state);
            (Some(format!("Update available: v{} — open Settings to get it", info.latest)), true)
        }
        Ok(None) => {
            state.update_available = None;
            state.update_status = format!("UP TO DATE (v{})", oled_platform::update::CURRENT_VERSION);
            state.update_retry_at = None;
            state.settings.last_update_check = unix_now();
            state.settings.available_update.clear();
            state.settings.available_update_url.clear();
            save_settings(state);
            (None, true)
        }
        Err(_) => {
            state.update_status = "CHECK FAILED (OFFLINE?)".into();
            state.update_retry_at = Some(Instant::now() + Duration::from_secs(6 * 60 * 60));
            (None, true)
        }
    }
}

fn spawn_worker(
    shared: Arc<Mutex<Arc<LiveSnapshot>>>,
    stop: Arc<AtomicBool>,
    active: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut sampler = HardwareMonitorService::new();
        let mut detector = GameDetector::new();
        let mut history = HardwareMonitorHistory::new(120);
        let mut fps = FpsService::auto();
        let mut obs_service = oled_platform::obs::ObsService::new();
        let mut last_metrics = HardwareMetrics::default();
        let mut last_fps = FpsSnapshot::default();
        let mut generation = 0u64;
        while !stop.load(Ordering::Relaxed) {
            let started = Instant::now();
            let game = detector.sample();
            if active.load(Ordering::Relaxed) {
                last_metrics = sampler.sample();
                history.push(last_metrics);
                last_fps = fps.poll(if game.active { Some(game.process_id) } else { None });
            }
            let obs = if active.load(Ordering::Relaxed) { obs_service.poll() } else { Default::default() };
            generation = generation.wrapping_add(1);
            let snapshot = LiveSnapshot {
                metrics: last_metrics,
                history: history.samples().iter().copied().collect(),
                fps: last_fps.clone(),
                game,
                generation,
                obs,
            };
            if let Ok(mut guard) = shared.lock() {
                *guard = Arc::new(snapshot);
            }
            let elapsed = started.elapsed();
            if let Some(remaining) = Duration::from_secs(1).checked_sub(elapsed) {
                thread::sleep(remaining);
            } else {
                thread::sleep(Duration::from_millis(200));
            }
        }
    })
}

unsafe fn foreground_display_for(dim_manager: &DisplayManager, snapshot: &LiveSnapshot) -> Option<String> {
    let displays = dim_manager.displays();
    let cx = (snapshot.game.foreground_left + snapshot.game.foreground_right) / 2;
    let cy = (snapshot.game.foreground_top + snapshot.game.foreground_bottom) / 2;
    displays
        .iter()
        .find(|d| cx >= d.left && cx < d.left + d.width && cy >= d.top && cy < d.top + d.height)
        .or_else(|| displays.iter().find(|d| d.primary))
        .or_else(|| displays.first())
        .map(|d| d.device_name.clone())
}

unsafe fn local_utc_offset_minutes(st: &SystemTimeRaw) -> i32 {
    let local = (st.hour as i32) * 60 + st.minute as i32;
    let utc_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let utc_min = ((utc_secs / 60) % 1440) as i32;
    let mut diff = local - utc_min;
    if diff > 720 { diff -= 1440; }
    if diff < -720 { diff += 1440; }
    diff
}

unsafe fn poll_ambient(state: &mut AppState) {
    if state.settings.ambient_light.enabled {
        let due = state
            .ambient_last_poll
            .map(|t| t.elapsed() >= Duration::from_secs(5))
            .unwrap_or(true);
        if due {
            state.ambient_last_poll = Some(Instant::now());
            state.ambient_lux = state.ambient.sample();
            state.ambient_extra_dim = state
                .ambient_lux
                .map(|lux| oled_core::ambient_extra_dim(lux, state.settings.ambient_light.sensitivity))
                .unwrap_or(0);
        }
    } else {
        state.ambient_extra_dim = 0;
        state.ambient_last_poll = None;
    }
}

unsafe fn apply_dimming(state: &mut AppState, snapshot: &LiveSnapshot) {
    let idle_secs = idle_seconds_now();
    let idle_active = state.settings.idle_dim.enabled
        && idle_secs >= state.settings.idle_dim.idle_minutes as u64 * 60;
    let mut st = SystemTimeRaw { year: 0, month: 0, dow: 0, day: 0, hour: 0, minute: 0, second: 0, ms: 0 };
    GetLocalTime(&mut st);
    let local_minutes = (st.hour as u32) * 60 + st.minute as u32;
    let doy = oled_core::day_of_year(st.year as u32, st.month as u32, st.day as u32);
    let offset = local_utc_offset_minutes(&st);
    let schedule_target = oled_core::schedule_level(&state.settings.schedule, local_minutes, doy, offset);
    let schedule_level = if schedule_target > 0 { Some(schedule_target) } else { None };
    let warmth_k = if state.settings.schedule.enabled
        && state.settings.schedule.warmth_enabled
        && schedule_target > 0
    {
        Some(state.settings.schedule.warmth_k)
    } else {
        None
    };
    let fg = snapshot.game.foreground_process.as_str();
    let capture_pause = state.settings.capture_aware_pause.enabled
        && state.settings.capture_aware_pause.pause_on_recording_apps
        && oled_core::is_capture_process(fg);
    let profile = state
        .settings
        .process_profiles
        .iter()
        .find(|p| p.process_name.eq_ignore_ascii_case(fg))
        .cloned();
    let profile_suspend = profile
        .as_ref()
        .map(|p| p.action.eq_ignore_ascii_case("suspend"))
        .unwrap_or(false);
    let profile_force = profile
        .as_ref()
        .filter(|p| p.action.eq_ignore_ascii_case("forceLevel"))
        .map(|p| p.level_percent);
    let profile_blackout = profile
        .as_ref()
        .map(|p| p.action.eq_ignore_ascii_case("blackout"))
        .unwrap_or(false);
    let profile_all_displays = profile
        .as_ref()
        .map(|p| p.apply_to_all_displays)
        .unwrap_or(true);
    let profile_display_id = if profile_some_profile(&profile) {
        foreground_display_for(&state.dim_manager, snapshot)
    } else {
        None
    };
    let ambient_level = if state.settings.ambient_light.enabled && state.ambient_extra_dim > 0 {
        Some(state.ambient_extra_dim)
    } else {
        None
    };
    // Fullscreen pause is opt-in. When enabled it only pauses the display that
    // actually shows the foreground fullscreen window, so dimming on other
    // displays is never dropped.
    let fullscreen_pause = state.settings.fullscreen_dim_pause_enabled && snapshot.game.foreground_fullscreen;
    let fullscreen_pause_display = if fullscreen_pause {
        foreground_display_for(&state.dim_manager, snapshot)
    } else {
        None
    };
    state.dim_manager.apply(&state.settings, DimModifiers {
        paused: state.paused,
        fullscreen_pause,
        fullscreen_pause_display,
        capture_pause,
        idle_active,
        schedule_level,
        warmth_k,
        ambient_level,
        profile_suspend,
        profile_force_level: profile_force,
        profile_blackout,
        profile_all_displays,
        profile_display_id,
    });
}

fn profile_some_profile(profile: &Option<oled_core::ProcessProfile>) -> bool {
    profile
        .as_ref()
        .map(|p| {
            p.action.eq_ignore_ascii_case("suspend")
                || p.action.eq_ignore_ascii_case("forceLevel")
                || p.action.eq_ignore_ascii_case("blackout")
        })
        .unwrap_or(false)
}
unsafe fn save_settings(state: &AppState) {
    let _ = state.store.save(&state.settings);
}

unsafe fn refresh_theme_windows() {
    let (panel, settings_hwnd, auto_hwnd) = APP.with(|cell| {
        cell.borrow().as_ref().map(|s| (s.panel_hwnd, s.settings_hwnd, s.automation_hwnd)).unwrap_or((0, 0, 0))
    });
    if panel != 0 {
        quick_panel::refresh();
    }
    if settings_hwnd != 0 {
        settings_ui::refresh_theme();
    }
    if auto_hwnd != 0 {
        automation_ui::refresh_theme();
    }
}
unsafe fn toggle_theme() {
    let dark = APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return true; };
        state.settings.dark_mode = !state.settings.dark_mode;
        save_settings(state);
        state.settings.dark_mode
    });
    refresh_theme_windows();
    quick_panel::refresh();
    let monitor_on = APP.with(|cell| cell.borrow().as_ref().map(|s| s.monitor_enabled).unwrap_or(false));
    if monitor_on {
        set_monitor_enabled(false);
        set_monitor_enabled(true);
    }
    osd::show(if dark { "Dark theme" } else { "Light theme" });
}
unsafe fn ensure_display_setting<'a>(state: &'a mut AppState, id: &str) -> &'a mut DisplaySettings {
    let idx = state.settings.displays.iter().position(|d| d.id.eq_ignore_ascii_case(id));
    if let Some(i) = idx { return &mut state.settings.displays[i]; }
    state.settings.displays.push(DisplaySettings { id: id.to_string(), name: id.to_string(), ..Default::default() });
    state.settings.displays.last_mut().unwrap()
}

unsafe fn create_blackout_window(display: &DisplayInfo) -> isize {
    let class = wide("OledSaverRustBlackout");
    let title = wide("");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.as_ptr(), title.as_ptr(), WS_POPUP,
        display.left, display.top, display.width, display.height,
        0, 0, GetModuleHandleW(ptr::null()), ptr::null_mut(),
    );
    if hwnd != 0 {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(hwnd, HWND_TOPMOST, display.left, display.top, display.width, display.height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
    hwnd
}

unsafe fn update_blackout_windows(state: &mut AppState) {
    if state.secondary_blackout && !state.monitor_enabled {
        let current = secondary_displays();
        let mut i = 0;
        while i < state.blackout_hwnds.len() {
            let (_, d) = &state.blackout_hwnds[i];
            let keep = current.iter().any(|c| {
                c.device_name.eq_ignore_ascii_case(&d.device_name)
                    && c.left == d.left
                    && c.top == d.top
                    && c.width == d.width
                    && c.height == d.height
            });
            if keep {
                i += 1;
            } else {
                let (hwnd, _) = state.blackout_hwnds.remove(i);
                DestroyWindow(hwnd);
            }
        }
        for display in current {
            if !state
                .blackout_hwnds
                .iter()
                .any(|(_, d)| d.device_name.eq_ignore_ascii_case(&display.device_name))
            {
                let hwnd = create_blackout_window(&display);
                if hwnd != 0 {
                    state.blackout_hwnds.push((hwnd, display));
                }
            }
        }
    } else {
        for (hwnd, _) in state.blackout_hwnds.drain(..) {
            DestroyWindow(hwnd);
        }
    }
}

unsafe fn idle_seconds_now() -> u64 {
    let mut li = LastInputInfo { cb_size: std::mem::size_of::<LastInputInfo>() as u32, dw_time: 0 };
    if GetLastInputInfo(&mut li) != 0 {
        (GetTickCount64() as u32).wrapping_sub(li.dw_time) as u64 / 1000
    } else {
        0
    }
}

fn foreground_ignored(name: &str) -> bool {
    if name.is_empty() { return true; }
    const IGNORED: &[&str] = &[
        "explorer", "searchhost", "startmenuexperiencehost", "shellexperiencehost", "lockapp",
        "applicationframehost", "textinputhost", "steam", "steamwebhelper", "oled-saver", "taskmgr",
    ];
    IGNORED.iter().any(|ig| ig.eq_ignore_ascii_case(name))
}

unsafe fn run_care_tick(state: &mut AppState, snapshot: &LiveSnapshot) {
    let now = Instant::now();
    let elapsed = now.saturating_duration_since(state.last_care_tick).as_secs_f64().clamp(0.0, 5.0);
    state.last_care_tick = now;
    state.care.tick();

    let mut st = SystemTimeRaw { year: 0, month: 0, dow: 0, day: 0, hour: 0, minute: 0, second: 0, ms: 0 };
    GetLocalTime(&mut st);
    let date = format!("{:04}-{:02}-{:02}", st.year, st.month, st.day);
    let now_minutes = st.hour as u32 * 60 + st.minute as u32;
    let idle = idle_seconds_now();
    let screen_active = screensaver::is_active();
    let care_busy = state.paused || screen_active || state.care.is_active() || state.monitor_enabled;

    // Panel care active-time tracking (7-day summary, local only).
    let display_ids: Vec<String> = state.dim_manager.displays().iter().map(|d| d.device_name.clone()).collect();
    let usage_active = !state.paused && !screen_active && !state.care.is_active() && idle < 300;
    state.panel_care.add_active_seconds(&date, &display_ids, elapsed, usage_active);
    state.care_save_ticks = state.care_save_ticks.wrapping_add(1);
    if state.care_save_ticks >= 30 {
        state.care_save_ticks = 0;
        state.panel_care.save();
    }

    // 20-20-20 break reminders.
    if state.settings.break_reminders.enabled {
        if idle < 300 {
            state.break_elapsed_secs = state.break_elapsed_secs.saturating_add(1);
        }
        if oled_core::break_reminder_due(state.break_elapsed_secs, state.settings.break_reminders.minutes) {
            osd::show("20-20-20 break: look 20 feet away for 20 seconds.");
            state.break_elapsed_secs = 0;
        }
    } else {
        state.break_elapsed_secs = 0;
    }

    // Static-session tracking and reminder.
    let fg = snapshot.game.foreground_process.as_str();
    let fg_ignored = foreground_ignored(fg);
    let (left, top, right, bottom) = (
        snapshot.game.foreground_left,
        snapshot.game.foreground_top,
        snapshot.game.foreground_right,
        snapshot.game.foreground_bottom,
    );
    if !fg_ignored && usage_active {
        let key = format!("{}:{}:{}:{}:{}", fg, left, top, right, bottom);
        if key != state.static_session_key {
            if state.static_session_elapsed_secs >= 30 {
                state.panel_care.record_static_session(state.static_session_elapsed_secs as f64);
            }
            state.static_session_key = key;
            state.static_session_elapsed_secs = 0;
        }
        state.static_session_elapsed_secs = state.static_session_elapsed_secs.saturating_add(1);
        let reminder_minutes = state.settings.panel_care.static_session_reminder_minutes.clamp(10, 360) as u64;
        if state.settings.panel_care.static_session_reminder_enabled
            && !snapshot.game.foreground_fullscreen
            && oled_core::static_session_reminder_due(state.static_session_elapsed_secs, state.settings.panel_care.static_session_reminder_minutes)
        {
            let title = if !snapshot.game.foreground_title.trim().is_empty() {
                snapshot.game.foreground_title.trim()
            } else if !fg.is_empty() {
                fg
            } else {
                "The active window"
            };
            osd::show(&format!("{title} has been on screen for about {reminder_minutes} minutes. Consider a short break or blackout."));
            state.panel_care.record_static_session(state.static_session_elapsed_secs as f64);
            state.panel_care.save();
            state.static_session_elapsed_secs = 0;
        }
    } else {
        if state.static_session_elapsed_secs >= 30 {
            state.panel_care.record_static_session(state.static_session_elapsed_secs as f64);
        }
        state.static_session_elapsed_secs = 0;
        state.static_session_key.clear();
    }

    let sc = state.settings.static_care.clone();
    let pc = state.settings.panel_care.clone();

    // Localized stagnant-region care: a soft glyph overlay on the foreground
    // window's region once that window/position has stayed put long enough.
    if sc.enabled && sc.region_enabled && !care_busy && idle < 120 && !fg_ignored && (right - left) >= 80 && (bottom - top) >= 80 {
        let cx = (left + right) / 2;
        let cy = (top + bottom) / 2;
        let display = state.dim_manager.displays().iter().find(|d| {
            cx >= d.left && cx < d.left + d.width as i32 && cy >= d.top && cy < d.top + d.height as i32
        }).cloned();
        if let Some(display) = display {
            let id = display.device_name.clone();
            let changed = match state.region_states.get(&id) {
                Some(prev) => {
                    prev.process != fg
                        || (prev.left - left).abs() > 16
                        || (prev.top - top).abs() > 16
                        || (prev.right - right).abs() > 16
                        || (prev.bottom - bottom).abs() > 16
                }
                None => true,
            };
            if changed {
                let last_care = state.region_states.get(&id).and_then(|r| r.last_care);
                state.region_states.insert(id, RegionState {
                    process: fg.to_string(), left, top, right, bottom, stable_since: now, last_care,
                });
            } else {
                let ready = state.region_states.get(&id).map(|r| {
                    let stable_ok = now.saturating_duration_since(r.stable_since).as_secs() >= sc.region_idle_minutes as u64 * 60;
                    let cooldown_ok = r.last_care.map(|t| now.saturating_duration_since(t).as_secs() >= sc.region_cooldown_minutes as u64 * 60).unwrap_or(true);
                    stable_ok && cooldown_ok
                }).unwrap_or(false);
                if ready {
                    let ix = left.max(display.left);
                    let iy = top.max(display.top);
                    let ir = right.min(display.left + display.width as i32);
                    let ib = bottom.min(display.top + display.height as i32);
                    if ir - ix >= 80 && ib - iy >= 80 {
                        if state.care.start_region(ix, iy, ir - ix, ib - iy, sc.region_opacity, sc.region_duration_seconds) {
                            if let Some(reg) = state.region_states.get_mut(&id) {
                                reg.last_care = Some(now);
                            }
                        }
                    }
                }
            }
        }
    }

    // Full-screen static care after idle.
    if sc.enabled && !care_busy && idle >= sc.idle_minutes as u64 * 60 {
        let allowed = state.static_care_next_allowed.map(|t| now >= t).unwrap_or(true);
        if allowed {
            if state.care.start_fullscreen_on(sc.opacity, sc.duration_seconds, &sc.display_ids) {
                state.static_care_next_allowed = Some(now + Duration::from_secs(sc.duration_seconds as u64 + sc.idle_minutes as u64 * 60));
            }
        }
    }

    // Daily scheduled refresh routine.
    if pc.refresh_enabled
        && !care_busy
        && idle >= 60
        && state.panel_care.state.last_refresh_date != date
    {
        if let Some((rh, rm)) = oled_core::parse_hhmm(&pc.refresh_time) {
            if now_minutes >= rh * 60 + rm {
                let opacity = (sc.opacity * 2.0).clamp(0.05, 0.3);
                if state.care.start_fullscreen_on(opacity, pc.refresh_duration_seconds, &sc.display_ids) {
                    state.panel_care.record_refresh(&date);
                    state.panel_care.save();
                    osd::show("Panel refresh routine started");
                }
            }
        }
    }
}
unsafe fn handle_hotkey(id: usize, snapshot: &LiveSnapshot) {
    APP.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(state) = borrow.as_mut() else { return; };
        match id {
            1 | 2 => {
                let delta: i32 = if id == 1 { -5 } else { 5 };
                let display_id = state.dim_manager.display_at_cursor().unwrap_or_else(|| {
                    state.dim_manager.displays().iter().find(|d| d.primary).map(|d| d.device_name.clone()).unwrap_or_default()
                });
                if display_id.is_empty() { return; }
                let ds = ensure_display_setting(state, &display_id);
                ds.extra_dim_percent = (ds.extra_dim_percent as i32 + delta).clamp(0, 100) as u8;
                let level = ds.extra_dim_percent;
                save_settings(state);
                apply_dimming(state, snapshot);
                osd::show(&format!("Dimming {level}%"));
            }
            3 => {
                let any_dim = state.settings.displays.iter().any(|d| d.extra_dim_percent > 0);
                if any_dim {
                    state.toggle_memory.clear();
                    for d in &mut state.settings.displays {
                        if d.extra_dim_percent > 0 {
                            state.toggle_memory.insert(d.id.clone(), d.extra_dim_percent);
                            d.extra_dim_percent = 0;
                        }
                    }
                } else if !state.toggle_memory.is_empty() {
                    let entries: Vec<(String, u8)> = state.toggle_memory.drain().collect();
                    for (id, level) in entries {
                        let ds = ensure_display_setting(state, &id);
                        ds.extra_dim_percent = level;
                    }
                } else {
                    for d in &mut state.settings.displays { d.extra_dim_percent = 50; }
                    if state.settings.displays.is_empty() {
                        if let Some(primary) = state.dim_manager.displays().iter().find(|d| d.primary).map(|d| d.device_name.clone()) {
                            ensure_display_setting(state, &primary).extra_dim_percent = 50;
                        }
                    }
                }
                save_settings(state);
                apply_dimming(state, snapshot);
                let still_dim = state.settings.displays.iter().any(|d| d.extra_dim_percent > 0);
                osd::show(if still_dim { "Dimming ON (50%)" } else { "Dimming OFF" });
            }
            4 => {
                for d in &mut state.settings.displays { d.extra_dim_percent = 0; }
                state.toggle_memory.clear();
                save_settings(state);
                apply_dimming(state, snapshot);
                osd::show("Dimming reset");
            }
            _ => {}
        }
    });
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let auto_monitor = args.iter().any(|a| a == "--hw-monitor");
    let store = SettingsStore::default_location();
    let (settings, _warning) = store.load();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(-4);
        let _ = CoInitializeEx(ptr::null(), 0x2);
        let instance = GetModuleHandleW(ptr::null());
        let mutex_name = wide("OledSaver.Rust.SingleInstance");
        let mutex = CreateMutexW(ptr::null(), 1, mutex_name.as_ptr());
        if mutex == 0 || GetLastError() == ERROR_ALREADY_EXISTS {
            if mutex != 0 {
                CloseHandle(mutex);
            }
            CoUninitialize();
            return;
        }
        let app_icon = load_app_icon();
        let app_icon_small = icon_from_ico(16).unwrap_or(app_icon);
        let tray_class_name = wide("OledSaverRustTray");
        let overlay_class_name = wide("OledSaverRustOverlay");
        let cursor = LoadCursorW(0, IDC_ARROW as *const u16);
        let tray_class = WndClassExW {
            cb_size: std::mem::size_of::<WndClassExW>() as u32,
            style: 0,
            lpfn_wnd_proc: tray_wnd_proc as *const () as usize,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: app_icon,
            h_cursor: cursor,
            hbr_background: 0,
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: tray_class_name.as_ptr(),
            h_icon_sm: app_icon_small,
        };
        let overlay_class = WndClassExW {
            lpfn_wnd_proc: overlay_wnd_proc as *const () as usize,
            lpsz_class_name: overlay_class_name.as_ptr(),
            ..tray_class
        };
        let panel_class_name = wide("OledSaverRustPanel");
        let panel_class = WndClassExW {
            lpfn_wnd_proc: quick_panel::wnd_proc as *const () as usize,
            lpsz_class_name: panel_class_name.as_ptr(),
            hbr_background: GetStockObject(4),
            ..tray_class
        };
        let _ = RegisterClassExW(&panel_class);
        let settings_class_name = wide("OledSaverRustSettings");
        let settings_class = WndClassExW {
            lpfn_wnd_proc: settings_ui::wnd_proc as *const () as usize,
            lpsz_class_name: settings_class_name.as_ptr(),
            hbr_background: GetStockObject(4),
            ..tray_class
        };
        let _ = RegisterClassExW(&settings_class);
        let automation_class_name = wide("OledSaverRustAutomation");
        let automation_class = WndClassExW {
            lpfn_wnd_proc: automation_ui::wnd_proc as *const () as usize,
            lpsz_class_name: automation_class_name.as_ptr(),
            hbr_background: GetStockObject(4),
            ..tray_class
        };
        let _ = RegisterClassExW(&automation_class);
        let tray_menu_class_name = wide("OledSaverRustTrayMenu");
        let tray_menu_class = WndClassExW {
            lpfn_wnd_proc: tray_menu::wnd_proc as *const () as usize,
            lpsz_class_name: tray_menu_class_name.as_ptr(),
            hbr_background: GetStockObject(4),
            ..tray_class
        };
        let _ = RegisterClassExW(&tray_menu_class);
        let blackout_class_name = wide("OledSaverRustBlackout");
        let blackout_class = WndClassExW {
            lpfn_wnd_proc: DefWindowProcW as *const () as usize,
            lpsz_class_name: blackout_class_name.as_ptr(),
            hbr_background: GetStockObject(4),
            ..tray_class
        };
        let _ = RegisterClassExW(&blackout_class);
        if RegisterClassExW(&tray_class) == 0 || RegisterClassExW(&overlay_class) == 0 {
            CloseHandle(mutex);
            CoUninitialize();
            return;
        }
        let tray_title = wide("OLED Saver Rust");
        log_line("app starting");
    let tray_hwnd = CreateWindowExW(
            0,
            tray_class_name.as_ptr(),
            tray_title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            instance,
            ptr::null_mut(),
        );
        if tray_hwnd == 0 {
            log_line("tray CreateWindowExW failed");
            CloseHandle(mutex);
            CoUninitialize();
            return;
        }
        let shared = Arc::new(Mutex::new(Arc::new(LiveSnapshot::default())));
        let stop = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicBool::new(false));
        let worker = spawn_worker(shared.clone(), stop.clone(), active.clone());
        let custom_icon = app_icon != LoadIconW(0, IDI_APPLICATION as *const u16);
        TRAY_HWND_GLOBAL.store(tray_hwnd, Ordering::Relaxed);
        let keyboard_hook = SetWindowsHookExW(WH_KEYBOARD_LL, keyboard_hook_proc as *const () as usize, instance, 0);
        let start_with_windows = settings.start_with_windows;
        let exe_path = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let dim_manager = DisplayManager::new();
        let stored_update = oled_platform::update::StoredUpdate {
            latest: settings.available_update.clone(),
            url: settings.available_update_url.clone(),
        };
        let update_available = stored_update.as_info();
        let update_status = if let Some(info) = &update_available {
            format!("UPDATE AVAILABLE: v{}", info.latest)
        } else if settings.last_update_check > 0 {
            format!("UP TO DATE (v{})", oled_platform::update::CURRENT_VERSION)
        } else {
            "NOT CHECKED YET".to_string()
        };
        let mut state = AppState {
            tray_hwnd,
            tray_icon: app_icon,
            tray_custom_icon: custom_icon,
            icon_small: app_icon_small,
            icon_small_custom: app_icon_small != app_icon && app_icon_small != 0,
            keyboard_hook,
            overlays: Vec::new(),
            monitor_enabled: false,
            settings,
            shared,
            stop,
            active,
            worker: Some(worker),
            store,
            dim_manager,
            paused: false,
            secondary_blackout: false,
            blackout_hwnds: Vec::new(),
            toggle_memory: HashMap::new(),
            panel_hwnd: 0,
            settings_hwnd: 0,
            automation_hwnd: 0,
            screensaver_idle_armed: true,
            screensaver_idle_started: false,
            care: care::CareManager::new(),
            panel_care: oled_core::PanelCareTracker::new(oled_core::PanelCareTracker::default_location()),
            last_care_tick: Instant::now(),
            static_care_next_allowed: None,
            region_states: HashMap::new(),
            break_elapsed_secs: 0,
            ambient: oled_platform::ambient::AmbientLightService::new(),
            ambient_lux: None,
            ambient_extra_dim: 0,
            ambient_last_poll: None,
            static_session_elapsed_secs: 0,
            static_session_key: String::new(),
            care_save_ticks: 0,
            update_check_rx: None,
            update_checking: false,
            update_available,
            update_status,
            update_retry_at: None,
        };
        tray_add(&mut state);
        APP.with(|cell| *cell.borrow_mut() = Some(state));
        if !exe_path.is_empty() { let _ = startup::set_enabled(start_with_windows, &exe_path); }
        SetTimer(tray_hwnd, TIMER_MONITOR, 1000, 0);
        let _ = reapply_hotkeys();
        if auto_monitor {
            set_monitor_enabled(true);
        }
        quick_panel::open();
        maybe_auto_update_check();
        let mut msg = std::mem::zeroed::<Msg>();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Cleanup.
        let mut ui_windows: Vec<Hwnd> = Vec::new();
        APP.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                KillTimer(state.tray_hwnd, TIMER_RENDER);
                KillTimer(state.tray_hwnd, TIMER_MONITOR);
                for id in 1..=4 { UnregisterHotKey(state.tray_hwnd, id); }
                // Defer destroying the custom UI windows until after this APP
                // borrow is released: their WM_DESTROY handlers re-enter APP to
                // clear the stored handle, which would panic on the active
                // RefCell borrow (and with panic = "abort" skip the dimming
                // restoration below).
                for hwnd in [state.panel_hwnd, state.settings_hwnd, state.automation_hwnd] {
                    if hwnd != 0 { ui_windows.push(hwnd); }
                }
                state.panel_hwnd = 0;
                state.settings_hwnd = 0;
                state.automation_hwnd = 0;
                state.panel_care.save();
                state.care.stop();
                display_tools::close_inspection();
                state.dim_manager.restore_all();
                screensaver::stop();
                osd::hide();
                for (hwnd, _) in state.blackout_hwnds.drain(..) { DestroyWindow(hwnd); }
                if state.keyboard_hook != 0 {
                    UnhookWindowsHookEx(state.keyboard_hook);
                }
                MONITOR_ACTIVE.store(false, Ordering::Relaxed);
                state.active.store(false, Ordering::Relaxed);
                state.stop.store(true, Ordering::Relaxed);
                for overlay in state.overlays.drain(..) {
                    DestroyWindow(overlay.hwnd);
                }
                tray_remove(state);
                if state.tray_custom_icon && state.tray_icon != 0 {
                    DestroyIcon(state.tray_icon);
                }
                if state.icon_small_custom && state.icon_small != 0 {
                    DestroyIcon(state.icon_small);
                }
                if let Some(worker) = state.worker.take() {
                    let _ = worker.join();
                }
            }
        });
        for hwnd in ui_windows {
            let _ = DestroyWindow(hwnd);
        }
        DestroyWindow(tray_hwnd);
        CloseHandle(mutex);
        CoUninitialize();
    }
}
