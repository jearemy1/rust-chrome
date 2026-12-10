use std::collections::HashSet;
use std::path::Path;

use url::Url;

use crate::extensions::chrome_user_data_dir;
use crate::security::{safe_title, sanitize_bookmark_url, sanitize_home_url, sanitize_search_url};
use crate::storage::{Bookmark, StartupMode};
use crate::theme::sanitize_theme_color;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromeSyncData {
    pub profile_dir: Option<String>,
    pub force_apply_prefs: bool,
    pub bookmarks: Vec<Bookmark>,
    pub theme: Option<String>,
    pub theme_color: Option<String>,
    pub search_url: Option<String>,
    pub home: Option<String>,
    pub restore_session: Option<bool>,
    pub startup_mode: Option<StartupMode>,
    pub startup_urls: Vec<String>,
    pub password_autosave: Option<bool>,
    pub prefs_sig: String,
    pub profiles_scanned: usize,
}

fn skcolor_to_hex(raw: i64) -> Option<String> {
    let argb = (raw as i32) as u32;
    if argb == 0 {
        return None;
    }
    let hex = format!(
        "#{:02x}{:02x}{:02x}",
        (argb >> 16) & 0xff,
        (argb >> 8) & 0xff,
        argb & 0xff
    );
    let clean = sanitize_theme_color(&hex);
    (clean != "default").then_some(clean)
}

fn parse_chrome_search_template(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.contains("{google:baseURL}") {
        return Some("https://www.google.com/search?q={}".into());
    }
    if !trimmed.contains("{searchTerms}") {
        return None;
    }
    let candidate = trimmed.replace("{searchTerms}", "RUSTCHROME_Q");
    let parsed = Url::parse(&candidate).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?;
    let port = parsed
        .port()
        .map(|p| format!(":{p}"))
        .unwrap_or_default();
    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(_, v)| !v.contains('{') && !v.contains('}'))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let mut base = format!("{}://{host}{port}{}", parsed.scheme(), parsed.path());
    if !pairs.is_empty() {
        let mut first = true;
        for (k, v) in pairs {
            base.push(if first { '?' } else { '&' });
            first = false;
            base.push_str(&k);
            base.push('=');
            base.push_str(&v);
        }
    }
    let replaced = base.replace("RUSTCHROME_Q", "{}");
    sanitize_search_url(&replaced)
}

fn collect_bookmark_nodes(
    node: &serde_json::Value,
    folder: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<Bookmark>,
) {
    let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if kind == "url" {
        if let Some(raw_url) = node.get("url").and_then(|v| v.as_str()) {
            let clean_url = sanitize_bookmark_url(raw_url);
            if !clean_url.is_empty() && seen.insert(clean_url.clone()) {
                let raw_name = node.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let title = safe_title(if raw_name.trim().is_empty() {
                    &clean_url
                } else {
                    raw_name
                });
                out.push(Bookmark {
                    title,
                    url: clean_url,
                    folder: crate::storage::sanitize_bookmark_folder(folder),
                });
            }
        }
        return;
    }
    let next_folder = if kind == "folder" {
        let raw_fname = node.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let clean = crate::storage::sanitize_bookmark_folder(raw_fname);
        if clean.is_empty() || clean.eq_ignore_ascii_case("Bookmarks bar") {
            folder.to_string()
        } else {
            clean
        }
    } else {
        folder.to_string()
    };
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            collect_bookmark_nodes(child, &next_folder, seen, out);
        }
    }
}

fn read_bookmarks_file(path: &Path, seen: &mut HashSet<String>, out: &mut Vec<Bookmark>) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(roots) = v.get("roots").and_then(|r| r.as_object()) else {
        return;
    };
    for (key, default_folder) in [
        ("bookmark_bar", ""),
        ("other", "Other bookmarks"),
        ("synced", "Mobile bookmarks"),
    ] {
        if let Some(node) = roots.get(key) {
            collect_bookmark_nodes(node, default_folder, seen, out);
        }
    }
}

/// Read ONLY safe UI/appearance/startup preferences from Chrome `Preferences`
/// (strictly ignoring passwords, cookies, tokens, and identity secrets).
fn merge_safe_preferences(path: &Path, search_template: &str, out: &mut ChromeSyncData) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    if out.theme.is_none()
        && let Some(scheme) = v
            .get("browser")
            .and_then(|b| b.get("theme"))
            .and_then(|t| t.get("color_scheme2"))
            .and_then(|x| x.as_u64())
    {
        out.theme = match scheme {
            2 => Some("dark".into()),
            1 => Some("light".into()),
            _ => None,
        };
    }
    if out.theme_color.is_none() {
        let user_col = v
            .get("browser")
            .and_then(|b| b.get("theme"))
            .and_then(|t| t.get("user_color2"))
            .and_then(|x| x.as_i64())
            .or_else(|| {
                v.get("autogenerated")
                    .and_then(|a| a.get("theme"))
                    .and_then(|t| t.get("color"))
                    .and_then(|x| x.as_i64())
            });
        if let Some(sk) = user_col {
            out.theme_color = skcolor_to_hex(sk);
        }
    }
    if out.search_url.is_none()
        && let Some(tmpl) = v
            .get("default_search_provider_data")
            .and_then(|d| {
                d.get("mirrored_template_url_data")
                    .or_else(|| d.get("template_url_data"))
            })
            .and_then(|t| t.get("url"))
            .and_then(|x| x.as_str())
    {
        out.search_url = parse_chrome_search_template(tmpl);
    }
    if out.home.is_none() {
        let is_ntp = v
            .get("homepage_is_newtabpage")
            .and_then(|x| x.as_bool())
            .unwrap_or(true);
        if !is_ntp {
            out.home = v
                .get("homepage")
                .and_then(|x| x.as_str())
                .and_then(|u| sanitize_home_url(search_template, u));
        }
    }
    if out.restore_session.is_none()
        && let Some(mode) = v
            .get("session")
            .and_then(|s| s.get("restore_on_startup"))
            .and_then(|x| x.as_u64())
    {
        match mode {
            1 => {
                out.restore_session = Some(true);
                out.startup_mode = Some(StartupMode::Continue);
            }
            4 => {
                out.restore_session = Some(false);
                out.startup_mode = Some(StartupMode::Specific);
                if let Some(arr) = v
                    .get("session")
                    .and_then(|s| s.get("startup_urls"))
                    .and_then(|x| x.as_array())
                {
                    for item in arr.iter().take(20) {
                        if let Some(raw) = item.as_str() {
                            let clean = sanitize_bookmark_url(raw);
                            if !clean.is_empty() && !out.startup_urls.iter().any(|u| u == &clean) {
                                out.startup_urls.push(clean);
                            }
                        }
                    }
                }
            }
            5 => {
                out.restore_session = Some(false);
                out.startup_mode = Some(StartupMode::NewTab);
            }
            _ => {}
        }
    }
    if out.password_autosave.is_none() {
        out.password_autosave = v
            .get("credentials_enable_service")
            .and_then(|x| x.as_bool());
    }
}

fn compute_prefs_sig(d: &ChromeSyncData) -> String {
    let mode_tag = match d.startup_mode {
        Some(StartupMode::NewTab) => "newtab",
        Some(StartupMode::Continue) => "continue",
        Some(StartupMode::Specific) => "specific",
        None => "",
    };
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        d.theme.as_deref().unwrap_or(""),
        d.theme_color.as_deref().unwrap_or(""),
        d.search_url.as_deref().unwrap_or(""),
        d.home.as_deref().unwrap_or(""),
        d.restore_session
            .map(|b| if b { "1" } else { "0" })
            .unwrap_or(""),
        mode_tag,
        d.startup_urls.join(","),
        d.password_autosave
            .map(|b| if b { "1" } else { "0" })
            .unwrap_or(""),
    )
}

/// Discover safe bookmarks and appearance/startup preferences from Chrome `User Data`.
pub fn discover_chrome_data_in(
    user_data: &Path,
    profile_filter: Option<&str>,
    search_template: &str,
) -> ChromeSyncData {
    let filter = profile_filter.map(str::trim).filter(|s| !s.is_empty());
    let mut out = ChromeSyncData {
        profile_dir: filter.map(str::to_string),
        ..ChromeSyncData::default()
    };
    if !user_data.is_dir() {
        return out;
    }
    let mut seen = HashSet::new();

    let mut dirs: Vec<std::path::PathBuf> = std::fs::read_dir(user_data)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();

    for p in dirs {
        let Some(dir_name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if dir_name.eq_ignore_ascii_case("Guest Profile")
            || dir_name.eq_ignore_ascii_case("System Profile")
        {
            continue;
        }
        if let Some(want) = filter
            && dir_name != want
        {
            continue;
        }
        let bm_file = p.join("Bookmarks");
        let pref_file = p.join("Preferences");
        if !bm_file.is_file() && !pref_file.is_file() {
            continue;
        }
        out.profiles_scanned += 1;
        if bm_file.is_file() {
            read_bookmarks_file(&bm_file, &mut seen, &mut out.bookmarks);
        }
        if pref_file.is_file() {
            merge_safe_preferences(&pref_file, search_template, &mut out);
        }
    }
    out.prefs_sig = compute_prefs_sig(&out);
    out
}

pub fn discover_chrome_data(
    profile_filter: Option<&str>,
    search_template: &str,
    force_apply_prefs: bool,
) -> ChromeSyncData {
    let mut data = chrome_user_data_dir()
        .map(|d| discover_chrome_data_in(&d, profile_filter, search_template))
        .unwrap_or_default();
    data.force_apply_prefs = force_apply_prefs;
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_safe_bookmarks_theme_colors_search_and_settings() {
        let root = std::env::temp_dir().join("rust-chrome-data-sync-test");
        let _ = std::fs::remove_dir_all(&root);
        let p1 = root.join("Profile 1");
        std::fs::create_dir_all(&p1).unwrap();
        std::fs::write(
            p1.join("Bookmarks"),
            r#"{
              "roots": {
                "bookmark_bar": {
                  "type": "folder",
                  "children": [
                    {"type":"url","name":"Google","url":"https://www.google.com/"},
                    {"type":"url","name":"Bad JS","url":"javascript:alert(1)"},
                    {"type":"folder","name":"Work","children":[
                      {"type":"url","name":"GitHub","url":"https://github.com/"},
                      {"type":"url","name":"Google Dup","url":"https://www.google.com/"}
                    ]}
                  ]
                }
              }
            }"#,
        )
        .unwrap();
        std::fs::write(
            p1.join("Preferences"),
            r#"{
              "homepage_is_newtabpage": false,
              "homepage": "https://www.google.com/",
              "credentials_enable_service": true,
              "browser": { "theme": { "color_scheme2": 2 } },
              "autogenerated": { "theme": { "color": -15098455 } },
              "default_search_provider_data": {
                "mirrored_template_url_data": {
                  "url": "https://duckduckgo.com/?q={searchTerms}&t=chrome"
                }
              },
              "session": { "restore_on_startup": 1 }
            }"#,
        )
        .unwrap();

        let data =
            discover_chrome_data_in(&root, Some("Profile 1"), "https://www.google.com/search?q={}");
        assert_eq!(data.profiles_scanned, 1);
        assert_eq!(data.bookmarks.len(), 2);
        assert_eq!(data.bookmarks[0].url, "https://www.google.com/");
        assert_eq!(data.bookmarks[1].url, "https://github.com/");
        assert_eq!(data.bookmarks[1].folder, "Work");
        assert_eq!(data.theme.as_deref(), Some("dark"));
        assert_eq!(data.theme_color.as_deref(), Some("#199da9"));
        assert_eq!(
            data.search_url.as_deref(),
            Some("https://duckduckgo.com/?q={}&t=chrome")
        );
        assert_eq!(data.home.as_deref(), Some("https://www.google.com/"));
        assert_eq!(data.restore_session, Some(true));
        assert_eq!(data.startup_mode, Some(StartupMode::Continue));
        assert_eq!(data.password_autosave, Some(true));
        assert!(!data.prefs_sig.is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_chrome_startup_pages_mode_and_urls() {
        let root = std::env::temp_dir().join("rust-chrome-startup-pages-test");
        let _ = std::fs::remove_dir_all(&root);
        let p1 = root.join("Default");
        std::fs::create_dir_all(&p1).unwrap();
        std::fs::write(
            p1.join("Preferences"),
            r#"{
              "session": {
                "restore_on_startup": 4,
                "startup_urls": ["https://github.com/", "javascript:alert(1)", "https://docs.rs/"]
              }
            }"#,
        )
        .unwrap();
        let data =
            discover_chrome_data_in(&root, Some("Default"), "https://www.google.com/search?q={}");
        assert_eq!(data.startup_mode, Some(StartupMode::Specific));
        assert_eq!(data.restore_session, Some(false));
        assert_eq!(
            data.startup_urls,
            vec!["https://github.com/".to_string(), "https://docs.rs/".to_string()]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_google_baseurl_template() {
        assert_eq!(
            parse_chrome_search_template("{google:baseURL}search?q={searchTerms}&ie={inputEncoding}"),
            Some("https://www.google.com/search?q={}".into())
        );
    }
}
