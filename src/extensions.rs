use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Hidden built-in Chrome helper component that has no UI or standalone support in WebView2.
const SKIP_CHROME_IDS: &[&str] = &["nmmhkkegccagdldgiimedpiccmgmieda"];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ExtensionRecord {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u32,
    pub path: String,
    #[serde(default)]
    pub popup_path: Option<String>,
    #[serde(default)]
    pub options_path: Option<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub chrome_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ChromeProfileInfo {
    pub dir_name: String,
    pub display_name: String,
    pub extension_count: usize,
    #[serde(default)]
    pub is_last_used: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChromeExtensionCandidate {
    pub chrome_id: String,
    pub profile_dir: String,
    pub profile_label: String,
    pub info: ManifestInfo,
    pub source_dir: PathBuf,
}

fn default_enabled() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u32,
    pub popup_path: Option<String>,
    pub options_path: Option<String>,
}

fn clean_rel_page(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim().trim_start_matches('/');
    if s.is_empty() || s.contains("://") || s.contains("..") {
        return None;
    }
    Some(s.to_string())
}

fn read_i18n_entry(msg_path: &Path, inner: &str) -> Option<String> {
    let raw = std::fs::read_to_string(msg_path).ok()?;
    let v: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let msg = v
        .get(inner)
        .or_else(|| {
            v.as_object().and_then(|obj| {
                obj.iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(inner))
                    .map(|(_, val)| val)
            })
        })
        .and_then(|entry| entry.get("message"))
        .and_then(|m| m.as_str())?;
    let clean = msg.trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

fn resolve_i18n_msg(dir: &Path, default_locale: Option<&str>, val: &str) -> String {
    let trimmed = val.trim();
    if let Some(inner) = trimmed.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) {
        let mut candidates: Vec<String> = Vec::new();
        if let Some(loc) = default_locale.filter(|l| !l.trim().is_empty()) {
            candidates.push(loc.trim().to_string());
        }
        for fallback in ["en", "en_US", "en-US", "id"] {
            if !candidates.iter().any(|c| c.eq_ignore_ascii_case(fallback)) {
                candidates.push(fallback.to_string());
            }
        }
        let locales_dir = dir.join("_locales");
        for loc in &candidates {
            if let Some(found) = read_i18n_entry(&locales_dir.join(loc).join("messages.json"), inner)
            {
                return found;
            }
        }
        if let Ok(entries) = std::fs::read_dir(&locales_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir()
                    && let Some(found) = read_i18n_entry(&path.join("messages.json"), inner)
                {
                    return found;
                }
            }
        }
    }
    trimmed.to_string()
}

/// Strip Windows `\\?\` verbatim path prefix so WebView2/Chromium accepts the path cleanly.
pub fn clean_local_path(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        p.to_path_buf()
    }
}

/// Resolve the unpacked extension root directory (supports a single nested folder from ZIP archives).
pub fn resolve_extension_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("manifest.json").is_file() {
        return Some(dir.to_path_buf());
    }
    let mut subdirs = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir());
    let first = subdirs.next()?;
    if subdirs.next().is_none() && first.join("manifest.json").is_file() {
        return Some(first);
    }
    None
}

/// Inspect an unpacked Chrome/Edge extension directory containing `manifest.json`.
pub fn inspect_extension_dir(dir: &Path) -> Result<ManifestInfo, String> {
    if !dir.is_dir() {
        return Err("Extension path is not a directory".into());
    }
    let manifest_path = dir.join("manifest.json");
    if !manifest_path.is_file() {
        return Err("Folder does not contain manifest.json".into());
    }
    let raw = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Failed to read manifest.json: {e}"))?;
    let v: serde_json::Value = serde_json::from_str(raw.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Invalid manifest.json: {e}"))?;

    let manifest_version = v
        .get("manifest_version")
        .and_then(|x| x.as_u64())
        .unwrap_or(3) as u32;
    let default_locale = v.get("default_locale").and_then(|x| x.as_str());

    let raw_name = v
        .get("name")
        .and_then(|x| x.as_str())
        .map(|s| resolve_i18n_msg(dir, default_locale, s))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            dir.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Extension")
                .to_string()
        });

    let version = v
        .get("version")
        .and_then(|x| x.as_str())
        .unwrap_or("0.0.0")
        .trim()
        .to_string();

    let description = v
        .get("description")
        .and_then(|x| x.as_str())
        .map(|s| resolve_i18n_msg(dir, default_locale, s))
        .unwrap_or_default();

    let popup_path = clean_rel_page(
        v.get("action")
            .and_then(|a| a.get("default_popup"))
            .and_then(|p| p.as_str())
            .or_else(|| {
                v.get("browser_action")
                    .and_then(|a| a.get("default_popup"))
                    .and_then(|p| p.as_str())
            })
            .or_else(|| {
                v.get("page_action")
                    .and_then(|a| a.get("default_popup"))
                    .and_then(|p| p.as_str())
            })
            .or_else(|| {
                v.get("side_panel")
                    .and_then(|s| s.get("default_path"))
                    .and_then(|p| p.as_str())
            }),
    );

    let options_path = clean_rel_page(
        v.get("options_ui")
            .and_then(|o| o.get("page"))
            .and_then(|p| p.as_str())
            .or_else(|| v.get("options_page").and_then(|p| p.as_str())),
    );

    Ok(ManifestInfo {
        name: raw_name,
        version,
        description,
        manifest_version,
        popup_path,
        options_path,
    })
}

/// Build a safe `chrome-extension://<id>/<page>` URL for an installed extension page.
pub fn extension_page_url(id: &str, rel_page: &str) -> Option<String> {
    let clean_id = id.trim();
    if clean_id.is_empty()
        || !clean_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    let clean_rel = clean_rel_page(Some(rel_page))?;
    Some(format!("chrome-extension://{clean_id}/{clean_rel}"))
}

pub fn chrome_user_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|p| p.join("Google").join("Chrome").join("User Data"))
        .filter(|p| p.is_dir())
}

fn is_chrome_ext_id(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|b| matches!(b, b'a'..=b'p' | b'0'..=b'9'))
}

pub fn parse_version_parts(raw: &str) -> Vec<u64> {
    raw.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<u64>().ok())
        .collect()
}

fn read_chrome_local_state(user_data: &Path) -> (HashMap<String, String>, Option<String>) {
    let mut out = HashMap::new();
    let Ok(raw) = std::fs::read_to_string(user_data.join("Local State")) else {
        return (out, None);
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return (out, None);
    };
    let last_used = v
        .get("profile")
        .and_then(|p| p.get("last_used"))
        .and_then(|s| s.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(cache) = v
        .get("profile")
        .and_then(|p| p.get("info_cache"))
        .and_then(|c| c.as_object())
    {
        for (dir_name, meta) in cache {
            if let Some(name) = meta
                .get("name")
                .and_then(|n| n.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.insert(dir_name.clone(), name.to_string());
            }
        }
    }
    (out, last_used)
}

fn read_chrome_profile_names(user_data: &Path) -> HashMap<String, String> {
    read_chrome_local_state(user_data).0
}

fn latest_extension_version_dir(ext_dir: &Path) -> Option<(PathBuf, ManifestInfo)> {
    let mut best: Option<(Vec<u64>, PathBuf, ManifestInfo)> = None;
    let Ok(entries) = std::fs::read_dir(ext_dir) else {
        return None;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() || !path.join("manifest.json").is_file() {
            continue;
        }
        let Ok(info) = inspect_extension_dir(&path) else {
            continue;
        };
        let folder_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let ver_key = parse_version_parts(if info.version.is_empty() {
            folder_name
        } else {
            &info.version
        });
        let replace = best
            .as_ref()
            .is_none_or(|(cur_ver, _, _)| ver_key > *cur_ver);
        if replace {
            best = Some((ver_key, path, info));
        }
    }
    best.map(|(_, path, info)| (path, info))
}

pub fn list_chrome_profiles_in(user_data: &Path) -> Vec<ChromeProfileInfo> {
    if !user_data.is_dir() {
        return Vec::new();
    }
    let (display_names, last_used) = read_chrome_local_state(user_data);
    let mut profiles = Vec::new();
    let Ok(entries) = std::fs::read_dir(user_data) else {
        return profiles;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(dir_name) = p.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        if dir_name.eq_ignore_ascii_case("Guest Profile")
            || dir_name.eq_ignore_ascii_case("System Profile")
        {
            continue;
        }
        let is_user_dir = dir_name == "Default" || dir_name.starts_with("Profile ");
        if !is_user_dir {
            continue;
        }
        let has_data = p.join("Preferences").is_file()
            || p.join("Bookmarks").is_file()
            || p.join("Extensions").is_dir();
        if !has_data {
            continue;
        }
        let count = discover_profile_extensions(&p, &dir_name, &display_names).len();
        let display_name = display_names
            .get(&dir_name)
            .cloned()
            .unwrap_or_else(|| dir_name.clone());
        let is_last = last_used.as_deref() == Some(dir_name.as_str());
        profiles.push(ChromeProfileInfo {
            dir_name,
            display_name,
            extension_count: count,
            is_last_used: is_last,
        });
    }
    profiles.sort_by(|a, b| {
        b.is_last_used
            .cmp(&a.is_last_used)
            .then_with(|| a.dir_name.cmp(&b.dir_name))
    });
    profiles
}

pub fn list_chrome_profiles() -> Vec<ChromeProfileInfo> {
    chrome_user_data_dir()
        .map(|d| list_chrome_profiles_in(&d))
        .unwrap_or_default()
}

fn discover_profile_extensions(
    profile_path: &Path,
    dir_name: &str,
    display_names: &HashMap<String, String>,
) -> Vec<ChromeExtensionCandidate> {
    let mut out = Vec::new();
    let ext_root = profile_path.join("Extensions");
    let Ok(ext_dirs) = std::fs::read_dir(&ext_root) else {
        return out;
    };
    let label = display_names
        .get(dir_name)
        .filter(|n| *n != dir_name)
        .map(|n| format!("{n} ({dir_name})"))
        .unwrap_or_else(|| dir_name.to_string());
    for ext_entry in ext_dirs.flatten() {
        let ext_path = ext_entry.path();
        if !ext_path.is_dir() {
            continue;
        }
        let Some(eid) = ext_path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !is_chrome_ext_id(eid) || SKIP_CHROME_IDS.contains(&eid) {
            continue;
        }
        if let Some((ver_dir, info)) = latest_extension_version_dir(&ext_path) {
            out.push(ChromeExtensionCandidate {
                chrome_id: eid.to_string(),
                profile_dir: dir_name.to_string(),
                profile_label: label.clone(),
                info,
                source_dir: clean_local_path(&ver_dir),
            });
        }
    }
    out
}

/// Discover Chrome extensions across all Chrome profiles (or one selected `profile_filter`).
/// Deduplicates by Chrome extension ID, keeping the newest installed version.
pub fn discover_chrome_extensions_in(
    user_data: &Path,
    profile_filter: Option<&str>,
) -> Vec<ChromeExtensionCandidate> {
    if !user_data.is_dir() {
        return Vec::new();
    }
    let display_names = read_chrome_profile_names(user_data);
    let mut by_id: HashMap<String, ChromeExtensionCandidate> = HashMap::new();
    let filter = profile_filter.map(str::trim).filter(|s| !s.is_empty());

    let Ok(entries) = std::fs::read_dir(user_data) else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(dir_name) = p.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
            continue;
        };
        if let Some(want) = filter
            && dir_name != want
        {
            continue;
        }
        for cand in discover_profile_extensions(&p, &dir_name, &display_names) {
            let replace = by_id.get(&cand.chrome_id).is_none_or(|cur| {
                parse_version_parts(&cand.info.version) > parse_version_parts(&cur.info.version)
            });
            if replace {
                by_id.insert(cand.chrome_id.clone(), cand);
            }
        }
    }
    let mut list: Vec<ChromeExtensionCandidate> = by_id.into_values().collect();
    list.sort_by_key(|a| a.info.name.to_ascii_lowercase());
    list
}

pub fn discover_chrome_extensions(profile_filter: Option<&str>) -> Vec<ChromeExtensionCandidate> {
    chrome_user_data_dir()
        .map(|d| discover_chrome_extensions_in(&d, profile_filter))
        .unwrap_or_default()
}

/// Copy a Chrome extension directory into rust-chrome's managed profile folder cleanly,
/// skipping symlinks/junctions to prevent directory loops or traversal.
pub fn copy_dir_clean(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("Failed to create extension folder: {e}"))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("Failed to read source extension: {e}"))?;
    for entry in entries.flatten() {
        let src_path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&src_path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let dst_path = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_clean(&src_path, &dst_path)?;
        } else if meta.is_file() {
            std::fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("Failed to copy extension file: {e}"))?;
        }
    }
    Ok(())
}

/// Stage a synced Chrome extension copy inside `<managed_root>/chrome-<chrome_id>`.
pub fn stage_chrome_extension_copy(
    cand: &ChromeExtensionCandidate,
    managed_root: &Path,
) -> Result<PathBuf, String> {
    if !is_chrome_ext_id(&cand.chrome_id) {
        return Err("Invalid Chrome extension ID".into());
    }
    let target = managed_root.join(format!("chrome-{}", cand.chrome_id));
    let staging = managed_root.join(format!("chrome-{}.tmp", cand.chrome_id));
    let _ = std::fs::remove_dir_all(&staging);
    if let Err(e) = copy_dir_clean(&cand.source_dir, &staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    if target.exists() {
        let _ = std::fs::remove_dir_all(&target);
    }
    if std::fs::rename(&staging, &target).is_err() {
        copy_dir_clean(&staging, &target)?;
        let _ = std::fs::remove_dir_all(&staging);
    }
    Ok(clean_local_path(&target.canonicalize().unwrap_or(target)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mv3_and_i18n_extension_manifest() {
        let dir = std::env::temp_dir().join("rust-chrome-ext-test");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(dir.join("_locales/en"));
        std::fs::write(
            dir.join("_locales/en/messages.json"),
            r#"{"appName":{"message":"My Helper"},"appDesc":{"message":"Helpful tool"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            r#"{
              "manifest_version": 3,
              "default_locale": "en",
              "name": "__MSG_appName__",
              "version": "1.2.3",
              "description": "__MSG_appDesc__",
              "action": { "default_popup": "/popup.html" },
              "options_ui": { "page": "options.html" }
            }"#,
        )
        .unwrap();

        let info = inspect_extension_dir(&dir).expect("should parse valid manifest");
        assert_eq!(info.name, "My Helper");
        assert_eq!(info.version, "1.2.3");
        assert_eq!(info.description, "Helpful tool");
        assert_eq!(info.manifest_version, 3);
        assert_eq!(info.popup_path.as_deref(), Some("popup.html"));
        assert_eq!(info.options_path.as_deref(), Some("options.html"));
        assert_eq!(
            extension_page_url("abcdefghijklmnop", "popup.html").as_deref(),
            Some("chrome-extension://abcdefghijklmnop/popup.html")
        );
        assert!(extension_page_url("../bad", "popup.html").is_none());
        assert!(extension_page_url("abc", "../secret.html").is_none());

        assert_eq!(
            clean_local_path(Path::new(r"\\?\C:\ext\demo")),
            PathBuf::from(r"C:\ext\demo")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_folder_without_manifest() {
        let dir = std::env::temp_dir().join("rust-chrome-ext-missing");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        assert!(inspect_extension_dir(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn discovers_and_stages_chrome_extensions_with_version_order() {
        let root = std::env::temp_dir().join("rust-chrome-sync-discovery-test");
        let _ = std::fs::remove_dir_all(&root);
        let ud = root.join("User Data");
        let managed = root.join("Managed");
        let ext_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let v_old = ud.join("Default/Extensions").join(ext_id).join("1.9.0_0");
        let v_new = ud.join("Profile 1/Extensions").join(ext_id).join("1.10.2_0");
        let skip_dir = ud.join("Default/Extensions").join("Temp");
        let internal_dir = ud
            .join("Default/Extensions")
            .join("nmmhkkegccagdldgiimedpiccmgmieda")
            .join("1.0.0_0");

        std::fs::create_dir_all(&v_old).unwrap();
        std::fs::create_dir_all(&v_new).unwrap();
        std::fs::create_dir_all(&skip_dir).unwrap();
        std::fs::create_dir_all(&internal_dir).unwrap();
        std::fs::write(
            ud.join("Local State"),
            r#"{"profile":{"info_cache":{"Default":{"name":"Personal"},"Profile 1":{"name":"Work"}}}}"#,
        )
        .unwrap();
        std::fs::write(
            v_old.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Test Tool","version":"1.9.0"}"#,
        )
        .unwrap();
        std::fs::write(
            v_new.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Test Tool","version":"1.10.2","action":{"default_popup":"popup.html"}}"#,
        )
        .unwrap();
        std::fs::write(v_new.join("popup.html"), "<h1>Hi</h1>").unwrap();
        std::fs::write(
            internal_dir.join("manifest.json"),
            r#"{"manifest_version":2,"name":"Chrome Web Store Payments","version":"1.0"}"#,
        )
        .unwrap();

        let profiles = list_chrome_profiles_in(&ud);
        assert_eq!(profiles.len(), 2);

        let all = discover_chrome_extensions_in(&ud, None);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].chrome_id, ext_id);
        assert_eq!(all[0].info.version, "1.10.2");
        assert_eq!(all[0].profile_label, "Work (Profile 1)");

        let copied = stage_chrome_extension_copy(&all[0], &managed).unwrap();
        assert!(copied.join("manifest.json").is_file());
        assert!(copied.join("popup.html").is_file());

        let only_default = discover_chrome_extensions_in(&ud, Some("Default"));
        assert_eq!(only_default.len(), 1);
        assert_eq!(only_default[0].info.version, "1.9.0");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn falls_back_to_side_panel_when_default_popup_missing() {
        let dir = std::env::temp_dir().join("rust-chrome-ext-sidepanel-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Panel Ext","version":"1.0","side_panel":{"default_path":"panel.html"}}"#,
        )
        .unwrap();

        let info = inspect_extension_dir(&dir).expect("should parse side_panel manifest");
        assert_eq!(info.popup_path.as_deref(), Some("panel.html"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
