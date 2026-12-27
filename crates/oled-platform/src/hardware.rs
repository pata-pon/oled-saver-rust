use crate::temperatures::TemperatureService;
use oled_core::HardwareMetrics;
use std::mem;
use std::time::SystemTime;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FileTime {
    low: u32,
    high: u32,
}

impl FileTime {
    fn to_u64(self) -> u64 {
        ((self.high as u64) << 32) | self.low as u64
    }
}

#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

impl Default for MemoryStatusEx {
    fn default() -> Self {
        Self {
            length: mem::size_of::<Self>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        }
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy)]
union PdhValue {
    double_value: f64,
    _raw: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PdhFormattedValue {
    status: u32,
    value: PdhValue,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PdhItem {
    name: *mut u16,
    formatted: PdhFormattedValue,
}

const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
const PDH_MORE_DATA: i32 = 0x8000_07D2u32 as i32;

#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(data_source: *const u16, user_data: usize, query: *mut isize) -> i32;
    fn PdhAddEnglishCounterW(
        query: isize,
        counter_path: *const u16,
        user_data: usize,
        counter: *mut isize,
    ) -> i32;
    fn PdhCollectQueryData(query: isize) -> i32;
    fn PdhGetFormattedCounterArrayW(
        counter: isize,
        format: u32,
        buffer_size: *mut u32,
        item_count: *mut u32,
        items: *mut PdhItem,
    ) -> i32;
    fn PdhCloseQuery(query: isize) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct PdhCounter {
    handle: isize,
}

impl Drop for PdhCounter {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                PdhCloseQuery(self.handle);
            }
        }
    }
}

struct GpuCounters {
    query: PdhCounter,
    engine: isize,
    memory: isize,
    tick: bool,
    cached_load: Option<f32>,
    cached_memory: Option<f32>,
}

fn open_pdh_counter(query: isize, path: &str) -> Option<isize> {
    let path_w = wide(path);
    let mut counter = 0isize;
    let status = unsafe {
        PdhAddEnglishCounterW(query, path_w.as_ptr(), 0, &mut counter)
    };
    if status == 0 && counter != 0 {
        Some(counter)
    } else {
        None
    }
}

fn open_gpu_counters() -> Option<GpuCounters> {
    let mut query = 0isize;
    if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 || query == 0 {
        return None;
    }
    let engine = open_pdh_counter(query, r"\GPU Engine(*)\Utilization Percentage");
    let memory = open_pdh_counter(query, r"\GPU Adapter Memory(*)\Dedicated Usage");
    if engine.is_none() && memory.is_none() {
        unsafe {
            PdhCloseQuery(query);
        }
        return None;
    }
    // Prime counters.
    unsafe {
        PdhCollectQueryData(query);
    }
    Some(GpuCounters {
        query: PdhCounter { handle: query },
        engine: engine.unwrap_or(0),
        memory: memory.unwrap_or(0),
        tick: true,
        cached_load: None,
        cached_memory: None,
    })
}

/// Streams formatted PDH counter array items without allocating a string per
/// instance (the GPU Engine counter has hundreds of instances; rebuilding
/// `Vec<(String, f64)>` every second was measurable worker CPU).
fn for_each_counter_item(counter: isize, mut f: impl FnMut(&[u16], f64)) -> bool {
    if counter == 0 {
        return false;
    }
    let mut size = 0u32;
    let mut count = 0u32;
    let first = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, std::ptr::null_mut())
    };
    if first != PDH_MORE_DATA && first != 0 {
        return false;
    }
    if size == 0 {
        return true;
    }
    let item_size = mem::size_of::<PdhItem>() as u32;
    let alloc_size = size;
    let mut buffer = vec![0u64; (alloc_size as usize + 7) / 8];
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut size,
            &mut count,
            buffer.as_mut_ptr() as *mut PdhItem,
        )
    };
    if status != 0 {
        return false;
    }
    let max_items = (alloc_size / item_size.max(1)).min(count);
    let base = buffer.as_ptr() as *const u8;
    for i in 0..max_items as usize {
        let offset = i * item_size as usize;
        if offset + mem::size_of::<PdhItem>() > alloc_size as usize {
            break;
        }
        let item = unsafe { &*(base.add(offset) as *const PdhItem) };
        if item.name.is_null() {
            continue;
        }
        let mut len = 0usize;
        unsafe {
            while *item.name.add(len) != 0 {
                len += 1;
                if len > 512 {
                    break;
                }
            }
        }
        let value = unsafe { item.formatted.value.double_value };
        if value.is_finite() {
            f(unsafe { std::slice::from_raw_parts(item.name, len) }, value);
        }
    }
    true
}

/// Stable hash of the GPU engine instance key (the `_luid_...` suffix), computed
/// directly on UTF-16 units to avoid allocating a String per engine instance.
fn engine_hash(name: &[u16]) -> u64 {
    const NEEDLE: [u16; 6] = [b'_' as u16, b'l' as u16, b'u' as u16, b'i' as u16, b'd' as u16, b'_' as u16];
    let start = name.windows(NEEDLE.len()).position(|w| w == &NEEDLE[..]).unwrap_or(0);
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &c in &name[start..] {
        h ^= c as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

pub struct HardwareMonitorService {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    has_cpu_baseline: bool,
    gpu: Option<GpuCounters>,
    temps: TemperatureService,
}

impl HardwareMonitorService {
    pub fn new() -> Self {
        let mut service = Self {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            has_cpu_baseline: false,
            gpu: open_gpu_counters(),
            temps: TemperatureService::new(),
        };
        if let Some((idle, kernel, user)) = read_system_times() {
            service.prev_idle = idle;
            service.prev_kernel = kernel;
            service.prev_user = user;
            service.has_cpu_baseline = true;
        }
        service
    }

    pub fn sample(&mut self) -> HardwareMetrics {
        let cpu = self.sample_cpu();
        let (mem_pct, mem_used, mem_total) = sample_memory();
        let mut gpu_load = None;
        let mut gpu_memory = None;
        if let Some(gpu) = &mut self.gpu {
            // Formatting the wildcard GPU Engine array (hundreds of instances) is
            // the priciest PDH call; refresh GPU metrics every other second and
            // reuse the previous reading in between (CPU/RAM still update at 1 Hz).
            if gpu.tick {
                let collected = unsafe { PdhCollectQueryData(gpu.query.handle) } == 0;
                if collected {
                    let mut per_engine: std::collections::HashMap<u64, f64> = std::collections::HashMap::new();
                    if for_each_counter_item(gpu.engine, |name, value| {
                        if value > 0.0 {
                            *per_engine.entry(engine_hash(name)).or_insert(0.0) += value;
                        }
                    }) {
                        let max = per_engine.values().copied().fold(0.0f64, f64::max).clamp(0.0, 100.0);
                        gpu.cached_load = Some(max as f32);
                    }
                    let mut memory_bytes = 0.0f64;
                    if for_each_counter_item(gpu.memory, |_, value| {
                        if value > 0.0 {
                            memory_bytes += value;
                        }
                    }) {
                        gpu.cached_memory = Some((memory_bytes / 1_073_741_824.0) as f32);
                    }
                }
            }
            gpu.tick = !gpu.tick;
            gpu_load = gpu.cached_load;
            gpu_memory = gpu.cached_memory;
        }
        let (cpu_temperature_c, gpu_temperature_c) = self.temps.sample();
        HardwareMetrics {
            timestamp: SystemTime::now(),
            cpu_load_percent: cpu,
            gpu_load_percent: gpu_load,
            memory_load_percent: mem_pct,
            memory_used_gb: mem_used,
            memory_total_gb: mem_total,
            gpu_memory_used_gb: gpu_memory,
            cpu_temperature_c,
            gpu_temperature_c,
            network_rx_bytes_per_sec: 0.0,
            network_tx_bytes_per_sec: 0.0,
        }
    }

    fn sample_cpu(&mut self) -> f32 {
        let Some((idle, kernel, user)) = read_system_times() else {
            return 0.0;
        };
        if !self.has_cpu_baseline {
            self.prev_idle = idle;
            self.prev_kernel = kernel;
            self.prev_user = user;
            self.has_cpu_baseline = true;
            return 0.0;
        }
        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_kernel = kernel.saturating_sub(self.prev_kernel);
        let d_user = user.saturating_sub(self.prev_user);
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;
        let total = d_kernel + d_user;
        if total == 0 {
            return 0.0;
        }
        let busy = total.saturating_sub(d_idle);
        (busy as f64 / total as f64 * 100.0).clamp(0.0, 100.0) as f32
    }
}

fn read_system_times() -> Option<(u64, u64, u64)> {
    let mut idle = FileTime::default();
    let mut kernel = FileTime::default();
    let mut user = FileTime::default();
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok == 0 {
        None
    } else {
        Some((idle.to_u64(), kernel.to_u64(), user.to_u64()))
    }
}

fn sample_memory() -> (f32, f32, f32) {
    let mut status = MemoryStatusEx::default();
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 || status.total_phys == 0 {
        return (0.0, 0.0, 0.0);
    }
    let total = status.total_phys as f64 / 1_073_741_824.0;
    let used = status.total_phys.saturating_sub(status.avail_phys) as f64 / 1_073_741_824.0;
    let percent = (used / total * 100.0).clamp(0.0, 100.0) as f32;
    (percent, used as f32, total as f32)
}

