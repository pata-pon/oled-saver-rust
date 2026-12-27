use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const DEFAULT_CPU_COLOR: &str = "#00E5FF";
pub const DEFAULT_GPU_COLOR: &str = "#FF3BD4";
pub const DEFAULT_MEMORY_COLOR: &str = "#FFB000";
pub const DEFAULT_GPU_MEMORY_COLOR: &str = "#8DFF4F";
pub const DEFAULT_CPU_ICON: &str = "lucide:cpu";
pub const DEFAULT_GPU_ICON: &str = "phosphor:graphics-card";
pub const DEFAULT_MEMORY_ICON: &str = "tabler:memory";
pub const DEFAULT_GPU_MEMORY_ICON: &str = "iconoir:electronics-chip";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HardwareMonitorSettings {
    pub layout: String,
    pub skin: String,
    pub cpu_color: String,
    pub gpu_color: String,
    pub memory_color: String,
    pub gpu_memory_color: String,
    pub cpu_icon: String,
    pub gpu_icon: String,
    pub memory_icon: String,
    pub gpu_memory_icon: String,
    pub show_background_grid: bool,
    pub show_particles: bool,
    pub show_stars: bool,
    pub motion_enabled: bool,
    /// Maximum number of Bauhaus floating objects drifting across the overlay
    /// background. New objects spawn as old ones leave the plane; 0 disables.
    pub max_floating_objects: u32,
}

impl Default for HardwareMonitorSettings {
    fn default() -> Self {
        Self {
            layout: "circle".into(),
            skin: "bauhaus".into(),
            cpu_color: DEFAULT_CPU_COLOR.into(),
            gpu_color: DEFAULT_GPU_COLOR.into(),
            memory_color: DEFAULT_MEMORY_COLOR.into(),
            gpu_memory_color: DEFAULT_GPU_MEMORY_COLOR.into(),
            cpu_icon: DEFAULT_CPU_ICON.into(),
            gpu_icon: DEFAULT_GPU_ICON.into(),
            memory_icon: DEFAULT_MEMORY_ICON.into(),
            gpu_memory_icon: DEFAULT_GPU_MEMORY_ICON.into(),
            show_background_grid: true,
            show_particles: true,
            show_stars: true,
            motion_enabled: true,
            max_floating_objects: 12,
        }
    }
}

impl HardwareMonitorSettings {
    pub fn normalize(&mut self) {
        if !self.layout.eq_ignore_ascii_case("circle") {
            self.layout = "circle".into();
        }
        if !self.skin.eq_ignore_ascii_case("neon") {
            self.skin = "bauhaus".into();
        } else {
            self.skin = "neon".into();
        }
        self.cpu_color = normalize_color(&self.cpu_color, DEFAULT_CPU_COLOR);
        self.gpu_color = normalize_color(&self.gpu_color, DEFAULT_GPU_COLOR);
        self.memory_color = normalize_color(&self.memory_color, DEFAULT_MEMORY_COLOR);
        self.gpu_memory_color = normalize_color(&self.gpu_memory_color, DEFAULT_GPU_MEMORY_COLOR);
        self.cpu_icon = normalize_icon(&self.cpu_icon, DEFAULT_CPU_ICON);
        self.gpu_icon = normalize_icon(&self.gpu_icon, DEFAULT_GPU_ICON);
        self.memory_icon = normalize_icon(&self.memory_icon, DEFAULT_MEMORY_ICON);
        self.gpu_memory_icon = normalize_icon(&self.gpu_memory_icon, DEFAULT_GPU_MEMORY_ICON);
        self.max_floating_objects = self.max_floating_objects.min(32);
    }
}

pub fn normalize_color(value: &str, fallback: &str) -> String {
    let raw = value.trim().trim_start_matches('#');
    if raw.len() == 6 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("#{}", raw.to_ascii_uppercase());
    }
    fallback.to_string()
}

fn normalize_icon(value: &str, fallback: &str) -> String {
    let trimmed = value.trim();
    if let Some((pack, name)) = trimmed.split_once(':') {
        let pack = pack.trim().to_ascii_lowercase();
        let name = name.trim().to_ascii_lowercase();
        if !pack.is_empty() && !name.is_empty() {
            return format!("{pack}:{name}");
        }
    }
    fallback.to_string()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct DisplaySettings {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub mode: String,
    pub extra_dim_percent: u8,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            enabled: true,
            mode: "auto".into(),
            extra_dim_percent: 0,
        }
    }
}

pub const CURRENT_SCHEMA_VERSION: u32 = 2;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub schema_version: u32,
    pub start_with_windows: bool,
    pub start_with_windows_prompted: bool,
    pub dark_mode: bool,
    pub idle_dim: IdleDimSettings,
    pub schedule: ScheduleSettings,
    pub fullscreen_dim_pause_enabled: bool,
    pub break_reminders: BreakReminderSettings,
    pub capture_aware_pause: CaptureAwarePauseSettings,
    pub ambient_light: AmbientLightSettings,
    pub hotkeys: HotkeySettings,
    pub process_profiles: Vec<ProcessProfile>,
    pub hardware_monitor: HardwareMonitorSettings,
    pub screensaver: ScreensaverSettings,
    pub static_care: StaticCareSettings,
    pub panel_care: PanelCareSettings,
    pub displays: Vec<DisplaySettings>,
    /// Weekly GitHub release check (opt-out in Settings).
    pub auto_update_check: bool,
    /// Unix seconds of the last successful update check (0 = never).
    pub last_update_check: u64,
    /// Latest version found by the update check (empty when up to date).
    pub available_update: String,
    /// Release page URL for `available_update`.
    pub available_update_url: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            start_with_windows: false,
            start_with_windows_prompted: true,
            dark_mode: true,
            idle_dim: IdleDimSettings::default(),
            schedule: ScheduleSettings::default(),
            fullscreen_dim_pause_enabled: false,
            break_reminders: BreakReminderSettings::default(),
            capture_aware_pause: CaptureAwarePauseSettings::default(),
            ambient_light: AmbientLightSettings::default(),
            hotkeys: HotkeySettings::default(),
            process_profiles: Vec::new(),
            hardware_monitor: HardwareMonitorSettings::default(),
            screensaver: ScreensaverSettings::default(),
            static_care: StaticCareSettings::default(),
            panel_care: PanelCareSettings::default(),
            displays: Vec::new(),
            auto_update_check: true,
            last_update_check: 0,
            available_update: String::new(),
            available_update_url: String::new(),
        }
    }
}

impl AppSettings {
    pub fn normalize(&mut self) {
        // v1 shipped with fullscreen pause enabled by default, which made extra
        // dimming vanish whenever a fullscreen window (e.g. a browser video)
        // had focus. v2 makes it opt-in and pauses only the display that
        // actually shows the fullscreen window.
        if self.schema_version < 2 {
            self.fullscreen_dim_pause_enabled = false;
        }
        self.schema_version = CURRENT_SCHEMA_VERSION;
        self.available_update = self.available_update.trim().trim_start_matches(['v', 'V']).to_string();
        self.available_update_url = self.available_update_url.trim().to_string();
        self.hardware_monitor.normalize();
        self.screensaver.idle_minutes = self.screensaver.idle_minutes.clamp(1, 240);
        self.idle_dim.idle_minutes = self.idle_dim.idle_minutes.clamp(1, 240);
        self.idle_dim.extra_dim_percent = self.idle_dim.extra_dim_percent.min(100);
        self.schedule.level_percent = self.schedule.level_percent.min(100);
        self.break_reminders.minutes = self.break_reminders.minutes.clamp(5, 180);
        self.ambient_light.normalize();
        self.hotkeys.normalize();
        self.screensaver.normalize();
        self.schedule.normalize();
        self.static_care.normalize();
        self.panel_care.normalize();
        for profile in &mut self.process_profiles {
            profile.level_percent = profile.level_percent.min(100);
            if profile.action.is_empty() { profile.action = "suspend".into(); }
        }
        for display in &mut self.displays {
            display.extra_dim_percent = display.extra_dim_percent.min(100);
            if display.mode.is_empty() {
                display.mode = "auto".into();
            }
            if display.mode != "auto"
                && display.mode != "hardware"
                && display.mode != "gamma"
                && display.mode != "overlay"
                && display.mode != "off"
            {
                display.mode = "auto".into();
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct IdleDimSettings {
    pub enabled: bool,
    pub idle_minutes: u32,
    pub extra_dim_percent: u8,
}
impl Default for IdleDimSettings {
    fn default() -> Self { Self { enabled: false, idle_minutes: 10, extra_dim_percent: 0 } }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreensaverSettings {
    pub enabled: bool,
    pub idle_minutes: u32,
    pub opacity: f64,
    pub speed: f64,
    pub density: f64,
    pub pattern_ids: Vec<String>,
    pub display_ids: Vec<String>,
}
impl Default for ScreensaverSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            idle_minutes: 10,
            opacity: 1.0,
            speed: 1.0,
            density: 1.0,
            pattern_ids: all_patterns(),
            display_ids: Vec::new(),
        }
    }
}
impl ScreensaverSettings {
    pub fn normalize(&mut self) {
        self.idle_minutes = self.idle_minutes.clamp(1, 240);
        if !self.opacity.is_finite() { self.opacity = 1.0; }
        self.opacity = self.opacity.clamp(0.1, 1.0);
        if !self.speed.is_finite() { self.speed = 1.0; }
        self.speed = self.speed.clamp(0.25, 4.0);
        if !self.density.is_finite() { self.density = 1.0; }
        self.density = self.density.clamp(0.25, 4.0);
        self.pattern_ids = normalize_pattern_list(&self.pattern_ids);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptureAwarePauseSettings {
    pub enabled: bool,
    pub pause_on_recording_apps: bool,
}
impl Default for CaptureAwarePauseSettings {
    fn default() -> Self { Self { enabled: false, pause_on_recording_apps: true } }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AmbientLightSettings {
    pub enabled: bool,
    pub sensitivity: f64,
}
impl Default for AmbientLightSettings {
    fn default() -> Self { Self { enabled: false, sensitivity: 1.0 } }
}
impl AmbientLightSettings {
    pub fn normalize(&mut self) {
        if !self.sensitivity.is_finite() { self.sensitivity = 1.0; }
        self.sensitivity = self.sensitivity.clamp(0.25, 4.0);
    }
}

pub const DEFAULT_DIM_DOWN: &str = "Ctrl+Alt+Down";
pub const DEFAULT_DIM_UP: &str = "Ctrl+Alt+Up";
pub const DEFAULT_TOGGLE: &str = "Ctrl+Alt+D";
pub const DEFAULT_RESET: &str = "Ctrl+Alt+Shift+R";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct HotkeySettings {
    pub enabled: bool,
    pub dim_down: String,
    pub dim_up: String,
    pub toggle: String,
    pub reset: String,
}
impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            dim_down: DEFAULT_DIM_DOWN.into(),
            dim_up: DEFAULT_DIM_UP.into(),
            toggle: DEFAULT_TOGGLE.into(),
            reset: DEFAULT_RESET.into(),
        }
    }
}
impl HotkeySettings {
    pub fn normalize(&mut self) {
        if parse_hotkey(&self.dim_down).is_none() { self.dim_down = DEFAULT_DIM_DOWN.into(); }
        if parse_hotkey(&self.dim_up).is_none() { self.dim_up = DEFAULT_DIM_UP.into(); }
        if parse_hotkey(&self.toggle).is_none() { self.toggle = DEFAULT_TOGGLE.into(); }
        if parse_hotkey(&self.reset).is_none() { self.reset = DEFAULT_RESET.into(); }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct StaticCareSettings {
    pub enabled: bool,
    pub idle_minutes: u32,
    pub duration_seconds: u32,
    pub opacity: f64,
    pub pattern: String,
    pub display_ids: Vec<String>,
    pub region_enabled: bool,
    pub region_idle_minutes: u32,
    pub region_duration_seconds: u32,
    pub region_cooldown_minutes: u32,
    pub region_opacity: f64,
}

impl Default for StaticCareSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            idle_minutes: 10,
            duration_seconds: 20,
            opacity: 0.08,
            pattern: "glyphRain".into(),
            display_ids: Vec::new(),
            region_enabled: false,
            region_idle_minutes: 15,
            region_duration_seconds: 8,
            region_cooldown_minutes: 30,
            region_opacity: 0.04,
        }
    }
}

impl StaticCareSettings {
    pub fn normalize(&mut self) {
        self.idle_minutes = self.idle_minutes.clamp(1, 240);
        self.duration_seconds = self.duration_seconds.clamp(5, 300);
        if !self.opacity.is_finite() { self.opacity = 0.08; }
        self.opacity = self.opacity.clamp(0.01, 0.3);
        self.pattern = normalize_pattern(&self.pattern);
        self.region_idle_minutes = self.region_idle_minutes.clamp(1, 240);
        self.region_duration_seconds = self.region_duration_seconds.clamp(5, 300);
        self.region_cooldown_minutes = self.region_cooldown_minutes.clamp(1, 240);
        if !self.region_opacity.is_finite() { self.region_opacity = 0.04; }
        self.region_opacity = self.region_opacity.clamp(0.01, 0.3);
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelCareSettings {
    pub static_session_reminder_enabled: bool,
    pub static_session_reminder_minutes: u32,
    pub refresh_enabled: bool,
    pub refresh_time: String,
    pub refresh_duration_seconds: u32,
    pub refresh_pattern: String,
}

impl Default for PanelCareSettings {
    fn default() -> Self {
        Self {
            static_session_reminder_enabled: true,
            static_session_reminder_minutes: 60,
            refresh_enabled: false,
            refresh_time: "21:00".into(),
            refresh_duration_seconds: 60,
            refresh_pattern: "glyphRain".into(),
        }
    }
}

impl PanelCareSettings {
    pub fn normalize(&mut self) {
        self.static_session_reminder_minutes = self.static_session_reminder_minutes.clamp(10, 360);
        if parse_hhmm(&self.refresh_time).is_none() {
            self.refresh_time = "21:00".into();
        } else {
            let (h, m) = parse_hhmm(&self.refresh_time).unwrap();
            self.refresh_time = format!("{h:02}:{m:02}");
        }
        self.refresh_duration_seconds = self.refresh_duration_seconds.clamp(10, 600);
        self.refresh_pattern = normalize_pattern(&self.refresh_pattern);
    }
}

pub fn all_patterns() -> Vec<String> {
    vec!["glyphRain".into(), "mascot".into(), "fireflies".into(), "aquarium".into()]
}

pub fn normalize_pattern(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "mascot" => "mascot".into(),
        "fireflies" => "fireflies".into(),
        "aquarium" => "aquarium".into(),
        "glyphrain" | "matrix" | "matrixfall" | "matrix-fall" | "monogram" | "starfield" => "glyphRain".into(),
        _ => "glyphRain".into(),
    }
}

pub fn normalize_pattern_list(ids: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    for id in ids {
        let normalized = normalize_pattern(id);
        if !result.iter().any(|existing: &String| existing.eq_ignore_ascii_case(&normalized)) {
            result.push(normalized);
        }
    }
    if result.is_empty() {
        all_patterns()
    } else {
        result
    }
}

pub fn is_capture_process(name: &str) -> bool {
    const CAPTURE: &[&str] = &[
        "obs", "obs64", "camtasia", "snippingtool", "snipandsketch", "zoom", "teams", "discord",
        "screensketch", "screenrec", "bandicam", "fraps",
    ];
    let lower = name.trim().to_ascii_lowercase();
    CAPTURE.iter().any(|item| *item == lower)
}

/// Maps ambient light (lux) to an extra dim percentage. Darker rooms dim more.
pub fn ambient_extra_dim(lux: f32, sensitivity: f64) -> u8 {
    if !lux.is_finite() || lux < 0.0 {
        return 0;
    }
    let sensitivity = if sensitivity.is_finite() { sensitivity.clamp(0.25, 4.0) } else { 1.0 };
    let darkness = 1.0_f64 - (lux as f64 / 300.0).clamp(0.0, 1.0);
    (30.0 * sensitivity * darkness).round().clamp(0.0, 60.0) as u8
}

pub fn parse_hotkey(text: &str) -> Option<(u32, u32)> {
    let mut mods = 0u32;
    let mut key: Option<u32> = None;
    for raw in text.split('+') {
        let token = raw.trim().to_ascii_lowercase();
        if token.is_empty() {
            continue;
        }
        match token.as_str() {
            "ctrl" | "control" => mods |= 0x0002,
            "alt" => mods |= 0x0001,
            "shift" => mods |= 0x0004,
            "win" | "windows" => mods |= 0x0008,
            other => {
                if key.is_some() {
                    return None;
                }
                let vk = match other {
                    "up" => 0x26,
                    "down" => 0x28,
                    "left" => 0x25,
                    "right" => 0x27,
                    "home" => 0x24,
                    "end" => 0x23,
                    "pageup" | "pgup" => 0x21,
                    "pagedown" | "pgdn" => 0x22,
                    "insert" | "ins" => 0x2D,
                    "delete" | "del" => 0x2E,
                    "space" => 0x20,
                    "tab" => 0x09,
                    "enter" | "return" => 0x0D,
                    "esc" | "escape" => 0x1B,
                    s if s.len() == 1 => {
                        let c = s.chars().next()?.to_ascii_uppercase();
                        if c.is_ascii_alphanumeric() { c as u32 } else { return None; }
                    }
                    s if s.starts_with('f') && s.len() <= 3 => {
                        let n: u32 = s[1..].parse().ok()?;
                        if (1..=24).contains(&n) { 0x70 + n - 1 } else { return None; }
                    }
                    _ => return None,
                };
                key = Some(vk);
            }
        }
    }
    Some((mods, key?))
}

pub fn day_of_year(year: u32, month: u32, day: u32) -> u32 {
    const CUM: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let idx = month.saturating_sub(1).min(11) as usize;
    let mut doy = CUM[idx] + day;
    if leap && month > 2 {
        doy += 1;
    }
    doy
}

/// Sunrise and sunset in UTC minutes since midnight for the given day/location.
pub fn sunrise_sunset_utc(day_of_year: u32, latitude: f64, longitude: f64) -> (f64, f64) {
    let rad = std::f64::consts::PI / 180.0;
    let g = std::f64::consts::TAU / 365.0 * (day_of_year.max(1) as f64 - 1.0 + 0.5);
    let decl = 0.006918
        - 0.399912 * g.cos() + 0.070257 * g.sin()
        - 0.006758 * (2.0 * g).cos() + 0.000907 * (2.0 * g).sin()
        - 0.002697 * (3.0 * g).cos() + 0.00148 * (3.0 * g).sin();
    let lat = latitude.clamp(-89.0, 89.0) * rad;
    let cos_ha = (((90.833 * rad).cos() - lat.sin() * decl) / (lat.cos() * decl.cos())).clamp(-1.0, 1.0);
    let ha = cos_ha.acos() / rad;
    let sunrise = 720.0 - 4.0 * longitude - ha * 4.0;
    let sunset = 720.0 - 4.0 * longitude + ha * 4.0;
    if sunrise.is_finite() && sunset.is_finite() {
        (sunrise, sunset)
    } else {
        (360.0, 1080.0)
    }
}

fn ramp_factor(minutes_from_edge: f64, transition: f64) -> f64 {
    if transition <= 0.0 { 1.0 } else { (minutes_from_edge / transition).clamp(0.0, 1.0) }
}

/// Computes the schedule dim level (0..100) with transition ramps.
/// `local_minutes` is minutes since local midnight; for `sunset` mode
/// `utc_offset_minutes` converts the computed UTC event times to local time.
pub fn schedule_level(settings: &ScheduleSettings, local_minutes: u32, doy: u32, utc_offset_minutes: i32) -> u8 {
    if !settings.enabled {
        return 0;
    }
    let level = settings.level_percent.min(100) as f64;
    let transition = settings.transition_minutes.max(1) as f64;
    let now = local_minutes as f64;
    if settings.mode.eq_ignore_ascii_case("sunset") {
        let (sunrise_utc, sunset_utc) = sunrise_sunset_utc(doy, settings.latitude, settings.longitude);
        let offset = utc_offset_minutes as f64;
        let mut sunrise = (sunrise_utc + offset).rem_euclid(1440.0);
        let mut sunset = (sunset_utc + offset).rem_euclid(1440.0);
        // Normalize so sunrise precedes sunset on the local timeline; if the
        // library/location reports the reverse (near-polar wrap), keep night
        // centered on the midnight boundary.
        if sunrise > sunset {
            std::mem::swap(&mut sunrise, &mut sunset);
        }
        let night = now >= sunset || now <= sunrise;
        if !night {
            return 0;
        }
        let since_sunset = if now >= sunset { now - sunset } else { now + 1440.0 - sunset };
        let until_sunrise = if now <= sunrise { sunrise - now } else { now + 1440.0 - sunrise };
        let factor = ramp_factor(since_sunset, transition).min(ramp_factor(until_sunrise, transition));
        return (level * factor).round().clamp(0.0, 100.0) as u8;
    }
    let Some((sh, sm)) = parse_hhmm(&settings.start_time) else { return 0; };
    let Some((eh, em)) = parse_hhmm(&settings.end_time) else { return 0; };
    let start = (sh * 60 + sm) as f64;
    let end = (eh * 60 + em) as f64;
    let day = 1440.0;
    let (active, since_start, until_end) = if start <= end {
        (now >= start && now <= end, now - start, end - now)
    } else {
        let active = now >= start || now <= end;
        let since = if now >= start { now - start } else { now + day - start };
        let until = if now <= end { end - now } else { end + day - now };
        (active, since, until)
    };
    if !active {
        return 0;
    }
    let factor = ramp_factor(since_start, transition).min(ramp_factor(until_end, transition));
    (level * factor).round().clamp(0.0, 100.0) as u8
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ScheduleSettings {
    pub enabled: bool,
    pub mode: String,
    pub start_time: String,
    pub end_time: String,
    pub transition_minutes: u32,
    pub level_percent: u8,
    pub latitude: f64,
    pub longitude: f64,
    pub warmth_enabled: bool,
    pub warmth_k: u32,
}
impl Default for ScheduleSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "fixed".into(),
            start_time: "23:00".into(),
            end_time: "07:00".into(),
            transition_minutes: 45,
            level_percent: 80,
            latitude: 40.0,
            longitude: -74.0,
            warmth_enabled: false,
            warmth_k: 3000,
        }
    }
}
impl ScheduleSettings {
    pub fn normalize(&mut self) {
        if !self.mode.eq_ignore_ascii_case("sunset") { self.mode = "fixed".into(); } else { self.mode = "sunset".into(); }
        if parse_hhmm(&self.start_time).is_none() { self.start_time = "23:00".into(); }
        if parse_hhmm(&self.end_time).is_none() { self.end_time = "07:00".into(); }
        self.transition_minutes = self.transition_minutes.clamp(1, 240);
        self.level_percent = self.level_percent.min(100);
        if !self.latitude.is_finite() { self.latitude = 40.0; }
        self.latitude = self.latitude.clamp(-90.0, 90.0);
        if !self.longitude.is_finite() { self.longitude = -74.0; }
        self.longitude = self.longitude.clamp(-180.0, 180.0);
        self.warmth_k = self.warmth_k.clamp(1500, 6500);
    }
}

pub fn break_reminder_due(elapsed_secs: u64, minutes: u32) -> bool {
    elapsed_secs >= minutes.clamp(5, 180) as u64 * 60
}

pub fn static_session_reminder_due(elapsed_secs: u64, minutes: u32) -> bool {
    elapsed_secs >= minutes.clamp(10, 360) as u64 * 60
}
pub fn gamma_factor(extra_dim_percent: u8) -> f32 {
    1.0 - 0.8 * (extra_dim_percent.min(100) as f32) / 100.0
}

pub fn overlay_alpha(extra_dim_percent: u8) -> u8 {
    (0.8 * extra_dim_percent.min(100) as f32 / 100.0 * 255.0).round().clamp(0.0, 204.0) as u8
}

/// Target monitor brightness for Hardware (DDC/CI / WMI) dimming, using the
/// same 0-80% software-dim fraction as gamma dimming while never going below
/// 1 and staying within the monitor-reported range.
pub fn hardware_target_brightness(baseline: u32, minimum: u32, maximum: u32, extra_dim_percent: u8) -> u32 {
    let pct = extra_dim_percent.min(100) as f64;
    let factor = 1.0 - 0.8 * pct / 100.0;
    let target = ((baseline as f64) * factor).round() as i64;
    let min_v = minimum.max(1) as i64;
    let max_v = maximum.max(minimum.max(1)) as i64;
    target.clamp(min_v, max_v) as u32
}

pub fn parse_hhmm(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim().split(':');
    let h: u32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    if h < 24 && m < 60 { Some((h, m)) } else { None }
}

pub fn schedule_active(settings: &ScheduleSettings, hour: u32, minute: u32) -> bool {
    if !settings.enabled { return false; }
    let Some((sh, sm)) = parse_hhmm(&settings.start_time) else { return false; };
    let Some((eh, em)) = parse_hhmm(&settings.end_time) else { return false; };
    let now = hour * 60 + minute;
    let start = sh * 60 + sm;
    let end = eh * 60 + em;
    if start == end { true }
    else if start < end { now >= start && now < end }
    else { now >= start || now < end }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProcessProfile {
    pub process_name: String,
    pub action: String, // "suspend", "blackout", "forceLevel"
    pub level_percent: u8,
    pub apply_to_all_displays: bool,
}
impl Default for ProcessProfile {
    fn default() -> Self { Self { process_name: String::new(), action: "suspend".into(), level_percent: 50, apply_to_all_displays: true } }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BreakReminderSettings {
    pub enabled: bool,
    pub minutes: u32,
}
impl Default for BreakReminderSettings {
    fn default() -> Self { Self { enabled: false, minutes: 20 } }
}
#[derive(Clone, Debug)]
pub struct SettingsStore {
    pub dir: PathBuf,
}

impl SettingsStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn default_location() -> Self {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join("OledSaver"))
    }

    pub fn file_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    pub fn backup_path(&self) -> PathBuf {
        self.dir.join("settings.json.bak")
    }

    fn read_settings(path: &Path) -> Option<AppSettings> {
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str::<AppSettings>(&text).ok()
    }

    /// Loads the stored settings. Settings live in `%APPDATA%\OledSaver`, which
    /// is independent of the install directory, so they survive reinstalls and
    /// updates. Missing fields fall back to defaults and older schemas are
    /// migrated in `normalize()`. If the main file is unreadable or corrupt the
    /// last good backup (`settings.json.bak`, written on every save) is used.
    pub fn load(&self) -> (AppSettings, Option<String>) {
        let file = self.file_path();
        let backup = self.backup_path();
        if !file.exists() {
            // A missing main file with a backup present means the last save
            // was interrupted (or the file was removed): recover the backup.
            if let Some(mut settings) = Self::read_settings(&backup) {
                settings.normalize();
                return (settings, None);
            }
            let mut settings = AppSettings::default();
            settings.normalize();
            return (settings, None);
        }
        match Self::read_settings(&file) {
            Some(mut settings) => {
                settings.normalize();
                (settings, None)
            }
            None => {
                // Main file corrupt/unreadable: recover from the last backup.
                if let Some(mut settings) = Self::read_settings(&backup) {
                    settings.normalize();
                    return (settings, None);
                }
                let mut settings = AppSettings::default();
                settings.normalize();
                (settings, Some("Could not read settings; defaults loaded".into()))
            }
        }
    }

    pub fn save(&self, settings: &AppSettings) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let mut normalized = settings.clone();
        normalized.normalize();
        let file = self.file_path();
        let backup = self.backup_path();
        if file.exists() {
            let _ = fs::copy(&file, &backup);
        }
        let tmp = self.dir.join("settings.json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&normalized)?)?;
        fs::rename(tmp, &file)?;
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelCareDay {
    pub date: String,
    pub active_seconds: f64,
    pub display_seconds: HashMap<String, f64>,
}

impl Default for PanelCareDay {
    fn default() -> Self {
        Self { date: String::new(), active_seconds: 0.0, display_seconds: HashMap::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelCareState {
    pub days: Vec<PanelCareDay>,
    pub longest_static_seconds: f64,
    pub last_refresh_date: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelCareSummary {
    pub active_hours_this_week: f64,
    pub longest_static_minutes: f64,
    pub care_score: i32,
    pub score_label: String,
    pub last_refresh_date: String,
}

fn date_to_days(date: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

#[derive(Clone, Debug)]
pub struct PanelCareTracker {
    pub state: PanelCareState,
    pub path: PathBuf,
}

impl PanelCareTracker {
    pub fn default_location() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("OledSaver").join("panelcare.json")
    }

    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let state = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<PanelCareState>(&text).ok())
            .unwrap_or_default();
        Self { state, path }
    }

    pub fn save(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.state) {
            let tmp = self.path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(tmp, &self.path);
            }
        }
    }

    pub fn add_active_seconds(&mut self, date: &str, display_ids: &[String], elapsed_seconds: f64, active: bool) {
        if !active || elapsed_seconds <= 0.0 {
            return;
        }
        let day = match self.state.days.iter_mut().find(|d| d.date == date) {
            Some(day) => day,
            None => {
                self.state.days.push(PanelCareDay { date: date.to_string(), ..Default::default() });
                self.state.days.last_mut().unwrap()
            }
        };
        day.active_seconds += elapsed_seconds;
        for id in display_ids {
            *day.display_seconds.entry(id.clone()).or_insert(0.0) += elapsed_seconds;
        }
        self.prune_days();
    }

    pub fn record_static_session(&mut self, seconds: f64) {
        if seconds >= 30.0 && seconds > self.state.longest_static_seconds {
            self.state.longest_static_seconds = seconds;
        }
    }

    pub fn record_refresh(&mut self, date: &str) {
        self.state.last_refresh_date = date.to_string();
    }

    fn prune_days(&mut self) {
        if self.state.days.len() > 90 {
            self.state.days.sort_by(|a, b| b.date.cmp(&a.date));
            self.state.days.truncate(90);
        }
    }

    pub fn summary(&mut self, _panel: &PanelCareSettings, _static: &StaticCareSettings, today: &str) -> PanelCareSummary {
        self.prune_days();
        let today_days = date_to_days(today).unwrap_or(0);
        let mut active_seconds = 0.0;
        for day in &self.state.days {
            if let Some(d) = date_to_days(&day.date) {
                let diff = today_days - d;
                if (0..7).contains(&diff) {
                    active_seconds += day.active_seconds.max(0.0);
                }
            }
        }
        let hours = (active_seconds / 3600.0).clamp(0.0, 168.0);
        let longest_minutes = (self.state.longest_static_seconds / 60.0).clamp(0.0, 1000.0);
        let mut score = 100.0_f64;
        if hours > 56.0 {
            score -= (hours - 56.0) * 0.8;
        }
        if longest_minutes > 60.0 {
            score -= (longest_minutes - 60.0) * 0.5;
        }
        let refreshed_recently = date_to_days(&self.state.last_refresh_date)
            .map(|r| (today_days - r) <= 8)
            .unwrap_or(false);
        if refreshed_recently {
            score += 5.0;
        }
        let care_score = score.round().clamp(0.0, 100.0) as i32;
        let score_label = match care_score {
            0..=39 => "Tired",
            40..=59 => "Watch",
            60..=84 => "Moderate",
            _ => "Healthy",
        };
        PanelCareSummary {
            active_hours_this_week: (hours * 10.0).round() / 10.0,
            longest_static_minutes: longest_minutes.round(),
            care_score,
            score_label: score_label.into(),
            last_refresh_date: self.state.last_refresh_date.clone(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HardwareMetrics {
    pub timestamp: SystemTime,
    pub cpu_load_percent: f32,
    pub gpu_load_percent: Option<f32>,
    pub memory_load_percent: f32,
    pub memory_used_gb: f32,
    pub memory_total_gb: f32,
    pub gpu_memory_used_gb: Option<f32>,
    pub cpu_temperature_c: Option<f32>,
    pub gpu_temperature_c: Option<f32>,
    pub network_rx_bytes_per_sec: f32,
    pub network_tx_bytes_per_sec: f32,
}

impl Default for HardwareMetrics {
    fn default() -> Self {
        Self {
            timestamp: SystemTime::UNIX_EPOCH,
            cpu_load_percent: 0.0,
            gpu_load_percent: None,
            memory_load_percent: 0.0,
            memory_used_gb: 0.0,
            memory_total_gb: 0.0,
            gpu_memory_used_gb: None,
            cpu_temperature_c: None,
            gpu_temperature_c: None,
            network_rx_bytes_per_sec: 0.0,
            network_tx_bytes_per_sec: 0.0,
        }
    }
}

impl HardwareMetrics {
    pub fn with_now(mut self) -> Self {
        self.timestamp = SystemTime::now();
        self
    }
}

#[derive(Clone, Debug)]
pub struct HardwareMonitorHistory {
    samples: VecDeque<HardwareMetrics>,
    capacity: usize,
}

impl Default for HardwareMonitorHistory {
    fn default() -> Self {
        Self::new(120)
    }
}

impl HardwareMonitorHistory {
    pub fn new(capacity: usize) -> Self {
        Self {
            samples: VecDeque::with_capacity(capacity.max(2)),
            capacity: capacity.max(2),
        }
    }

    pub fn push(&mut self, sample: HardwareMetrics) {
        self.samples.push_back(sample);
        while self.samples.len() > self.capacity {
            self.samples.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    pub fn samples(&self) -> &VecDeque<HardwareMetrics> {
        &self.samples
    }

    pub fn latest(&self) -> Option<HardwareMetrics> {
        self.samples.back().copied()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameContext {
    pub active: bool,
    pub steam: bool,
    pub app_id: Option<u32>,
    pub process_id: u32,
    pub foreground_process: String,
    pub foreground_title: String,
    pub foreground_fullscreen: bool,
    pub foreground_left: i32,
    pub foreground_top: i32,
    pub foreground_right: i32,
    pub foreground_bottom: i32,
    pub name: String,
    pub process_name: String,
    pub exe_path: String,
    pub window_title: String,
    pub fullscreen: bool,
    pub session_seconds: u64,
    pub display_refresh_hz: u32,
    pub display_width: u32,
    pub display_height: u32,
    pub hdr: bool,
}

#[derive(Clone, Debug)]
pub struct GameSessionTracker {
    current_key: Option<String>,
    started_at: Option<SystemTime>,
}

impl Default for GameSessionTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl GameSessionTracker {
    pub fn new() -> Self {
        Self {
            current_key: None,
            started_at: None,
        }
    }

    /// Updates session tracking. `key` identifies the active game; None ends the session.
    pub fn update(&mut self, key: Option<String>, now: SystemTime) -> u64 {
        match (&key, &self.current_key) {
            (Some(k), Some(cur)) if k == cur => {
                self.started_at
                    .and_then(|s| now.duration_since(s).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            }
            (Some(k), _) => {
                self.current_key = Some(k.clone());
                self.started_at = Some(now);
                0
            }
            (None, _) => {
                self.current_key = None;
                self.started_at = None;
                0
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FpsSourceKind {
    None,
    RtssSharedMemory,
    PresentMonEtw,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FpsSnapshot {
    pub available: bool,
    pub source: FpsSourceKind,
    pub average_fps: f32,
    pub low_1_percent_fps: f32,
    pub low_0_1_percent_fps: f32,
    pub frame_time_ms: f32,
}

impl Default for FpsSnapshot {
    fn default() -> Self {
        Self {
            available: false,
            source: FpsSourceKind::None,
            average_fps: 0.0,
            low_1_percent_fps: 0.0,
            low_0_1_percent_fps: 0.0,
            frame_time_ms: 0.0,
        }
    }
}

/// Rolling frame-time accumulator for optional FPS providers (RTSS / PresentMon ETW).
#[derive(Clone, Debug)]
pub struct FpsAccumulator {
    frame_times_ms: VecDeque<f32>,
    capacity: usize,
    source: FpsSourceKind,
}

impl FpsAccumulator {
    pub fn new(capacity: usize, source: FpsSourceKind) -> Self {
        Self {
            frame_times_ms: VecDeque::with_capacity(capacity.max(2)),
            capacity: capacity.max(2),
            source,
        }
    }

    pub fn push_frame_time(&mut self, frame_time_ms: f32) {
        if frame_time_ms.is_finite() && frame_time_ms > 0.0 {
            self.frame_times_ms.push_back(frame_time_ms);
            while self.frame_times_ms.len() > self.capacity {
                self.frame_times_ms.pop_front();
            }
        }
    }

    pub fn clear(&mut self) {
        self.frame_times_ms.clear();
    }

    pub fn snapshot(&self) -> FpsSnapshot {
        if self.frame_times_ms.len() < 2 {
            return FpsSnapshot {
                source: self.source,
                ..Default::default()
            };
        }
        let values: Vec<f32> = self.frame_times_ms.iter().copied().collect();
        let avg = values.iter().sum::<f32>() / values.len() as f32;
        let mut sorted = values.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let low_1 = percentile_low_fps(&sorted, 0.99);
        let low_01 = percentile_low_fps(&sorted, 0.999);
        FpsSnapshot {
            available: true,
            source: self.source,
            average_fps: 1000.0 / avg.max(0.001),
            low_1_percent_fps: low_1,
            low_0_1_percent_fps: low_01,
            frame_time_ms: avg,
        }
    }
}

fn percentile_low_fps(sorted_frame_times_ms: &[f32], percentile: f32) -> f32 {
    if sorted_frame_times_ms.is_empty() {
        return 0.0;
    }
    let idx = ((sorted_frame_times_ms.len() as f32 - 1.0) * percentile)
        .round()
        .clamp(0.0, sorted_frame_times_ms.len() as f32 - 1.0) as usize;
    1000.0 / sorted_frame_times_ms[idx].max(0.001)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_defaults_and_normalization() {
        let mut hw = HardwareMonitorSettings::default();
        assert_eq!(hw.cpu_color, "#00E5FF");
        assert!(hw.show_stars);
        assert_eq!(hw.max_floating_objects, 12);
        hw.max_floating_objects = 99;
        hw.cpu_color = "ff00aa".into();
        hw.gpu_color = "bad".into();
        hw.cpu_icon = " Lucide:CPU ".into();
        hw.memory_icon = "broken".into();
        hw.layout = "grid".into();
        hw.normalize();
        assert_eq!(hw.cpu_color, "#FF00AA");
        assert_eq!(hw.gpu_color, DEFAULT_GPU_COLOR);
        assert_eq!(hw.cpu_icon, "lucide:cpu");
        assert_eq!(hw.memory_icon, DEFAULT_MEMORY_ICON);
        assert_eq!(hw.layout, "circle");
        assert_eq!(hw.max_floating_objects, 32);
    }

    #[test]
    fn fullscreen_pause_defaults_off_and_v1_settings_migrate() {
        let fresh = AppSettings::default();
        assert!(!fresh.fullscreen_dim_pause_enabled);
        assert_eq!(fresh.schema_version, CURRENT_SCHEMA_VERSION);

        // Legacy file written by v2.0.0 (schema 1, fullscreen pause default on).
        let mut legacy: AppSettings =
            serde_json::from_str(r#"{"schemaVersion":1,"fullscreenDimPauseEnabled":true}"#).unwrap();
        assert!(legacy.fullscreen_dim_pause_enabled);
        legacy.normalize();
        assert!(!legacy.fullscreen_dim_pause_enabled);
        assert_eq!(legacy.schema_version, CURRENT_SCHEMA_VERSION);

        // Once migrated, an explicit opt-in is preserved across reloads.
        let mut opted_in: AppSettings =
            serde_json::from_str(r#"{"schemaVersion":2,"fullscreenDimPauseEnabled":true}"#).unwrap();
        opted_in.normalize();
        assert!(opted_in.fullscreen_dim_pause_enabled);
        assert_eq!(opted_in.schema_version, CURRENT_SCHEMA_VERSION);
    }

    #[test]
    fn update_check_settings_default_and_roundtrip() {
        let fresh = AppSettings::default();
        assert!(fresh.auto_update_check);
        assert_eq!(fresh.last_update_check, 0);
        assert!(fresh.available_update.is_empty());
        assert!(fresh.available_update_url.is_empty());

        // Settings saved before this feature existed load with auto-check on.
        let mut old: AppSettings = serde_json::from_str(r#"{"schemaVersion":2,"displays":[]}"#).unwrap();
        old.normalize();
        assert!(old.auto_update_check);
        old.auto_update_check = false;
        old.last_update_check = 1_700_000_000;
        old.available_update = "v2.1.0".into();
        old.available_update_url = " https://example.invalid/release ".into();
        let json = serde_json::to_string(&old).unwrap();
        let mut back: AppSettings = serde_json::from_str(&json).unwrap();
        back.normalize();
        assert!(!back.auto_update_check);
        assert_eq!(back.last_update_check, 1_700_000_000);
        assert_eq!(back.available_update, "2.1.0");
        assert_eq!(back.available_update_url, "https://example.invalid/release");
    }

    #[test]
    fn settings_store_roundtrip_and_repair() {
        let dir = std::env::temp_dir().join(format!(
            "oled-rust-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let store = SettingsStore::new(&dir);
        let mut settings = AppSettings::default();
        settings.hardware_monitor.cpu_color = "#112233".into();
        settings.hardware_monitor.show_stars = false;
        store.save(&settings).unwrap();
        let (loaded, warning) = store.load();
        assert!(warning.is_none());
        assert_eq!(loaded.hardware_monitor.cpu_color, "#112233");
        assert!(!loaded.hardware_monitor.show_stars);
        fs::write(store.file_path(), "{not json").unwrap();
        let (repaired, warning) = store.load();
        assert!(warning.is_some());
        assert_eq!(repaired.hardware_monitor.cpu_color, "#00E5FF");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_store_recovers_previous_settings_when_main_file_is_damaged_or_missing() {
        let dir = std::env::temp_dir().join(format!(
            "oled-rust-bak-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let store = SettingsStore::new(&dir);
        let mut first = AppSettings::default();
        first.hardware_monitor.cpu_color = "#112233".into();
        first.displays.push(DisplaySettings {
            id: r"\\.\DISPLAY1".into(),
            name: "Panel A".into(),
            enabled: true,
            mode: "auto".into(),
            extra_dim_percent: 42,
        });
        store.save(&first).unwrap();
        // Second save rotates the first file into settings.json.bak.
        let mut second = first.clone();
        second.hardware_monitor.cpu_color = "#445566".into();
        store.save(&second).unwrap();
        assert!(store.backup_path().exists());

        // Corrupt main file -> previous backup is restored without a warning.
        fs::write(store.file_path(), "{broken").unwrap();
        let (recovered, warning) = store.load();
        assert!(warning.is_none());
        assert_eq!(recovered.hardware_monitor.cpu_color, "#112233");
        assert_eq!(recovered.displays[0].extra_dim_percent, 42);

        // Interrupted save left no main file -> backup is still recovered.
        fs::remove_file(store.file_path()).unwrap();
        let (recovered2, warning2) = store.load();
        assert!(warning2.is_none());
        assert_eq!(recovered2.hardware_monitor.cpu_color, "#112233");
        assert_eq!(recovered2.displays[0].name, "Panel A");

        // Both files unusable -> defaults with warning.
        fs::write(store.file_path(), "nope").unwrap();
        fs::write(store.backup_path(), "also nope").unwrap();
        let (defaults, warning3) = store.load();
        assert!(warning3.is_some());
        assert_eq!(defaults.hardware_monitor.cpu_color, "#00E5FF");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn screensaver_settings_normalize_and_roundtrip() {
        let mut settings = AppSettings::default();
        assert!(!settings.screensaver.enabled);
        assert_eq!(settings.screensaver.idle_minutes, 10);
        settings.screensaver.enabled = true;
        settings.screensaver.idle_minutes = 0;
        settings.normalize();
        assert_eq!(settings.screensaver.idle_minutes, 1);
        let json = serde_json::to_string(&settings).unwrap();
        let parsed: AppSettings = serde_json::from_str(&json).unwrap();
        assert!(parsed.screensaver.enabled);
        assert_eq!(parsed.screensaver.idle_minutes, 1);
    }

    #[test]
    fn history_keeps_newest_samples() {
        let mut history = HardwareMonitorHistory::new(3);
        for i in 0..5 {
            history.push(HardwareMetrics {
                cpu_load_percent: (i * 10) as f32,
                ..Default::default()
            });
        }
        assert_eq!(history.samples().len(), 3);
        assert_eq!(history.latest().unwrap().cpu_load_percent, 40.0);
        let values: Vec<f32> = history.samples().iter().map(|s| s.cpu_load_percent).collect();
        assert_eq!(values, vec![20.0, 30.0, 40.0]);
    }

    #[test]
    fn game_session_tracks_changes() {
        let start = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
        let mut tracker = GameSessionTracker::new();
        assert_eq!(tracker.update(Some("steam:10".into()), start), 0);
        assert_eq!(
            tracker.update(Some("steam:10".into()), start + std::time::Duration::from_secs(42)),
            42
        );
        assert_eq!(
            tracker.update(Some("steam:20".into()), start + std::time::Duration::from_secs(50)),
            0
        );
        assert_eq!(tracker.update(None, start), 0);
    }

    #[test]
    fn fps_accumulator_reports_average_and_lows() {
        let mut acc = FpsAccumulator::new(100, FpsSourceKind::RtssSharedMemory);
        for _ in 0..90 {
            acc.push_frame_time(10.0); // 100 fps
        }
        for _ in 0..10 {
            acc.push_frame_time(25.0); // 40 fps
        }
        let snap = acc.snapshot();
        assert!(snap.available);
        assert_eq!(snap.source, FpsSourceKind::RtssSharedMemory);
        assert!((snap.average_fps - 1000.0 / 11.5).abs() < 0.5);
        assert!(snap.low_1_percent_fps < 50.0);
        assert!(snap.low_0_1_percent_fps < 50.0);
    }

    #[test]
    fn dimming_policy_and_schedule_work() {
        assert!((gamma_factor(0) - 1.0).abs() < 1e-6);
        assert!((gamma_factor(50) - 0.6).abs() < 1e-6);
        assert!((gamma_factor(100) - 0.2).abs() < 1e-6);
        assert_eq!(overlay_alpha(0), 0);
        assert_eq!(overlay_alpha(100), 204);
        assert_eq!(overlay_alpha(250), 204);
        assert_eq!(hardware_target_brightness(100, 0, 100, 0), 100);
        assert_eq!(hardware_target_brightness(100, 0, 100, 50), 60);
        assert_eq!(hardware_target_brightness(100, 0, 100, 100), 20);
        assert_eq!(hardware_target_brightness(50, 10, 100, 100), 10);
        assert_eq!(hardware_target_brightness(0, 0, 100, 50), 1);
        assert_eq!(hardware_target_brightness(500, 1, 400, 0), 400);
        let mut s = ScheduleSettings::default();
        assert!(!schedule_active(&s, 23, 30));
        s.enabled = true;
        assert!(schedule_active(&s, 23, 30));
        assert!(!schedule_active(&s, 12, 0));
        assert!(schedule_active(&s, 6, 59));
        assert!(!schedule_active(&s, 7, 0));
        s.start_time = "08:00".into(); s.end_time = "17:00".into();
        assert!(schedule_active(&s, 12, 0));
        assert!(!schedule_active(&s, 18, 0));
    }
}
#[cfg(test)]
mod care_tests {
    use super::*;

    #[test]
    fn static_and_panel_care_settings_normalize() {
        let mut s = AppSettings::default();
        s.static_care.idle_minutes = 0;
        s.static_care.duration_seconds = 9999;
        s.static_care.opacity = 0.9;
        s.static_care.pattern = "matrix".into();
        s.static_care.region_cooldown_minutes = 0;
        s.panel_care.refresh_time = "bad".into();
        s.panel_care.refresh_duration_seconds = 1;
        s.panel_care.static_session_reminder_minutes = 1;
        s.normalize();
        assert_eq!(s.static_care.idle_minutes, 1);
        assert_eq!(s.static_care.duration_seconds, 300);
        assert!((s.static_care.opacity - 0.3).abs() < 1e-9);
        assert_eq!(s.static_care.pattern, "glyphRain");
        assert_eq!(s.static_care.region_cooldown_minutes, 1);
        assert_eq!(s.panel_care.refresh_time, "21:00");
        assert_eq!(s.panel_care.refresh_duration_seconds, 10);
        assert_eq!(s.panel_care.static_session_reminder_minutes, 10);
    }

    #[test]
    fn panel_care_tracker_summary_and_roundtrip() {
        let mut tracker = PanelCareTracker::new(std::env::temp_dir().join("oled-core-panelcare-test.json"));
        tracker.state = PanelCareState::default();
        let today = "2026-12-25";
        tracker.add_active_seconds(today, &["DISPLAY1".into()], 3600.0, true);
        tracker.add_active_seconds("2026-12-20", &["DISPLAY1".into()], 3600.0, true);
        tracker.add_active_seconds("2026-12-01", &[], 50000.0, true); // outside 7 days
        tracker.add_active_seconds(today, &[], 100.0, false); // inactive ignored
        tracker.record_static_session(7200.0);
        tracker.record_static_session(10.0);
        assert_eq!(tracker.state.longest_static_seconds, 7200.0);
        let s = tracker.summary(&PanelCareSettings::default(), &StaticCareSettings::default(), today);
        assert!((s.active_hours_this_week - 2.0).abs() < 1e-6);
        assert!((s.longest_static_minutes - 120.0).abs() < 1e-6);
        // 120 min static => -30; 2h active => no deduction => 70 Moderate
        assert_eq!(s.care_score, 70);
        assert_eq!(s.score_label, "Moderate");
        tracker.record_refresh(today);
        let s2 = tracker.summary(&PanelCareSettings::default(), &StaticCareSettings::default(), today);
        assert_eq!(s2.care_score, 75);
        assert!(!break_reminder_due(299, 5));
        assert!(break_reminder_due(300, 5));
        assert!(break_reminder_due(300, 1));
        assert!(!break_reminder_due(300, 180));
        assert!(static_session_reminder_due(600, 10));
        assert!(!static_session_reminder_due(599, 10));
        let path = tracker.path.clone();
        tracker.save();
        let loaded = PanelCareTracker::new(&path);
        assert_eq!(loaded.state, tracker.state);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn schedule_modes_transitions_and_warmth() {
        let mut s = ScheduleSettings::default();
        s.enabled = true;
        s.start_time = "22:00".into();
        s.end_time = "06:00".into();
        s.level_percent = 80;
        s.transition_minutes = 30;
        assert_eq!(schedule_level(&s, 21 * 60, 1, 0), 0);
        assert_eq!(schedule_level(&s, 22 * 60 + 15, 1, 0), 40);
        assert_eq!(schedule_level(&s, 23 * 60 + 30, 1, 0), 80);
        assert_eq!(schedule_level(&s, 5 * 60 + 45, 1, 0), 40);
        assert_eq!(schedule_level(&s, 12 * 60, 1, 0), 0);
        s.mode = "sunset".into();
        s.latitude = 40.0;
        s.longitude = -74.0;
        let (sr, ss) = sunrise_sunset_utc(172, s.latitude, s.longitude);
        assert!(sr.is_finite() && ss.is_finite());
        assert!(ss > sr);
        // At local midnight deep night -> full level; midday -> zero.
        let midnight = schedule_level(&s, 0, 172, -300);
        assert_eq!(midnight, 80);
        let noon = schedule_level(&s, 12 * 60, 172, -300);
        assert_eq!(noon, 0);
    }

    #[test]
    fn hotkeys_ambient_capture_and_patterns() {
        assert_eq!(parse_hotkey("Ctrl+Alt+Down"), Some((3, 0x28)));
        assert_eq!(parse_hotkey("Ctrl+Alt+Shift+R"), Some((7, b'R' as u32)));
        assert_eq!(parse_hotkey("Ctrl+Alt+D"), Some((3, b'D' as u32)));
        assert_eq!(parse_hotkey("Ctrl+Shift+F5"), Some((6, 0x74)));
        assert_eq!(parse_hotkey("Hyper+X"), None);
        assert_eq!(parse_hotkey(""), None);
        assert_eq!(ambient_extra_dim(0.0, 1.0), 30);
        assert_eq!(ambient_extra_dim(300.0, 1.0), 0);
        assert_eq!(ambient_extra_dim(0.0, 2.0), 60);
        assert!(is_capture_process("obs64"));
        assert!(is_capture_process("OBS"));
        assert!(!is_capture_process("firefox"));
        assert_eq!(normalize_pattern("starfield"), "glyphRain");
        assert_eq!(normalize_pattern("Mascot"), "mascot");
        let mut sc = AppSettings::default();
        sc.screensaver.pattern_ids = vec!["Fireflies".into(), "fireflies".into(), "bogus".into()];
        sc.screensaver.opacity = 5.0;
        sc.screensaver.normalize();
        assert_eq!(sc.screensaver.pattern_ids, vec!["fireflies".to_string(), "glyphRain".to_string()]);
        assert_eq!(sc.screensaver.opacity, 1.0);
        sc.screensaver.pattern_ids.clear();
        sc.screensaver.normalize();
        assert_eq!(sc.screensaver.pattern_ids.len(), 4);
        sc.hotkeys.dim_down = "bad+x+y".into();
        sc.hotkeys.normalize();
        assert_eq!(sc.hotkeys.dim_down, DEFAULT_DIM_DOWN);
        assert_eq!(day_of_year(2024, 12, 31), 366);
        assert_eq!(day_of_year(2025, 12, 31), 365);
    }}
