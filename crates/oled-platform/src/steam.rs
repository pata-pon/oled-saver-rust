use std::collections::HashSet;
use std::ffi::{c_void, OsString};
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamGame {
    pub app_id: u32,
    pub name: String,
    pub install_dir: String,
    pub install_path_lower: String,
}

#[derive(Clone, Debug, Default)]
pub struct SteamLibrary {
    games: Vec<SteamGame>,
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        hkey: isize,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        value_type: *mut u32,
        data: *mut c_void,
        data_size: *mut u32,
    ) -> i32;
}

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
const RRF_RT_REG_SZ: u32 = 0x0000_0002;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_reg_string(hkey: isize, subkey: &str, value: &str) -> Option<String> {
    let subkey_w = wide(subkey);
    let value_w = wide(value);
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(
            hkey,
            subkey_w.as_ptr(),
            value_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != 0 || size == 0 {
        return None;
    }
    let mut buffer = vec![0u16; (size as usize).div_ceil(2) + 1];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            hkey,
            subkey_w.as_ptr(),
            value_w.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr() as *mut c_void,
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let text = OsString::from_wide(&buffer[..len])
        .to_string_lossy()
        .into_owned();
    let trimmed = text.trim().to_owned();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    let mut escaped = false;
    for ch in line.chars() {
        if in_quote {
            if escaped {
                current.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                tokens.push(std::mem::take(&mut current));
                in_quote = false;
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quote = true;
        }
    }
    tokens
}

fn parse_vdf_paths(text: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in text.lines() {
        let tokens = quoted_tokens(line);
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") {
            let path = tokens[1].replace('/', "\\");
            if !path.is_empty() {
                paths.push(PathBuf::from(path));
            }
        }
    }
    paths
}

fn parse_app_manifest(text: &str, common_dir: &Path) -> Option<SteamGame> {
    let mut app_id = None;
    let mut name = String::new();
    let mut install_dir = String::new();
    for line in text.lines() {
        let tokens = quoted_tokens(line);
        if tokens.len() < 2 {
            continue;
        }
        match tokens[0].to_ascii_lowercase().as_str() {
            "appid" => app_id = tokens[1].parse::<u32>().ok(),
            "name" => name = tokens[1].clone(),
            "installdir" => install_dir = tokens[1].replace('/', "\\"),
            _ => {}
        }
    }
    let app_id = app_id?;
    if name.is_empty() || install_dir.is_empty() {
        return None;
    }
    let install_path = common_dir.join(&install_dir);
    let install_path_lower = normalize_path(&install_path.to_string_lossy());
    Some(SteamGame {
        app_id,
        name,
        install_dir,
        install_path_lower,
    })
}

fn normalize_path(path: &str) -> String {
    path.replace('/', "\\").to_ascii_lowercase()
}

impl SteamLibrary {
    pub fn discover() -> Self {
        let Some(root) = find_steam_root() else {
            return Self::default();
        };
        let mut libraries = vec![root.clone()];
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = fs::read_to_string(&vdf_path) {
            for path in parse_vdf_paths(&text) {
                if !libraries
                    .iter()
                    .any(|existing| normalize_path(&existing.to_string_lossy()) == normalize_path(&path.to_string_lossy()))
                {
                    libraries.push(path);
                }
            }
        }
        let mut seen_apps = HashSet::new();
        let mut games = Vec::new();
        for library in libraries {
            let steamapps = library.join("steamapps");
            let common_dir = steamapps.join("common");
            let Ok(entries) = fs::read_dir(&steamapps) else {
                continue;
            };
            for entry in entries.flatten() {
                let file_name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if !file_name.starts_with("appmanifest_") || !file_name.ends_with(".acf") {
                    continue;
                }
                if let Ok(text) = fs::read_to_string(entry.path()) {
                    if let Some(game) = parse_app_manifest(&text, &common_dir) {
                        if seen_apps.insert(game.app_id) {
                            games.push(game);
                        }
                    }
                }
            }
        }
        games.sort_by(|a, b| b.install_path_lower.len().cmp(&a.install_path_lower.len()));
        Self { games }
    }

    pub fn find_by_exe(&self, exe_path: &str) -> Option<&SteamGame> {
        let normalized = normalize_path(exe_path);
        self.games
            .iter()
            .find(|game| normalized.starts_with(&game.install_path_lower))
    }
}

fn find_steam_root() -> Option<PathBuf> {
    let mut candidate = read_reg_string(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath");
    if candidate.is_none() {
        candidate = read_reg_string(
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        );
    }
    if candidate.is_none() {
        candidate = read_reg_string(HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath");
    }
    candidate
        .map(|p| PathBuf::from(p.replace('/', "\\")))
        .filter(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vdf_library_paths() {
        let vdf = r#"
"libraryfolders"
{
    "0"
    {
        "path"        "C:\\Program Files (x86)\\Steam"
    }
    "1"
    {
        "path"        "D:\\SteamLibrary"
    }
}
"#;
        let paths = parse_vdf_paths(vdf);
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[1], PathBuf::from(r"D:\SteamLibrary"));
    }

    #[test]
    fn matches_steam_game_by_executable() {
        let library = SteamLibrary {
            games: vec![SteamGame {
                app_id: 1091500,
                name: "Cyberpunk 2077".into(),
                install_dir: "Cyberpunk 2077".into(),
                install_path_lower: normalize_path(r"D:\SteamLibrary\steamapps\common\Cyberpunk 2077"),
            }],
        };
        let found = library.find_by_exe(r"D:\SteamLibrary\steamapps\common\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe");
        assert_eq!(found.unwrap().app_id, 1091500);
        assert!(library.find_by_exe(r"C:\Windows\System32\notepad.exe").is_none());
    }
}
