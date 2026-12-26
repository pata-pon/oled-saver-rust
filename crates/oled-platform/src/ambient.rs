//! Optional ambient light sensor via the Windows ACPI light sensor WMI class
//! (`root\WMI`, `MSAcpi_LightSensor`). Returns `None` when no sensor exists.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::core::{BSTR, VARIANT};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoInitializeSecurity, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemContext, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator,
};

const WMI_NAMESPACE: &str = r"ROOT\WMI";
const SENSOR_QUERY: &str = "SELECT CurrentReading FROM MSAcpi_LightSensor";
const RETRY_INTERVAL: Duration = Duration::from_secs(30);
const WMI_TIMEOUT_MS: i32 = 1_000;

pub struct AmbientLightService {
    state: RefCell<AmbientState>,
}

struct AmbientState {
    client: Option<WmiClient>,
    next_connect_attempt: Instant,
}

impl Default for AmbientLightService {
    fn default() -> Self {
        Self::new()
    }
}

impl AmbientLightService {
    pub fn new() -> Self {
        Self {
            state: RefCell::new(AmbientState { client: None, next_connect_attempt: Instant::now() }),
        }
    }

    /// Reads the current illuminance in lux. Returns `None` when the sensor or
    /// WMI provider is absent; retries connection every 30 seconds.
    pub fn sample(&self) -> Option<f32> {
        let Ok(mut state) = self.state.try_borrow_mut() else { return None; };
        if state.client.is_none() && Instant::now() >= state.next_connect_attempt {
            state.client = WmiClient::connect();
            state.next_connect_attempt = Instant::now() + RETRY_INTERVAL;
        }
        let Some(client) = state.client.as_ref() else { return None; };
        match client.read_lux() {
            Some(lux) => Some(lux),
            None => {
                state.client = None;
                state.next_connect_attempt = Instant::now() + RETRY_INTERVAL;
                None
            }
        }
    }
}

struct ComGuard {
    should_uninitialize: bool,
}

impl ComGuard {
    fn initialize() -> Option<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            let _ = unsafe {
                CoInitializeSecurity(
                    None,
                    -1,
                    None,
                    None,
                    RPC_C_AUTHN_LEVEL_DEFAULT,
                    RPC_C_IMP_LEVEL_IMPERSONATE,
                    None,
                    EOAC_NONE,
                    None,
                )
            };
            Some(Self { should_uninitialize: true })
        } else if hr == RPC_E_CHANGED_MODE {
            Some(Self { should_uninitialize: false })
        } else {
            None
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninitialize {
            unsafe { CoUninitialize() };
        }
    }
}

struct WmiClient {
    services: IWbemServices,
    _com: ComGuard,
}

impl WmiClient {
    fn connect() -> Option<Self> {
        let com = ComGuard::initialize()?;
        unsafe {
            let locator: IWbemLocator =
                CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
            let namespace = BSTR::from(WMI_NAMESPACE);
            let empty = BSTR::new();
            let services = locator
                .ConnectServer(&namespace, &empty, &empty, &empty, 0, &empty, None::<&IWbemContext>)
                .ok()?;
            Some(Self { services, _com: com })
        }
    }

    fn read_lux(&self) -> Option<f32> {
        let language = BSTR::from("WQL");
        let query = BSTR::from(SENSOR_QUERY);
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let enumerator = unsafe {
            self.services
                .ExecQuery(&language, &query, flags, None::<&IWbemContext>)
                .ok()?
        };
        let mut objects: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        let hr = unsafe { enumerator.Next(WMI_TIMEOUT_MS, &mut objects, &mut returned) };
        let object = objects[0].take()?;
        let mut value = VARIANT::default();
        unsafe { object.Get(windows::core::w!("CurrentReading"), 0, &mut value, None, None).ok()? };
        let lux = f64::try_from(&value).ok()? as f32;
        if lux.is_finite() && lux >= 0.0 && lux < 200_000.0 && hr.is_ok() {
            Some(lux)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_sample_is_optional_and_does_not_panic() {
        let service = AmbientLightService::new();
        let sample = service.sample();
        if let Some(lux) = sample {
            assert!(lux.is_finite() && lux >= 0.0);
        }
    }
}
