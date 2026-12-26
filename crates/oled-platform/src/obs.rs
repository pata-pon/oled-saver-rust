//! OBS Studio detection for the hardware-monitor OBS widget.
//!
//! - Always detects whether OBS is running (obs64.exe / obs32.exe / obs.exe).
//! - When OBS's built-in WebSocket server (obs-websocket v5) is enabled, the
//!   server port/password are read from OBS's own config and a tiny localhost
//!   WebSocket client queries `GetRecordStatus` so the widget can show
//!   recording (red), paused (yellow) or not recording (gray).
//! - If the WebSocket server is disabled/unreachable, OBS still counts as
//!   "running" (gray = not recording / unknown), and nothing blocks or fails.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObsSnapshot {
    pub running: bool,
    pub connected: bool,
    pub recording: bool,
    pub paused: bool,
}

pub struct ObsService {
    cached: ObsSnapshot,
    log: LogTail,
}

impl ObsService {
    pub fn new() -> Self {
        Self { cached: ObsSnapshot::default(), log: LogTail::default() }
    }

    /// Polls OBS process presence and its record state. Prefers OBS WebSocket
    /// (`GetRecordStatus`) when the server is enabled; otherwise derives the
    /// state from OBS's live session log (`Recording Start/Stop`, pause/unpause).
    /// Intended to be called from the worker thread about once a second.
    pub fn poll(&mut self) -> ObsSnapshot {
        if !is_obs_running() {
            self.cached = ObsSnapshot::default();
            self.log.reset();
            return self.cached.clone();
        }
        if let Some((recording, paused)) = read_websocket_config().and_then(|cfg| query_record_status(&cfg)) {
            self.cached = ObsSnapshot { running: true, connected: true, recording, paused: recording && paused };
            return self.cached.clone();
        }
        // Fallback: parse the live OBS session log (works without WebSocket).
        self.log.poll();
        self.cached = ObsSnapshot {
            running: true,
            connected: false,
            recording: self.log.recording,
            paused: self.log.recording && self.log.paused,
        };
        self.cached.clone()
    }
}

#[derive(Default)]
struct LogTail {
    path: Option<std::path::PathBuf>,
    offset: u64,
    recording: bool,
    paused: bool,
}

impl LogTail {
    fn reset(&mut self) {
        self.path = None;
        self.offset = 0;
        self.recording = false;
        self.paused = false;
    }

    fn poll(&mut self) {
        let Some(dir) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("obs-studio").join("logs")) else {
            self.reset();
            return;
        };
        let latest = std::fs::read_dir(&dir).ok().and_then(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("txt")).unwrap_or(false))
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    Some((meta.modified().ok()?, e.path()))
                })
                .max_by(|a, b| a.0.cmp(&b.0))
                .map(|(_, p)| p)
        });
        let Some(path) = latest else {
            self.reset();
            return;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            self.reset();
            return;
        };
        let len = meta.len();
        if self.path.as_ref() != Some(&path) || len < self.offset {
            self.path = Some(path.clone());
            self.offset = 0;
            self.recording = false;
            self.paused = false;
        }
        use std::io::{Seek, SeekFrom};
        let Ok(mut file) = std::fs::File::open(&path) else { return; };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        // Cap each incremental read so a huge log never stalls the worker.
        let mut buf = Vec::new();
        if file.take(2 * 1024 * 1024).read_to_end(&mut buf).is_err() {
            return;
        }
        let Some(last_nl) = buf.iter().rposition(|&b| b == b'\n') else {
            return;
        };
        let text = String::from_utf8_lossy(&buf[..=last_nl]);
        for line in text.lines() {
            apply_log_line(line, &mut self.recording, &mut self.paused);
        }
        self.offset += (last_nl + 1) as u64;
    }
}

fn apply_log_line(line: &str, recording: &mut bool, paused: &mut bool) {
    let l = line.to_ascii_lowercase();
    if l.contains("==== recording start") || l.contains("starting recording due to") {
        *recording = true;
        *paused = false;
    } else if l.contains("==== recording stop") || l.contains("stopping recording due to") || l.contains("output 'simple_file_output': stopping") {
        *recording = false;
        *paused = false;
    } else if l.contains("unpausing recording")
        || l.contains("resuming recording")
        || l.contains("unpause recording")
        || l.contains("resume recording")
        || (l.contains("output") && (l.contains("unpaused") || l.contains("resumed") || l.contains("resuming")))
    {
        *paused = false;
    } else if l.contains("pausing recording") || (l.contains("output") && l.contains("paused")) {
        if *recording {
            *paused = true;
        }
    }
}

impl Default for ObsService {
    fn default() -> Self {
        Self::new()
    }
}

/// True when an OBS Studio process is running.
pub fn is_obs_running() -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false; };
        let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let name = exe_name(&entry.szExeFile);
                if name.eq_ignore_ascii_case("obs64.exe") || name.eq_ignore_ascii_case("obs32.exe") || name.eq_ignore_ascii_case("obs.exe") {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

fn exe_name(raw: &[u16]) -> String {
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    String::from_utf16_lossy(&raw[..end])
}

struct WsConfig {
    port: u16,
    password: String,
}

/// Reads OBS's obs-websocket configuration (`server_enabled`, port, password).
/// Returns None when OBS has no WebSocket config or the server is disabled.
fn read_websocket_config() -> Option<WsConfig> {
    let appdata = std::env::var_os("APPDATA")?;
    let path = std::path::PathBuf::from(appdata)
        .join("obs-studio")
        .join("plugin_config")
        .join("obs-websocket")
        .join("config.json");
    let text = std::fs::read_to_string(path).ok()?;
    parse_websocket_config(&text)
}

fn parse_websocket_config(text: &str) -> Option<WsConfig> {
    let v: Value = serde_json::from_str(text).ok()?;
    let enabled = v.get("server_enabled").and_then(|x| x.as_bool()).unwrap_or(false);
    if !enabled {
        return None;
    }
    let port = v.get("server_port").and_then(|x| x.as_u64()).unwrap_or(4455).clamp(1, 65535) as u16;
    let password = v.get("server_password").and_then(|x| x.as_str()).unwrap_or("").to_string();
    Some(WsConfig { port, password })
}

// ---------------------------------------------------------------------------
// Minimal localhost WebSocket client (RFC 6455, text frames only)
// ---------------------------------------------------------------------------

fn query_record_status(cfg: &WsConfig) -> Option<(bool, bool)> {
    let addr = SocketAddr::from(([127, 0, 0, 1], cfg.port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(280)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(450)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_nodelay(true);

    // HTTP upgrade handshake.
    let key = "b2xlZC1zYXZlci1vYnM="; // fixed valid base64 nonce
    let request = format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
        cfg.port, key
    );
    stream.write_all(request.as_bytes()).ok()?;
    let mut header = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while header.len() < 4096 {
        if stream.read_exact(&mut byte).is_err() {
            return None;
        }
        header.push(byte[0]);
        if header.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let header_text = String::from_utf8_lossy(&header);
    if !header_text.starts_with("HTTP/1.1 101") && !header_text.starts_with("HTTP/1.0 101") {
        return None;
    }

    // OBS sends Hello first (op 0).
    let (hello_op, hello_payload) = read_frame(&mut stream)?;
    if hello_op != 1 {
        return None;
    }
    let hello: Value = serde_json::from_slice(&hello_payload).ok()?;
    if hello.get("op").and_then(|v| v.as_i64()) != Some(0) {
        return None;
    }
    let d = hello.get("d")?;
    let rpc_version = d.get("rpcVersion").and_then(|v| v.as_i64()).unwrap_or(1);
    let mut identify = json!({ "op": 1, "d": { "rpcVersion": rpc_version, "eventSubscriptions": 0 } });
    if let Some(auth) = d.get("authentication") {
        let challenge = auth.get("challenge").and_then(|v| v.as_str()).unwrap_or("");
        let salt = auth.get("salt").and_then(|v| v.as_str()).unwrap_or("");
        let secret = base64_encode(&sha1(format!("{}{}", cfg.password, salt).as_bytes()));
        let auth_value = base64_encode(&sha1(format!("{}{}", secret, challenge).as_bytes()));
        identify["d"]["authentication"] = Value::String(auth_value);
    }
    write_frame(&mut stream, 1, identify.to_string().as_bytes())?;

    // Ask for the current record status.
    let request_id = "oled-saver-obs";
    let req = json!({ "op": 6, "d": { "requestType": "GetRecordStatus", "requestId": request_id } });
    write_frame(&mut stream, 1, req.to_string().as_bytes())?;

    let mut result = None;
    for _ in 0..24 {
        let (op, payload) = match read_frame(&mut stream) {
            Some(f) => f,
            None => break,
        };
        if op == 9 {
            // ping -> pong
            let _ = write_frame(&mut stream, 10, &payload);
            continue;
        }
        if op == 8 {
            break;
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&payload) else { continue; };
        if msg.get("op").and_then(|v| v.as_i64()) != Some(7) {
            continue;
        }
        if msg.get("d").and_then(|v| v.get("requestId")).and_then(|v| v.as_str()) != Some(request_id) {
            continue;
        }
        let d = &msg["d"];
        let ok = d.get("requestStatus").and_then(|v| v.get("result")).and_then(|v| v.as_bool()).unwrap_or(false);
        if !ok {
            break;
        }
        let data = &d["responseData"];
        let active = data.get("outputActive").and_then(|v| v.as_bool()).unwrap_or(false);
        let paused = data.get("outputPaused").and_then(|v| v.as_bool()).unwrap_or(false);
        result = Some((active, paused));
        break;
    }
    let _ = write_frame(&mut stream, 8, &[]);
    result
}

fn read_frame(stream: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
    let mut hdr = [0u8; 2];
    stream.read_exact(&mut hdr).ok()?;
    let opcode = hdr[0] & 0x0f;
    let masked = hdr[1] & 0x80 != 0;
    let mut len = (hdr[1] & 0x7f) as usize;
    if len == 126 {
        let mut b = [0u8; 2];
        stream.read_exact(&mut b).ok()?;
        len = u16::from_be_bytes(b) as usize;
    } else if len == 127 {
        let mut b = [0u8; 8];
        stream.read_exact(&mut b).ok()?;
        let v = u64::from_be_bytes(b);
        if v > 1_000_000 {
            return None;
        }
        len = v as usize;
    }
    if len > 1_000_000 {
        return None;
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask).ok()?;
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).ok()?;
    if masked {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= mask[i % 4];
        }
    }
    Some((opcode, payload))
}

fn write_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) -> Option<()> {
    let mut frame = Vec::with_capacity(payload.len() + 14);
    frame.push(0x80 | (opcode & 0x0f));
    let len = payload.len();
    if len < 126 {
        frame.push(0x80 | len as u8);
    } else if len <= 65535 {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    let mask = [0x5Au8, 0x31, 0xC7, 0x09];
    frame.extend_from_slice(&mask);
    for (i, b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    stream.write_all(&frame).ok()?;
    stream.flush().ok()?;
    Some(())
}

// ---------------------------------------------------------------------------
// SHA-1 + Base64 (for the WebSocket handshake / OBS auth)
// ---------------------------------------------------------------------------

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_and_base64_vectors() {
        let digest = sha1(b"abc");
        let hex: String = digest.iter().map(|b| format!("{:02x}", b)).collect();
        assert_eq!(hex, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"M"), "TQ==");
        let key = "dGhlIHNhbXBsZSBub25jZQ==258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
        assert_eq!(base64_encode(&sha1(key.as_bytes())), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn obs_log_state_machine() {
        let mut rec = false;
        let mut paused = false;
        apply_log_line("16:12:53.232: Starting recording due to hotkey", &mut rec, &mut paused);
        assert!(rec && !paused);
        apply_log_line("17:29:16.262: Pausing recording due to hotkey", &mut rec, &mut paused);
        assert!(rec && paused);
        apply_log_line("17:29:16.262: output simple_file_output paused", &mut rec, &mut paused);
        assert!(rec && paused);
        apply_log_line("17:30:00.000: Unpausing recording due to hotkey", &mut rec, &mut paused);
        assert!(rec && !paused);
        apply_log_line("17:31:00.000: Stopping recording due to hotkey", &mut rec, &mut paused);
        assert!(!rec && !paused);
        apply_log_line("17:32:00.000: ==== Recording Start ====", &mut rec, &mut paused);
        apply_log_line("17:33:00.000: ==== Recording Stop ====", &mut rec, &mut paused);
        assert!(!rec && !paused);
    }

    #[test]
    fn obs_websocket_config_parsing() {
        let cfg = parse_websocket_config(r#"{"server_enabled":true,"server_port":4455,"server_password":"secret"}"#).unwrap();
        assert_eq!(cfg.port, 4455);
        assert_eq!(cfg.password, "secret");
        assert!(parse_websocket_config(r#"{"server_enabled":false,"server_port":4455}"#).is_none());
        assert!(parse_websocket_config("not json").is_none());
        let defaults = parse_websocket_config(r#"{"server_enabled":true}"#).unwrap();
        assert_eq!(defaults.port, 4455);
        assert!(defaults.password.is_empty());
    }
}
