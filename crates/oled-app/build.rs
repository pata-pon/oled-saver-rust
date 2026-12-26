//! Embeds the Bauhaus app icon and version info into `oled-saver.exe` as a
//! Win32 resource. Windows 11 uses the executable's embedded icon for taskbar
//! buttons (window-class icons alone only cover the preview header / Alt-Tab),
//! and Explorer/shortcuts read it too.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    if let Ok(rc) = env::var("RC") {
        let p = PathBuf::from(rc);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(paths) = env::var_os("PATH") {
        for dir in env::split_paths(&paths) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for base in [
        env::var_os("ProgramFiles(x86)").map(PathBuf::from),
        env::var_os("ProgramFiles").map(PathBuf::from),
    ]
    .into_iter()
    .flatten()
    {
        for kit in ["Windows Kits\\10\\bin", "Windows Kits\\11\\bin"] {
            let Ok(entries) = fs::read_dir(base.join(kit)) else { continue };
            for entry in entries.flatten() {
                let cand = entry.path().join("x64").join("rc.exe");
                if !cand.is_file() {
                    continue;
                }
                let ver: Vec<u32> = entry
                    .file_name()
                    .to_string_lossy()
                    .split('.')
                    .map(|s| s.parse().unwrap_or(0))
                    .collect();
                if best.as_ref().map(|(v, _)| ver > *v).unwrap_or(true) {
                    best = Some((ver, cand));
                }
            }
        }
    }
    best.map(|(_, path)| path)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/OledSaverPixIcon.ico");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let Some(rc_exe) = find_rc() else {
        println!(
            "cargo:warning=rc.exe from the Windows SDK was not found; the executable icon/version resource will not be embedded"
        );
        return;
    };
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico = manifest.join("..").join("..").join("assets").join("OledSaverPixIcon.ico");
    let ico = ico.canonicalize().unwrap_or(ico);
    let ico_rc = ico.to_string_lossy().replace('\\', "/");
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    while parts.len() < 4 {
        parts.push(0);
    }
    let (a, b, c, d) = (parts[0], parts[1], parts[2], parts[3]);
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("oled-saver.rc");
    let res_path = out_dir.join("oled-saver.res");
    let script = format!(
        r#"1 ICON "{ico_rc}"

1 VERSIONINFO
FILEVERSION {a},{b},{c},{d}
PRODUCTVERSION {a},{b},{c},{d}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "OLED Saver contributors"
      VALUE "FileDescription", "OLED Saver"
      VALUE "FileVersion", "{version}.0"
      VALUE "InternalName", "oled-saver"
      VALUE "LegalCopyright", "MIT License - OLED Saver contributors"
      VALUE "OriginalFilename", "oled-saver.exe"
      VALUE "ProductName", "OLED Saver"
      VALUE "ProductVersion", "{version}.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico_rc = ico_rc,
        a = a,
        b = b,
        c = c,
        d = d,
        version = version
    );
    if let Err(err) = fs::write(&rc_path, script) {
        println!("cargo:warning=could not write resource script: {err}");
        return;
    }
    match Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .output()
    {
        Ok(out) if out.status.success() => {
            println!("cargo:rustc-link-arg-bin=oled-saver={}", res_path.display());
        }
        Ok(out) => println!(
            "cargo:warning=rc.exe failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(err) => println!("cargo:warning=could not run rc.exe: {err}"),
    }
}
