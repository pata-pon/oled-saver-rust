use crate::display::{self, DisplayInfo};
use crate::ddc::DdcChannel;
use oled_core::{gamma_factor, hardware_target_brightness, overlay_alpha, AppSettings, DisplaySettings};
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[link(name = "gdi32")]
extern "system" {
    fn CreateDCW(driver: *const u16, device: *const u16, port: *const u16, devmode: *const c_void) -> isize;
    fn DeleteDC(hdc: isize) -> i32;
    fn GetDeviceGammaRamp(hdc: isize, ramp: *mut u16) -> i32;
    fn SetDeviceGammaRamp(hdc: isize, ramp: *const u16) -> i32;
    fn GetStockObject(index: i32) -> isize;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(class: *const DimWndClass) -> u16;
    fn CreateWindowExW(exstyle: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, instance: isize, param: *mut c_void) -> isize;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn SetLayeredWindowAttributes(hwnd: isize, key: u32, alpha: u8, flags: u32) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn LoadCursorW(instance: isize, name: *const u16) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

#[repr(C)]
struct DimWndClass {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: usize,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: isize,
}

#[repr(C)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const LWA_ALPHA: u32 = 0x2;
const SW_SHOWNOACTIVATE: i32 = 4;
const SW_HIDE: i32 = 0;
const HWND_TOPMOST: isize = -1;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct RecoveryFile {
    gamma: Vec<GammaRecovery>,
    hardware: Vec<HardwareRecovery>,
}

#[derive(Serialize, Deserialize, Clone)]
struct GammaRecovery {
    device: String,
    ramp: Vec<u16>,
}

#[derive(Serialize, Deserialize, Clone)]
struct HardwareRecovery {
    device: String,
    baseline: u32,
    last_written: u32,
}

fn recovery_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("OledSaver").join("recovery.json")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn read_gamma(device: &str) -> Option<Vec<u16>> {
    let driver = wide("DISPLAY");
    let dev = wide(device);
    unsafe {
        let hdc = CreateDCW(driver.as_ptr(), dev.as_ptr(), std::ptr::null(), std::ptr::null());
        if hdc == 0 {
            return None;
        }
        let mut ramp = vec![0u16; 768];
        let ok = GetDeviceGammaRamp(hdc, ramp.as_mut_ptr()) != 0;
        DeleteDC(hdc);
        if ok { Some(ramp) } else { None }
    }
}

pub fn write_gamma(device: &str, ramp: &[u16]) -> bool {

    if ramp.len() < 768 {
        return false;
    }
    let driver = wide("DISPLAY");
    let dev = wide(device);
    unsafe {
        let hdc = CreateDCW(driver.as_ptr(), dev.as_ptr(), std::ptr::null(), std::ptr::null());
        if hdc == 0 {
            return false;
        }
        let ok = SetDeviceGammaRamp(hdc, ramp.as_ptr()) != 0;
        DeleteDC(hdc);
        ok
    }
}

fn restore_pending_recovery() {
    let path = recovery_path();
    let Ok(text) = fs::read_to_string(&path) else { return; };
    if let Ok(file) = serde_json::from_str::<RecoveryFile>(&text) {
        for entry in file.gamma {
            if entry.ramp.len() == 768 {
                let _ = write_gamma(&entry.device, &entry.ramp);
            }
        }
        for entry in file.hardware {
            if let Some(mut channel) = DdcChannel::open_for_device_name(&entry.device) {
                let _ = channel.restore_pending(entry.baseline, entry.last_written);
            }
        }
    }
    let _ = fs::remove_file(&path);
}

fn save_recovery(runtimes: &[DisplayRuntime]) {
    let path = recovery_path();
    let mut file = RecoveryFile::default();
    for rt in runtimes {
        if rt.gamma_applied {
            if let Some(ramp) = &rt.original_gamma {
                file.gamma.push(GammaRecovery { device: rt.info.device_name.clone(), ramp: ramp.clone() });
            }
        }
        if rt.hardware_applied {
            if let Some(hw) = rt.hardware.as_ref() {
                file.hardware.push(HardwareRecovery {
                    device: rt.info.device_name.clone(),
                    baseline: hw.baseline(),
                    last_written: hw.last_written(),
                });
            }
        }
    }
    if file.gamma.is_empty() && file.hardware.is_empty() {
        let _ = fs::remove_file(&path);
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(text) = serde_json::to_string(&file) {
        let _ = fs::write(path, text);
    }
}

pub struct DisplayRuntime {
    pub info: DisplayInfo,
    original_gamma: Option<Vec<u16>>,
    gamma_applied: bool,
    gamma_percent: u8,
    gamma_warmth_k: u32,
    overlay_hwnd: isize,
    overlay_alpha: u8,
    hardware: Option<DdcChannel>,
    hardware_retry_at: Option<Instant>,
    hardware_applied: bool,
}

#[derive(Clone, Default)]
pub struct DimModifiers {
    pub paused: bool,
    pub fullscreen_pause: bool,
    /// Device name of the display that hosts the foreground fullscreen window.
    /// Only that display pauses for fullscreen; other displays keep dimming.
    pub fullscreen_pause_display: Option<String>,
    pub capture_pause: bool,
    pub idle_active: bool,
    pub schedule_level: Option<u8>,
    pub warmth_k: Option<u32>,
    pub ambient_level: Option<u8>,
    pub profile_suspend: bool,
    pub profile_force_level: Option<u8>,
    pub profile_blackout: bool,
    pub profile_all_displays: bool,
    pub profile_display_id: Option<String>,
}

fn create_runtime(info: DisplayInfo) -> DisplayRuntime {
    let original_gamma = read_gamma(&info.device_name);
    DisplayRuntime {
        info,
        original_gamma,
        gamma_applied: false,
        gamma_percent: 0,
        gamma_warmth_k: 0,
        overlay_hwnd: 0,
        overlay_alpha: 0,
        hardware: None,
        hardware_retry_at: None,
        hardware_applied: false,
    }
}

pub struct DisplayManager {
    runtimes: Vec<DisplayRuntime>,
    class_registered: bool,
}

impl DisplayManager {
    pub fn new() -> Self {
        restore_pending_recovery();
        let runtimes = display::enumerate().into_iter().map(create_runtime).collect();
        Self { runtimes, class_registered: false }
    }

    /// Re-enumerates the active monitors and reconciles the runtime list.
    /// Monitors powered on / plugged in after startup are added (so they get
    /// dimming and a Quick Panel card), removed monitors are restored and
    /// dropped, and geometry/name changes are picked up in place.
    fn sync_displays(&mut self, infos: Vec<DisplayInfo>) {
        if infos.is_empty() {
            return;
        }
        let mut next: Vec<DisplayRuntime> = Vec::with_capacity(infos.len());
        for info in infos {
            if let Some(pos) = self
                .runtimes
                .iter()
                .position(|rt| rt.info.device_name.eq_ignore_ascii_case(&info.device_name))
            {
                let mut rt = self.runtimes.swap_remove(pos);
                let moved = rt.info.left != info.left
                    || rt.info.top != info.top
                    || rt.info.width != info.width
                    || rt.info.height != info.height;
                rt.info = info;
                if moved && rt.overlay_hwnd != 0 {
                    // Keep an existing dim overlay aligned with the new geometry.
                    unsafe {
                        SetWindowPos(
                            rt.overlay_hwnd,
                            HWND_TOPMOST,
                            rt.info.left,
                            rt.info.top,
                            rt.info.width,
                            rt.info.height,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                }
                next.push(rt);
            } else {
                next.push(create_runtime(info));
            }
        }
        // Anything still in self.runtimes is no longer attached: undo its
        // dimming/hardware state and tear down its overlay.
        for mut rt in self.runtimes.drain(..) {
            restore_runtime(&mut rt);
            destroy_overlay(&mut rt);
        }
        self.runtimes = next;
    }

    /// Cheap public hook for UI code that needs the up-to-date monitor list
    /// before the next dimming tick (e.g. opening/repainting the Quick Panel).
    pub fn refresh(&mut self) {
        let infos = display::enumerate();
        self.sync_displays(infos);
    }

    pub fn displays(&self) -> Vec<DisplayInfo> {
        self.runtimes.iter().map(|r| r.info.clone()).collect()
    }

    fn register_overlay_class(&mut self) {
        if self.class_registered {
            return;
        }
        let name = wide("OledSaverRustDimOverlay");
        let class = DimWndClass {
            cb_size: std::mem::size_of::<DimWndClass>() as u32,
            style: 0,
            lpfn_wnd_proc: dummy_wnd_proc as *const () as usize,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: unsafe { GetModuleHandleW(std::ptr::null()) },
            h_icon: 0,
            h_cursor: unsafe { LoadCursorW(0, 32512 as *const u16) },
            hbr_background: unsafe { GetStockObject(4) },
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: name.as_ptr(),
            h_icon_sm: 0,
        };
        unsafe {
            RegisterClassExW(&class);
        }
        self.class_registered = true;
    }

    pub fn apply(&mut self, settings: &AppSettings, modifiers: DimModifiers) {
        let infos = display::enumerate();
        self.sync_displays(infos);
        self.register_overlay_class();
        let display_settings: Vec<DisplaySettings> = self
            .runtimes
            .iter()
            .map(|rt| {
                settings
                    .displays
                    .iter()
                    .find(|d| d.id.eq_ignore_ascii_case(&rt.info.device_name))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
        for (rt, ds) in self.runtimes.iter_mut().zip(display_settings.iter()) {
            let profile_applies = modifiers.profile_all_displays
                || modifiers
                    .profile_display_id
                    .as_ref()
                    .map(|id| id.eq_ignore_ascii_case(&rt.info.device_name))
                    .unwrap_or(true);
            let profile_suspend = modifiers.profile_suspend && profile_applies;
            let profile_blackout = modifiers.profile_blackout && profile_applies;
            let profile_force = if profile_applies { modifiers.profile_force_level } else { None };
            let fullscreen_pause = modifiers.fullscreen_pause
                && modifiers
                    .fullscreen_pause_display
                    .as_ref()
                    .map(|id| id.eq_ignore_ascii_case(&rt.info.device_name))
                    .unwrap_or(true);
            if profile_blackout {
                restore_hardware(rt);
                if !apply_blackout(rt, &mut self.class_registered) {
                    restore_runtime(rt);
                }
                continue;
            }
            if ds.mode == "off" || !ds.enabled || modifiers.paused || fullscreen_pause || modifiers.capture_pause || profile_suspend {
                restore_runtime(rt);
                continue;
            }
            if ds.mode != "hardware" && rt.hardware_applied {
                restore_hardware(rt);
            }
            let mut percent = ds.extra_dim_percent.min(100);
            if let Some(level) = modifiers.schedule_level {
                percent = percent.max(level);
            }
            if modifiers.idle_active && settings.idle_dim.enabled {
                percent = percent.max(settings.idle_dim.extra_dim_percent);
            }
            if settings.ambient_light.enabled {
                if let Some(level) = modifiers.ambient_level {
                    percent = percent.max(level);
                }
            }
            if let Some(level) = profile_force {
                percent = level;
            }
            let percent = percent.min(100);
            if percent == 0 {
                restore_runtime(rt);
                continue;
            }
            if ds.mode == "hardware" {
                if apply_hardware_runtime(rt, percent) {
                    continue;
                }
                // Hardware channel unavailable: fall back to Gamma/Overlay.
            }
            let use_overlay_first = ds.mode == "overlay";
            let use_gamma = ds.mode == "gamma" || ds.mode == "auto" || ds.mode == "hardware";
            if use_overlay_first {
                if !apply_overlay(rt, percent, &mut self.class_registered) {
                    apply_gamma_runtime(rt, percent, modifiers.warmth_k);
                }
            } else if use_gamma {
                if apply_gamma_runtime(rt, percent, modifiers.warmth_k) {
                    hide_overlay(rt);
                } else {
                    // Some display drivers reject combined dim+warm ramps.
                    // Fall back to a warm-only gamma ramp plus an overlay for
                    // the dim level so both effects are still applied.
                    if modifiers.warmth_k.is_some() {
                        let _ = apply_gamma_runtime(rt, 0, modifiers.warmth_k);
                    }
                    if !apply_overlay(rt, percent, &mut self.class_registered) {
                        restore_runtime(rt);
                    }
                }
            } else if !apply_overlay(rt, percent, &mut self.class_registered) {
                restore_runtime(rt);
            }
        }
        save_recovery(&self.runtimes);
    }

    pub fn restore_all(&mut self) {
        for rt in &mut self.runtimes {
            restore_runtime(rt);
        }
        let _ = fs::remove_file(recovery_path());
    }

    pub fn display_at_cursor(&self) -> Option<String> {
        let mut pt = Point { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return None;
        }
        self.runtimes
            .iter()
            .find(|r| pt.x >= r.info.left && pt.x < r.info.right() && pt.y >= r.info.top && pt.y < r.info.bottom())
            .map(|r| r.info.device_name.clone())
    }
}

impl Drop for DisplayManager {
    fn drop(&mut self) {
        self.restore_all();
    }
}

unsafe extern "system" fn dummy_wnd_proc(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize {
    windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(
        windows::Win32::Foundation::HWND(hwnd as *mut c_void),
        msg,
        windows::Win32::Foundation::WPARAM(wparam),
        windows::Win32::Foundation::LPARAM(lparam),
    ).0
}

pub fn build_gamma_ramp(original: &[u16], percent: u8, warmth_k: Option<u32>) -> Vec<u16> {
    let factor = gamma_factor(percent) as f64;
    let t = warmth_k
        .map(|k| ((6500.0 - k as f64) / 3800.0).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let mul = [1.0 + t * 0.11, 1.0 - t * 0.04, 1.0 - t * 0.22];
    original
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let channel = (i / 256).min(2);
            (((*v as f64) * mul[channel] * factor).round()).clamp(0.0, 65535.0) as u16
        })
        .collect()
}

fn apply_gamma_runtime(rt: &mut DisplayRuntime, percent: u8, warmth_k: Option<u32>) -> bool {
    let Some(orig) = &rt.original_gamma else { return false; };
    let warmth_marker = warmth_k.unwrap_or(0);
    if rt.gamma_applied && rt.gamma_percent == percent && rt.gamma_warmth_k == warmth_marker {
        return true;
    }
    let ramp = build_gamma_ramp(orig, percent, warmth_k);
    if write_gamma(&rt.info.device_name, &ramp) {
        rt.gamma_applied = true;
        rt.gamma_percent = percent;
        rt.gamma_warmth_k = warmth_marker;
        true
    } else {
        // Some drivers reject very dark gamma ramps. Roll back any previously
        // applied gamma ramp so the overlay fallback does not compound with
        // the stale gamma dim (which would make the screen darker than asked).
        restore_gamma_ramp(rt);
        false
    }
}

fn ensure_overlay(rt: &mut DisplayRuntime, registered: &mut bool) -> bool {
    if rt.overlay_hwnd != 0 {
        return true;
    }
    if !*registered {
        return false;
    }
    let class = wide("OledSaverRustDimOverlay");
    let title = wide("OLED Saver Rust dimmer");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            rt.info.left,
            rt.info.top,
            rt.info.width,
            rt.info.height,
            0,
            0,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        )
    };
    if hwnd == 0 {
        return false;
    }
    rt.overlay_hwnd = hwnd;
    rt.overlay_alpha = 0;
    true
}

fn apply_blackout(rt: &mut DisplayRuntime, registered: &mut bool) -> bool {
    restore_hardware(rt);
    if rt.gamma_applied {
        if let Some(orig) = &rt.original_gamma {
            let _ = write_gamma(&rt.info.device_name, orig);
        }
        rt.gamma_applied = false;
        rt.gamma_percent = 0;
        rt.gamma_warmth_k = 0;
    }
    if !ensure_overlay(rt, registered) {
        return false;
    }
    unsafe {
        SetWindowPos(
            rt.overlay_hwnd,
            HWND_TOPMOST,
            rt.info.left,
            rt.info.top,
            rt.info.width,
            rt.info.height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        SetLayeredWindowAttributes(rt.overlay_hwnd, 0, 255, LWA_ALPHA);
        ShowWindow(rt.overlay_hwnd, SW_SHOWNOACTIVATE);
    }
    rt.overlay_alpha = 255;
    true
}

fn apply_overlay(rt: &mut DisplayRuntime, percent: u8, registered: &mut bool) -> bool {
    let alpha = overlay_alpha(percent);
    if alpha == 0 {
        hide_overlay(rt);
        return true;
    }
    if rt.overlay_hwnd != 0 && rt.overlay_alpha == alpha {
        return true;
    }
    if !ensure_overlay(rt, registered) {
        return false;
    }
    unsafe {
        SetWindowPos(
            rt.overlay_hwnd,
            HWND_TOPMOST,
            rt.info.left,
            rt.info.top,
            rt.info.width,
            rt.info.height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        SetLayeredWindowAttributes(rt.overlay_hwnd, 0, alpha, LWA_ALPHA);
        ShowWindow(rt.overlay_hwnd, SW_SHOWNOACTIVATE);
    }
    rt.overlay_alpha = alpha;
    true
}
fn hide_overlay(rt: &mut DisplayRuntime) {
    if rt.overlay_hwnd != 0 {
        unsafe {
            ShowWindow(rt.overlay_hwnd, SW_HIDE);
        }
        rt.overlay_alpha = 0;
    }
}

fn restore_gamma_ramp(rt: &mut DisplayRuntime) {
    if rt.gamma_applied {
        if let Some(orig) = &rt.original_gamma {
            let _ = write_gamma(&rt.info.device_name, orig);
        }
        rt.gamma_applied = false;
        rt.gamma_percent = 0;
        rt.gamma_warmth_k = 0;
    }
}

fn destroy_overlay(rt: &mut DisplayRuntime) {
    if rt.overlay_hwnd != 0 {
        unsafe {
            DestroyWindow(rt.overlay_hwnd);
        }
        rt.overlay_hwnd = 0;
        rt.overlay_alpha = 0;
    }
}

fn restore_hardware(rt: &mut DisplayRuntime) {
    if !rt.hardware_applied {
        return;
    }
    if let Some(hw) = rt.hardware.as_mut() {
        let _ = hw.restore();
    }
    rt.hardware_applied = false;
}

fn apply_hardware_runtime(rt: &mut DisplayRuntime, percent: u8) -> bool {
    if rt.hardware.is_none() {
        if let Some(retry) = rt.hardware_retry_at {
            if Instant::now() < retry {
                return false;
            }
        }
        match DdcChannel::open_for_display(&rt.info) {
            Ok(channel) => {
                rt.hardware = Some(channel);
                rt.hardware_retry_at = None;
            }
            Err(_) => {
                rt.hardware_retry_at = Some(Instant::now() + Duration::from_secs(30));
                return false;
            }
        }
    }
    let Some(hw) = rt.hardware.as_mut() else { return false; };
    let target = hardware_target_brightness(hw.baseline(), hw.minimum(), hw.maximum(), percent);
    if rt.hardware_applied && hw.last_written() == target {
        return true;
    }
    if hw.set(target) {
        rt.hardware_applied = true;
        restore_gamma_ramp(rt);
        destroy_overlay(rt);
        true
    } else {
        let _ = hw.restore();
        rt.hardware = None;
        rt.hardware_retry_at = Some(Instant::now() + Duration::from_secs(30));
        rt.hardware_applied = false;
        false
    }
}

fn restore_runtime(rt: &mut DisplayRuntime) {
    restore_gamma_ramp(rt);
    destroy_overlay(rt);
    restore_hardware(rt);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamma_ramp_dims_and_warms() {
        let orig: Vec<u16> = (0..768).map(|i| ((i % 256) as u16) * 128).collect();
        let normal = build_gamma_ramp(&orig, 0, None);
        assert_eq!(normal, orig);
        let dim = build_gamma_ramp(&orig, 50, None);
        assert!(dim[255] < orig[255]);
        assert!((dim[255] as f64 - orig[255] as f64 * 0.6).abs() < 2.0);
        let warm = build_gamma_ramp(&orig, 0, Some(2000));
        let red = warm[255] as f64 / orig[255] as f64;
        let green = warm[256 + 255] as f64 / orig[256 + 255] as f64;
        let blue = warm[512 + 255] as f64 / orig[512 + 255] as f64;
        assert!(red > 1.0);
        assert!(green < red);
        assert!(blue < green);
        let neutral = build_gamma_ramp(&orig, 0, Some(6500));
        assert_eq!(neutral, orig);
    }

    fn fake_display(device: &str, left: i32, width: i32, height: i32, primary: bool, name: &str) -> DisplayInfo {
        DisplayInfo {
            device_name: device.into(),
            left,
            top: 0,
            width,
            height,
            primary,
            refresh_hz: 60,
            hmonitor: 0,
            friendly_name: name.into(),
        }
    }

    #[test]
    fn sync_displays_adds_updates_and_removes_monitors() {
        let mut mgr = DisplayManager { runtimes: Vec::new(), class_registered: false };
        let d1 = fake_display(r"\\.\DISPLAY1", 0, 2560, 1440, true, "Primary");
        mgr.sync_displays(vec![d1.clone()]);
        assert_eq!(mgr.displays().len(), 1);

        // Hot-plug / power on a second monitor after startup.
        let d2 = fake_display(r"\\.\DISPLAY2", 2560, 1440, 2560, false, "Second");
        mgr.sync_displays(vec![d1.clone(), d2.clone()]);
        let names: Vec<_> = mgr.displays().into_iter().map(|d| d.device_name).collect();
        assert_eq!(names, vec![r"\\.\DISPLAY1", r"\\.\DISPLAY2"]);
        assert_eq!(mgr.displays()[1].friendly_name, "Second");

        // Existing runtimes keep their state across geometry / name updates.
        mgr.runtimes[0].gamma_percent = 42;
        let mut moved = d1.clone();
        moved.width = 1920;
        moved.height = 1080;
        moved.friendly_name = "Renamed".into();
        mgr.sync_displays(vec![moved]);
        assert_eq!(mgr.displays().len(), 1);
        assert_eq!(mgr.runtimes[0].gamma_percent, 42);
        assert_eq!(mgr.displays()[0].width, 1920);
        assert_eq!(mgr.displays()[0].friendly_name, "Renamed");

        // A transient empty enumeration must not wipe the current monitors.
        mgr.sync_displays(Vec::new());
        assert_eq!(mgr.displays().len(), 1);

        // Re-attach: the monitor is re-added to the runtime list.
        mgr.sync_displays(vec![d1, d2]);
        assert_eq!(mgr.displays().len(), 2);
        mgr.restore_all();
    }
}