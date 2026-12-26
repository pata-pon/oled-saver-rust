use std::collections::HashMap;
use std::mem;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW, ENUM_CURRENT_SETTINGS,
};

#[derive(Clone, Debug, Default)]
pub struct DisplayInfo {
    pub device_name: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub primary: bool,
    pub refresh_hz: u32,
    pub hmonitor: isize,
    pub friendly_name: String,
}

impl DisplayInfo {
    pub fn display_name(&self) -> &str {
        if self.friendly_name.trim().is_empty() {
            &self.device_name
        } else {
            &self.friendly_name
        }
    }

    pub fn right(&self) -> i32 {
        self.left + self.width
    }

    pub fn bottom(&self) -> i32 {
        self.top + self.height
    }

    pub fn contains_rect(&self, r: &RECT) -> bool {
        r.left <= self.left
            && r.top <= self.top
            && r.right >= self.right()
            && r.bottom >= self.bottom()
    }
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<DisplayInfo>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut MONITORINFO).as_bool() {
        let len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..len]);
        let mut refresh = 0u32;
        let wide: Vec<u16> = device_name
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut devmode = DEVMODEW {
            dmSize: mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(
            windows::core::PCWSTR(wide.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut devmode,
        )
        .as_bool()
        {
            refresh = devmode.dmDisplayFrequency;
        }
        list.push(DisplayInfo {
            device_name,
            left: info.monitorInfo.rcMonitor.left,
            top: info.monitorInfo.rcMonitor.top,
            width: info.monitorInfo.rcMonitor.right - info.monitorInfo.rcMonitor.left,
            height: info.monitorInfo.rcMonitor.bottom - info.monitorInfo.rcMonitor.top,
            primary: (info.monitorInfo.dwFlags & 1) != 0,
            refresh_hz: refresh,
            hmonitor: hmonitor.0 as isize,
            friendly_name: String::new(),
        });
    }
    BOOL(1)
}

fn utf16z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

/// Maps GDI device names (e.g. `\\.\DISPLAY1`) to the Windows monitor friendly
/// name (the physical monitor model name) via the display configuration API.
fn query_friendly_names() -> HashMap<String, String> {
    let mut map = HashMap::new();
    unsafe {
        for _attempt in 0..3 {
            let mut path_count = 0u32;
            let mut mode_count = 0u32;
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).is_err() {
                break;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
            let status = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                Some(std::ptr::null_mut()),
            );
            if status.0 == 122 {
                continue;
            }
            if status.0 != 0 {
                break;
            }
            for path in paths.iter().take(path_count as usize) {
                let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
                src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
                src.header.size = mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
                src.header.adapterId = path.sourceInfo.adapterId;
                src.header.id = path.sourceInfo.id;
                if DisplayConfigGetDeviceInfo(&mut src.header) != 0 {
                    continue;
                }
                let gdi = utf16z(&src.viewGdiDeviceName);
                if gdi.is_empty() {
                    continue;
                }
                let mut tgt = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
                tgt.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
                tgt.header.size = mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
                tgt.header.adapterId = path.targetInfo.adapterId;
                tgt.header.id = path.targetInfo.id;
                let friendly = if DisplayConfigGetDeviceInfo(&mut tgt.header) == 0 {
                    utf16z(&tgt.monitorFriendlyDeviceName)
                } else {
                    String::new()
                };
                if !friendly.is_empty() {
                    map.insert(gdi.to_ascii_lowercase(), friendly);
                }
            }
            break;
        }
    }
    map
}

pub fn enumerate() -> Vec<DisplayInfo> {
    let mut monitors: Vec<DisplayInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitor_proc),
            LPARAM((&mut monitors as *mut Vec<DisplayInfo>) as isize),
        );
    }
    let names = query_friendly_names();
    for (index, info) in monitors.iter_mut().enumerate() {
        if let Some(name) = names.get(&info.device_name.to_ascii_lowercase()) {
            info.friendly_name = name.clone();
        }
        if info.friendly_name.trim().is_empty() {
            info.friendly_name = format!("Display {}", index + 1);
        }
    }
    monitors
}

pub fn secondary_displays() -> Vec<DisplayInfo> {
    enumerate().into_iter().filter(|d| !d.primary).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumerates_at_least_one_display() {
        let displays = enumerate();
        println!("displays: {:?}", displays);
        assert!(!displays.is_empty());
        assert!(displays.iter().any(|d| d.primary));
        assert!(displays.iter().all(|d| !d.friendly_name.trim().is_empty()));
    }
}