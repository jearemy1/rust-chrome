use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let cand = dir.join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        for v in versions {
            let cand = v.join("x64").join("rc.exe");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/rust-chrome.ico");
    println!("cargo:rerun-if-changed=assets/rust-chrome-64.rgba");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("assets").join("rust-chrome.ico");
    if !ico_path.is_file() {
        return;
    }
    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found; skipping Windows PE icon resource");
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_file = out_dir.join("rust_chrome.rc");
    let res_file = out_dir.join("rust_chrome.res");
    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.1.0".into());
    let mut parts = ver.split('.').map(|s| s.parse::<u16>().unwrap_or(0));
    let v1 = parts.next().unwrap_or(0);
    let v2 = parts.next().unwrap_or(1);
    let v3 = parts.next().unwrap_or(0);
    let v4 = parts.next().unwrap_or(0);

    let rc_body = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION {v1},{v2},{v3},{v4}
PRODUCTVERSION {v1},{v2},{v3},{v4}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "rust-chrome"
      VALUE "FileDescription", "rust-chrome Desktop Browser"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "rust-chrome"
      VALUE "OriginalFilename", "rust-chrome.exe"
      VALUE "ProductName", "rust-chrome"
      VALUE "ProductVersion", "{ver}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
    );

    if std::fs::write(&rc_file, rc_body).is_err() {
        return;
    }
    let status = Command::new(rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_file)
        .arg(&rc_file)
        .status();
    if let Ok(st) = status
        && st.success()
        && res_file.is_file()
    {
        println!("cargo:rustc-link-arg-bins={}", res_file.display());
    } else {
        println!("cargo:warning=rc.exe failed; skipping Windows PE icon resource");
    }
}
