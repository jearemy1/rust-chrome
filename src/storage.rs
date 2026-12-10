use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const MAX_PROFILES: usize = 16;
pub const MAX_CLOSED_TABS: usize = 25;
pub const MAX_SESSION_TABS: usize = 64;
pub const MAX_DOWNLOADS: usize = 200;
const NAME_REJECT: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|', '.'];
const DANGEROUS_EXTS: &[&str] = &[
    "exe", "msi", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "scr", "com", "pif", "hta",
    "jar", "wsf", "wsh", "reg", "cpl", "lnk", "url", "iso", "img", "vhd", "vhdx", "chm",
    "msc", "application", "appref-ms", "scf", "settingcontent-ms",
];

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub theme: String,
    pub home: String,
    pub search_url: String,
    pub adblock: bool,
    pub zoom: f64,
    #[serde(default)]
    pub allowed_sites: Vec<String>,
    #[serde(default = "default_true")]
    pub restore_session: bool,
    #[serde(default = "default_true")]
    pub hardware_acceleration: bool,
    #[serde(default)]
    pub adblock_exceptions: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "light".into(),
            home: "https://www.google.com".into(),
            search_url: "https://www.google.com/search?q={}".into(),
            adblock: true,
            zoom: 1.0,
            allowed_sites: Vec::new(),
            restore_session: true,
            hardware_acceleration: true,
            adblock_exceptions: Vec::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct HistoryEntry {
    pub title: String,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Profile {
    pub name: String,
    pub incognito: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct SessionState {
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
    #[serde(default)]
    pub active_index: usize,
    #[serde(default)]
    pub closed: Vec<SessionTab>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    InProgress,
    Completed,
    Failed,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DownloadEntry {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub path: String,
    pub status: DownloadStatus,
    #[serde(default)]
    pub dangerous: bool,
}

pub fn is_restorable_closed_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed == "about:blank" {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    if low == "rustchrome://newtab"
        || low.starts_with("rustchrome://warning")
        || low.starts_with("rustchrome://error")
    {
        return false;
    }
    low.starts_with("http://") || low.starts_with("https://") || low.starts_with("rustchrome://")
}

pub fn is_dangerous_download(filename: &str) -> bool {
    let cleaned = filename.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let Some(ext) = Path::new(cleaned).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let low = ext.to_ascii_lowercase();
    DANGEROUS_EXTS.contains(&low.as_str())
}

pub fn normalize_loaded_downloads(entries: &mut [DownloadEntry]) {
    for e in entries {
        if e.status == DownloadStatus::InProgress {
            e.status = DownloadStatus::Failed;
        }
    }
}

pub fn unique_download_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("download");
    let ext = path.extension().and_then(|e| e.to_str());
    for n in 1..1000u32 {
        let name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Default".into(),
            incognito: false,
        }
    }
}

pub fn base_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("rust-chrome")
}

pub fn sanitize_name(name: &str) -> String {
    let n: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !NAME_REJECT.contains(c))
        .take(24)
        .collect();
    if n.is_empty() {
        "Profile".into()
    } else {
        n
    }
}

pub fn data_dir_for(name: &str) -> PathBuf {
    base_dir().join("profiles").join(sanitize_name(name))
}

pub fn extensions_dir_for(name: &str) -> PathBuf {
    data_dir_for(name).join("extensions")
}

pub fn legacy_history_file(profile: &str) -> String {
    format!("history_{}.json", sanitize_name(profile))
}

pub fn load_json_at<T: DeserializeOwned + Default>(path: &Path) -> T {
    match std::fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => T::default(),
    }
}

pub fn save_json_at<T: Serialize>(path: &Path, v: &T) {
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(s) = serde_json::to_string_pretty(v) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, &s).is_ok()
        && std::fs::rename(&tmp, path).is_err()
    {
        let _ = std::fs::write(path, &s);
        let _ = std::fs::remove_file(&tmp);
    }
}

pub fn load_json<T: DeserializeOwned + Default>(name: &str) -> T {
    load_json_at(&base_dir().join(name))
}

pub fn save_json<T: Serialize>(name: &str, v: &T) {
    save_json_at(&base_dir().join(name), v);
}

pub fn load_profile_json<T: DeserializeOwned + Default>(
    profile: &str,
    file: &str,
    legacy_name: Option<&str>,
) -> T {
    let p = data_dir_for(profile).join(file);
    if p.exists() {
        return load_json_at(&p);
    }
    if let Some(legacy) = legacy_name {
        let lp = base_dir().join(legacy);
        if lp.exists() {
            return load_json_at(&lp);
        }
    }
    T::default()
}

pub fn save_profile_json<T: Serialize>(profile: &str, file: &str, v: &T) {
    save_json_at(&data_dir_for(profile).join(file), v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_names_cannot_traverse() {
        assert_eq!(sanitize_name("../..\\Windows"), "Windows");
        let dir = data_dir_for("..\\..\\evil");
        assert!(!dir.to_string_lossy().contains(".."));
    }

    #[test]
    fn atomic_save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join("rust-chrome-storage-test");
        let path = dir.join("test_settings.json");
        let _ = std::fs::remove_dir_all(&dir);
        let s = Settings {
            theme: "dark".into(),
            zoom: 1.25,
            ..Settings::default()
        };
        save_json_at(&path, &s);
        let loaded: Settings = load_json_at(&path);
        assert_eq!(loaded.theme, "dark");
        assert!((loaded.zoom - 1.25).abs() < f64::EPSILON);
        assert!(loaded.restore_session);
        assert!(loaded.hardware_acceleration);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_and_download_helpers() {
        assert!(is_restorable_closed_url("https://example.com"));
        assert!(is_restorable_closed_url("rustchrome://history"));
        assert!(!is_restorable_closed_url("rustchrome://newtab"));
        assert!(!is_restorable_closed_url("rustchrome://warning?token=abc"));
        assert!(!is_restorable_closed_url("about:blank"));

        assert!(is_dangerous_download("setup.EXE"));
        assert!(is_dangerous_download("script.ps1"));
        assert!(is_dangerous_download("shortcut.lnk "));
        assert!(is_dangerous_download("image.iso."));
        assert!(!is_dangerous_download("report.pdf"));

        let mut dls = vec![DownloadEntry {
            id: 1,
            url: "https://example.com/a.zip".into(),
            filename: "a.zip".into(),
            path: "a.zip".into(),
            status: DownloadStatus::InProgress,
            dangerous: false,
        }];
        normalize_loaded_downloads(&mut dls);
        assert_eq!(dls[0].status, DownloadStatus::Failed);

        let dir = std::env::temp_dir().join("rust-chrome-dl-unique-test");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let orig = dir.join("file.txt");
        let _ = std::fs::write(&orig, "x");
        let unique = unique_download_path(&orig);
        assert_eq!(unique.file_name().and_then(|s| s.to_str()), Some("file (1).txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
