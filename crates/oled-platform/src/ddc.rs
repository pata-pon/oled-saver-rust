//! DDC/CI hardware brightness channel using Windows low-level monitor APIs.
//!
//! Opens physical monitors from a display's `HMONITOR`, probes monitor
//! capabilities, reads/writes VCP 0x10 (luminance) via `GetMonitorBrightness` /
//! `SetMonitorBrightness` with raw VCP fallback, verifies write readback and
//! restores the captured baseline on exit or recovery.

use crate::display::{self, DisplayInfo};
use std::time::Duration;

#[repr(C)]
#[derive(Clone, Copy)]
struct PhysicalMonitor {
    handle: isize,
    description: [u16; 128],
}

impl PhysicalMonitor {
    const ZERO: Self = Self { handle: 0, description: [0; 128] };
}

#[link(name = "dxva2")]
extern "system" {
    fn GetNumberOfPhysicalMonitorsFromHMONITOR(hmonitor: isize, count: *mut u32) -> i32;
    fn GetPhysicalMonitorsFromHMONITOR(hmonitor: isize, size: u32, monitors: *mut PhysicalMonitor) -> i32;
    fn DestroyPhysicalMonitor(handle: isize) -> i32;
    fn GetMonitorBrightness(handle: isize, minimum: *mut u32, current: *mut u32, maximum: *mut u32) -> i32;
    fn SetMonitorBrightness(handle: isize, value: u32) -> i32;
    fn GetVCPFeatureAndVCPFeatureReply(
        handle: isize,
        code: u8,
        vcp_type: *mut u32,
        current: *mut u32,
        maximum: *mut u32,
    ) -> i32;
    fn SetVCPFeature(handle: isize, code: u8, value: u32) -> i32;
    fn GetCapabilitiesStringLength(handle: isize, len: *mut u32) -> i32;
    fn CapabilitiesRequestAndCapabilitiesReply(handle: isize, reply: *mut u8, len: u32) -> i32;
}

const VCP_BRIGHTNESS: u8 = 0x10;

/// Parses a monitor capabilities string and reports whether VCP `code` is
/// advertised in the `vcp(...)` section. Returns `None` when no vcp section
/// exists (some monitors don't implement the capabilities string).
pub fn capabilities_support_vcp(caps: &str, code: u8) -> Option<bool> {
    let lower = caps.to_ascii_lowercase();
    let start = lower.find("vcp(")? + 4;
    let rest = &caps[start..];
    let mut depth = 1i32;
    let mut end = rest.len();
    for (idx, ch) in rest.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = idx;
                    break;
                }
            }
            _ => {}
        }
    }
    let section = &rest[..end];
    let target = format!("{:02x}", code);
    let target_short = format!("{:x}", code);
    for token in section.split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == '[' || c == ']') {
        let t = token.trim().trim_start_matches("0x").to_ascii_lowercase();
        if t == target || t == target_short {
            return Some(true);
        }
    }
    Some(false)
}

fn probe_capabilities(handle: isize) -> Option<String> {
    unsafe {
        let mut len = 0u32;
        if GetCapabilitiesStringLength(handle, &mut len) == 0 || len == 0 || len > 65535 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        if CapabilitiesRequestAndCapabilitiesReply(handle, buf.as_mut_ptr(), len) == 0 {
            return None;
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..end]).into_owned())
    }
}

fn read_bounds(handle: isize) -> Option<(u32, u32, u32)> {
    unsafe {
        let (mut min_v, mut cur_v, mut max_v) = (0u32, 0u32, 0u32);
        if GetMonitorBrightness(handle, &mut min_v, &mut cur_v, &mut max_v) != 0 && max_v > 0 && max_v >= min_v {
            return Some((min_v, cur_v, max_v));
        }
        let (mut vcp_type, mut cur, mut max) = (0u32, 0u32, 0u32);
        if GetVCPFeatureAndVCPFeatureReply(handle, VCP_BRIGHTNESS, &mut vcp_type, &mut cur, &mut max) != 0 && max > 0 {
            return Some((1, cur, max));
        }
        None
    }
}

pub struct DdcChannel {
    handles: Vec<isize>,
    handle: isize,
    minimum: u32,
    maximum: u32,
    baseline: u32,
    last_written: u32,
    capabilities: Option<String>,
}

impl DdcChannel {
    /// Opens the first physical monitor behind `hmonitor` and verifies that
    /// hardware brightness (VCP 0x10) can be read.
    pub fn open(hmonitor: isize) -> Result<Self, String> {
        if hmonitor == 0 {
            return Err("display has no native monitor handle".into());
        }
        unsafe {
            let mut count = 0u32;
            if GetNumberOfPhysicalMonitorsFromHMONITOR(hmonitor, &mut count) == 0 || count == 0 {
                return Err("no physical monitor reported for display".into());
            }
            let count = count.min(16);
            let mut monitors = vec![PhysicalMonitor::ZERO; count as usize];
            if GetPhysicalMonitorsFromHMONITOR(hmonitor, count, monitors.as_mut_ptr()) == 0 {
                return Err("GetPhysicalMonitorsFromHMONITOR failed".into());
            }
            // Some drivers return a null physical-monitor value even though
            // the count/array call succeeded and brightness APIs work; keep it
            // and let the capability read below be the source of truth.
            let handles: Vec<isize> = monitors.iter().map(|m| m.handle).collect();
            let handle = monitors[0].handle;
            let capabilities = probe_capabilities(handle);
            if let Some(caps) = &capabilities {
                if capabilities_support_vcp(caps, VCP_BRIGHTNESS) == Some(false) {
                    // Keep going: some firmware reports incomplete capability
                    // strings even though VCP 0x10 works; the read is definitive.
                }
            }
            let Some((min_v, cur_v, max_v)) = read_bounds(handle) else {
                for h in &handles {
                    if *h != 0 {
                        DestroyPhysicalMonitor(*h);
                    }
                }
                return Err("DDC/CI brightness read failed (VCP 0x10)".into());
            };
            Ok(Self {
                handles,
                handle,
                minimum: min_v,
                maximum: max_v.max(min_v.saturating_add(1)),
                baseline: cur_v.clamp(min_v, max_v.max(min_v)),
                last_written: cur_v,
                capabilities,
            })
        }
    }

    pub fn open_for_display(info: &DisplayInfo) -> Result<Self, String> {
        Self::open(info.hmonitor)
    }

    pub fn open_for_device_name(device_name: &str) -> Option<Self> {
        let info = display::enumerate()
            .into_iter()
            .find(|d| d.device_name.eq_ignore_ascii_case(device_name))?;
        Self::open_for_display(&info).ok()
    }

    pub fn minimum(&self) -> u32 {
        self.minimum
    }

    pub fn maximum(&self) -> u32 {
        self.maximum
    }

    pub fn baseline(&self) -> u32 {
        self.baseline
    }

    pub fn last_written(&self) -> u32 {
        self.last_written
    }

    pub fn capabilities(&self) -> Option<&str> {
        self.capabilities.as_deref()
    }

    /// Reads the current brightness value from the monitor.
    pub fn current(&self) -> Option<u32> {
        read_bounds(self.handle).map(|(_, cur, _)| cur)
    }

    /// Writes brightness (clamped to monitor range), then verifies by readback.
    pub fn set(&mut self, value: u32) -> bool {
        let target = value.clamp(self.minimum.max(1), self.maximum.max(self.minimum.max(1)));
        let wrote = unsafe {
            if SetMonitorBrightness(self.handle, target) != 0 {
                true
            } else {
                SetVCPFeature(self.handle, VCP_BRIGHTNESS, target) != 0
            }
        };
        if !wrote {
            return false;
        }
        std::thread::sleep(Duration::from_millis(45));
        if let Some(current) = self.current() {
            self.last_written = current;
            (current as i64 - target as i64).abs() <= 2
        } else {
            self.last_written = target;
            true
        }
    }

    /// Restores baseline unless brightness was changed externally since our
    /// last write (then it is left alone, mirroring the original app).
    pub fn restore(&mut self) -> bool {
        let Some(current) = self.current() else { return false; };
        if (current as i64 - self.last_written as i64).abs() > 2 {
            return true;
        }
        if current == self.baseline {
            return true;
        }
        self.set(self.baseline)
    }

    /// Used by startup recovery to restore a baseline saved in recovery.json.
    pub fn restore_pending(&mut self, baseline: u32, last_written: u32) -> bool {
        let Some(current) = self.current() else { return false; };
        if (current as i64 - last_written as i64).abs() > 2 {
            return true;
        }
        if current == baseline {
            return true;
        }
        self.baseline = baseline;
        self.set(baseline)
    }
}

impl Drop for DdcChannel {
    fn drop(&mut self) {
        for h in &self.handles {
            if *h != 0 {
                unsafe {
                    DestroyPhysicalMonitor(*h);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_capabilities_vcp_support() {
        let caps = "(prot(monitor)type(lcd)cmds(01 02 03)vcp(02 04 10 12 14(01 05 08) 60(01 03)))";
        assert_eq!(capabilities_support_vcp(caps, 0x10), Some(true));
        assert_eq!(capabilities_support_vcp(caps, 0x12), Some(true));
        assert_eq!(capabilities_support_vcp(caps, 0x60), Some(true));
        assert_eq!(capabilities_support_vcp(caps, 0xAA), Some(false));
        assert_eq!(capabilities_support_vcp("(prot(monitor))", 0x10), None);
        assert_eq!(capabilities_support_vcp("vcp(0x10 0x12)", 0x10), Some(true));
    }

    #[test]
    fn ddc_probe_is_safe_on_this_machine() {
        let displays = display::enumerate();
        assert!(!displays.is_empty());
        let mut available = 0;
        for d in &displays {
            match DdcChannel::open_for_display(d) {
                Ok(channel) => {
                    available += 1;
                    assert!(channel.maximum() >= channel.minimum());
                    println!(
                        "DDC {}: min={} max={} baseline={} caps={:?}",
                        d.device_name,
                        channel.minimum(),
                        channel.maximum(),
                        channel.baseline(),
                        channel.capabilities().map(|c| c.len())
                    );
                }
                Err(err) => println!("DDC {} unavailable: {}", d.device_name, err),
            }
        }
        println!("DDC channels available: {available}");
    }
}
