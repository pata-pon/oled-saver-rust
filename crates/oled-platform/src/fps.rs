use oled_core::{FpsAccumulator, FpsSnapshot, FpsSourceKind};
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Optional FPS provider abstraction.
///
/// Steam has no public FPS API, so frame metrics come from passive sources:
/// - RTSS shared memory (read-only; used when RivaTuner/Afterburner is running)
/// - PresentMon-style ETW helper (planned/bundled as optional tool)
pub trait FpsProvider: Send {
    fn source(&self) -> FpsSourceKind;
    fn poll(&mut self, active_pid: Option<u32>, accumulator: &mut FpsAccumulator) -> bool;
}

pub struct NullFpsProvider;

impl FpsProvider for NullFpsProvider {
    fn source(&self) -> FpsSourceKind {
        FpsSourceKind::None
    }
    fn poll(&mut self, _active_pid: Option<u32>, _accumulator: &mut FpsAccumulator) -> bool {
        false
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn MapViewOfFile(handle: isize, access: u32, off_hi: u32, off_lo: u32, bytes: usize) -> *const c_void;
    fn UnmapViewOfFile(ptr: *const c_void) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}

const FILE_MAP_READ: u32 = 0x0004;

/// Read-only RTSS shared memory reader (`RTSSSharedMemoryV2`).
pub struct RtssProvider {
    view: *const u8,
    mapping: isize,
    last_pid: Option<u32>,
    last_frames: u32,
    last_time: u32,
}

unsafe impl Send for RtssProvider {}

impl RtssProvider {
    pub fn try_open() -> Option<Self> {
        let name: Vec<u16> = "RTSSSharedMemoryV2".encode_utf16().chain(std::iter::once(0)).collect();
        let mapping = unsafe { OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr()) };
        if mapping == 0 {
            return None;
        }
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0) } as *const u8;
        if view.is_null() {
            unsafe { CloseHandle(mapping); }
            return None;
        }
        // Validate signature ('RTSS' = 0x53535452).
        let signature = unsafe { *(view as *const u32) };
        if signature != 0x5353_5452 && signature != 0x5254_5353 {
            unsafe { UnmapViewOfFile(view as *const c_void); CloseHandle(mapping); }
            return None;
        }
        Some(Self {
            view,
            mapping,
            last_pid: None,
            last_frames: 0,
            last_time: 0,
        })
    }

    unsafe fn read_u32(&self, offset: usize) -> u32 {
        *(self.view.add(offset) as *const u32)
    }

    fn sample_pid(&mut self, pid: u32) -> Option<f32> {
        unsafe {
            let entry_size = self.read_u32(8) as usize;
            let arr_offset = self.read_u32(12) as usize;
            let arr_size = self.read_u32(16) as usize;
            if entry_size < 288 || arr_size == 0 || arr_size > 1024 || arr_offset > (16 * 1024 * 1024) {
                return None;
            }
            for i in 0..arr_size as usize {
                let base = arr_offset + i * entry_size;
                if self.read_u32(base) != pid {
                    continue;
                }
                let time0 = self.read_u32(base + 268);
                let time1 = self.read_u32(base + 272);
                let frames = self.read_u32(base + 276);
                let frame_time = self.read_u32(base + 280);
                let _ = (time0, frame_time);
                if time1 == 0 {
                    return None;
                }
                let dt = time1.wrapping_sub(self.last_time);
                let df = frames.wrapping_sub(self.last_frames);
                let first = self.last_pid != Some(pid);
                self.last_pid = Some(pid);
                self.last_frames = frames;
                self.last_time = time1;
                if !first && dt > 0 && dt < 10000 && df > 0 && df < 10000 {
                    let fps = df as f32 * 1000.0 / dt as f32;
                    if fps.is_finite() && fps > 0.5 && fps < 2000.0 {
                        return Some(1000.0 / fps);
                    }
                }
                return None;
            }
        }
        None
    }
}

impl FpsProvider for RtssProvider {
    fn source(&self) -> FpsSourceKind {
        FpsSourceKind::RtssSharedMemory
    }

    fn poll(&mut self, active_pid: Option<u32>, accumulator: &mut FpsAccumulator) -> bool {
        let Some(pid) = active_pid else { return false; };
        if self.last_pid != Some(pid) {
            self.last_pid = Some(pid);
            // Reset delta baseline; first RTSS sample establishes it.
            self.last_frames = 0;
            self.last_time = 0;
            // Force first=true path on next sample by clearing baseline timestamp logic.
            self.last_pid = None;
        }
        if let Some(frame_ms) = self.sample_pid(pid) {
            accumulator.push_frame_time(frame_ms);
            true
        } else {
            let _ = self.last_pid;
            false
        }
    }
}

impl Drop for RtssProvider {
    fn drop(&mut self) {
        if !self.view.is_null() {
            unsafe {
                UnmapViewOfFile(self.view as *const c_void);
                CloseHandle(self.mapping);
            }
        }
    }
}

/// Optional PresentMon CLI ETW capture provider.
///
/// PresentMon captures frame events through its own ETW session and writes CSV
/// rows to a temporary file. Captures are short timed windows, only started while
/// a game is active and the hardware monitor is visible. Without elevation ETW
/// may yield no frames; in that case the provider disables itself after the first
/// empty capture and the app falls back to RTSS/Null without holding any process.
pub struct PresentMonProvider {
    exe: PathBuf,
    csv_path: PathBuf,
    child: Option<Child>,
    pid: Option<u32>,
    read_offset: u64,
    line_buffer: String,
    frame_col: Option<usize>,
    started: Option<Instant>,
    saw_data: bool,
    disabled: bool,
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CAPTURE_SECONDS: u32 = 5;

fn find_presentmon() -> Option<PathBuf> {
    if let Ok(override_path) = std::env::var("OLEDSAVER_PRESENTMON") {
        let trimmed = override_path.trim();
        if trimmed == "0" || trimmed.is_empty() {
            return None;
        }
        let p = PathBuf::from(trimmed);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("PresentMon.exe"));
            candidates.push(dir.join("tools").join("PresentMon.exe"));
            if let Some(root) = dir.parent().and_then(|p| p.parent()) {
                candidates.push(root.join("tools").join("PresentMon.exe"));
            }
            if let Some(parent) = dir.parent() {
                candidates.push(parent.join("tools").join("PresentMon.exe"));
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("tools").join("PresentMon.exe"));
        candidates.push(cwd.join("PresentMon.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn extract_frame_column(header: &str) -> Option<usize> {
    let cleaned = header.trim_start_matches('\u{feff}');
    for (idx, col) in cleaned.split(',').enumerate() {
        let name = col.trim().trim_matches('"');
        if name.eq_ignore_ascii_case("msBetweenPresents") {
            return Some(idx);
        }
    }
    None
}

fn parse_frame_ms(line: &str, col: usize) -> Option<f32> {
    let value = line.split(',').nth(col)?.trim().trim_matches('"');
    let ms: f32 = value.parse().ok()?;
    if ms.is_finite() && ms > 0.05 && ms < 2000.0 {
        Some(ms)
    } else {
        None
    }
}

impl PresentMonProvider {
    pub fn try_new() -> Option<Self> {
        let exe = find_presentmon()?;
        let pid = std::process::id();
        let csv_path = std::env::temp_dir().join(format!("oled-saver-presentmon-{pid}.csv"));
        Some(Self {
            exe,
            csv_path,
            child: None,
            pid: None,
            read_offset: 0,
            line_buffer: String::new(),
            frame_col: None,
            started: None,
            saw_data: false,
            disabled: false,
        })
    }

    fn stop_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.started = None;
    }

    fn reset_capture(&mut self, pid: u32) {
        self.stop_child();
        self.pid = Some(pid);
        self.read_offset = 0;
        self.line_buffer.clear();
        self.frame_col = None;
        self.saw_data = false;
        self.disabled = false;
        let _ = std::fs::remove_file(&self.csv_path);
    }

    fn spawn_capture(&mut self) -> bool {
        if self.disabled {
            return false;
        }
        let Some(pid) = self.pid else { return false; };
        let _ = std::fs::remove_file(&self.csv_path);
        self.read_offset = 0;
        self.line_buffer.clear();
        self.frame_col = None;
        let mut cmd = Command::new(&self.exe);
        cmd.arg("--process_id")
            .arg(pid.to_string())
            .arg("--output_file")
            .arg(&self.csv_path)
            .arg("--no_console_stats")
            .arg("--v1_metrics")
            .arg("--timed")
            .arg(CAPTURE_SECONDS.to_string())
            .arg("--terminate_after_timed")
            .arg("--stop_existing_session")
            .arg("--session_name")
            .arg("OledSaverCapture")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.spawn() {
            Ok(child) => {
                self.child = Some(child);
                self.started = Some(Instant::now());
                true
            }
            Err(_) => {
                self.disabled = true;
                false
            }
        }
    }

    fn drain_csv(&mut self, accumulator: &mut FpsAccumulator) -> bool {
        let mut file = match OpenOptions::new().read(true).open(&self.csv_path) {
            Ok(f) => f,
            Err(_) => return false,
        };
        if file.seek(SeekFrom::Start(self.read_offset)).is_err() {
            return false;
        }
        let mut chunk = String::new();
        if file.read_to_string(&mut chunk).is_err() {
            return false;
        }
        self.read_offset = file.stream_position().unwrap_or(self.read_offset);
        let mut pushed = false;
        self.line_buffer.push_str(&chunk);
        loop {
            let Some(pos) = self.line_buffer.find('\n') else { break; };
            let line = self.line_buffer[..pos].trim().to_string();
            self.line_buffer.drain(..=pos);
            if line.is_empty() {
                continue;
            }
            if self.frame_col.is_none() {
                if let Some(col) = extract_frame_column(&line) {
                    self.frame_col = Some(col);
                }
                continue;
            }
            let col = self.frame_col.unwrap_or(0);
            if let Some(ms) = parse_frame_ms(&line, col) {
                accumulator.push_frame_time(ms);
                self.saw_data = true;
                pushed = true;
            }
        }
        let _ = file.flush();
        pushed
    }
}

impl FpsProvider for PresentMonProvider {
    fn source(&self) -> FpsSourceKind {
        FpsSourceKind::PresentMonEtw
    }

    fn poll(&mut self, active_pid: Option<u32>, accumulator: &mut FpsAccumulator) -> bool {
        if self.disabled {
            return false;
        }
        let Some(pid) = active_pid else {
            self.stop_child();
            self.pid = None;
            return false;
        };
        if self.pid != Some(pid) {
            self.reset_capture(pid);
        }
        let mut pushed = self.drain_csv(accumulator);
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) => {
                    self.child = None;
                    self.started = None;
                    if !self.saw_data {
                        // Capture ended without frames (usually ETW needs elevation).
                        self.disabled = true;
                        let _ = std::fs::remove_file(&self.csv_path);
                        return pushed;
                    }
                    pushed |= self.drain_csv(accumulator);
                    if self.spawn_capture() {
                        pushed |= self.drain_csv(accumulator);
                    }
                }
                Ok(None) => {
                    if !self.saw_data
                        && self.started.map(|t| t.elapsed() > Duration::from_secs(CAPTURE_SECONDS as u64 + 3)).unwrap_or(false)
                    {
                        self.stop_child();
                        self.disabled = true;
                        let _ = std::fs::remove_file(&self.csv_path);
                    }
                }
                Err(_) => {
                    self.stop_child();
                    self.disabled = true;
                }
            }
        } else if self.saw_data {
            if self.spawn_capture() {
                pushed |= self.drain_csv(accumulator);
            }
        } else if self.started.is_none() {
            if self.spawn_capture() {
                pushed |= self.drain_csv(accumulator);
            }
        }
        pushed
    }
}

impl Drop for PresentMonProvider {
    fn drop(&mut self) {
        self.stop_child();
        let _ = std::fs::remove_file(&self.csv_path);
    }
}

pub struct FpsService {
    accumulator: FpsAccumulator,
    provider: Box<dyn FpsProvider>,
}

impl FpsService {
    pub fn new(provider: Box<dyn FpsProvider>) -> Self {
        let source = provider.source();
        Self {
            accumulator: FpsAccumulator::new(480, source),
            provider,
        }
    }

    pub fn auto() -> Self {
        if let Some(rtss) = RtssProvider::try_open() {
            return Self::new(Box::new(rtss));
        }
        if let Some(pm) = PresentMonProvider::try_new() {
            return Self::new(Box::new(pm));
        }
        Self::new(Box::new(NullFpsProvider))
    }

    pub fn poll(&mut self, active_pid: Option<u32>) -> FpsSnapshot {
        let _ = self.provider.poll(active_pid, &mut self.accumulator);
        self.accumulator.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_presentmon_header_and_frame_values() {
        let header = "\u{feff}Application,ProcessID,TimeInSeconds,msBetweenPresents,msInPresentAPI";
        let col = extract_frame_column(header).unwrap();
        assert_eq!(col, 3);
        assert_eq!(parse_frame_ms("game.exe,123,1.234,16.7,0.5", col), Some(16.7));
        assert_eq!(parse_frame_ms("game.exe,123,1.234,0.0,0.5", col), None);
        assert_eq!(parse_frame_ms("game.exe,123,1.234,bad,0.5", col), None);
        assert_eq!(extract_frame_column("Application,ProcessID"), None);
    }
}