use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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

fn resolve_i18n_msg(dir: &Path, default_locale: Option<&str>, val: &str) -> String {
    let trimmed = val.trim();
    if let Some(inner) = trimmed.strip_prefix("__MSG_").and_then(|s| s.strip_suffix("__")) {
        let mut candidates: Vec<&str> = Vec::new();
        if let Some(loc) = default_locale.filter(|l| !l.trim().is_empty()) {
            candidates.push(loc.trim());
        }
        for fallback in ["en", "en_US", "id"] {
            if !candidates.contains(&fallback) {
                candidates.push(fallback);
            }
        }
        for loc in candidates {
            let msg_path = dir.join("_locales").join(loc).join("messages.json");
            if let Ok(raw) = std::fs::read_to_string(msg_path)
                && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
                && let Some(msg) = v
                    .get(inner)
                    .or_else(|| {
                        v.as_object().and_then(|obj| {
                            obj.iter()
                                .find(|(k, _)| k.eq_ignore_ascii_case(inner))
                                .map(|(_, val)| val)
                        })
                    })
                    .and_then(|entry| entry.get("message"))
                    .and_then(|m| m.as_str())
            {
                let clean = msg.trim();
                if !clean.is_empty() {
                    return clean.to_string();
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
    let v: serde_json::Value = serde_json::from_str(&raw)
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
}
