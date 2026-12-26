use crate::display;
use crate::steam::SteamLibrary;
use oled_core::{GameContext, GameSessionTracker};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId,
};

#[derive(Clone, Debug, Default)]
pub struct ForegroundInfo {
    pub process_id: u32,
    pub process_name: String,
    pub exe_path: String,
    pub window_title: String,
    pub rect: RECT,
    pub fullscreen: bool,
}

fn foreground_info(displays: &[display::DisplayInfo]) -> Option<ForegroundInfo> {
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32));
        if pid == 0 {
            return None;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return None;
        }
        let title_len = GetWindowTextLengthW(hwnd);
        let mut title_buf = vec![0u16; (title_len.max(0) as usize) + 1];
        let copied = if title_len > 0 {
            GetWindowTextW(hwnd, &mut title_buf) as usize
        } else {
            0
        };
        let window_title = String::from_utf16_lossy(&title_buf[..copied.min(title_buf.len())]);

        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path_buf = [0u16; 1024];
        let mut path_len = path_buf.len() as u32;
        let exe_path = if QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path_buf.as_mut_ptr()),
            &mut path_len,
        )
        .is_ok()
        {
            String::from_utf16_lossy(&path_buf[..path_len as usize])
        } else {
            String::new()
        };
        let _ = CloseHandle(process);

        let process_name = Path::new(&exe_path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let fullscreen = displays.iter().any(|d| d.contains_rect(&rect));
        Some(ForegroundInfo {
            process_id: pid,
            process_name,
            exe_path,
            window_title,
            rect,
            fullscreen,
        })
    }
}

fn is_ignored_process(process_name: &str) -> bool {
    const IGNORED: &[&str] = &[
        "explorer",
        "searchhost",
        "startmenuexperiencehost",
        "shellexperiencehost",
        "lockapp",
        "applicationframehost",
        "textinputhost",
        "steam",
        "steamwebhelper",
        "oled-saver",
        "taskmgr",
    ];
    let lower = process_name.to_ascii_lowercase();
    IGNORED.iter().any(|ignored| *ignored == lower)
}

pub struct GameDetector {
    steam: SteamLibrary,
    tracker: GameSessionTracker,
    displays: Vec<display::DisplayInfo>,
    displays_at: Option<Instant>,
}

impl GameDetector {
    pub fn new() -> Self {
        Self {
            steam: SteamLibrary::discover(),
            tracker: GameSessionTracker::new(),
            displays: Vec::new(),
            displays_at: None,
        }
    }

    /// Display topology changes rarely; refresh it at most every ten seconds
    /// instead of running EnumDisplayMonitors + QueryDisplayConfig on every sample.
    fn refresh_displays(&mut self) {
        let stale = self
            .displays_at
            .map(|t| t.elapsed() >= Duration::from_secs(10))
            .unwrap_or(true);
        if self.displays.is_empty() || stale {
            self.displays = display::enumerate();
            self.displays_at = Some(Instant::now());
        }
    }

    pub fn sample(&mut self) -> GameContext {
        self.refresh_displays();
        let displays = &self.displays;
        let mut context = GameContext::default();
        if let Some(fg) = foreground_info(displays) {
            let center_x = (fg.rect.left + fg.rect.right) / 2;
            let center_y = (fg.rect.top + fg.rect.bottom) / 2;
            let display = displays
                .iter()
                .find(|d| {
                    center_x >= d.left
                        && center_x < d.right()
                        && center_y >= d.top
                        && center_y < d.bottom()
                })
                .or_else(|| displays.iter().find(|d| d.primary))
                .or_else(|| displays.first());
            if let Some(display) = display {
                context.display_refresh_hz = display.refresh_hz;
                context.display_width = display.width as u32;
                context.display_height = display.height as u32;
            }

            context.process_id = fg.process_id;
            context.foreground_process = fg.process_name.clone();
            context.foreground_title = fg.window_title.clone();
            context.foreground_fullscreen = fg.fullscreen;
            context.foreground_left = fg.rect.left;
            context.foreground_top = fg.rect.top;
            context.foreground_right = fg.rect.right;
            context.foreground_bottom = fg.rect.bottom;
            let steam_game = self.steam.find_by_exe(&fg.exe_path).cloned();
            let mut session_key = None;
            if let Some(game) = steam_game {
                context.active = true;
                context.steam = true;
                context.app_id = Some(game.app_id);
                context.name = game.name;
                context.process_name = fg.process_name.clone();
                context.exe_path = fg.exe_path.clone();
                context.window_title = fg.window_title.clone();
                context.fullscreen = fg.fullscreen;
                session_key = Some(format!("steam:{}", game.app_id));
            } else if fg.fullscreen && !is_ignored_process(&fg.process_name) {
                context.active = true;
                context.name = if fg.window_title.trim().is_empty() {
                    fg.process_name.clone()
                } else {
                    fg.window_title.trim().to_owned()
                };
                context.process_name = fg.process_name.clone();
                context.exe_path = fg.exe_path.clone();
                context.window_title = fg.window_title.clone();
                context.fullscreen = true;
                session_key = Some(format!("proc:{}", fg.exe_path.to_ascii_lowercase()));
            }
            context.session_seconds = self.tracker.update(session_key, SystemTime::now());
        } else {
            self.tracker.update(None, SystemTime::now());
            if let Some(display) = displays.iter().find(|d| d.primary).or_else(|| displays.first()) {
                context.display_refresh_hz = display.refresh_hz;
                context.display_width = display.width as u32;
                context.display_height = display.height as u32;
            }
        }
        context
    }
}

impl Default for GameDetector {
    fn default() -> Self {
        Self::new()
    }
}
