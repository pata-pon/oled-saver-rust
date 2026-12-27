//! Temperature sensors for the hardware-monitor overlay.
//!
//! No administrator rights and no extra runtime are required:
//! - **GPU (native):** AMD GPUs through the Display Library PMLog interface
//!   (`atiadlxx.dll`, dynamically loaded), NVIDIA GPUs through NVML
//!   (`nvml.dll`). Both are vendor DLLs already present with the graphics
//!   driver; when neither is available the overlay shows `--`.
//! - **CPU:** read from the AMD Radeon Software CPU Metrics Server's shared
//!   memory on Ryzen systems (the `CPUMetricsServer.exe` helper that ships with
//!   Adrenalin; no admin rights needed), or from `root\LibreHardwareMonitor` /
//!   `root\OpenHardwareMonitor` WMI while one of those tools is running, or
//!   from the ACPI thermal zone (`MSAcpi_ThermalZoneTemperature`). Many desktop
//!   boards expose no ACPI thermal zone; when none of those sources is
//!   available CPU temperature shows `--` while the GPU temperature still works.
//!
//! GPU temperature is sampled every call (cheap); CPU sampling (AMD shared
//! memory or WMI/ACPI) runs on a background thread about every 4 seconds and
//! failed sources are only re-probed once a minute.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PLAUSIBLE_MIN: f32 = 1.0;
const PLAUSIBLE_MAX: f32 = 125.0;
const CPU_REFRESH_INTERVAL: Duration = Duration::from_secs(4);
const SOURCE_RETRY_INTERVAL: Duration = Duration::from_secs(60);

pub fn plausible(value: f32) -> Option<f32> {
    if value.is_finite() && value >= PLAUSIBLE_MIN && value <= PLAUSIBLE_MAX {
        Some(value)
    } else {
        None
    }
}

/// ACPI thermal-zone values are tenths of Kelvin.
pub fn acpi_tenths_kelvin_to_celsius(raw: f64) -> Option<f32> {
    if !raw.is_finite() || raw <= 0.0 {
        return None;
    }
    plausible((raw / 10.0 - 273.15) as f32)
}

/// Chooses a CPU temperature from LibreHardwareMonitor/OpenHardwareMonitor
/// sensor rows (`(name, value)`). Returns `None` when no CPU sensor is listed.
pub fn pick_cpu_sensor(rows: &[(String, f64)]) -> Option<f32> {
    let valid = |v: f64| plausible(v as f32);
    let mut best: Option<(u8, f32)> = None;
    for (name, value) in rows {
        let Some(temp) = valid(*value) else { continue; };
        let lower = name.to_ascii_lowercase();
        let rank = if lower.contains("cpu package") {
            0
        } else if lower.contains("tctl") || lower.contains("tdie") {
            0
        } else if lower.contains("cpu ccd") {
            1
        } else if lower.starts_with("cpu") && !lower.contains("fan") && !lower.contains("power") {
            2
        } else if lower.contains("core max") {
            3
        } else if lower.contains("core average") {
            4
        } else {
            continue;
        };
        match best {
            Some((b, _)) if b <= rank => {}
            _ => best = Some((rank, temp)),
        }
    }
    best.map(|(_, t)| t)
}

/// GPU fallback temperature from LibreHardwareMonitor/OpenHardwareMonitor.
pub fn pick_gpu_sensor(rows: &[(String, f64)]) -> Option<f32> {
    let mut best: Option<(u8, f32)> = None;
    for (name, value) in rows {
        let Some(temp) = plausible(*value as f32) else { continue; };
        let lower = name.to_ascii_lowercase();
        let rank = if lower.contains("gpu core") || lower.contains("gpu temperature") {
            0
        } else if lower.contains("gpu hot spot") || lower.contains("gpu hotspot") {
            1
        } else {
            continue;
        };
        match best {
            Some((b, _)) if b <= rank => {}
            _ => best = Some((rank, temp)),
        }
    }
    best.map(|(_, t)| t)
}

/// AMD Display Library PMLog temperature sensor ids (ADL_PMLOG_TEMPERATURE_*).
const PMLOG_TEMPERATURE_EDGE: usize = 8;
const PMLOG_TEMPERATURE_MEM: usize = 9;
const PMLOG_TEMPERATURE_HOTSPOT: usize = 27;
const PMLOG_TEMPERATURE_GFX: usize = 28;
const PMLOG_TEMPERATURE_SOC: usize = 29;
const PMLOG_SENSOR_COUNT: usize = 256;

/// Chooses the GPU core temperature from one AMD PMLog snapshot:
/// discrete GPUs report `EDGE`; APUs report `GFX` (or `SOC`).
fn pick_adl_temperature(sensors: &[AdlSensor; PMLOG_SENSOR_COUNT]) -> Option<f32> {
    for id in [
        PMLOG_TEMPERATURE_EDGE,
        PMLOG_TEMPERATURE_GFX,
        PMLOG_TEMPERATURE_SOC,
        PMLOG_TEMPERATURE_HOTSPOT,
        PMLOG_TEMPERATURE_MEM,
    ] {
        let sensor = sensors[id];
        if sensor.supported != 0 {
            if let Some(t) = plausible(sensor.value as f32) {
                return Some(t);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Win32 API used by the temperature providers
// ---------------------------------------------------------------------------

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> isize;
    fn FreeLibrary(module: isize) -> i32;
    fn GetProcAddress(module: isize, name: *const u8) -> *const c_void;
    fn GetProcessHeap() -> isize;
    fn HeapAlloc(heap: isize, flags: u32, bytes: usize) -> *mut c_void;
    fn OpenFileMappingW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn MapViewOfFile(
        handle: isize,
        access: u32,
        offset_high: u32,
        offset_low: u32,
        bytes: usize,
    ) -> *const c_void;
    fn UnmapViewOfFile(view: *const c_void) -> i32;
    fn CloseHandle(handle: isize) -> i32;
    fn OpenMutexW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
    fn ReleaseMutex(mutex: isize) -> i32;
    fn SetEvent(event: isize) -> i32;
    fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------------------
// AMD ADL (atiadlxx.dll) PMLog temperature
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AdlSensor {
    supported: i32,
    value: i32,
}

#[repr(C)]
struct AdlPmLogOutput {
    size: i32,
    sensors: [AdlSensor; PMLOG_SENSOR_COUNT],
}

impl Default for AdlPmLogOutput {
    fn default() -> Self {
        Self { size: std::mem::size_of::<Self>() as i32, sensors: [AdlSensor::default(); PMLOG_SENSOR_COUNT] }
    }
}

unsafe extern "C" fn adl_alloc(size: i32) -> *mut c_void {
    if size <= 0 {
        std::ptr::null_mut()
    } else {
        unsafe { HeapAlloc(GetProcessHeap(), 0, size as usize) }
    }
}

type AdlInit = unsafe extern "C" fn(unsafe extern "C" fn(i32) -> *mut c_void, i32, *mut *mut c_void) -> i32;
type AdlDestroy = unsafe extern "C" fn(*mut c_void) -> i32;
type AdlNumAdapters = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
type AdlQueryPmLog = unsafe extern "C" fn(*mut c_void, i32, *mut AdlPmLogOutput) -> i32;

struct AdlSession {
    module: isize,
    context: *mut c_void,
    adapter: i32,
    destroy: AdlDestroy,
    query: AdlQueryPmLog,
    num_adapters: AdlNumAdapters,
}

impl Drop for AdlSession {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.context);
            FreeLibrary(self.module);
        }
    }
}

impl AdlSession {
    fn open() -> Option<Self> {
        unsafe {
            let dll = wide("atiadlxx.dll");
            let module = LoadLibraryW(dll.as_ptr());
            if module == 0 {
                return None;
            }
            let resolve = |name: &[u8]| -> *const c_void { GetProcAddress(module, name.as_ptr()) };
            let init_ptr = resolve(b"ADL2_Main_Control_Create\0");
            let destroy_ptr = resolve(b"ADL2_Main_Control_Destroy\0");
            let num_ptr = resolve(b"ADL2_Adapter_NumberOfAdapters_Get\0");
            let query_ptr = resolve(b"ADL2_New_QueryPMLogData_Get\0");
            if init_ptr.is_null() || destroy_ptr.is_null() || num_ptr.is_null() || query_ptr.is_null() {
                FreeLibrary(module);
                return None;
            }
            let init: AdlInit = std::mem::transmute(init_ptr);
            let destroy: AdlDestroy = std::mem::transmute(destroy_ptr);
            let num_adapters: AdlNumAdapters = std::mem::transmute(num_ptr);
            let query: AdlQueryPmLog = std::mem::transmute(query_ptr);
            let mut context: *mut c_void = std::ptr::null_mut();
            if init(adl_alloc, 1, &mut context) != 0 || context.is_null() {
                FreeLibrary(module);
                return None;
            }
            let mut session = Self { module, context, adapter: -1, destroy, query, num_adapters };
            session.adapter = session.find_adapter().unwrap_or(-1);
            if session.adapter < 0 {
                return None;
            }
            Some(session)
        }
    }

    fn query_pmlog(&self, adapter: i32) -> Option<AdlPmLogOutput> {
        let mut out = AdlPmLogOutput::default();
        let rc = unsafe { (self.query)(self.context, adapter, &mut out) };
        if rc == 0 {
            Some(out)
        } else {
            None
        }
    }

    /// Prefers a discrete GPU (reports EDGE) over an APU/iGPU (reports GFX).
    fn find_adapter(&self) -> Option<i32> {
        let mut count = 0i32;
        if unsafe { (self.num_adapters)(self.context, &mut count) } != 0 || count <= 0 {
            return None;
        }
        let mut gfx_fallback = None;
        for adapter in 0..count.min(16) {
            let Some(log) = self.query_pmlog(adapter) else { continue; };
            if log.sensors[PMLOG_TEMPERATURE_EDGE].supported != 0 {
                return Some(adapter);
            }
            if gfx_fallback.is_none() && pick_adl_temperature(&log.sensors).is_some() {
                gfx_fallback = Some(adapter);
            }
        }
        gfx_fallback
    }

    fn read(&mut self) -> Option<f32> {
        if self.adapter >= 0 {
            if let Some(log) = self.query_pmlog(self.adapter) {
                if let Some(t) = pick_adl_temperature(&log.sensors) {
                    return Some(t);
                }
            }
        }
        self.adapter = self.find_adapter().unwrap_or(-1);
        if self.adapter >= 0 {
            return self
                .query_pmlog(self.adapter)
                .and_then(|log| pick_adl_temperature(&log.sensors));
        }
        None
    }
}

// ---------------------------------------------------------------------------
// NVIDIA NVML (nvml.dll) temperature fallback
// ---------------------------------------------------------------------------

type NvmlInit = unsafe extern "C" fn() -> i32;
type NvmlShutdown = unsafe extern "C" fn() -> i32;
type NvmlGetCount = unsafe extern "C" fn(*mut u32) -> i32;
type NvmlGetHandle = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type NvmlGetTemp = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;

struct NvmlSession {
    module: isize,
    device: *mut c_void,
    shutdown: NvmlShutdown,
    get_temp: NvmlGetTemp,
}

impl Drop for NvmlSession {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
            FreeLibrary(self.module);
        }
    }
}

impl NvmlSession {
    fn open() -> Option<Self> {
        unsafe {
            let mut module = LoadLibraryW(wide("nvml.dll").as_ptr());
            if module == 0 {
                for base in [std::env::var_os("ProgramFiles"), std::env::var_os("ProgramW6432")] {
                    let Some(base) = base else { continue };
                    let mut path = std::path::PathBuf::from(base);
                    path.push("NVIDIA Corporation");
                    path.push("NVSMI");
                    path.push("nvml.dll");
                    if path.is_file() {
                        module = LoadLibraryW(wide(&path.to_string_lossy()).as_ptr());
                        if module != 0 {
                            break;
                        }
                    }
                }
            }
            if module == 0 {
                return None;
            }
            let resolve = |name: &[u8]| -> *const c_void { GetProcAddress(module, name.as_ptr()) };
            let init_ptr = resolve(b"nvmlInit_v2\0");
            let shutdown_ptr = resolve(b"nvmlShutdown\0");
            let count_ptr = resolve(b"nvmlDeviceGetCount_v2\0");
            let handle_ptr = resolve(b"nvmlDeviceGetHandleByIndex_v2\0");
            let temp_ptr = resolve(b"nvmlDeviceGetTemperature\0");
            if init_ptr.is_null()
                || shutdown_ptr.is_null()
                || count_ptr.is_null()
                || handle_ptr.is_null()
                || temp_ptr.is_null()
            {
                FreeLibrary(module);
                return None;
            }
            let init: NvmlInit = std::mem::transmute(init_ptr);
            let shutdown: NvmlShutdown = std::mem::transmute(shutdown_ptr);
            let get_count: NvmlGetCount = std::mem::transmute(count_ptr);
            let get_handle: NvmlGetHandle = std::mem::transmute(handle_ptr);
            let get_temp: NvmlGetTemp = std::mem::transmute(temp_ptr);
            if init() != 0 {
                FreeLibrary(module);
                return None;
            }
            let mut count = 0u32;
            if get_count(&mut count) != 0 || count == 0 {
                shutdown();
                FreeLibrary(module);
                return None;
            }
            let mut device: *mut c_void = std::ptr::null_mut();
            if get_handle(0, &mut device) != 0 || device.is_null() {
                shutdown();
                FreeLibrary(module);
                return None;
            }
            Some(Self { module, device, shutdown, get_temp })
        }
    }

    fn read(&mut self) -> Option<f32> {
        let mut celsius = 0u32;
        let rc = unsafe { (self.get_temp)(self.device, 0, &mut celsius) };
        if rc == 0 {
            plausible(celsius as f32)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// AMD Radeon Software CPU Metrics Server (shared memory, CPU)
// ---------------------------------------------------------------------------

mod amd_metrics {
    use super::{
        plausible, wide, CloseHandle, MapViewOfFile, OpenEventW, OpenFileMappingW, OpenMutexW,
        ReleaseMutex, SetEvent, UnmapViewOfFile, WaitForSingleObject,
    };
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    /// Base name of the shared memory, mutex and event created by
    /// `CPUMetricsServer.exe` (Radeon Software / Adrenalin, installed with the
    /// AMD graphics driver; on Ryzen systems the Ryzen Master SDK task starts
    /// it). The server is a normal user-session process; its objects are
    /// accessible to standard users.
    const SHARED_MEMORY_NAME: &str = "954b280e-5529-4492-bab2-bb7a502552f8";
    const CAPTURE_FLAG_OFFSET: usize = 0x000;
    const SAMPLE_COUNTER_OFFSET: usize = 0x1C0;
    const TEMPERATURE_OFFSET: usize = 0x1E4;

    const FILE_MAP_WRITE: u32 = 0x0002;
    const FILE_MAP_READ: u32 = 0x0004;
    const MUTEX_ALL_ACCESS: u32 = 0x001F0001;
    const EVENT_ALL_ACCESS: u32 = 0x001F0003;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_ABANDONED: u32 = 0x80;
    const SAMPLE_TIMEOUT: Duration = Duration::from_millis(1200);

    struct OwnedHandle(isize);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    struct MappedView(*const c_void);
    impl Drop for MappedView {
        fn drop(&mut self) {
            unsafe {
                UnmapViewOfFile(self.0);
            }
        }
    }

    fn lock(mutex: isize, timeout_ms: u32) -> bool {
        let result = unsafe { WaitForSingleObject(mutex, timeout_ms) };
        result == WAIT_OBJECT_0 || result == WAIT_ABANDONED
    }

    /// Decodes the CPU temperature field (degrees Celsius, `f32`) from a
    /// snapshot of the metrics server's shared memory.
    #[cfg(test)]
    pub(super) fn extract_temperature(view: &[u8]) -> Option<f32> {
        if view.len() < TEMPERATURE_OFFSET + 4 {
            return None;
        }
        let raw = f32::from_le_bytes(
            view[TEMPERATURE_OFFSET..TEMPERATURE_OFFSET + 4].try_into().ok()?,
        );
        plausible(raw)
    }

    /// The server only refreshes the dynamic metrics when a client raises the
    /// capture flag and signals the `_event` event. It then acquires the
    /// `_mutex`, samples the CPU and bumps the counter at `0x1C0`, releases the
    /// mutex and resets the event. We temporarily raise the flag, signal the
    /// event and wait for the counter to change; the previous flag value is
    /// restored afterwards.
    unsafe fn sample(view: *const c_void, mutex: isize, event: isize) -> Option<f32> {
        let base = view.cast::<u8>() as *mut u8;
        if !lock(mutex, 800) {
            return None;
        }
        let old_flag = std::ptr::read_volatile(base.add(CAPTURE_FLAG_OFFSET));
        let before =
            std::ptr::read_volatile(base.add(SAMPLE_COUNTER_OFFSET).cast::<u32>());
        std::ptr::write_volatile(base.add(CAPTURE_FLAG_OFFSET), 1u8);
        ReleaseMutex(mutex);

        let deadline = Instant::now() + SAMPLE_TIMEOUT;
        let mut next_signal = Instant::now();
        let mut fresh = false;
        let mut temperature = None;
        while Instant::now() < deadline {
            if Instant::now() >= next_signal {
                SetEvent(event);
                next_signal = Instant::now() + Duration::from_millis(100);
            }
            if lock(mutex, 20) {
                let after =
                    std::ptr::read_volatile(base.add(SAMPLE_COUNTER_OFFSET).cast::<u32>());
                if after != before {
                    let raw =
                        std::ptr::read_volatile(base.add(TEMPERATURE_OFFSET).cast::<f32>());
                    temperature = plausible(raw);
                    fresh = true;
                    std::ptr::write_volatile(base.add(CAPTURE_FLAG_OFFSET), old_flag);
                    ReleaseMutex(mutex);
                    break;
                }
                ReleaseMutex(mutex);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        if !fresh {
            // Restore the capture flag if no sample completed in time.
            let restore_deadline = Instant::now() + Duration::from_millis(800);
            while Instant::now() < restore_deadline {
                if lock(mutex, 20) {
                    std::ptr::write_volatile(base.add(CAPTURE_FLAG_OFFSET), old_flag);
                    ReleaseMutex(mutex);
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        temperature
    }

    /// Returns the CPU temperature from Radeon Software's CPU Metrics Server,
    /// or `None` when that helper is not running/present or exposes no reading.
    pub fn cpu_temperature() -> Option<f32> {
        unsafe {
            let mapping_name = wide(SHARED_MEMORY_NAME);
            let mapping = OwnedHandle(OpenFileMappingW(
                FILE_MAP_READ | FILE_MAP_WRITE,
                0,
                mapping_name.as_ptr(),
            ));
            if mapping.0 == 0 {
                return None;
            }
            let view = MappedView(MapViewOfFile(
                mapping.0,
                FILE_MAP_READ | FILE_MAP_WRITE,
                0,
                0,
                0,
            ));
            if view.0.is_null() {
                return None;
            }
            let mutex_name = wide(&format!("{SHARED_MEMORY_NAME}_mutex"));
            let mutex = OwnedHandle(OpenMutexW(MUTEX_ALL_ACCESS, 0, mutex_name.as_ptr()));
            if mutex.0 == 0 {
                return None;
            }
            let event_name = wide(&format!("{SHARED_MEMORY_NAME}_event"));
            let event = OwnedHandle(OpenEventW(EVENT_ALL_ACCESS, 0, event_name.as_ptr()));
            if event.0 == 0 {
                return None;
            }
            sample(view.0, mutex.0, event.0)
        }
    }
}

// ---------------------------------------------------------------------------
// WMI temperature sources (CPU)
// ---------------------------------------------------------------------------

#[cfg(target_os = "windows")]
mod wmi {
    use super::{acpi_tenths_kelvin_to_celsius, pick_cpu_sensor, pick_gpu_sensor, wide};
    use std::time::Instant;
    use windows::core::{BSTR, PCWSTR, VARIANT};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
        WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE,
    };

    pub struct ComGuard {
        initialized: bool,
    }

    impl ComGuard {
        pub fn new() -> Self {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            Self { initialized: hr.is_ok() }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.initialized {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn query_rows(
        namespace: &str,
        wql: &str,
        mut row: impl FnMut(&IWbemClassObject),
    ) -> Result<usize, String> {
        unsafe {
            let locator: IWbemLocator =
                CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
            let services = locator
                .ConnectServer(
                    &BSTR::from(namespace),
                    &BSTR::new(),
                    &BSTR::new(),
                    &BSTR::new(),
                    0,
                    &BSTR::new(),
                    None,
                )
                .map_err(|e| format!("connect {namespace}: {e}"))?;
            let _ = CoSetProxyBlanket(
                &services,
                10, // RPC_C_AUTHN_WINNT
                0,  // RPC_C_AUTHZ_NONE
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            );
            // Start the query asynchronously, then poll with a short timeout.
            // (A blocking ExecQuery or WBEM_INFINITE Next call costs ~1 s per
            // query on the built-in WMI providers even for one-row results.)
            let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
            let enumerator = services
                .ExecQuery(&BSTR::from("WQL"), &BSTR::from(wql), flags, None)
                .map_err(|e| format!("query {namespace}: {e}"))?;
            let deadline = Instant::now() + std::time::Duration::from_millis(1500);
            let mut count = 0usize;
            loop {
                let mut objects: [Option<IWbemClassObject>; 1] = [None];
                let mut returned = 0u32;
                let _ = enumerator.Next(20, &mut objects, &mut returned);
                if returned > 0 {
                    if let Some(obj) = objects[0].take() {
                        row(&obj);
                        count += 1;
                    }
                    continue;
                }
                // Before the first row the provider may still be starting up;
                // after at least one row a zero result means the enumeration is done.
                if count > 0 || Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Ok(count)
        }
    }

    fn get_variant(obj: &IWbemClassObject, field: &str) -> Option<VARIANT> {
        let w = wide(field);
        let mut value = VARIANT::default();
        unsafe {
            obj.Get(PCWSTR(w.as_ptr()), 0, &mut value as *mut VARIANT, None, None)
                .ok()?;
        }
        Some(value)
    }

    fn get_string(obj: &IWbemClassObject, field: &str) -> Option<String> {
        let value = get_variant(obj, field)?;
        let bstr = BSTR::try_from(&value).ok()?;
        Some(bstr.to_string())
    }

    fn get_f64(obj: &IWbemClassObject, field: &str) -> Option<f64> {
        let value = get_variant(obj, field)?;
        if let Ok(v) = f64::try_from(&value) {
            return Some(v);
        }
        if let Ok(v) = i64::try_from(&value) {
            return Some(v as f64);
        }
        if let Ok(v) = i32::try_from(&value) {
            return Some(v as f64);
        }
        if let Ok(v) = u32::try_from(&value) {
            return Some(v as f64);
        }
        None
    }

    fn odm_sensors(namespace: &str) -> Option<(Option<f32>, Option<f32>)> {
        let mut rows: Vec<(String, f64)> = Vec::new();
        query_rows(
            namespace,
            "SELECT Name, Value FROM Sensor WHERE SensorType='Temperature'",
            |obj| {
                if let (Some(name), Some(value)) = (get_string(obj, "Name"), get_f64(obj, "Value")) {
                    rows.push((name, value));
                }
            },
        )
        .ok()?;
        if rows.is_empty() {
            return None;
        }
        Some((pick_cpu_sensor(&rows), pick_gpu_sensor(&rows)))
    }

    pub fn libre_hardware_monitor() -> Option<(Option<f32>, Option<f32>)> {
        odm_sensors(r"ROOT\LibreHardwareMonitor")
    }

    pub fn open_hardware_monitor() -> Option<(Option<f32>, Option<f32>)> {
        odm_sensors(r"ROOT\OpenHardwareMonitor")
    }

    pub fn acpi_thermal_zone() -> Option<f32> {
        let mut best: Option<f32> = None;
        let mut any = false;
        let _ = query_rows(
            r"ROOT\WMI",
            "SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature",
            |obj| {
                any = true;
                if let Some(raw) = get_f64(obj, "CurrentTemperature") {
                    if let Some(c) = acpi_tenths_kelvin_to_celsius(raw) {
                        best = Some(best.map(|b| b.max(c)).unwrap_or(c));
                    }
                }
            },
        );
        if any && best.is_none() {
            return None;
        }
        best
    }
}

// ---------------------------------------------------------------------------
// Public service
// ---------------------------------------------------------------------------

enum GpuBackend {
    Adl(AdlSession),
    Nvml(NvmlSession),
}

struct GpuTemperature {
    backend: Option<GpuBackend>,
    retry_at: Option<Instant>,
}

impl GpuTemperature {
    fn new() -> Self {
        Self { backend: None, retry_at: None }
    }

    fn sample(&mut self) -> Option<f32> {
        if self.backend.is_none() {
            if let Some(at) = self.retry_at {
                if Instant::now() < at {
                    return None;
                }
            }
            if let Some(adl) = AdlSession::open() {
                self.backend = Some(GpuBackend::Adl(adl));
            } else if let Some(nvml) = NvmlSession::open() {
                self.backend = Some(GpuBackend::Nvml(nvml));
            } else {
                self.retry_at = Some(Instant::now() + SOURCE_RETRY_INTERVAL);
                return None;
            }
        }
        match self.backend.as_mut() {
            Some(GpuBackend::Adl(adl)) => adl.read(),
            Some(GpuBackend::Nvml(nvml)) => nvml.read(),
            None => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CpuSource {
    Unknown,
    AmdMetrics,
    LibreHardwareMonitor,
    OpenHardwareMonitor,
    Acpi,
    None,
}

struct CpuTemperature {
    source: CpuSource,
    retry_at: Option<Instant>,
    gpu_fallback: Option<f32>,
}

impl CpuTemperature {
    fn new() -> Self {
        Self { source: CpuSource::Unknown, retry_at: None, gpu_fallback: None }
    }

    fn sample(&mut self) -> Option<f32> {
        // Native AMD path first: reading the Radeon Software metrics server's
        // shared memory is fast and needs no extra software or admin rights.
        if let Some(temp) = amd_metrics::cpu_temperature() {
            self.source = CpuSource::AmdMetrics;
            return Some(temp);
        }
        if self.source == CpuSource::AmdMetrics {
            self.source = CpuSource::Unknown;
        }
        // Retry a previously unavailable source only once per minute.
        if self.source == CpuSource::None {
            if let Some(at) = self.retry_at {
                if Instant::now() < at {
                    return None;
                }
            }
            self.source = CpuSource::Unknown;
        }
        let from_odm = |odm: Option<(Option<f32>, Option<f32>)>, this: &mut Self| -> Option<Option<f32>> {
            let (cpu, gpu) = odm?;
            if gpu.is_some() {
                this.gpu_fallback = gpu;
            }
            if cpu.is_some() {
                Some(cpu)
            } else {
                None
            }
        };
        match self.source {
            CpuSource::LibreHardwareMonitor => {
                if let Some(result) = from_odm(wmi::libre_hardware_monitor(), self) {
                    return result;
                }
                self.source = CpuSource::Unknown;
            }
            CpuSource::OpenHardwareMonitor => {
                if let Some(result) = from_odm(wmi::open_hardware_monitor(), self) {
                    return result;
                }
                self.source = CpuSource::Unknown;
            }
            CpuSource::Acpi => {
                if let Some(temp) = wmi::acpi_thermal_zone() {
                    return Some(temp);
                }
                self.source = CpuSource::Unknown;
            }
            CpuSource::AmdMetrics | CpuSource::Unknown | CpuSource::None => {}
        }
        if self.source == CpuSource::Unknown {
            if let Some(result) = from_odm(wmi::libre_hardware_monitor(), self) {
                self.source = CpuSource::LibreHardwareMonitor;
                return result;
            }
            if let Some(result) = from_odm(wmi::open_hardware_monitor(), self) {
                self.source = CpuSource::OpenHardwareMonitor;
                return result;
            }
            if let Some(temp) = wmi::acpi_thermal_zone() {
                self.source = CpuSource::Acpi;
                return Some(temp);
            }
            self.source = CpuSource::None;
            self.retry_at = Some(Instant::now() + SOURCE_RETRY_INTERVAL);
        }
        None
    }
}

fn store_temperature(slot: &AtomicU32, value: Option<f32>) {
    slot.store(value.map(f32::to_bits).unwrap_or(0), Ordering::Relaxed);
}

fn load_temperature(slot: &AtomicU32) -> Option<f32> {
    let bits = slot.load(Ordering::Relaxed);
    if bits == 0 {
        None
    } else {
        Some(f32::from_bits(bits))
    }
}

/// Background thread for the WMI/ACPI CPU temperature source. WMI queries can
/// take a second or more (provider latency), so they never run on the worker
/// thread that publishes hardware-monitor samples.
fn cpu_temperature_worker(cpu_slot: Arc<AtomicU32>, gpu_fallback_slot: Arc<AtomicU32>) {
    let _com = wmi::ComGuard::new();
    let mut cpu = CpuTemperature::new();
    loop {
        let value = cpu.sample();
        store_temperature(&cpu_slot, value);
        store_temperature(&gpu_fallback_slot, cpu.gpu_fallback);
        // While a source works refresh every few seconds; when no CPU source
        // exists, retry the probe only once a minute (CpuTemperature also
        // gates probes internally).
        let sleep_for = if value.is_some() { CPU_REFRESH_INTERVAL } else { SOURCE_RETRY_INTERVAL };
        std::thread::sleep(sleep_for);
    }
}

/// Samples CPU and GPU temperatures for the hardware monitor.
pub struct TemperatureService {
    gpu: GpuTemperature,
    cpu_slot: Arc<AtomicU32>,
    gpu_fallback_slot: Arc<AtomicU32>,
}

impl TemperatureService {
    pub fn new() -> Self {
        let cpu_slot = Arc::new(AtomicU32::new(0));
        let gpu_fallback_slot = Arc::new(AtomicU32::new(0));
        let cpu_thread = cpu_slot.clone();
        let gpu_thread = gpu_fallback_slot.clone();
        let spawned = std::thread::Builder::new()
            .name("oled-temp".into())
            .spawn(move || cpu_temperature_worker(cpu_thread, gpu_thread));
        if spawned.is_err() {
            // Without the background thread CPU temperature stays "--".
        }
        Self { gpu: GpuTemperature::new(), cpu_slot, gpu_fallback_slot }
    }

    /// Returns `(cpu_celsius, gpu_celsius)`. cheap to call once per second:
    /// GPU temperature is read directly (sub-millisecond vendor call); the
    /// CPU temperature is published by the background thread.
    pub fn sample(&mut self) -> (Option<f32>, Option<f32>) {
        let gpu = self.gpu.sample().or_else(|| load_temperature(&self.gpu_fallback_slot));
        let cpu = load_temperature(&self.cpu_slot);
        (cpu, gpu)
    }
}

impl Default for TemperatureService {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_plausibility_and_acpi_conversion() {
        assert_eq!(plausible(54.0), Some(54.0));
        assert_eq!(plausible(1.0), Some(1.0));
        assert_eq!(plausible(125.0), Some(125.0));
        assert_eq!(plausible(0.4), None);
        assert_eq!(plausible(200.0), None);
        assert_eq!(plausible(f32::NAN), None);
        assert_eq!(acpi_tenths_kelvin_to_celsius(3002.0), Some(27.05)); // 300.2 K
        assert_eq!(acpi_tenths_kelvin_to_celsius(0.0), None);
        assert_eq!(acpi_tenths_kelvin_to_celsius(-5.0), None);
        assert_eq!(acpi_tenths_kelvin_to_celsius(1.0), None); // implausible
    }

    fn rows(items: &[(&str, f64)]) -> Vec<(String, f64)> {
        items.iter().map(|(n, v)| ((*n).to_string(), *v)).collect()
    }

    #[test]
    fn picks_cpu_and_gpu_sensors_from_odm_rows() {
        let cpu = rows(&[
            ("GPU Core", 52.0),
            ("Core #1", 48.5),
            ("Core Average", 49.0),
            ("CPU Package", 61.25),
        ]);
        assert_eq!(pick_cpu_sensor(&cpu), Some(61.25));

        let ryzen = rows(&[("Core (Tctl/Tdie)", 58.0), ("Core #1", 55.0)]);
        assert_eq!(pick_cpu_sensor(&ryzen), Some(58.0));

        let fallback = rows(&[("Core Max", 63.0), ("GPU Hot Spot", 70.0), ("CPU fan", 1200.0)]);
        assert_eq!(pick_cpu_sensor(&fallback), Some(63.0));
        assert_eq!(pick_gpu_sensor(&fallback), Some(70.0));

        let gpus = rows(&[("GPU Hot Spot", 74.0), ("GPU Core", 59.5)]);
        assert_eq!(pick_gpu_sensor(&gpus), Some(59.5));

        assert_eq!(pick_cpu_sensor(&rows(&[("CPU Package", 300.0)])), None);
        assert_eq!(pick_gpu_sensor(&rows(&[("Ambient", 25.0)])), None);
        assert_eq!(pick_cpu_sensor(&[]), None);
    }

    #[test]
    fn decodes_amd_metrics_shared_memory_temperature() {
        let mut view = vec![0u8; 0x1F8];
        view[0x1E4..0x1E8].copy_from_slice(&57.5f32.to_le_bytes());
        assert_eq!(amd_metrics::extract_temperature(&view), Some(57.5));
        view[0x1E4..0x1E8].copy_from_slice(&(-1.0f32).to_le_bytes());
        assert_eq!(amd_metrics::extract_temperature(&view), None);
        view[0x1E4..0x1E8].copy_from_slice(&300.0f32.to_le_bytes());
        assert_eq!(amd_metrics::extract_temperature(&view), None);
        assert_eq!(amd_metrics::extract_temperature(&[]), None);
    }

    #[test]
    fn picks_adl_pmlog_sensors_preferring_edge() {
        let mut sensors = [AdlSensor::default(); PMLOG_SENSOR_COUNT];
        // iGPU / APU style: only GFX + SoC.
        sensors[PMLOG_TEMPERATURE_GFX] = AdlSensor { supported: 1, value: 56 };
        sensors[PMLOG_TEMPERATURE_SOC] = AdlSensor { supported: 1, value: 58 };
        assert_eq!(pick_adl_temperature(&sensors), Some(56.0));

        // Discrete GPU: edge, memory and hotspot; edge wins for the core temp.
        let mut sensors = [AdlSensor::default(); PMLOG_SENSOR_COUNT];
        sensors[PMLOG_TEMPERATURE_EDGE] = AdlSensor { supported: 1, value: 54 };
        sensors[PMLOG_TEMPERATURE_MEM] = AdlSensor { supported: 1, value: 58 };
        sensors[PMLOG_TEMPERATURE_HOTSPOT] = AdlSensor { supported: 1, value: 61 };
        assert_eq!(pick_adl_temperature(&sensors), Some(54.0));

        // Unsupported / bogus readings are ignored.
        sensors[PMLOG_TEMPERATURE_EDGE] = AdlSensor { supported: 0, value: 54 };
        assert_eq!(pick_adl_temperature(&sensors), Some(61.0));
        let mut zero = [AdlSensor::default(); PMLOG_SENSOR_COUNT];
        zero[PMLOG_TEMPERATURE_EDGE] = AdlSensor { supported: 1, value: 0 };
        assert_eq!(pick_adl_temperature(&zero), None);
        assert_eq!(pick_adl_temperature(&[AdlSensor::default(); PMLOG_SENSOR_COUNT]), None);
    }
}
