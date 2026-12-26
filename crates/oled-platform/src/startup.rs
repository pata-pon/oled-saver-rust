#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(hkey: isize, subkey: *const u16, options: u32, sam: u32, result: *mut isize) -> i32;
    fn RegSetValueExW(hkey: isize, name: *const u16, reserved: u32, ty: u32, data: *const u8, size: u32) -> i32;
    fn RegDeleteValueW(hkey: isize, name: *const u16) -> i32;
    fn RegCloseKey(hkey: isize) -> i32;
}

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const KEY_SET_VALUE: u32 = 0x0002;
const REG_SZ: u32 = 1;
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "OledSaver";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn set_enabled(enabled: bool, exe_path: &str) -> bool {
    let subkey = wide(RUN_SUBKEY);
    let value = wide(VALUE_NAME);
    let mut hkey = 0isize;
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) };
    if status != 0 {
        return false;
    }
    let ok = if enabled {
        let data = format!("\"{}\"", exe_path);
        let bytes: Vec<u16> = data.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            RegSetValueExW(hkey, value.as_ptr(), 0, REG_SZ, bytes.as_ptr() as *const u8, (bytes.len() * 2) as u32) == 0
        }
    } else {
        unsafe { RegDeleteValueW(hkey, value.as_ptr()) == 0 || true }
    };
    unsafe {
        RegCloseKey(hkey);
    }
    ok
}
