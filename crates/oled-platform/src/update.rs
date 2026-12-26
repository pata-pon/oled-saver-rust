//! Weekly update check against the public GitHub Releases API (WinHTTP).
//!
//! This is the only outbound network call in the app (besides localhost OBS
//! WebSocket): it sends a single anonymous GET request for the latest release
//! metadata with a `User-Agent: OLED-Saver/<version>` header, no identifiers
//! and no telemetry. It can be turned off in Settings
//! (`autoUpdateCheck`), and manual checks are only triggered by the user.

use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::ptr;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE: &str = "https://github.com/pata-pon/oled-saver-rust/releases/latest";
pub const CHECK_INTERVAL_SECS: u64 = 7 * 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateInfo {
    /// Latest release version without a leading `v` (e.g. `"2.1.0"`).
    pub latest: String,
    /// Link to the GitHub release page so the user can download it.
    pub url: String,
}

/// Serialized form stored in `settings.json` (`availableUpdate*`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StoredUpdate {
    pub latest: String,
    pub url: String,
}

impl StoredUpdate {
    pub fn is_available(&self) -> bool {
        !self.latest.trim().is_empty() && is_newer(&self.latest, CURRENT_VERSION)
    }

    pub fn as_info(&self) -> Option<UpdateInfo> {
        if self.is_available() {
            Some(UpdateInfo {
                latest: normalize_version(&self.latest),
                url: if self.url.trim().is_empty() { RELEASES_PAGE.to_string() } else { self.url.clone() },
            })
        } else {
            None
        }
    }
}

/// Parses `"v2.1.0"`, `"2.1.0"` or `"2.1.0-beta.1"` into `(major, minor, patch)`.
pub fn parse_version(input: &str) -> Option<(u32, u32, u32)> {
    let s = input.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn normalize_version(tag: &str) -> String {
    match parse_version(tag) {
        Some((maj, min, patch)) => format!("{maj}.{min}.{patch}"),
        None => tag.trim().trim_start_matches(['v', 'V']).to_string(),
    }
}

/// True when `candidate` is a newer semantic version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Parses the JSON returned by `GET /repos/pata-pon/oled-saver-rust/releases/latest`.
/// Returns `Ok(Some(info))` only when the release is newer than this build.
pub fn parse_latest_release(body: &str) -> Result<Option<UpdateInfo>, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|err| format!("Invalid update response: {err}"))?;
    let tag = value
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Update response is missing tag_name".to_string())?;
    let Some(version) = parse_version(tag) else {
        return Err("Update response has an invalid tag_name".into());
    };
    let url = value
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| u.starts_with("https://"))
        .unwrap_or(RELEASES_PAGE)
        .to_string();
    let current = parse_version(CURRENT_VERSION).unwrap_or((0, 0, 0));
    if version > current {
        Ok(Some(UpdateInfo {
            latest: format!("{}.{}.{}", version.0, version.1, version.2),
            url,
        }))
    } else {
        Ok(None)
    }
}

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access_type: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> isize;
    fn WinHttpConnect(session: isize, server: *const u16, port: u16, reserved: u32) -> isize;
    fn WinHttpOpenRequest(
        connect: isize,
        verb: *const u16,
        object: *const u16,
        version: *const u16,
        referrer: *const u16,
        accept_types: *const *const u16,
        flags: u32,
    ) -> isize;
    fn WinHttpSendRequest(
        request: isize,
        headers: *const u16,
        headers_len: u32,
        optional: *mut c_void,
        optional_len: u32,
        total_len: u32,
        context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(request: isize, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        request: isize,
        info_level: u32,
        name: *const u16,
        buffer: *mut c_void,
        buffer_len: *mut u32,
        index: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(request: isize, available: *mut u32) -> i32;
    fn WinHttpReadData(request: isize, buffer: *mut c_void, to_read: u32, read: *mut u32) -> i32;
    fn WinHttpSetTimeouts(handle: isize, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpCloseHandle(handle: isize) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct WinHttpHandle(isize);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

/// Fetches the latest release metadata body from GitHub (HTTPS, 4–6 s timeouts).
fn fetch_latest_release() -> Result<String, String> {
    let agent = wide(&format!("OLED-Saver/{}", CURRENT_VERSION));
    let mut session = unsafe { WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, ptr::null(), ptr::null(), 0) };
    if session == 0 {
        session = unsafe { WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, ptr::null(), ptr::null(), 0) };
    }
    if session == 0 {
        return Err("Could not initialize WinHTTP".into());
    }
    let session = WinHttpHandle(session);

    let host = wide("api.github.com");
    let connect = unsafe { WinHttpConnect(session.0, host.as_ptr(), 443, 0) };
    if connect == 0 {
        return Err("Could not connect to GitHub".into());
    }
    let connect = WinHttpHandle(connect);
    unsafe {
        let _ = WinHttpSetTimeouts(connect.0, 4000, 4000, 6000, 6000);
    }

    let verb = wide("GET");
    let path = wide("/repos/pata-pon/oled-saver-rust/releases/latest");
    let request = unsafe {
        WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if request == 0 {
        return Err("Could not create the update request".into());
    }
    let request = WinHttpHandle(request);

    let headers = wide(&format!(
        "Accept: application/vnd.github+json\r\nUser-Agent: OLED-Saver/{}\r\nX-GitHub-Api-Version: 2022-11-28\r\n",
        CURRENT_VERSION
    ));
    let header_len = (headers.len() - 1) as u32;
    let ok = unsafe {
        WinHttpSendRequest(request.0, headers.as_ptr(), header_len, ptr::null_mut(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(request.0, ptr::null_mut()) != 0
    };
    if !ok {
        return Err("GitHub could not be reached".into());
    }

    let mut status: u32 = 0;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    let status_ok = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_len,
            ptr::null_mut(),
        ) != 0
    };
    if !status_ok {
        return Err("GitHub returned no HTTP status".into());
    }
    if status != 200 {
        return Err(format!("GitHub returned HTTP {status}"));
    }

    let mut body: Vec<u8> = Vec::new();
    loop {
        let mut available: u32 = 0;
        if unsafe { WinHttpQueryDataAvailable(request.0, &mut available) } == 0 {
            return Err("Failed to read the update response".into());
        }
        if available == 0 {
            break;
        }
        let chunk = available.min(16 * 1024) as usize;
        let mut buffer = vec![0u8; chunk];
        let mut read: u32 = 0;
        if unsafe { WinHttpReadData(request.0, buffer.as_mut_ptr() as *mut c_void, chunk as u32, &mut read) } == 0 {
            return Err("Failed to read the update response".into());
        }
        if read == 0 {
            break;
        }
        body.extend_from_slice(&buffer[..read as usize]);
        if body.len() > 512 * 1024 {
            return Err("Update response was unexpectedly large".into());
        }
    }
    String::from_utf8(body).map_err(|_| "Update response was not valid UTF-8".into())
}

/// Performs the update check synchronously (call from a background thread).
pub fn check_for_update() -> Result<Option<UpdateInfo>, String> {
    let body = fetch_latest_release()?;
    parse_latest_release(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_versions() {
        assert_eq!(parse_version("v2.1.0"), Some((2, 1, 0)));
        assert_eq!(parse_version(" 2.1.0 "), Some((2, 1, 0)));
        assert_eq!(parse_version("2.1.0-beta.2"), Some((2, 1, 0)));
        assert_eq!(parse_version("2.1"), Some((2, 1, 0)));
        assert_eq!(parse_version("banana"), None);
        assert_eq!(normalize_version("v2.1.0"), "2.1.0");
        assert!(is_newer("v2.1.0", "2.0.3"));
        assert!(is_newer("2.10.0", "2.9.9"));
        assert!(!is_newer("2.0.3", "2.0.3"));
        assert!(!is_newer("2.0.2", "2.0.3"));
        assert!(!is_newer("garbage", "2.0.3"));
        assert_eq!(CHECK_INTERVAL_SECS, 604_800);
    }

    #[test]
    fn parses_github_release_payload() {
        let newer = r#"{"tag_name":"v99.0.0","html_url":"https://github.com/pata-pon/oled-saver-rust/releases/tag/v99.0.0","name":"OLED Saver v99.0.0"}"#;
        let info = parse_latest_release(newer).unwrap().expect("newer release must be reported");
        assert_eq!(info.latest, "99.0.0");
        assert_eq!(info.url, "https://github.com/pata-pon/oled-saver-rust/releases/tag/v99.0.0");

        // Same version as this build -> no update.
        let same = format!(r#"{{"tag_name":"v{}","html_url":"https://example.invalid"}}"#, CURRENT_VERSION);
        assert!(parse_latest_release(&same).unwrap().is_none());

        // Older release -> no update.
        assert!(parse_latest_release(r#"{"tag_name":"v0.0.1"}"#).unwrap().is_none());

        // Invalid payloads -> error.
        assert!(parse_latest_release("not json").is_err());
        assert!(parse_latest_release(r#"{"name":"no tag"}"#).is_err());
        assert!(parse_latest_release(r#"{"tag_name":"beta"}"#).is_err());
    }

    #[test]
    fn stored_update_detects_available_release() {
        let newer = StoredUpdate { latest: "99.0.0".into(), url: "https://example.invalid/release".into() };
        assert!(newer.is_available());
        let info = newer.as_info().unwrap();
        assert_eq!(info.latest, "99.0.0");
        assert_eq!(info.url, "https://example.invalid/release");

        let stale = StoredUpdate { latest: CURRENT_VERSION.into(), url: String::new() };
        assert!(!stale.is_available());
        assert!(stale.as_info().is_none());

        let empty = StoredUpdate::default();
        assert!(!empty.is_available());
    }
}
