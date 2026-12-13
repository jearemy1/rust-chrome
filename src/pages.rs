use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use url::Url;
use wry::http::{Request, Response, header};

use crate::extensions::{ChromeProfileInfo, ExtensionRecord};
use crate::passwords::{PasswordAudit, SavedCredential, ScannedCsvInfo, audit_passwords};
use crate::security::{Threat, host_of, html_escape};
use crate::storage::{
    Bookmark, ClosedGroup, DownloadEntry, DownloadStatus, HistoryEntry, NtpShortcut, Profile,
    SessionTab, Settings, TAB_GROUP_COLORS, TopSite,
};
use crate::theme::{THEME_PRESETS, ThemePalette, compute_palette, sanitize_part_color};
use crate::win_integration::query_default_browser_status;

pub const SCHEME: &str = "rustchrome";
pub const INTERNAL_HOST: &str = "rustchrome.localhost";

#[derive(Clone)]
pub struct WarningEntry {
    pub url: String,
    pub threat: Threat,
}

#[derive(Clone)]
pub struct ErrorEntry {
    pub url: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub struct TaskTabEntry {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub active: bool,
    pub pinned: bool,
    pub audible: bool,
    pub loading: bool,
    pub sleeping: bool,
    pub mem_kb: Option<u64>,
    pub is_split: bool,
    pub group_name: String,
}

#[derive(Clone, Default)]
pub struct ReaderArticle {
    pub title: String,
    pub url: String,
    pub blocks: Vec<String>,
}

#[derive(Default)]
pub struct InternalState {
    pub incognito: bool,
    pub guest: bool,
    pub history: Vec<HistoryEntry>,
    pub downloads: Vec<DownloadEntry>,
    pub bookmarks: Vec<Bookmark>,
    pub settings: Settings,
    pub env_hw_accel: bool,
    pub extensions: Vec<ExtensionRecord>,
    pub extensions_status: String,
    pub chrome_profiles: Vec<ChromeProfileInfo>,
    pub chrome_sync_status: String,
    pub closed_tabs: Vec<SessionTab>,
    pub closed_groups: Vec<ClosedGroup>,
    pub passwords: Vec<SavedCredential>,
    pub passwords_scan: Option<ScannedCsvInfo>,
    pub passwords_status: String,
    pub engine_version: String,
    pub profiles: Vec<Profile>,
    pub active_profile: String,
    pub profile_picker_on_startup: bool,
    pub tasks: Vec<TaskTabEntry>,
    pub process_mem: Vec<(String, u32, u64)>,
    pub reader_article: Option<ReaderArticle>,
    pub warnings: HashMap<String, WarningEntry>,
    pub errors: HashMap<String, ErrorEntry>,
}

/// Convert display URL `rustchrome://page?q` into WebView2 HTTPS workaround URL
/// `https://rustchrome.localhost/page?q`.
pub fn to_webview_url(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != SCHEME {
        return None;
    }
    let host = parsed.host_str().unwrap_or("");
    let path = parsed.path();
    let route = if host.eq_ignore_ascii_case("localhost") || host.is_empty() {
        if path.is_empty() || path == "/" {
            "/newtab".to_string()
        } else {
            path.to_string()
        }
    } else if path.is_empty() || path == "/" {
        format!("/{host}")
    } else {
        format!("/{host}{path}")
    };
    let mut out = format!("https://{INTERNAL_HOST}{route}");
    if let Some(q) = parsed.query() {
        out.push('?');
        out.push_str(q);
    }
    Some(out)
}

/// Convert WebView2 internal URL `https://rustchrome.localhost/page?q` back into
/// clean display URL `rustchrome://page?q`.
pub fn from_webview_url(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" || parsed.host_str() != Some(INTERNAL_HOST) {
        return None;
    }
    let route = parsed.path().trim_start_matches('/');
    let route = if route.is_empty() { "newtab" } else { route };
    let mut out = format!("{SCHEME}://{route}");
    if let Some(q) = parsed.query() {
        out.push('?');
        out.push_str(q);
    }
    Some(out)
}

pub fn is_internal_webview_url(raw: &str) -> bool {
    Url::parse(raw.trim())
        .is_ok_and(|u| u.scheme() == "https" && u.host_str() == Some(INTERNAL_HOST))
}

pub fn initial_builder_url(route: &str) -> String {
    format!("{SCHEME}://localhost/{}", route.trim_start_matches('/'))
}

pub fn handle_protocol_request(
    state: &Arc<Mutex<InternalState>>,
    req: Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let uri = req.uri().to_string();
    let (route, query) = parse_route_and_query(&uri);
    let html = {
        let guard = state.lock().ok();
        let pal = guard
            .as_ref()
            .map(|s| {
                if s.guest {
                    compute_palette("light", "default", false)
                } else {
                    compute_palette(&s.settings.theme, &s.settings.theme_color, s.incognito)
                }
            })
            .unwrap_or_else(|| compute_palette("light", "default", false));

        match route.as_str() {
            "newtab" | "" => {
                let (inco, gst, st, profs, sites) = guard
                    .as_ref()
                    .map(|s| {
                        (
                            s.incognito,
                            s.guest,
                            s.settings.clone(),
                            s.chrome_profiles.clone(),
                            crate::storage::top_sites_filtered(
                                &s.history,
                                &s.settings.dismissed_top_sites,
                                8,
                            ),
                        )
                    })
                    .unwrap_or_else(|| (false, false, Settings::default(), Vec::new(), Vec::new()));
                start_html(inco, gst, &st, &profs, &sites, &pal)
            }
            "reader" => {
                let art = guard.and_then(|s| s.reader_article.clone());
                reader_html(art.as_ref(), &pal)
            }
            "history" => {
                let (entries, ctabs, cgroups) = guard
                    .map(|s| {
                        (
                            s.history.clone(),
                            s.closed_tabs.clone(),
                            s.closed_groups.clone(),
                        )
                    })
                    .unwrap_or_default();
                history_html(&entries, &ctabs, &cgroups, &pal)
            }
            "downloads" => {
                let entries = guard.map(|s| s.downloads.clone()).unwrap_or_default();
                downloads_html(&entries, &pal)
            }
            "bookmarks" => {
                let (entries, folders) = guard
                    .map(|s| (s.bookmarks.clone(), s.settings.bookmark_folders.clone()))
                    .unwrap_or_default();
                bookmarks_html(&entries, &folders, &pal)
            }
            "passwords" => {
                let (creds, inco, scan, status) = guard
                    .map(|s| {
                        (
                            s.passwords.clone(),
                            s.incognito,
                            s.passwords_scan.clone(),
                            s.passwords_status.clone(),
                        )
                    })
                    .unwrap_or_default();
                passwords_html(&creds, inco, scan.as_ref(), &status, &pal)
            }
            "settings" => {
                let feeds = crate::browser::default_feed_status(
                    &guard.as_ref().map(|s| s.active_profile.clone()).unwrap_or_default(),
                );
                let (st, inco, env_hw, profs, sync_st, eng_ver, pws, exts) = guard
                    .map(|s| {
                        (
                            s.settings.clone(),
                            s.incognito,
                            s.env_hw_accel,
                            s.chrome_profiles.clone(),
                            s.chrome_sync_status.clone(),
                            s.engine_version.clone(),
                            s.passwords.clone(),
                            s.extensions.clone(),
                        )
                    })
                    .unwrap_or_else(|| {
                        (
                            Settings::default(),
                            false,
                            true,
                            Vec::new(),
                            String::new(),
                            String::new(),
                            Vec::new(),
                            Vec::new(),
                        )
                    });
                let safety = compute_safety_check(&st, &pws, &exts, &eng_ver);
                settings_html(&st, inco, env_hw, &profs, &sync_st, &safety, &pal, &feeds)
            }
            "extensions" => {
                let (exts, profs, inco, status) = guard
                    .map(|s| {
                        (
                            s.extensions.clone(),
                            s.chrome_profiles.clone(),
                            s.incognito,
                            s.extensions_status.clone(),
                        )
                    })
                    .unwrap_or_default();
                extensions_html(&exts, &profs, inco, &status, &pal)
            }
            "tasks" => {
                let (tasks, exts, procs) = guard
                    .map(|s| (s.tasks.clone(), s.extensions.clone(), s.process_mem.clone()))
                    .unwrap_or_default();
                tasks_html(&tasks, &exts, &procs, &pal)
            }
            "help" => help_html(&pal),
            "shortcuts" => {
                let st = guard.map(|s| s.settings.clone()).unwrap_or_default();
                shortcuts_html(&st, &pal)
            }
            "profile-picker" => {
                let (profs, active_prof, show_startup) = guard
                    .map(|s| {
                        (
                            s.profiles.clone(),
                            s.active_profile.clone(),
                            s.profile_picker_on_startup,
                        )
                    })
                    .unwrap_or_else(|| (vec![Profile::default()], "Profile".into(), true));
                profile_picker_html(&profs, &active_prof, show_startup, &pal)
            }
            "warning" => {
                let token = query_param(&query, "token").unwrap_or_default();
                if let Some(entry) = guard.and_then(|s| s.warnings.get(&token).cloned()) {
                    warning_html(&entry.url, &entry.threat, &token, &pal)
                } else {
                    not_found_html("Warning expired or invalid.", &pal)
                }
            }
            "error" => {
                let token = query_param(&query, "token").unwrap_or_default();
                if let Some(entry) = guard.and_then(|s| s.errors.get(&token).cloned()) {
                    error_html(&entry.url, &entry.reason, &pal)
                } else {
                    not_found_html("Error details unavailable.", &pal)
                }
            }
            other => not_found_html(&format!("Unknown internal page: {other}"), &pal),
        }
    };

    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Frame-Options", "DENY")
        .header("Content-Security-Policy", "frame-ancestors 'none'")
        .body(Cow::Owned(html.into_bytes()))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"Internal error" as &[u8])))
}

fn parse_route_and_query(uri: &str) -> (String, String) {
    if let Ok(parsed) = Url::parse(uri) {
        let host = parsed.host_str().unwrap_or("");
        let path = parsed.path().trim_matches('/');
        let route = if host.eq_ignore_ascii_case("localhost") || host.is_empty() {
            path.to_string()
        } else if path.is_empty() {
            host.to_string()
        } else {
            format!("{host}/{path}")
        };
        let query = parsed.query().unwrap_or("").to_string();
        return (route, query);
    }
    ("newtab".into(), String::new())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

fn render_color_swatches(cur_color: &str, seed_hex: &str) -> String {
    let mut out = String::from("<div class=\"swatches\">");
    for (id, label, hex) in THEME_PRESETS {
        let active = if cur_color.eq_ignore_ascii_case(id) {
            " on"
        } else {
            ""
        };
        let bg = if *id == "default" {
            "linear-gradient(135deg,#dee1e6 50%,#1a73e8 50%)".to_string()
        } else {
            (*hex).to_string()
        };
        out.push_str(&format!(
            "<button class=\"swatch{active}\" data-tc=\"{id}\" title=\"{label}\" style=\"background:{bg};\"></button>"
        ));
    }
    let custom_active = if cur_color.starts_with('#') { " on" } else { "" };
    let seed_esc = html_escape(seed_hex);
    out.push_str(&format!(
        "<label class=\"swatch-custom{custom_active}\" title=\"Custom Chrome color\"><input type=\"color\" id=\"tc-custom\" value=\"{seed_esc}\"></label></div>"
    ));
    out
}

fn swatch_css() -> &'static str {
    r#".swatches { display:flex; flex-wrap:wrap; align-items:center; gap:9px; }
  .swatch {
    position:relative; width:28px; height:28px; border-radius:50%; border:2px solid transparent; cursor:pointer;
    padding:0; box-shadow:inset 0 0 0 1px rgba(128,128,128,.28); transition:transform .12s ease, box-shadow .12s ease;
  }
  .swatch:hover { transform:scale(1.1); }
  .swatch.on { border-color:var(--card); box-shadow:0 0 0 2px var(--accent); }
  .swatch.on::after {
    content:''; position:absolute; inset:0; margin:auto; width:12px; height:12px;
    background:url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='white' stroke-width='3' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M5 13l4 4L19 7'/%3E%3C/svg%3E") center/contain no-repeat;
    filter:drop-shadow(0 1px 1px rgba(0,0,0,.45));
  }
  .swatch-custom {
    display:inline-flex; align-items:center; justify-content:center; width:30px; height:30px;
    border-radius:50%; border:1px solid var(--bord); overflow:hidden; cursor:pointer;
  }
  .swatch-custom.on { box-shadow:0 0 0 2px var(--card), 0 0 0 4px var(--accent); }
  .swatch-custom input { width:38px; height:38px; border:0; padding:0; margin:-4px; background:none; cursor:pointer; }"#
}

fn switch_css() -> &'static str {
    r#"input[type=checkbox].rc-tog {
    appearance:none; -webkit-appearance:none; position:relative; flex:0 0 auto;
    width:36px; height:20px; border-radius:10px; background:var(--bord);
    margin:0; cursor:pointer; transition:background-color .16s ease;
  }
  input[type=checkbox].rc-tog::after {
    content:''; position:absolute; top:3px; left:3px; width:14px; height:14px; border-radius:50%;
    background:var(--card); box-shadow:0 1px 3px rgba(0,0,0,.25); transition:transform .16s ease;
  }
  input[type=checkbox].rc-tog:checked { background:var(--accent); }
  input[type=checkbox].rc-tog:checked::after { transform:translateX(16px); background:var(--accent-fg); }"#
}

const WALLPAPER_COLORS: &[(&str, &str)] = &[
    ("#ffffff", "Snow"),
    ("#f1f3f4", "Cloud"),
    ("#fce8e6", "Blush"),
    ("#fef7e0", "Sand"),
    ("#e6f4ea", "Mint"),
    ("#e8f0fe", "Sky"),
    ("#e4e7eb", "Slate"),
    ("#202124", "Charcoal"),
    ("#1a2b3c", "Midnight"),
    ("#0b3d2e", "Forest"),
];

fn ntp_wallpaper_data_url(settings: &Settings) -> Option<String> {
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
    let path = settings.ntp_wallpaper_image.trim();
    if path.is_empty() {
        return None;
    }
    let mime = match path.rsplit('.').next().map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("bmp") => "image/bmp",
        Some("gif") => "image/gif",
        _ => return None,
    };
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", crate::browser::encode_base64(&data)))
}

/// Inline `background-*` declarations for the New Tab page (image wins over color).
fn ntp_wallpaper_style(settings: &Settings) -> String {
    if let Some(data_url) = ntp_wallpaper_data_url(settings) {
        return format!(
            "background-image:url(\"{data_url}\");background-size:cover;background-position:center;background-repeat:no-repeat;"
        );
    }
    let color = sanitize_part_color(&settings.ntp_wallpaper_color);
    if color.is_empty() {
        String::new()
    } else {
        format!("background-color:{color};")
    }
}

fn render_wallpaper_swatches(current: &str) -> String {
    let mut out = String::from("<div class=\"swatches\">");
    let cur = sanitize_part_color(current);
    for (hex, label) in WALLPAPER_COLORS {
        let active = if cur.eq_ignore_ascii_case(hex) { " on" } else { "" };
        out.push_str(&format!(
            "<button class=\"swatch{active}\" data-wp=\"{hex}\" title=\"{label}\" style=\"background:{hex};\"></button>"
        ));
    }
    let seed_esc = html_escape(if cur.is_empty() { "#f1f3f4" } else { &cur });
    out.push_str(&format!(
        "<label class=\"swatch-custom\" title=\"Custom wallpaper color\"><input type=\"color\" id=\"wp-custom\" value=\"{seed_esc}\"></label></div>"
    ));
    out
}

/// Per-chrome-part color controls: tab strip, toolbar and omnibox.
fn render_part_color_pickers(settings: &Settings, pal: &ThemePalette) -> String {
    let cur = |key: &str, fallback: &str| -> String {
        settings
            .theme_part_colors
            .get(key)
            .map(|s| sanitize_part_color(s))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fallback.to_string())
    };
    let strip = html_escape(&cur("strip", &pal.strip));
    let toolbar = html_escape(&cur("toolbar", &pal.tb));
    let omnibox = html_escape(&cur("omnibox", &pal.omni));
    format!(
        r#"<div class="part-colors">
      <label class="pc-row"><span>Tab strip</span><input type="color" class="pc-inp" data-part="strip" value="{strip}"></label>
      <label class="pc-row"><span>Toolbar</span><input type="color" class="pc-inp" data-part="toolbar" value="{toolbar}"></label>
      <label class="pc-row"><span>Omnibox</span><input type="color" class="pc-inp" data-part="omnibox" value="{omnibox}"></label>
      <button class="pc-reset-btn" id="pc-reset" style="width:100%;margin-top:2px;">Reset part colors</button>
    </div>"#
    )
}

fn part_color_css() -> &'static str {
    r#".part-colors { display:flex; flex-direction:column; gap:8px; }
  .pc-row { display:flex; align-items:center; justify-content:space-between; font-size:13px; color:var(--fg); }
  .pc-inp { width:44px; height:26px; border:1px solid var(--bord); border-radius:8px; background:var(--omni); padding:2px; cursor:pointer; }
  .pc-inp::-webkit-color-swatch-wrapper { padding:0; }
  .pc-inp::-webkit-color-swatch { border:none; border-radius:5px; }
  .pc-reset-btn { border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:18px; padding:7px 14px; font:12.5px system-ui,sans-serif; cursor:pointer; }
  .pc-reset-btn:hover { background:var(--hover); }"#
}

const BRAND_LOGO_SVG: &str = include_str!("../assets/rust-chrome.svg");
const SVG_SYNC: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-15.5-6.36L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 15.5 6.36L21 16"/><path d="M16 16h5v5"/></svg>"#;
const SVG_WARN: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4M12 17h.01"/></svg>"#;
const SVG_FOLDER: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>"#;
const SVG_STAR: &str = r#"<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"><path d="M12 2.5l2.9 6 6.6.9-4.8 4.6 1.2 6.5L12 17.4 6.1 20.5l1.2-6.5-4.8-4.6 6.6-.9z"/></svg>"#;
const SVG_BOOKMARKS: &str = r#"<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M6 4h12a1 1 0 0 1 1 1v16l-7-4-7 4V5a1 1 0 0 1 1-1z"/></svg>"#;
const SVG_EDIT: &str = r#"<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/></svg>"#;
const SVG_FILE: &str = r#"<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>"#;
const SVG_GLOBE: &str = r#"<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>"#;
const SVG_KEY: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="7.5" cy="15.5" r="5.5"/><path d="M21 2l-9.6 9.6M15.5 7.5l3 3"/></svg>"#;
const SVG_SUN: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>"#;
const SVG_MOON: &str = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M20 14.5A8 8 0 0 1 9.5 4a7 7 0 1 0 10.5 10.5z"/></svg>"#;
const SVG_SEARCH: &str = r#"<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>"#;

fn not_found_html(msg: &str, pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    let escaped = html_escape(msg);
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>rust-chrome</title><style>
  {vars}
  body {{ margin:0; height:100vh; display:flex; flex-direction:column; align-items:center; justify-content:center;
         font:14px system-ui,sans-serif; color:var(--fg); background:var(--bg); gap:12px; }}
  button {{ border:0; border-radius:18px; padding:8px 18px; background:var(--accent); color:var(--accent-fg); cursor:pointer; font:600 13px system-ui,sans-serif; }}
</style></head>
<body>
  <div>{escaped}</div>
  <button onclick="window.ipc.postMessage(JSON.stringify({{c:'nav',u:'rustchrome://newtab'}}))">Back to New Tab</button>
</body></html>"#
    )
}

fn json_for_script(s: &str, fallback: &str) -> String {
    serde_json::to_string(s)
        .unwrap_or_else(|_| fallback.into())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub fn warning_html(url: &str, t: &Threat, token: &str, pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    let shown = html_escape(&url.chars().take(300).collect::<String>());
    let host = html_escape(
        &crate::security::host_of(url)
            .chars()
            .take(120)
            .collect::<String>(),
    );
    let reason = html_escape(&t.reason);
    let headline = if t.fake {
        "Fake site ahead"
    } else {
        "Dangerous site blocked"
    };
    let suggest = t
        .suggested
        .as_deref()
        .map(|s| {
            let s_html = html_escape(s);
            let s_json = json_for_script(s, "\"\"");
            format!(
                "<div class=\"suggest\">Did you mean <a id=\"sug\" href=\"#\" data-sug=\"{s_html}\">{s_html}</a>?</div>",
            )
            + &format!("<script>window.__RC_SUG = {s_json};</script>")
        })
        .unwrap_or_default();
    let token_json = json_for_script(token, "\"\"");
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Security warning</title><style>
  {vars}
  html,body {{ margin:0; height:100%; }}
  body {{
    display:flex; flex-direction:column; align-items:center; justify-content:center; gap:16px;
    background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    padding:32px; text-align:center;
  }}
  .icon {{ font-size:52px; color:var(--danger); }}
  h1 {{ margin:0; font-size:24px; font-weight:600; }}
  .reason {{ color:var(--fg2); max-width:580px; line-height:1.55; }}
  .url {{ font-family:ui-monospace,Consolas,monospace; font-size:12.5px; color:var(--danger);
          background:var(--danger-soft); border-radius:8px; padding:8px 12px; max-width:640px; word-break:break-all; }}
  .suggest {{ color:var(--fg2); }}
  .suggest a {{ color:var(--accent); }}
  .row {{ display:flex; gap:10px; margin-top:10px; }}
  button {{ border:0; border-radius:18px; padding:9px 22px; font:600 13px system-ui,sans-serif; cursor:pointer; }}
  #back {{ background:var(--accent); color:var(--accent-fg); }}
  #go {{ background:transparent; color:var(--fg2); text-decoration:underline; }}
  .adv {{ color:var(--fg2); font-size:11.5px; margin-top:6px; opacity:.85; }}
</style></head>
<body>
  <div class="icon">&#9888;</div>
  <h1>{headline}</h1>
  <div class="url">{shown}</div>
  <div class="reason">{reason}</div>
  {suggest}
  <div class="row">
    <button id="back">Back to safety</button>
    <button id="go">Proceed to {host} (unsafe)</button>
  </div>
  <div class="adv">Checked locally by rust-chrome heuristics &middot; not a Google Safe Browsing verdict</div>
<script>
  const TOKEN = {token_json};
  document.getElementById('back').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'cancel', s: TOKEN }}));
  document.getElementById('go').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'proceed', s: TOKEN }}));
  var sug = document.getElementById('sug');
  if (sug) sug.onclick = (e) => {{ e.preventDefault(); window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: window.__RC_SUG || sug.textContent }})); }};
</script>
</body></html>"#,
    )
}

fn site_favicon_html(url: &str, title: &str) -> String {
    let host = host_of(url);
    let letter: String = if !host.is_empty() {
        host.chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "W".to_string())
    } else {
        title
            .trim()
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "R".to_string())
    };
    let letter_esc = html_escape(&letter);
    let low = url.trim().to_ascii_lowercase();
    if !host.is_empty() && (low.starts_with("http://") || low.starts_with("https://")) {
        let fav_url = format!(
            "https://www.google.com/s2/favicons?domain={}&sz=32",
            html_escape(&host)
        );
        format!(
            "<img class=\"h-fav\" src=\"{fav_url}\" alt=\"\" referrerpolicy=\"no-referrer\" onerror=\"this.style.display='none';this.nextElementSibling.style.display='inline-flex';\"><span class=\"h-fav-ch\" style=\"display:none\">{letter_esc}</span>"
        )
    } else {
        format!("<span class=\"h-fav-ch\">{letter_esc}</span>")
    }
}

pub fn history_html(
    entries: &[HistoryEntry],
    closed_tabs: &[SessionTab],
    closed_groups: &[ClosedGroup],
    pal: &ThemePalette,
) -> String {
    let vars = pal.css_vars();
    let now = crate::storage::unix_now_secs();
    let mut bucket_names: Vec<String> = Vec::new();
    let mut bucket_rows: Vec<String> = Vec::new();
    let mut grp_keys: Vec<(String, u8)> = Vec::new();
    let mut grp_rows: Vec<String> = Vec::new();
    let mut grp_counts: Vec<usize> = Vec::new();
    let mut grp_urls: Vec<std::collections::HashSet<String>> = Vec::new();
    for (idx, e) in entries.iter().enumerate().rev() {
        let day = crate::storage::history_day_bucket(e.visited_at, now);
        let title_raw = if e.title.trim().is_empty() {
            &e.url
        } else {
            &e.title
        };
        let title = html_escape(title_raw);
        let url = html_escape(&e.url);
        let day_esc = html_escape(&day);
        let time_str = if e.visited_at > 0 {
            let secs_in_day = e.visited_at % 86_400;
            format!("{:02}:{:02}", secs_in_day / 3600, (secs_in_day % 3600) / 60)
        } else {
            "&middot;".to_string()
        };
        let grp_badge = if let Some(g) = &e.group {
            let (_, hex) = TAB_GROUP_COLORS[g.color as usize % TAB_GROUP_COLORS.len()];
            let gname = html_escape(if g.name.trim().is_empty() { "Group" } else { &g.name });
            format!("<span class=\"g-pill\"><span class=\"g-dot\" style=\"background:{hex}\"></span>{gname}</span>")
        } else {
            String::new()
        };
        let fav_html = site_favicon_html(&e.url, title_raw);
        let row_html = format!(
            "<div class=\"row\" data-idx=\"{idx}\" data-ts=\"{ts}\" data-day=\"{day_esc}\" data-u=\"{url}\" data-q=\"{title} {url}\">\
             <span class=\"tm\" data-ts=\"{ts}\">{time_str}</span>\
             <span class=\"h-ic\">{fav_html}</span>\
             <span class=\"grow\"><div class=\"t-line\"><span class=\"t\">{title}</span>{grp_badge}</div><div class=\"u\">{url}</div></span>\
             <button class=\"btn act-del\" data-hdel=\"{idx}\" title=\"Delete\">Delete</button>\
             </div>",
            ts = e.visited_at
        );
        let pos = match bucket_names.iter().position(|d| d == &day) {
            Some(p) => p,
            None => {
                bucket_names.push(day.clone());
                bucket_rows.push(String::new());
                bucket_names.len() - 1
            }
        };
        bucket_rows[pos].push_str(&row_html);

        if let Some(g) = &e.group {
            let key = (g.name.clone(), g.color % TAB_GROUP_COLORS.len() as u8);
            let gpos = match grp_keys.iter().position(|k| k == &key) {
                Some(p) => p,
                None => {
                    grp_keys.push(key);
                    grp_rows.push(String::new());
                    grp_counts.push(0);
                    grp_urls.push(std::collections::HashSet::new());
                    grp_keys.len() - 1
                }
            };
            grp_counts[gpos] += 1;
            grp_urls[gpos].insert(e.url.clone());
            grp_rows[gpos].push_str(&row_html);
        }
    }
    let mut sections = String::new();
    for (day, rows) in bucket_names.iter().zip(bucket_rows.iter()) {
        let day_esc = html_escape(day);
        sections.push_str(&format!(
            "<section class=\"day-grp\" data-day=\"{day_esc}\">\
             <div class=\"day-head\"><h2>{day_esc}</h2>\
             <div class=\"day-acts\">\
               <button class=\"btn\" data-day-del=\"{day_esc}\" title=\"More actions\">Delete</button>\
             </div></div>\
             <div class=\"day-list\">{rows}</div></section>"
        ));
    }
    let mut group_sections = String::new();
    let multi_groups = grp_keys.len() > 1;
    for (gidx, (((gname, gcolor), (rows, cnt)), sites)) in grp_keys
        .iter()
        .zip(grp_rows.iter().zip(grp_counts.iter()))
        .zip(grp_urls.iter())
        .enumerate()
    {
        let (_, hex) = TAB_GROUP_COLORS[*gcolor as usize % TAB_GROUP_COLORS.len()];
        let raw_label = if gname.trim().is_empty() { "Unnamed group" } else { gname.as_str() };
        let label = html_escape(raw_label);
        let gname_attr = html_escape(gname);
        let site_cnt = sites.len();
        let collapsed_cls = if multi_groups && gidx >= 2 { " collapsed" } else { "" };
        let chev = if multi_groups && gidx >= 2 { "&#9656;" } else { "&#9662;" };
        group_sections.push_str(&format!(
            "<section class=\"day-grp h-grp-card{collapsed_cls}\" data-gname=\"{label}\">\
             <div class=\"day-head h-grp-head\">\
               <button class=\"g-tog\" type=\"button\" data-grp-toggle title=\"Collapse or expand group\"><span class=\"g-chev\">{chev}</span><span class=\"g-dot lg\" style=\"background:{hex}\"></span><h2>{label}</h2><span class=\"sub\">{site_cnt} sites &middot; {cnt} visits</span></button>\
               <button class=\"btn pri\" data-open-hist-grp=\"{gname_attr}\" data-open-hist-col=\"{gcolor}\">Open group</button>\
             </div>\
             <div class=\"day-list\">{rows}</div></section>"
        ));
    }
    let mut recent_html = String::new();
    for (ui_idx, cg) in closed_groups.iter().rev().take(6).enumerate() {
        let (_, hex) = TAB_GROUP_COLORS[cg.group.color as usize % TAB_GROUP_COLORS.len()];
        let label = if cg.group.name.trim().is_empty() {
            if cg.is_window { "Closed window".to_string() } else { "Closed group".to_string() }
        } else {
            cg.group.name.clone()
        };
        let label_esc = html_escape(&label);
        let preview: Vec<String> = cg
            .tabs
            .iter()
            .take(3)
            .map(|t| html_escape(if t.title.trim().is_empty() { &t.url } else { &t.title }))
            .collect();
        let preview_str = preview.join(" &middot; ");
        let btn_lbl = if cg.is_window { "Restore window" } else { "Restore group" };
        let tab_cnt = cg.tabs.len();
        recent_html.push_str(&format!(
            "<div class=\"rc-row\" data-rc-q=\"{label_esc} {preview_str}\">\
               <span class=\"g-dot lg\" style=\"background:{hex}\"></span>\
               <span class=\"grow\"><div class=\"t\">{label_esc} <span class=\"sub\">({tab_cnt} tabs)</span></div><div class=\"u\">{preview_str}</div></span>\
               <button class=\"btn pri\" data-rc-grp=\"{ui_idx}\">{btn_lbl}</button>\
             </div>"
        ));
    }
    for (ui_idx, ct) in closed_tabs.iter().rev().take(6).enumerate() {
        let t_esc = html_escape(if ct.title.trim().is_empty() { &ct.url } else { &ct.title });
        let u_esc = html_escape(&ct.url);
        let grp_pill = if let Some(g) = &ct.group {
            let (_, hex) = TAB_GROUP_COLORS[g.color as usize % TAB_GROUP_COLORS.len()];
            let gn = html_escape(if g.name.trim().is_empty() { "Group" } else { &g.name });
            format!("<span class=\"g-pill\"><span class=\"g-dot\" style=\"background:{hex}\"></span>{gn}</span>")
        } else {
            String::new()
        };
        let ct_fav = site_favicon_html(&ct.url, if ct.title.trim().is_empty() { &ct.url } else { &ct.title });
        recent_html.push_str(&format!(
            "<div class=\"rc-row\" data-rc-q=\"{t_esc} {u_esc}\">\
               <span class=\"h-ic\">{ct_fav}</span>\
               <span class=\"grow\"><div class=\"t-line\"><span class=\"t\">{t_esc}</span>{grp_pill}</div><div class=\"u\">{u_esc}</div></span>\
               <button class=\"btn\" data-rc-tab=\"{ui_idx}\">Restore</button>\
             </div>"
        ));
    }
    let recent_card = if recent_html.is_empty() {
        String::new()
    } else {
        format!(
            "<section class=\"day-grp\" id=\"h-recent\">\
               <div class=\"day-head\"><h2>Recently closed (Tabs &amp; Groups)</h2><span class=\"sub\">Ctrl+Shift+T</span></div>\
               <div class=\"day-list\">{recent_html}</div>\
             </section>"
        )
    };
    let empty_cls = if entries.is_empty() { "" } else { " hidden" };
    let grp_empty_cls = if group_sections.is_empty() { "" } else { " hidden" };
    let grp_tab_lbl = if grp_keys.is_empty() {
        "By group".to_string()
    } else {
        format!("By group ({})", grp_keys.len())
    };
    let grp_bar_html = if grp_keys.len() > 1 {
        format!(
            "<div class=\"grp-bar\"><span class=\"sub\">{} tab groups in history</span><button class=\"btn\" id=\"h-grp-toggle-all\" type=\"button\">Expand all</button></div>",
            grp_keys.len()
        )
    } else {
        String::new()
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>History</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; -webkit-font-smoothing:antialiased; }}
  header {{ background:var(--tb); display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; padding:16px 28px; border-bottom:1px solid var(--bord); position:sticky; top:0; z-index:4; }}
  h1 {{ margin:0 0 2px; font-size:20px; font-weight:500; }}
  .sub {{ color:var(--fg2); font-size:12px; }}
  .tools {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}
  .seg {{ display:inline-flex; gap:3px; padding:3px; background:var(--omni); border:1px solid var(--bord); border-radius:20px; }}
  .seg-btn {{ border:0; background:transparent; color:var(--fg2); border-radius:16px; padding:5px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; }}
  .seg-btn.on {{ background:var(--accent); color:var(--accent-fg); font-weight:600; }}
  .search-box {{ position:relative; display:inline-flex; align-items:center; }}
  .search-box svg {{ position:absolute; left:12px; color:var(--fg2); pointer-events:none; }}
  .search {{ height:34px; width:240px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:17px; padding:0 14px 0 34px; font:13px system-ui,sans-serif; outline:none; }}
  .search:focus {{ border-color:var(--accent); background:var(--card); }}
  .btn {{ border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:18px; padding:6px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; transition:background-color .12s ease; }}
  .btn:hover:not(:disabled) {{ background:var(--hover); }}
  .btn:disabled {{ opacity:.4; cursor:default; }}
  .btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .btn.danger {{ color:var(--danger); border-color:var(--bord); }}
  .btn.danger:hover {{ background:var(--danger-soft); border-color:var(--danger); }}
  select.btn {{ background:var(--card); color:var(--fg); }}
  .wrap {{ max-width:840px; margin:0 auto; padding:20px 24px 48px; display:flex; flex-direction:column; gap:16px; }}
  .day-grp {{ background:var(--card); border:1px solid var(--bord); border-radius:14px; overflow:hidden; }}
  .day-head {{ display:flex; align-items:center; justify-content:space-between; gap:12px; padding:12px 18px; border-bottom:1px solid var(--bord); }}
  .day-head h2 {{ margin:0; font-size:14px; font-weight:600; color:var(--fg); }}
  .g-head-title {{ display:flex; align-items:center; gap:9px; }}
  .g-pill {{ display:inline-flex; align-items:center; gap:5px; padding:1px 8px; border-radius:999px; background:var(--omni); border:1px solid var(--bord); font-size:11px; color:var(--fg2); flex:0 0 auto; }}
  .g-dot {{ width:8px; height:8px; border-radius:50%; flex:0 0 auto; display:inline-block; }}
  .g-dot.lg {{ width:11px; height:11px; }}
  .t-line {{ display:flex; align-items:center; gap:8px; overflow:hidden; }}
  .row, .rc-row {{ display:flex; gap:12px; align-items:center; padding:10px 18px; border-bottom:1px solid var(--bord); transition:background-color .1s ease; }}
  .row {{ cursor:pointer; }}
  .row:last-child, .rc-row:last-child {{ border-bottom:0; }}
  .row:hover, .rc-row:hover {{ background:var(--hover); }}
  .tm {{ color:var(--fg2); font-size:12px; font-variant-numeric:tabular-nums; width:42px; flex:0 0 auto; }}
  .h-ic {{ width:26px; height:26px; border-radius:7px; background:var(--omni); color:var(--fg2); display:inline-flex; align-items:center; justify-content:center; flex:0 0 auto; overflow:hidden; }}
  .h-fav {{ width:16px; height:16px; border-radius:3px; object-fit:contain; display:block; }}
  .h-fav-ch {{ width:26px; height:26px; border-radius:7px; background:var(--accent-soft); color:var(--accent); font:600 11px/1 system-ui,sans-serif; display:inline-flex; align-items:center; justify-content:center; }}
  .g-tog {{ border:0; background:transparent; color:inherit; font:inherit; display:flex; align-items:center; gap:9px; padding:0; cursor:pointer; text-align:left; }}
  .g-chev {{ width:14px; color:var(--fg2); font-size:12px; text-align:center; }}
  .h-grp-card.collapsed .day-list {{ display:none; }}
  .h-grp-card.collapsed .day-head {{ border-bottom:0; }}
  .grp-bar {{ display:flex; align-items:center; justify-content:space-between; margin-bottom:10px; padding:0 2px; }}
  .grow {{ flex:1 1 auto; overflow:hidden; }}
  .t {{ white-space:nowrap; text-overflow:ellipsis; overflow:hidden; font-weight:500; }}
  .u {{ color:var(--fg2); font-size:12px; white-space:nowrap; text-overflow:ellipsis; overflow:hidden; margin-top:1px; }}
  .act-del {{ padding:4px 11px; opacity:.45; flex:0 0 auto; transition:opacity .12s ease, border-color .12s ease; }}
  .row:hover .act-del {{ opacity:1; }}
  .act-del:hover {{ border-color:var(--danger); color:var(--danger); background:var(--danger-soft); }}
  .pager {{ display:flex; align-items:center; justify-content:space-between; padding:4px 0; }}
  .empty {{ padding:48px 24px; color:var(--fg2); text-align:center; background:var(--card); border:1px solid var(--bord); border-radius:14px; }}
  .hidden {{ display:none !important; }}
</style></head>
<body>
  <header>
    <div><h1>History</h1><div class="sub">{n} entries &middot; Ctrl+H</div></div>
    <div class="tools">
      <div class="seg" role="tablist">
        <button class="seg-btn on" id="h-tab-date">By date</button>
        <button class="seg-btn" id="h-tab-group">{grp_tab_lbl}</button>
      </div>
      <div class="search-box">{SVG_SEARCH}<input class="search" id="h-search" placeholder="Search history"></div>
      <select class="btn" id="h-sort">
        <option value="newest">Newest first</option>
        <option value="oldest">Oldest first</option>
      </select>
      <button class="btn danger" id="h-clear">Delete browsing data</button>
    </div>
  </header>
  <div class="wrap" id="h-wrap">
    {recent_card}
    <div id="h-date-pane">
      <div class="empty{empty_cls}" id="h-empty">Empty</div>
      <div id="h-sections">{sections}</div>
      <div class="pager" id="h-pager">
        <button class="btn" id="h-prev">Previous</button>
        <span class="sub" id="h-page-info"></span>
        <button class="btn" id="h-next">Next</button>
      </div>
    </div>
    <div id="h-group-pane" class="hidden">
      <div class="empty{grp_empty_cls}" id="h-grp-empty">No grouped browsing history yet &mdash; assign tabs to a Tab Group to track history by group.</div>
      {grp_bar_html}
      <div id="h-groups" style="display:flex;flex-direction:column;gap:16px;">{group_sections}</div>
    </div>
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  const PAGE_SIZE = 50;
  let page = 0;
  let viewMode = 'date';
  const searchEl = document.getElementById('h-search');
  const sortEl = document.getElementById('h-sort');
  const secHost = document.getElementById('h-sections');
  const grpHost = document.getElementById('h-groups');
  const datePane = document.getElementById('h-date-pane');
  const grpPane = document.getElementById('h-group-pane');
  const tabDate = document.getElementById('h-tab-date');
  const tabGroup = document.getElementById('h-tab-group');
  const emptyEl = document.getElementById('h-empty');
  const grpEmptyEl = document.getElementById('h-grp-empty');
  const prevBtn = document.getElementById('h-prev');
  const nextBtn = document.getElementById('h-next');
  const pageInfo = document.getElementById('h-page-info');
  const tzOffsetSecs = -new Date().getTimezoneOffset() * 60;
  function localDayBucket(ts) {{
    if (!ts) return 'Earlier';
    const nowDay = Math.floor((Date.now() / 1000 + tzOffsetSecs) / 86400);
    const entDay = Math.floor((ts + tzOffsetSecs) / 86400);
    const diff = Math.max(0, nowDay - entDay);
    if (diff === 0) return 'Today';
    if (diff === 1) return 'Yesterday';
    if (diff <= 30) return diff + ' days ago';
    return 'Earlier';
  }}
  (function normalizeLocalHistory() {{
    const rows = Array.from(secHost.querySelectorAll('.row[data-u]'));
    if (!rows.length) return;
    const buckets = new Map();
    rows.forEach(r => {{
      const ts = +(r.getAttribute('data-ts') || 0);
      if (ts > 0) {{
        const d = new Date(ts * 1000);
        const hh = String(d.getHours()).padStart(2, '0');
        const mm = String(d.getMinutes()).padStart(2, '0');
        const tm = r.querySelector('.tm');
        if (tm) tm.textContent = hh + ':' + mm;
      }}
      const bucket = localDayBucket(ts);
      r.setAttribute('data-day', bucket);
      if (!buckets.has(bucket)) buckets.set(bucket, []);
      buckets.get(bucket).push(r);
    }});
    secHost.innerHTML = '';
    buckets.forEach((bRows, day) => {{
      const sec = document.createElement('section');
      sec.className = 'day-grp';
      sec.setAttribute('data-day', day);
      const head = document.createElement('div');
      head.className = 'day-head';
      const h2 = document.createElement('h2');
      h2.textContent = day;
      const acts = document.createElement('div');
      acts.className = 'day-acts';
      const del = document.createElement('button');
      del.className = 'btn';
      del.setAttribute('data-day-del', day);
      del.title = 'More actions';
      del.textContent = 'Delete';
      del.onclick = (e) => {{
        e.stopPropagation();
        post({{ c: 'history_delete_day', s: day, tz: tzOffsetSecs }});
      }};
      acts.appendChild(del);
      head.appendChild(h2);
      head.appendChild(acts);
      const list = document.createElement('div');
      list.className = 'day-list';
      bRows.forEach(r => list.appendChild(r));
      sec.appendChild(head);
      sec.appendChild(list);
      secHost.appendChild(sec);
    }});
  }})();
  function applyHistoryView() {{
    const q = (searchEl.value || '').trim().toLowerCase();
    const recentSec = document.getElementById('h-recent');
    if (recentSec) {{
      const rcRows = Array.from(recentSec.querySelectorAll('.rc-row'));
      let rcAny = false;
      rcRows.forEach(r => {{
        const show = !q || (r.getAttribute('data-rc-q') || '').toLowerCase().includes(q);
        r.classList.toggle('hidden', !show);
        if (show) rcAny = true;
      }});
      recentSec.classList.toggle('hidden', viewMode !== 'date' || !rcAny);
    }}
    if (viewMode === 'date') {{
      const allRows = Array.from(secHost.querySelectorAll('.row[data-u]'));
      const matched = allRows.filter(r => !q || (r.getAttribute('data-q') || '').toLowerCase().includes(q));
      const pages = Math.max(1, Math.ceil(matched.length / PAGE_SIZE));
      if (page >= pages) page = pages - 1;
      if (page < 0) page = 0;
      const start = page * PAGE_SIZE;
      const end = start + PAGE_SIZE;
      const visibleSet = new Set(matched.slice(start, end));
      allRows.forEach(r => r.classList.toggle('hidden', !visibleSet.has(r)));
      secHost.querySelectorAll('.day-grp').forEach(sec => {{
        const any = Array.from(sec.querySelectorAll('.row[data-u]')).some(r => !r.classList.contains('hidden'));
        sec.classList.toggle('hidden', !any);
      }});
      emptyEl.classList.toggle('hidden', matched.length > 0);
      prevBtn.disabled = page <= 0;
      nextBtn.disabled = page + 1 >= pages;
      pageInfo.textContent = matched.length ? ('Page ' + (page + 1) + ' of ' + pages) : '';
      document.getElementById('h-pager').classList.toggle('hidden', matched.length <= PAGE_SIZE);
    }} else {{
      const cards = Array.from(grpHost.querySelectorAll('.h-grp-card'));
      let anyCard = false;
      cards.forEach(card => {{
        const gmatch = q && (card.getAttribute('data-gname') || '').toLowerCase().includes(q);
        let anyRow = false;
        card.querySelectorAll('.row[data-u]').forEach(r => {{
          const show = !q || gmatch || (r.getAttribute('data-q') || '').toLowerCase().includes(q);
          r.classList.toggle('hidden', !show);
          if (show) anyRow = true;
        }});
        card.classList.toggle('hidden', !anyRow);
        if (anyRow) {{
          anyCard = true;
          if (q) {{
            card.classList.remove('collapsed');
            const ch = card.querySelector('.g-chev');
            if (ch) ch.textContent = '\u25be';
          }}
        }}
      }});
      grpEmptyEl.classList.toggle('hidden', anyCard);
      const gbar = document.querySelector('.grp-bar');
      if (gbar) gbar.classList.toggle('hidden', !anyCard);
    }}
  }}
  function setView(m) {{
    viewMode = m;
    tabDate.classList.toggle('on', m === 'date');
    tabGroup.classList.toggle('on', m === 'group');
    datePane.classList.toggle('hidden', m !== 'date');
    grpPane.classList.toggle('hidden', m !== 'group');
    sortEl.classList.toggle('hidden', m !== 'date');
    applyHistoryView();
  }}
  tabDate.onclick = () => setView('date');
  tabGroup.onclick = () => setView('group');
  function reverseDomOrder() {{
    const grps = Array.from(secHost.querySelectorAll('.day-grp')).reverse();
    grps.forEach(g => {{
      const list = g.querySelector('.day-list');
      Array.from(list.querySelectorAll('.row')).reverse().forEach(r => list.appendChild(r));
      secHost.appendChild(g);
    }});
  }}
  sortEl.onchange = () => {{ reverseDomOrder(); page = 0; applyHistoryView(); }};
  searchEl.oninput = () => {{ page = 0; applyHistoryView(); }};
  prevBtn.onclick = () => {{ if (page > 0) {{ page--; applyHistoryView(); window.scrollTo(0, 0); }} }};
  nextBtn.onclick = () => {{ page++; applyHistoryView(); window.scrollTo(0, 0); }};
  document.getElementById('h-clear').onclick = () => post({{ c: 'cleardata' }});
  document.querySelectorAll('.row[data-u]').forEach(r => {{
    r.onclick = (e) => {{
      if (e.target.hasAttribute('data-hdel')) return;
      post({{ c: 'nav', u: r.getAttribute('data-u') }});
    }};
  }});
  document.querySelectorAll('[data-hdel]').forEach(b => {{
    b.onclick = (e) => {{
      e.stopPropagation();
      const row = b.closest('.row[data-u]');
      post({{
        c: 'history_delete',
        i: +b.getAttribute('data-hdel'),
        ts: +(row?.getAttribute('data-ts') || 0),
        u: row?.getAttribute('data-u') || ''
      }});
    }};
  }});
  secHost.querySelectorAll('[data-day-del]').forEach(b => {{
    b.onclick = (e) => {{ e.stopPropagation(); post({{ c: 'history_delete_day', s: b.getAttribute('data-day-del'), tz: tzOffsetSecs }}); }};
  }});
  document.querySelectorAll('[data-rc-grp]').forEach(b => {{
    b.onclick = () => post({{ c: 'reopen_closed_group', i: +b.getAttribute('data-rc-grp') }});
  }});
  document.querySelectorAll('[data-rc-tab]').forEach(b => {{
    b.onclick = () => post({{ c: 'reopen_closed_at', i: +b.getAttribute('data-rc-tab') }});
  }});
  document.querySelectorAll('[data-grp-toggle]').forEach(btn => {{
    btn.onclick = () => {{
      const card = btn.closest('.h-grp-card');
      if (!card) return;
      const collapsed = card.classList.toggle('collapsed');
      const ch = btn.querySelector('.g-chev');
      if (ch) ch.textContent = collapsed ? '\u25b8' : '\u25be';
    }};
  }});
  const toggleAllBtn = document.getElementById('h-grp-toggle-all');
  if (toggleAllBtn) {{
    toggleAllBtn.onclick = () => {{
      const cards = Array.from(grpHost.querySelectorAll('.h-grp-card'));
      const anyCollapsed = cards.some(c => c.classList.contains('collapsed'));
      cards.forEach(c => {{
        c.classList.toggle('collapsed', !anyCollapsed);
        const ch = c.querySelector('.g-chev');
        if (ch) ch.textContent = anyCollapsed ? '\u25be' : '\u25b8';
      }});
      toggleAllBtn.textContent = anyCollapsed ? 'Collapse all' : 'Expand all';
    }};
  }}
  document.querySelectorAll('[data-open-hist-grp]').forEach(b => {{
    b.onclick = () => post({{
      c: 'open_history_group',
      name: b.getAttribute('data-open-hist-grp') || '',
      color: +(b.getAttribute('data-open-hist-col') || 0)
    }});
  }});
  applyHistoryView();
</script>
</body></html>"#,
        n = entries.len(),
    )
}

fn fmt_bytes_rust(n: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB"];
    let mut v = n as f64;
    let mut idx = 0usize;
    while v >= 1024.0 && idx + 1 < UNITS.len() {
        v /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[idx])
    }
}

pub fn downloads_html(entries: &[DownloadEntry], pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    let mut rows = String::new();
    for d in entries.iter().rev() {
        let name = html_escape(if d.filename.is_empty() { "download" } else { &d.filename });
        let url = html_escape(&d.url);
        let path = html_escape(&d.path);
        let (badge_cls, status_text) = match d.status {
            DownloadStatus::InProgress if d.paused => ("", "Paused".to_string()),
            DownloadStatus::InProgress if d.total_bytes > 0 => {
                let pct = (d.bytes_received.saturating_mul(100) / d.total_bytes).min(100);
                ("prog", format!("Downloading {pct}%"))
            }
            DownloadStatus::InProgress => ("prog", "Downloading\u{2026}".to_string()),
            DownloadStatus::Completed => ("ok", "Completed".to_string()),
            DownloadStatus::Failed => ("err", "Failed / Cancelled".to_string()),
        };
        let warn = if d.dangerous {
            format!("<span class=\"warn\">{SVG_WARN} Executable / potentially dangerous</span>")
        } else {
            String::new()
        };
        let size_line = if d.total_bytes > 0 {
            let speed = if d.status == DownloadStatus::InProgress && !d.paused && d.speed_bps > 0 {
                format!(" &middot; {}/s", fmt_bytes_rust(d.speed_bps))
            } else {
                String::new()
            };
            format!(
                "<div class=\"meta\">{} / {}{speed}</div>",
                fmt_bytes_rust(d.bytes_received),
                fmt_bytes_rust(d.total_bytes)
            )
        } else if d.bytes_received > 0 {
            format!("<div class=\"meta\">{}</div>", fmt_bytes_rust(d.bytes_received))
        } else {
            String::new()
        };
        let prog_bar = if d.status == DownloadStatus::InProgress {
            let pct = d
                .bytes_received
                .saturating_mul(100)
                .checked_div(d.total_bytes)
                .map_or(35, |p| p.min(100));
            let op = if d.paused { "opacity:.45;" } else { "" };
            format!("<div class=\"prog\"><div class=\"bar\" style=\"width:{pct}%;{op}\"></div></div>")
        } else {
            String::new()
        };
        let actions = match d.status {
            DownloadStatus::InProgress => {
                let pr = if d.paused {
                    format!("<button class=\"btn pri\" data-res=\"{}\">Resume</button>", d.id)
                } else {
                    format!("<button class=\"btn\" data-pause=\"{}\">Pause</button>", d.id)
                };
                format!("{pr}<button class=\"btn danger\" data-can=\"{}\">Cancel</button>", d.id)
            }
            DownloadStatus::Completed => {
                if d.dangerous {
                    let safety_btns = if d.danger_kept {
                        String::new()
                    } else {
                        format!(
                            "<button class=\"btn\" data-keep=\"{}\">Keep</button><button class=\"btn danger\" data-discard=\"{}\">Discard</button>",
                            d.id, d.id
                        )
                    };
                    format!(
                        "{safety_btns}<button class=\"btn\" data-rev=\"{}\">Show in folder</button><button class=\"btn\" data-rem=\"{}\">Remove</button>",
                        d.id, d.id
                    )
                } else {
                    format!(
                        "<button class=\"btn pri\" data-open=\"{}\">Open</button><button class=\"btn\" data-rev=\"{}\">Show in folder</button><button class=\"btn\" data-rem=\"{}\">Remove</button>",
                        d.id, d.id, d.id
                    )
                }
            }
            DownloadStatus::Failed => {
                format!(
                    "<button class=\"btn pri\" data-retry=\"{}\">Retry</button><button class=\"btn\" data-rem=\"{}\">Remove</button>",
                    d.id, d.id
                )
            }
        };
        let ico = if d.dangerous { SVG_WARN } else { SVG_FILE };
        let ico_cls = if d.dangerous { "dl-ico warn-ico" } else { "dl-ico" };
        rows.push_str(&format!(
            "<div class=\"card\" data-name=\"{name}\"><div class=\"dl-main\"><div class=\"{ico_cls}\">{ico}</div><div class=\"dl-body\"><div class=\"top\"><span class=\"name\">{name}</span><span class=\"badge {badge_cls}\">{status_text}</span>{warn}</div>{size_line}{prog_bar}<div class=\"meta\">{url}</div><div class=\"meta\">{path}</div><div class=\"acts\">{actions}</div></div></div></div>"
        ));
    }
    let empty = if entries.is_empty() {
        "<div class=\"empty\">Files you download appear here</div>"
    } else {
        ""
    };
    let initial_json = serde_json::to_string(entries)
        .unwrap_or_else(|_| "[]".into())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Downloads</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; -webkit-font-smoothing:antialiased; }}
  header {{ background:var(--tb); display:flex; align-items:center; justify-content:space-between; gap:14px; flex-wrap:wrap; padding:16px 28px; border-bottom:1px solid var(--bord); position:sticky; top:0; z-index:4; }}
  h1 {{ margin:0 0 2px; font-size:20px; font-weight:500; }}
  .sub {{ color:var(--fg2); font-size:12px; }}
  .tools {{ display:flex; align-items:center; gap:8px; }}
  .search-box {{ position:relative; display:inline-flex; align-items:center; }}
  .search-box svg {{ position:absolute; left:12px; color:var(--fg2); pointer-events:none; }}
  .search {{ height:34px; width:240px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:17px; padding:0 14px 0 34px; font:13px system-ui,sans-serif; outline:none; }}
  .search:focus {{ border-color:var(--accent); background:var(--card); }}
  .wrap {{ margin:0 auto; padding:20px 24px 48px; display:flex; flex-direction:column; gap:12px; max-width:740px; }}
  .card {{ background:var(--card); border:1px solid var(--bord); border-radius:14px; padding:14px 16px; transition:border-color .12s ease; }}
  .card:hover {{ border-color:var(--fg2); }}
  .dl-main {{ display:flex; align-items:flex-start; gap:14px; }}
  .dl-ico {{ width:36px; height:36px; border-radius:10px; background:var(--accent-soft); color:var(--accent); display:flex; align-items:center; justify-content:center; flex:0 0 auto; margin-top:2px; }}
  .dl-ico.warn-ico {{ background:var(--warn-bg); color:var(--warn-fg); }}
  .dl-body {{ flex:1 1 auto; min-width:0; display:flex; flex-direction:column; gap:6px; }}
  .top {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}
  .name {{ font-weight:600; font-size:14px; word-break:break-all; }}
  .badge {{ font-size:11px; padding:2px 8px; border-radius:10px; background:var(--omni); color:var(--fg2); }}
  .badge.prog {{ background:var(--accent-soft); color:var(--accent); font-weight:500; }}
  .badge.ok {{ background:var(--ok-bg); color:var(--ok-fg); font-weight:500; }}
  .badge.err {{ background:var(--danger-soft); color:var(--danger); font-weight:500; }}
  .warn {{ font-size:11px; padding:2px 8px; border-radius:10px; background:var(--warn-bg); color:var(--warn-fg); font-weight:600; display:inline-flex; align-items:center; gap:4px; }}
  .meta {{ color:var(--fg2); font-size:12px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .prog {{ width:100%; height:6px; background:var(--omni); border-radius:3px; overflow:hidden; }}
  .bar {{ height:100%; background:var(--accent); transition:width .18s linear; }}
  .acts {{ display:flex; gap:8px; margin-top:4px; flex-wrap:wrap; }}
  .btn {{ border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:18px; padding:5px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; }}
  .btn:hover {{ background:var(--hover); }}
  .btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .btn.danger {{ color:var(--danger); border-color:var(--danger); }}
  .empty {{ padding:48px 24px; color:var(--fg2); text-align:center; background:var(--card); border:1px solid var(--bord); border-radius:14px; }}
</style></head>
<body>
  <header>
    <div><h1>Downloads</h1><div class="sub" id="dl-sub">{n} items &middot; Ctrl+J</div></div>
    <div class="tools">
      <div class="search-box">{SVG_SEARCH}<input class="search" id="dl-search" placeholder="Search download history"></div>
      <button class="btn" id="clear">Clear all</button>
    </div>
  </header>
  <div class="wrap" id="dl-list">{empty}{rows}</div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  const listEl = document.getElementById('dl-list');
  const subEl = document.getElementById('dl-sub');
  const searchEl = document.getElementById('dl-search');
  let allItems = {initial_json};
  const DL_FILE_SVG = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>';
  const DL_WARN_SVG = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4M12 17h.01"/></svg>';
  function esc(s) {{ return String(s == null ? '' : s).replace(/[&<>"']/g, c => ({{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}}[c])); }}
  function fmtBytes(n) {{
    if (!n || n <= 0) return '0 B';
    const u = ['B', 'KB', 'MB', 'GB'];
    let i = 0; let v = n;
    while (v >= 1024 && i < u.length - 1) {{ v /= 1024; i++; }}
    return (i === 0 ? v : v.toFixed(1)) + ' ' + u[i];
  }}
  function bindActs(root) {{
    root.querySelectorAll('[data-open]').forEach(b => b.onclick = () => post({{ c: 'open_download', i: +b.getAttribute('data-open') }}));
    root.querySelectorAll('[data-keep]').forEach(b => b.onclick = () => post({{ c: 'keep_download', i: +b.getAttribute('data-keep') }}));
    root.querySelectorAll('[data-discard]').forEach(b => b.onclick = () => post({{ c: 'discard_download', i: +b.getAttribute('data-discard') }}));
    root.querySelectorAll('[data-rev]').forEach(b => b.onclick = () => post({{ c: 'reveal_download', i: +b.getAttribute('data-rev') }}));
    root.querySelectorAll('[data-pause]').forEach(b => b.onclick = () => post({{ c: 'pause_download', i: +b.getAttribute('data-pause') }}));
    root.querySelectorAll('[data-res]').forEach(b => b.onclick = () => post({{ c: 'resume_download', i: +b.getAttribute('data-res') }}));
    root.querySelectorAll('[data-can]').forEach(b => b.onclick = () => post({{ c: 'cancel_download', i: +b.getAttribute('data-can') }}));
    root.querySelectorAll('[data-rem]').forEach(b => b.onclick = () => post({{ c: 'remove_download', i: +b.getAttribute('data-rem') }}));
    root.querySelectorAll('[data-retry]').forEach(b => b.onclick = () => post({{ c: 'retry_download', i: +b.getAttribute('data-retry') }}));
  }}
  function renderList() {{
    const q = (searchEl.value || '').trim().toLowerCase();
    const filtered = allItems.slice().reverse().filter(d => !q || (d.filename || '').toLowerCase().includes(q) || (d.url || '').toLowerCase().includes(q));
    subEl.textContent = allItems.length + ' items \u00b7 Ctrl+J';
    if (!filtered.length) {{
      listEl.innerHTML = '<div class="empty">' + (allItems.length ? 'No matching downloads' : 'Files you download appear here') + '</div>';
      return;
    }}
    listEl.innerHTML = filtered.map(d => {{
      const inProg = d.status === 'in_progress';
      const pct = d.total_bytes > 0 ? Math.min(100, Math.round(d.bytes_received * 100 / d.total_bytes)) : 0;
      const cls = inProg ? (d.paused ? '' : 'prog') : (d.status === 'completed' ? 'ok' : 'err');
      const txt = inProg ? (d.paused ? 'Paused' : (d.total_bytes > 0 ? ('Downloading ' + pct + '%') : 'Downloading\u2026')) : (d.status === 'completed' ? 'Completed' : 'Failed / Cancelled');
      const warn = d.dangerous ? ('<span class="warn">' + DL_WARN_SVG + ' Executable / potentially dangerous</span>') : '';
      const spd = (inProg && !d.paused && d.speed_bps > 0) ? (' &middot; ' + fmtBytes(d.speed_bps) + '/s') : '';
      const sz = d.total_bytes > 0 ? ('<div class="meta">' + fmtBytes(d.bytes_received) + ' / ' + fmtBytes(d.total_bytes) + spd + '</div>') : (d.bytes_received > 0 ? ('<div class="meta">' + fmtBytes(d.bytes_received) + '</div>') : '');
      const prog = inProg ? ('<div class="prog"><div class="bar" style="width:' + (d.total_bytes > 0 ? pct : 35) + '%;' + (d.paused ? 'opacity:.45;' : '') + '"></div></div>') : '';
      let acts = '';
      if (inProg) {{
        acts = (d.paused ? '<button class="btn pri" data-res="' + d.id + '">Resume</button>' : '<button class="btn" data-pause="' + d.id + '">Pause</button>')
          + '<button class="btn danger" data-can="' + d.id + '">Cancel</button>';
      }} else if (d.status === 'completed') {{
        const safety = (d.dangerous && !d.danger_kept)
          ? ('<button class="btn" data-keep="' + d.id + '">Keep</button><button class="btn danger" data-discard="' + d.id + '">Discard</button>')
          : '';
        acts = (d.dangerous ? safety : '<button class="btn pri" data-open="' + d.id + '">Open</button>')
          + '<button class="btn" data-rev="' + d.id + '">Show in folder</button>'
          + '<button class="btn" data-rem="' + d.id + '">Remove</button>';
      }} else {{
        acts = '<button class="btn pri" data-retry="' + d.id + '">Retry</button><button class="btn" data-rem="' + d.id + '">Remove</button>';
      }}
      const ico = d.dangerous ? DL_WARN_SVG : DL_FILE_SVG;
      const icoCls = d.dangerous ? 'dl-ico warn-ico' : 'dl-ico';
      return '<div class="card"><div class="dl-main"><div class="' + icoCls + '">' + ico + '</div><div class="dl-body"><div class="top"><span class="name">' + esc(d.filename || 'download') + '</span><span class="badge ' + cls + '">' + txt + '</span>' + warn + '</div>'
        + sz + prog + '<div class="meta">' + esc(d.url) + '</div><div class="meta">' + esc(d.path) + '</div><div class="acts">' + acts + '</div></div></div></div>';
    }}).join('');
    bindActs(listEl);
  }}
  window.updateDownloads = (items) => {{
    allItems = Array.isArray(items) ? items : [];
    renderList();
  }};
  document.getElementById('clear').onclick = () => post({{ c: 'clear_downloads' }});
  searchEl.oninput = renderList;
  bindActs(document);
</script>
</body></html>"#,
        n = entries.len(),
    )
}

pub fn bookmarks_html(entries: &[Bookmark], saved_folders: &[String], pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    let mut folder_list: Vec<String> = Vec::new();
    for f in saved_folders {
        let clean = crate::storage::sanitize_bookmark_folder(f);
        if !clean.is_empty() && !folder_list.iter().any(|x| x == &clean) {
            folder_list.push(clean);
        }
    }
    for b in entries {
        let clean = crate::storage::sanitize_bookmark_folder(&b.folder);
        if !clean.is_empty() && !folder_list.iter().any(|x| x == &clean) {
            folder_list.push(clean);
        }
    }
    let root_count = entries.iter().filter(|b| b.folder.is_empty()).count();
    let mut tree_items = format!(
        "<button class=\"tree-item on\" data-tfolder=\"__all__\"><span class=\"ti-lbl\">{SVG_BOOKMARKS}<span>Bookmarks</span></span><span class=\"cnt\">{}</span></button>\
         <button class=\"tree-item\" data-tfolder=\"\"><span class=\"ti-lbl\">{SVG_STAR}<span>Bookmarks bar</span></span><span class=\"cnt\">{root_count}</span></button>",
        entries.len()
    );
    let mut folder_opts = String::from("<option value=\"\">Bookmarks bar</option>");
    for f in &folder_list {
        let count = entries.iter().filter(|b| &b.folder == f).count();
        let f_esc = html_escape(f);
        folder_opts.push_str(&format!("<option value=\"{f_esc}\">{f_esc}</option>"));
        tree_items.push_str(&format!(
            "<div class=\"tree-row\">\
               <button class=\"tree-item\" data-tfolder=\"{f_esc}\"><span class=\"ti-lbl\">{SVG_FOLDER}<span>{f_esc}</span></span><span class=\"cnt\">{count}</span></button>\
               <div class=\"tree-acts\">\
                 <button class=\"icon-btn\" data-fren=\"{f_esc}\" title=\"Rename\">{SVG_EDIT}</button>\
                 <button class=\"icon-btn danger\" data-fdel=\"{f_esc}\" title=\"Delete\">&times;</button>\
               </div>\
             </div>"
        ));
    }

    let mut rows = String::new();
    for (idx, b) in entries.iter().enumerate() {
        let title_raw = if b.title.trim().is_empty() {
            &b.url
        } else {
            &b.title
        };
        let title = html_escape(title_raw);
        let url = html_escape(&b.url);
        let f_esc = html_escape(&b.folder);
        let badge = if b.folder.is_empty() {
            String::new()
        } else {
            format!("<span class=\"fbadge\">{SVG_FOLDER}<span>{f_esc}</span></span>")
        };
        let mut row_opts = format!(
            "<option value=\"\"{}>Bookmarks bar</option>",
            if b.folder.is_empty() { " selected" } else { "" }
        );
        for f in &folder_list {
            let opt_esc = html_escape(f);
            let sel = if &b.folder == f { " selected" } else { "" };
            row_opts.push_str(&format!("<option value=\"{opt_esc}\"{sel}>{opt_esc}</option>"));
        }
        rows.push_str(&format!(
            "<div class=\"row\" data-idx=\"{idx}\" data-folder=\"{f_esc}\" data-u=\"{url}\" data-q=\"{title} {url} {f_esc}\">\
               <span class=\"dot\">{SVG_STAR}</span>\
               <span class=\"grow\"><div class=\"t\">{title}{badge}</div><div class=\"u\">{url}</div>\
                 <div class=\"edit-box hidden\" data-edit-box=\"{idx}\">\
                   <input class=\"inp\" data-edit-title=\"{idx}\" value=\"{title}\" placeholder=\"Title\">\
                   <input class=\"inp\" data-edit-url=\"{idx}\" value=\"{url}\" placeholder=\"URL\" style=\"min-width:220px;\">\
                   <select class=\"inp\" data-edit-folder=\"{idx}\">{row_opts}</select>\
                   <button class=\"btn pri\" data-edit-save=\"{idx}\">Save</button>\
                   <button class=\"btn\" data-edit-cancel=\"{idx}\">Cancel</button>\
                 </div>\
               </span>\
               <div class=\"row-acts\">\
                 <button class=\"btn\" data-ren=\"{idx}\" title=\"More actions\">Rename</button>\
                 <button class=\"btn danger\" data-del=\"{idx}\">Delete</button>\
               </div>\
             </div>"
        ));
    }
    let _ = folder_opts;
    let empty_cls = if entries.is_empty() { "" } else { " hidden" };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Bookmark manager</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; -webkit-font-smoothing:antialiased; }}
  header {{ background:var(--tb); display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; padding:16px 24px; border-bottom:1px solid var(--bord); position:sticky; top:0; z-index:4; }}
  h1 {{ margin:0 0 2px; font-size:20px; font-weight:500; }}
  .sub {{ color:var(--fg2); font-size:12px; }}
  .tools {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}
  .search-box {{ position:relative; display:inline-flex; align-items:center; }}
  .search-box svg {{ position:absolute; left:12px; color:var(--fg2); pointer-events:none; }}
  .search {{ height:34px; width:210px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:17px; padding:0 14px 0 34px; font:13px system-ui,sans-serif; outline:none; }}
  .search:focus {{ border-color:var(--accent); background:var(--card); }}
  .inp {{ height:32px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:8px; padding:0 10px; font:12.5px system-ui,sans-serif; outline:none; }}
  .inp:focus {{ border-color:var(--accent); }}
  .btn {{ border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:18px; padding:5px 13px; font:500 12px system-ui,sans-serif; cursor:pointer; display:inline-flex; align-items:center; gap:6px; }}
  .btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .btn.danger {{ color:var(--danger); border-color:var(--bord); }}
  .btn.danger:hover {{ background:var(--danger-soft); border-color:var(--danger); }}
  .btn:hover {{ background:var(--hover); }}
  .layout {{ display:flex; align-items:flex-start; min-height:calc(100vh - 76px); }}
  .tree {{ width:248px; flex:0 0 auto; padding:14px 10px; border-right:1px solid var(--bord); display:flex; flex-direction:column; gap:3px; }}
  .tree-row {{ display:flex; align-items:center; gap:2px; }}
  .tree-item {{ flex:1 1 auto; display:flex; align-items:center; justify-content:space-between; gap:8px; border:0; background:transparent; color:var(--fg); border-radius:18px; padding:8px 12px; font:13px system-ui,sans-serif; cursor:pointer; text-align:left; overflow:hidden; }}
  .tree-item:hover {{ background:var(--hover); }}
  .tree-item.on {{ background:var(--accent-soft); color:var(--accent); font-weight:600; }}
  .ti-lbl {{ display:inline-flex; align-items:center; gap:9px; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }}
  .ti-lbl svg {{ flex:0 0 auto; }}
  .cnt {{ font-size:11px; color:var(--fg2); }}
  .tree-acts {{ display:flex; gap:2px; flex:0 0 auto; }}
  .icon-btn {{ border:0; background:transparent; color:var(--fg2); width:26px; height:26px; border-radius:50%; cursor:pointer; display:inline-flex; align-items:center; justify-content:center; }}
  .icon-btn:hover {{ background:var(--hover); color:var(--fg); }}
  .icon-btn.danger:hover {{ color:var(--danger); }}
  .main {{ flex:1 1 auto; min-width:0; padding:18px 24px 40px; max-width:900px; }}
  .fren-bar {{ display:flex; align-items:center; gap:8px; padding:10px 14px; margin-bottom:12px; background:var(--card); border:1px solid var(--bord); border-radius:12px; }}
  .list-card {{ background:var(--card); border:1px solid var(--bord); border-radius:14px; overflow:hidden; }}
  .row {{ display:flex; gap:12px; align-items:center; padding:11px 16px; cursor:pointer; border-bottom:1px solid var(--bord); transition:background-color .1s ease; }}
  .row:last-child {{ border-bottom:0; }}
  .row:hover {{ background:var(--hover); }}
  .dot {{ width:26px; height:26px; border-radius:7px; background:var(--accent-soft); color:var(--accent); display:inline-flex; align-items:center; justify-content:center; flex:0 0 auto; }}
  .grow {{ flex:1 1 auto; overflow:hidden; }}
  .t {{ white-space:nowrap; text-overflow:ellipsis; overflow:hidden; font-weight:500; display:flex; align-items:center; gap:8px; }}
  .fbadge {{ font-size:11px; padding:2px 8px; border-radius:10px; background:var(--omni); color:var(--fg2); font-weight:400; display:inline-flex; align-items:center; gap:4px; }}
  .fbadge svg {{ width:12px; height:12px; }}
  .u {{ color:var(--fg2); font-size:12px; white-space:nowrap; text-overflow:ellipsis; overflow:hidden; margin-top:1px; }}
  .row-acts {{ display:flex; gap:6px; flex:0 0 auto; opacity:.75; transition:opacity .12s ease; }}
  .row:hover .row-acts {{ opacity:1; }}
  .edit-box {{ display:flex; gap:6px; flex-wrap:wrap; margin-top:8px; }}
  .empty {{ padding:48px 24px; color:var(--fg2); text-align:center; background:var(--card); border:1px solid var(--bord); border-radius:14px; }}
  .hidden {{ display:none !important; }}
</style></head>
<body>
  <header>
    <div><h1>Bookmark manager</h1><div class="sub">Bookmarks &middot; {n} saved</div></div>
    <div class="tools">
      <div class="search-box">{SVG_SEARCH}<input class="search" id="bm-search" placeholder="Search bookmarks"></div>
      <input class="inp" id="bm-folder-inp" placeholder="Folder name" style="width:140px;">
      <button class="btn" id="bm-add-folder">Add folder</button>
      <button class="btn" id="bm-sort">Sort by name</button>
      <button class="btn" id="bm-import-html">Import bookmarks HTML</button>
      <button class="btn" id="bm-export-html">Export bookmarks</button>
      <button class="btn pri" id="bm-sync">{SVG_SYNC}<span>Import from Chrome</span></button>
    </div>
  </header>
  <div class="layout">
    <aside class="tree">{tree_items}</aside>
    <main class="main">
      <div class="fren-bar hidden" id="fren-bar">
        <span class="sub">Rename</span>
        <input class="inp" id="fren-inp" placeholder="Folder name">
        <button class="btn pri" id="fren-save">Save</button>
        <button class="btn" id="fren-cancel">Cancel</button>
      </div>
      <div class="empty{empty_cls}" id="bm-empty">Empty</div>
      <div class="list-card" id="bm-list">{rows}</div>
    </main>
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  const savedFolder = sessionStorage.getItem('rc_bm_folder');
  let activeFolder = (savedFolder !== null && Array.from(document.querySelectorAll('[data-tfolder]')).some(b => (b.getAttribute('data-tfolder') || '') === savedFolder))
    ? savedFolder
    : '__all__';
  let renamingFolder = '';
  const searchEl = document.getElementById('bm-search');
  const listEl = document.getElementById('bm-list');
  const emptyEl = document.getElementById('bm-empty');
  const frenBar = document.getElementById('fren-bar');
  const frenInp = document.getElementById('fren-inp');
  document.querySelectorAll('[data-tfolder]').forEach(x => x.classList.toggle('on', (x.getAttribute('data-tfolder') || '') === activeFolder));
  function applyFilter() {{
    const q = (searchEl.value || '').trim().toLowerCase();
    let vis = 0;
    listEl.querySelectorAll('.row[data-u]').forEach(r => {{
      const f = r.getAttribute('data-folder') || '';
      const txt = (r.getAttribute('data-q') || '').toLowerCase();
      const folderOk = q ? true : (activeFolder === '__all__' || f === activeFolder);
      const show = folderOk && (!q || txt.includes(q));
      r.classList.toggle('hidden', !show);
      if (show) vis++;
    }});
    listEl.classList.toggle('hidden', vis === 0);
    emptyEl.classList.toggle('hidden', vis > 0);
  }}
  document.getElementById('bm-sync').onclick = () => post({{ c: 'sync_chrome_data', s: '' }});
  document.getElementById('bm-import-html').onclick = () => post({{ c: 'import_bookmarks_html' }});
  document.getElementById('bm-export-html').onclick = () => post({{ c: 'export_bookmarks_html' }});
  document.getElementById('bm-sort').onclick = () => post({{ c: 'bookmark_sort', s: activeFolder }});
  const folderInp = document.getElementById('bm-folder-inp');
  const submitNewFolder = () => {{
    const nm = (folderInp.value || '').trim();
    if (nm) post({{ c: 'bookmark_add_folder', name: nm }});
  }};
  document.getElementById('bm-add-folder').onclick = submitNewFolder;
  folderInp.addEventListener('keydown', (e) => {{ if (e.key === 'Enter') submitNewFolder(); }});
  document.querySelectorAll('[data-tfolder]').forEach(btn => {{
    btn.onclick = () => {{
      activeFolder = btn.getAttribute('data-tfolder') || '';
      sessionStorage.setItem('rc_bm_folder', activeFolder);
      document.querySelectorAll('[data-tfolder]').forEach(x => x.classList.toggle('on', x === btn));
      applyFilter();
    }};
  }});
  document.querySelectorAll('[data-fren]').forEach(btn => {{
    btn.onclick = (e) => {{
      e.stopPropagation();
      renamingFolder = btn.getAttribute('data-fren') || '';
      frenInp.value = renamingFolder;
      frenBar.classList.remove('hidden');
      frenInp.focus();
      frenInp.select();
    }};
  }});
  document.getElementById('fren-save').onclick = () => {{
    const nm = (frenInp.value || '').trim();
    if (renamingFolder && nm) {{
      if (activeFolder === renamingFolder) sessionStorage.setItem('rc_bm_folder', nm);
      post({{ c: 'bookmark_rename_folder', g_name: renamingFolder, name: nm }});
    }}
  }};
  document.getElementById('fren-cancel').onclick = () => frenBar.classList.add('hidden');
  document.querySelectorAll('[data-fdel]').forEach(btn => {{
    btn.onclick = (e) => {{
      e.stopPropagation();
      post({{ c: 'bookmark_delete_folder', name: btn.getAttribute('data-fdel') }});
    }};
  }});
  searchEl.oninput = applyFilter;
  listEl.querySelectorAll('.row[data-u]').forEach(r => {{
    r.onclick = (e) => {{
      if (e.target.closest('.row-acts') || e.target.closest('.edit-box')) return;
      post({{ c: 'nav', u: r.getAttribute('data-u') }});
    }};
  }});
  listEl.querySelectorAll('[data-ren]').forEach(b => {{
    b.onclick = (e) => {{
      e.stopPropagation();
      const idx = b.getAttribute('data-ren');
      const box = listEl.querySelector('[data-edit-box="' + idx + '"]');
      if (box) box.classList.toggle('hidden');
    }};
  }});
  listEl.querySelectorAll('[data-edit-cancel]').forEach(b => {{
    b.onclick = (e) => {{
      e.stopPropagation();
      const idx = b.getAttribute('data-edit-cancel');
      const box = listEl.querySelector('[data-edit-box="' + idx + '"]');
      if (box) box.classList.add('hidden');
    }};
  }});
  listEl.querySelectorAll('[data-edit-save]').forEach(b => {{
    b.onclick = (e) => {{
      e.stopPropagation();
      const idx = +b.getAttribute('data-edit-save');
      const t = listEl.querySelector('[data-edit-title="' + idx + '"]');
      const u = listEl.querySelector('[data-edit-url="' + idx + '"]');
      const f = listEl.querySelector('[data-edit-folder="' + idx + '"]');
      post({{ c: 'bookmark_rename', i: idx, name: t ? t.value : '', u: u ? u.value : '', s: f ? f.value : '' }});
    }};
  }});
  listEl.querySelectorAll('[data-del]').forEach(b => {{
    b.onclick = (e) => {{
      e.stopPropagation();
      post({{ c: 'bookmark_remove', i: +b.getAttribute('data-del') }});
    }};
  }});
  applyFilter();
</script>
</body></html>"#,
        n = entries.len(),
    )
}

/// Chrome net-error presentation (copy verbatim from `rea-notes/error-pages.md`).
pub struct ErrorCopy {
    pub title: &'static str,
    pub message: String,
    pub code: String,
}

/// Turn our raw navigation-failure reason into the title/message Chrome shows,
/// and pull the `ERR_*` / cert code out for the "Details" disclosure.
pub fn error_copy(url: &str, reason: &str) -> ErrorCopy {
    let code = reason
        .rsplit_once('(')
        .and_then(|(_, rest)| rest.strip_suffix(')'))
        .filter(|c| c.starts_with("ERR_"))
        .unwrap_or("")
        .to_string();
    let raw_host = host_of(url);
    let host = if raw_host.is_empty() {
        url.trim().to_string()
    } else {
        raw_host
    };
    let h = html_escape(&host);
    let url_esc = html_escape(&url.chars().take(300).collect::<String>());
    let reason_l = reason.to_ascii_lowercase();
    if code.starts_with("ERR_PROCESS_FAILED") {
        return ErrorCopy {
            title: "Aw, Snap!",
            message: "Something went wrong while displaying this webpage.".to_string(),
            code,
        };
    }
    if code.starts_with("ERR_CERT") || reason_l.contains("ssl certificate") {
        return ErrorCopy {
            title: "Your connection is not private",
            message: format!(
                "Attackers might be trying to steal your information from <strong>{h}</strong> (for example, passwords, messages, or credit cards)."
            ),
            code,
        };
    }
    let down = format!(
        "The webpage at <strong>{url_esc}</strong> might be temporarily down or it may have moved permanently to a new web address."
    );
    let (title, message) = match code.as_str() {
        "ERR_PROCESS_FAILED" => (
            "Aw, Snap!",
            "Something went wrong while displaying this webpage.".to_string(),
        ),
        "ERR_NAME_NOT_RESOLVED" => (
            "This site can\u{2019}t be reached",
            format!(
                "<strong>{h}</strong>\u{2019}s server IP address could not be found. Check if there is a typo in <span>{h}</span>."
            ),
        ),
        "ERR_CONNECTION_TIMED_OUT" => (
            "This site can\u{2019}t be reached",
            format!("<strong>{h}</strong> took too long to respond."),
        ),
        "ERR_CONNECTION_REFUSED" => (
            "This site can\u{2019}t be reached",
            format!("<strong>{h}</strong> refused to connect."),
        ),
        "ERR_CONNECTION_RESET" => (
            "This site can\u{2019}t be reached",
            "The connection was reset.".to_string(),
        ),
        "ERR_CONNECTION_ABORTED" => (
            "This site can\u{2019}t be reached",
            "The connection was aborted.".to_string(),
        ),
        "ERR_INTERNET_DISCONNECTED" => (
            "No internet connection",
            "Check your connection, then try again.".to_string(),
        ),
        "ERR_INVALID_RESPONSE" | "ERR_TOO_MANY_REDIRECTS" => {
            ("This page isn\u{2019}t working", down)
        }
        _ => ("This site can\u{2019}t be reached", down),
    };
    ErrorCopy { title, message, code }
}

pub fn error_html(url: &str, reason: &str, pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    let copy = error_copy(url, reason);
    let shown_url = html_escape(&url.chars().take(300).collect::<String>());
    let url_json = json_for_script(url, "\"rustchrome://newtab\"");
    let details = if copy.code.is_empty() {
        String::new()
    } else {
        format!(
            "<details class=\"det\"><summary>Details</summary><div class=\"code\">{}</div></details>",
            html_escape(&copy.code)
        )
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>{title}</title><style>
  {vars}
  html,body {{ margin:0; height:100%; }}
  body {{
    display:flex; flex-direction:column; align-items:center; justify-content:center; gap:14px;
    background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; padding:32px; text-align:center;
  }}
  .icon {{ font-size:52px; color:var(--fg2); line-height:1; }}
  h1 {{ margin:0; font-size:22px; font-weight:500; }}
  .msg {{ max-width:620px; line-height:1.65; color:var(--fg); }}
  .msg strong {{ font-weight:600; }}
  .url {{ font-family:ui-monospace,Consolas,monospace; font-size:12px; color:var(--fg2);
          background:var(--omni); border-radius:8px; padding:7px 12px; max-width:640px; word-break:break-all; }}
  .det {{ color:var(--fg2); font-size:12px; }}
  .det summary {{ cursor:pointer; }}
  .code {{ font-family:ui-monospace,Consolas,monospace; background:var(--omni); border-radius:6px;
           padding:6px 10px; margin-top:6px; }}
  .row {{ display:flex; gap:10px; margin-top:6px; }}
  button {{ border:1px solid var(--bord); border-radius:18px; padding:8px 20px; font:600 13px system-ui,sans-serif; cursor:pointer; background:var(--card); color:var(--fg); }}
  button.pri {{ border:0; background:var(--accent); color:var(--accent-fg); }}
</style></head>
<body>
  <div class="icon"><svg width="56" height="56" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/><path d="M9.5 13.5h.01M14.5 13.5h.01"/><path d="M9.5 17.5a3.5 3.5 0 0 1 5 0"/></svg></div>
  <h1>{title}</h1>
  <div class="msg">{message}</div>
  <div class="url">{shown_url}</div>
  <div class="row">
    <button class="pri" id="retry">Reload</button>
    <button id="home">Back to New Tab</button>
  </div>
  {details}
<script>
  const TARGET = {url_json};
  document.getElementById('retry').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: TARGET }}));
  document.getElementById('home').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: 'rustchrome://newtab' }}));
</script>
</body></html>"#,
        title = copy.title,
        message = copy.message,
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SafetyCheckReport {
    pub pw_audit: PasswordAudit,
    pub protections_ok: bool,
    pub protections_detail: String,
    pub heavy_ext_count: usize,
    pub engine_ok: bool,
    pub engine_version: String,
}

pub fn compute_safety_check(
    s: &Settings,
    creds: &[SavedCredential],
    exts: &[ExtensionRecord],
    engine_version: &str,
) -> SafetyCheckReport {
    let pw_audit = audit_passwords(creds);
    let mut missing = Vec::new();
    if !s.adblock {
        missing.push("Privacy Shield");
    }
    if !s.secure_dns {
        missing.push("Secure DNS");
    }
    if !s.https_first {
        missing.push("HTTPS-First Mode");
    }
    let protections_ok = missing.is_empty();
    let protections_detail = if protections_ok {
        "Privacy Shield, Secure DNS, and HTTPS-First Mode are active".into()
    } else {
        format!("Recommended protections off: {}", missing.join(", "))
    };
    let heavy_ext_count = exts
        .iter()
        .filter(|e| e.enabled && e.ram_impact == "all_sites")
        .count();
    let engine_ok = !engine_version.trim().is_empty();
    SafetyCheckReport {
        pw_audit,
        protections_ok,
        protections_detail,
        heavy_ext_count,
        engine_ok,
        engine_version: engine_version.trim().to_string(),
    }
}

/// "just now", "5 minutes ago", "3 hours ago", "2 days ago".
fn human_age(age: std::time::Duration) -> String {
    let secs = age.as_secs();
    let plural = |n: u64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match secs {
        0..60 => "just now".into(),
        60..3_600 => plural(secs / 60, "minute"),
        3_600..172_800 => plural(secs / 3_600, "hour"),
        _ => plural(secs / 86_400, "day"),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn settings_html(
    s: &Settings,
    incognito: bool,
    env_hw_accel: bool,
    chrome_profiles: &[ChromeProfileInfo],
    sync_status: &str,
    safety: &SafetyCheckReport,
    pal: &ThemePalette,
    feeds: &[crate::browser::FeedStatus],
) -> String {
    let vars = pal.css_vars();
    let swatches_style = swatch_css();
    let swatches_html = render_color_swatches(&s.theme_color, &pal.seed_hex);
    let part_color_style = part_color_css();
    let part_pickers_html = render_part_color_pickers(s, pal);
    let wallpaper_swatches_html = render_wallpaper_swatches(&s.ntp_wallpaper_color);
    let home = html_escape(&s.home);
    let search_val = html_escape(&s.search_url);
    let light_on = if !pal.dark { " on" } else { "" };
    let dark_on = if pal.dark { " on" } else { "" };
    let ad_checked = if s.adblock { "checked" } else { "" };
    let hw_checked = if s.hardware_acceleration { "checked" } else { "" };
    let pw_checked = if s.password_autosave { "checked" } else { "" };
    let show_home_checked = if s.show_home_button { "checked" } else { "" };
    let vtabs_checked = if s.vertical_tabs { "checked" } else { "" };
    let bmbar_checked = if s.show_bookmarks_bar { "checked" } else { "" };
    let ask_dl_checked = if s.ask_download_location { "checked" } else { "" };
    let show_dl_done_checked = if s.show_downloads_when_done {
        "checked"
    } else {
        ""
    };
    let gpc_checked = if s.send_gpc { "checked" } else { "" };
    let dnt_checked = if s.send_dnt { "checked" } else { "" };
    let https_first_checked = if s.https_first { "checked" } else { "" };
    let clear_exit_checked = if s.clear_cookies_on_exit { "checked" } else { "" };
    let addr_checked = if s.autofill_addresses { "checked" } else { "" };
    let pay_checked = if s.autofill_payments { "checked" } else { "" };
    let caret_checked = if s.caret_browsing { "checked" } else { "" };
    let focus_checked = if s.show_focus_outline { "checked" } else { "" };
    let confirm_close_checked = if s.confirm_close_multi_tab { "checked" } else { "" };
    let def_status = query_default_browser_status();
    let default_browser_row = if def_status.is_default() {
        r#"<div class="row"><div><div class="sc-ok">rust-chrome is your default browser</div><div class="muted">Registered for HTTP and HTTPS links in Windows Default Apps</div></div><button class="btn" id="s-default-apps">Open Default Apps</button></div>"#.to_string()
    } else if def_status.registered {
        r#"<div class="row"><div><div>Make rust-chrome the default browser</div><div class="muted">Registered for HTTP/HTTPS in Windows &mdash; click Open Default Apps to finish switching</div></div><div style="display:flex;gap:8px;"><button class="btn" id="s-register-default">Refresh registration</button><button class="btn pri" id="s-default-apps">Open Default Apps</button></div></div>"#.to_string()
    } else {
        r#"<div class="row"><div><div>Make rust-chrome the default browser</div><div class="muted">Register HTTP/HTTPS protocol handler and open Windows Default Apps</div></div><div style="display:flex;gap:8px;"><button class="btn pri" id="s-register-default">Make default</button><button class="btn" id="s-default-apps">Open Default Apps</button></div></div>"#.to_string()
    };
    let eng_ver_esc = html_escape(if safety.engine_version.trim().is_empty() {
        "Microsoft Edge WebView2 (Chromium)"
    } else {
        &safety.engine_version
    });
    let safety_eng_badge = if safety.engine_ok {
        format!("<span class=\"sc-ok\">&#10003; Up to date</span> <span class=\"muted\">{eng_ver_esc}</span>")
    } else {
        "<span class=\"sc-warn\">WebView2 runtime initializing</span>".into()
    };
    let pw_issues = safety.pw_audit.weak_count + safety.pw_audit.reused_count;
    let safety_pw_badge = if safety.pw_audit.total == 0 {
        "<span class=\"sc-ok\">&#10003; No saved passwords to review</span>".into()
    } else if pw_issues == 0 {
        format!(
            "<span class=\"sc-ok\">&#10003; No weak or reused passwords ({} checked)</span>",
            safety.pw_audit.total
        )
    } else {
        format!(
            "<span class=\"sc-warn\">! {} weak, {} reused password(s) across {} saved</span>",
            safety.pw_audit.weak_count, safety.pw_audit.reused_count, safety.pw_audit.total
        )
    };
    let safety_prot_badge = if safety.protections_ok {
        format!(
            "<span class=\"sc-ok\">&#10003; {}</span>",
            html_escape(&safety.protections_detail)
        )
    } else {
        format!(
            "<span class=\"sc-warn\">! {}</span>",
            html_escape(&safety.protections_detail)
        )
    };
    let safety_prot_btn = if safety.protections_ok {
        String::new()
    } else {
        "<button class=\"btn pri\" id=\"s-safety-fix\">Turn on protections</button>".into()
    };
    let safety_ext_badge = if safety.heavy_ext_count == 0 {
        "<span class=\"sc-ok\">&#10003; No broad-access (all sites) extensions active</span>".into()
    } else {
        format!(
            "<span class=\"sc-warn\">! {} enabled extension(s) can read site data on all websites</span>",
            safety.heavy_ext_count
        )
    };
    let tp_checked = if s.block_third_party_trackers {
        "checked"
    } else {
        ""
    };
    let cookie_banner_checked = if s.block_cookie_banners {
        "checked"
    } else {
        ""
    };
    let mut cookie_opts = String::new();
    let cur_cookie = crate::storage::sanitize_cookie_mode(&s.third_party_cookies_mode);
    for (id, label) in [
        ("allow", "Allow third-party cookies"),
        ("block_incognito", "Block third-party cookies in Incognito"),
        ("block_all", "Block third-party cookies"),
    ] {
        let sel = if cur_cookie == id { " selected" } else { "" };
        cookie_opts.push_str(&format!("<option value=\"{id}\"{sel}>{label}</option>"));
    }
    let font_opts_fn = |cur: &str, list: &[&str]| -> String {
        let mut out = String::new();
        for f in list {
            let sel = if cur.eq_ignore_ascii_case(f) { " selected" } else { "" };
            let f_esc = html_escape(f);
            out.push_str(&format!("<option value=\"{f_esc}\"{sel}>{f_esc}</option>"));
        }
        out
    };
    let f_std_opts = font_opts_fn(&s.font_standard, &["Segoe UI", "Arial", "Roboto", "Verdana", "Calibri", "Tahoma"]);
    let f_ser_opts = font_opts_fn(&s.font_serif, &["Times New Roman", "Georgia", "Cambria", "Garamond"]);
    let f_san_opts = font_opts_fn(&s.font_sans, &["Arial", "Segoe UI", "Roboto", "Helvetica", "Verdana"]);
    let f_mon_opts = font_opts_fn(&s.font_mono, &["Consolas", "Cascadia Mono", "Courier New", "Lucida Console"]);
    let mut f_size_opts = String::new();
    for sz in [12u8, 14, 16, 18, 20, 24] {
        let sel = if s.font_size == sz { " selected" } else { "" };
        f_size_opts.push_str(&format!("<option value=\"{sz}\"{sel}>{sz}px</option>"));
    }
    let mut f_min_opts = String::new();
    for sz in [0u8, 10, 12, 14, 16, 18] {
        let sel = if s.min_font_size == sz { " selected" } else { "" };
        let lbl = if sz == 0 { "None".to_string() } else { format!("{sz}px") };
        f_min_opts.push_str(&format!("<option value=\"{sz}\"{sel}>{lbl}</option>"));
    }
    let mut addr_rows = String::new();
    for a in &s.saved_addresses {
        let nm = html_escape(&a.name);
        let det = html_escape(&format!(
            "{}{}{}{}",
            a.street,
            if a.city.is_empty() { "" } else { ", " },
            a.city,
            if a.email.is_empty() { String::new() } else { format!(" · {}", a.email) }
        ));
        addr_rows.push_str(&format!(
            "<div class=\"ex-row\"><span><b>{nm}</b> <span class=\"muted\">{det}</span></span><button class=\"btn\" data-rm-addr=\"{}\">Remove</button></div>",
            a.id
        ));
    }
    if addr_rows.is_empty() {
        addr_rows = "<div class=\"muted\">No saved addresses yet.</div>".into();
    }
    let mut site_search_rows = String::new();
    for ss in &s.site_searches {
        let kw = html_escape(&ss.keyword);
        let nm = html_escape(&ss.name);
        let tmpl = html_escape(&ss.url_template);
        site_search_rows.push_str(&format!(
            "<div class=\"ex-row\"><span><b>@{kw}</b> &middot; {nm} <span class=\"muted\">({tmpl})</span></span><button class=\"btn\" data-rm-ss=\"{kw}\">Remove</button></div>"
        ));
    }
    if site_search_rows.is_empty() {
        site_search_rows = "<div class=\"muted\">No site search shortcuts yet.</div>".into();
    }
    let doh_checked = if s.secure_dns { "checked" } else { "" };
    let mut doh_opts = String::new();
    let cur_doh = crate::storage::sanitize_doh_provider(&s.secure_dns_provider);
    for (id, label) in [
        ("cloudflare", "Cloudflare (1.1.1.1)"),
        ("google", "Google (Public DNS)"),
        ("quad9", "Quad9 (9.9.9.9)"),
        ("automatic", "Automatic (OS + DoH fallback)"),
    ] {
        let sel = if cur_doh == id { " selected" } else { "" };
        doh_opts.push_str(&format!("<option value=\"{id}\"{sel}>{label}</option>"));
    }
    let custom_filter_domains: usize = s.filter_lists.iter().map(|f| f.domains).sum();
    let total_filter_rules = crate::adblock::BLOCKED.len() + custom_filter_domains;
    let mut filter_rows = String::new();
    for fl in &s.filter_lists {
        let f_esc = html_escape(&fl.name);
        filter_rows.push_str(&format!(
            "<div class=\"ex-row\"><span><b>{f_esc}</b> ({} domains)</span><button class=\"btn\" data-rm-filter=\"{f_esc}\">Remove</button></div>",
            fl.domains
        ));
    }
    if filter_rows.is_empty() {
        filter_rows = "<div class=\"muted\">No custom hosts/domain lists imported yet.</div>".into();
    }
    let feed_auto_checked = if s.auto_update_filter_lists { "checked" } else { "" };
    let now = std::time::SystemTime::now();
    let mut feed_rows = String::new();
    for f in feeds {
        let age = match f.updated {
            Some(t) => format!("updated {}", human_age(now.duration_since(t).unwrap_or_default())),
            None => "not downloaded yet".into(),
        };
        feed_rows.push_str(&format!(
            "<div class=\"ex-row\"><span><b>{}</b> <span class=\"muted\">{}</span></span><span class=\"muted\">{age}</span></div>",
            html_escape(f.label),
            html_escape(&f.host)
        ));
    }
    let mut sleep_opts = String::new();
    for (secs, label) in [
        (0u64, "Off"),
        (300, "5 minutes"),
        (900, "15 minutes"),
        (1800, "30 minutes"),
    ] {
        let sel = if s.sleep_timeout_secs == secs {
            " selected"
        } else {
            ""
        };
        sleep_opts.push_str(&format!("<option value=\"{secs}\"{sel}>{label}</option>"));
    }
    let mut sleep_ex_rows = String::new();
    for site in &s.sleep_exceptions {
        let site_esc = html_escape(site);
        sleep_ex_rows.push_str(&format!(
            "<div class=\"ex-row\"><span>{site_esc}</span><button class=\"btn\" data-rm-sleep=\"{site_esc}\">Remove</button></div>"
        ));
    }
    if sleep_ex_rows.is_empty() {
        sleep_ex_rows = "<div class=\"muted\">No excluded sites yet. Add messaging or mail hosts to keep them awake.</div>".into();
    }
    let startup_mode = s.effective_startup_mode();
    let st_newtab_chk = if startup_mode == crate::storage::StartupMode::NewTab {
        "checked"
    } else {
        ""
    };
    let st_cont_chk = if startup_mode == crate::storage::StartupMode::Continue {
        "checked"
    } else {
        ""
    };
    let st_spec_chk = if startup_mode == crate::storage::StartupMode::Specific {
        "checked"
    } else {
        ""
    };
    let mut startup_rows = String::new();
    for (idx, u) in s.startup_urls.iter().enumerate() {
        let u_esc = html_escape(u);
        startup_rows.push_str(&format!(
            "<div class=\"ex-row\"><span>{u_esc}</span><button class=\"btn\" data-rm-startup=\"{idx}\">Remove</button></div>"
        ));
    }
    if startup_rows.is_empty() {
        startup_rows = "<div class=\"muted\">No specific startup pages added yet.</div>".into();
    }
    let dl_loc_display = if s.downloads_location.trim().is_empty() {
        "%USERPROFILE%\\Downloads (default)".to_string()
    } else {
        s.downloads_location.clone()
    };
    let dl_loc_esc = html_escape(&dl_loc_display);
    let zoom_pct = (s.zoom * 100.0).round() as i32;
    let mut zoom_opts = String::new();
    for pct in [75, 80, 90, 100, 110, 125, 150] {
        let val = format!("{:.2}", pct as f64 / 100.0);
        let sel = if (zoom_pct - pct).abs() <= 2 {
            " selected"
        } else {
            ""
        };
        zoom_opts.push_str(&format!("<option value=\"{val}\"{sel}>{pct}%</option>"));
    }
    let mut site_zoom_rows = String::new();
    if !s.site_zoom.is_empty() {
        let mut entries: Vec<(&String, &f64)> = s.site_zoom.iter().collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));
        for (host, z) in entries {
            let h_esc = html_escape(host);
            let pct = (z * 100.0).round() as i32;
            site_zoom_rows.push_str(&format!(
                "<div class=\"ex-row\"><span><code>{h_esc}</code> &middot; {pct}%</span><button class=\"btn\" data-rm-zoom=\"{h_esc}\">Reset</button></div>"
            ));
        }
    }
    let site_zoom_block = if site_zoom_rows.is_empty() {
        String::new()
    } else {
        format!(
            "<div style=\"padding-top:8px;border-top:1px solid var(--bord);display:flex;flex-direction:column;gap:6px;\"><div><strong>Customized site zoom</strong></div>{site_zoom_rows}</div>"
        )
    };
    let mut lang_opts = String::new();
    for (code, label) in [
        ("en-US", "English (United States)"),
        ("id", "Indonesian (Bahasa Indonesia)"),
        ("en-GB", "English (United Kingdom)"),
        ("ja", "Japanese"),
        ("ko", "Korean"),
        ("zh-CN", "Chinese (Simplified)"),
        ("es", "Spanish"),
        ("fr", "French"),
        ("de", "German"),
        ("pt-BR", "Portuguese (Brazil)"),
    ] {
        let sel = if s.language.eq_ignore_ascii_case(code) {
            " selected"
        } else {
            ""
        };
        lang_opts.push_str(&format!("<option value=\"{code}\"{sel}>{label}</option>"));
    }
    let hw_restart_note = if s.hardware_acceleration != env_hw_accel {
        "<div class=\"note\">Hardware acceleration changed. Restart rust-chrome for this change to take effect.</div>"
    } else {
        ""
    };
    let auto_sync_checked = if s.auto_sync_chrome { "checked" } else { "" };
    let mut prof_opts = String::new();
    for p in chrome_profiles {
        let dir_esc = html_escape(&p.dir_name);
        let name_esc = html_escape(&p.display_name);
        let star = if p.is_last_used { " (Last used)" } else { "" };
        let sel = if s.linked_chrome_profile.as_deref() == Some(p.dir_name.as_str())
            || (s.linked_chrome_profile.is_none() && p.is_last_used)
        {
            " selected"
        } else {
            ""
        };
        prof_opts.push_str(&format!(
            "<option value=\"{dir_esc}\"{sel}>{name_esc} ({dir_esc}){star}</option>"
        ));
    }
    if prof_opts.is_empty() {
        prof_opts = "<option value=\"\">No Chrome profiles found</option>".into();
    }
    let linked_info = if let Some(dir) = s.linked_chrome_profile.as_deref() {
        let label = chrome_profiles
            .iter()
            .find(|p| p.dir_name == dir)
            .map(|p| format!("{} ({})", p.display_name, p.dir_name))
            .unwrap_or_else(|| dir.to_string());
        format!(
            "<div class=\"linked-box\"><div><b>Linked 1-to-1 with Chrome:</b> {}</div><div style=\"display:flex;gap:6px;flex-wrap:wrap;\"><button class=\"btn pri\" id=\"s-sync-now\">{SVG_SYNC}<span>Sync Now</span></button><button class=\"btn\" id=\"s-unlink\">Unlink</button></div></div>",
            html_escape(&label)
        )
    } else {
        "<div class=\"muted\">Not linked to a Chrome profile yet. Pick one below to mirror its theme, colors, search engine, bookmarks, and extensions.</div>".into()
    };
    let sync_banner = if sync_status.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"status\">{}</div>",
            html_escape(sync_status)
        )
    };
    let presets = [
        ("Google", "https://www.google.com/search?q={}"),
        ("Bing", "https://www.bing.com/search?q={}"),
        ("DuckDuckGo", "https://duckduckgo.com/?q={}"),
        ("Yahoo", "https://search.yahoo.com/search?p={}"),
    ];
    let mut matched_preset = false;
    let mut search_opts = String::new();
    for (label, url) in presets {
        let sel = if s.search_url == url {
            matched_preset = true;
            " selected"
        } else {
            ""
        };
        let url_esc = html_escape(url);
        search_opts.push_str(&format!("<option value=\"{url_esc}\"{sel}>{label}</option>"));
    }
    let custom_sel = if matched_preset { "" } else { " selected" };
    search_opts.push_str(&format!("<option value=\"\" {custom_sel}>Custom</option>"));
    let mut ex_rows = String::new();
    for site in &s.adblock_exceptions {
        let esc_site = html_escape(site);
        ex_rows.push_str(&format!(
            "<div class=\"ex-row\"><span>{esc_site}</span><button class=\"btn\" data-unpause=\"{esc_site}\">Resume blocking</button></div>"
        ));
    }
    if ex_rows.is_empty() {
        ex_rows = "<div class=\"muted\">No paused sites</div>".into();
    }
    let mut perm_hosts: Vec<(&String, &crate::storage::SitePermissions)> = s
        .permissions
        .iter()
        .filter(|(_, p)| !p.is_all_default())
        .collect();
    perm_hosts.sort_by(|a, b| a.0.cmp(b.0));
    let mut perm_rows = String::new();
    for (host, perms) in perm_hosts {
        let h_esc = html_escape(host);
        let mut sel_list = String::new();
        for (kind, label) in crate::storage::SitePermissions::KINDS {
            let cur = perms.get(kind).as_str();
            let o_ask = if cur == "ask" { " selected" } else { "" };
            let o_allow = if cur == "allow" { " selected" } else { "" };
            let o_block = if cur == "block" { " selected" } else { "" };
            sel_list.push_str(&format!(
                "<label class=\"perm-chip\"><span>{label}</span><select class=\"inp perm-sel\" data-perm-host=\"{h_esc}\" data-perm-kind=\"{kind}\"><option value=\"ask\"{o_ask}>Ask (default)</option><option value=\"allow\"{o_allow}>Allow</option><option value=\"block\"{o_block}>Block</option></select></label>"
            ));
        }
        perm_rows.push_str(&format!(
            "<div class=\"perm-card\"><div class=\"row\"><b>{h_esc}</b><button class=\"btn\" data-perm-reset=\"{h_esc}\">Reset permissions</button></div><div class=\"perm-grid\">{sel_list}</div></div>"
        ));
    }
    if perm_rows.is_empty() {
        perm_rows = "<div class=\"muted\">No site-specific permissions saved yet. Click the site information icon in the address bar on any website to manage Location, Camera, Microphone, Notifications, Clipboard, or Motion sensors.</div>".into();
    }
    let inco_note = if incognito {
        "<div class=\"note\">Incognito session: theme and settings changes apply temporarily to this session.</div>"
    } else {
        ""
    };
    let switches_css = switch_css();
    let ico_user = r#"<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><circle cx="12" cy="8" r="4"/><path d="M4 20c1.6-3.5 4.8-5 8-5s6.4 1.5 8 5"/></svg>"#;
    let ico_pal = r#"<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><circle cx="9" cy="10" r="1.2" fill="currentColor"/><circle cx="14.5" cy="9.5" r="1.2" fill="currentColor"/><circle cx="9.5" cy="14.5" r="1.2" fill="currentColor"/></svg>"#;
    let ico_bolt = r#"<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M13 2L4 14h7l-1 8 9-12h-7z"/></svg>"#;
    let ico_shield = r#"<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l7 3v6c0 5-3.5 8.2-7 9.5C8.5 20.2 5 17 5 12V6l7-3z"/></svg>"#;
    let ico_gauge = r#"<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><path d="M12 14l4-4"/><path d="M4.6 17A9 9 0 1 1 19.4 17"/></svg>"#;
    let ico_dl = r#"<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11"/><path d="M7.5 11.5L12 16l4.5-4.5"/><path d="M5 19.5h14"/></svg>"#;
    format!(
        r##"<!doctype html>
<html><head><meta charset="utf-8"><title>Settings</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; scroll-behavior:smooth; }}
  body {{ background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; -webkit-font-smoothing:antialiased; }}
  header {{ background:var(--tb); display:flex; align-items:center; justify-content:space-between; gap:14px; flex-wrap:wrap; padding:16px 28px; border-bottom:1px solid var(--bord); position:sticky; top:0; z-index:4; }}
  h1 {{ margin:0 0 2px; font-size:20px; font-weight:500; }}
  .sub {{ color:var(--fg2); font-size:12px; }}
  .search-box {{ position:relative; display:inline-flex; align-items:center; }}
  .search-box svg {{ position:absolute; left:13px; color:var(--fg2); pointer-events:none; }}
  .s-search {{ height:36px; width:min(320px, 72vw); border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:18px; padding:0 14px 0 36px; font:13px system-ui,sans-serif; outline:none; }}
  .s-search:focus {{ border-color:var(--accent); background:var(--card); }}
  .layout {{ display:flex; align-items:flex-start; max-width:1080px; margin:0 auto; }}
  .side {{ width:236px; flex:0 0 auto; padding:18px 12px; position:sticky; top:76px; display:flex; flex-direction:column; gap:3px; }}
  .nav-item {{ display:flex; align-items:center; gap:11px; border:0; background:transparent; color:var(--fg); border-radius:20px; padding:9px 14px; font:500 13px system-ui,sans-serif; cursor:pointer; text-align:left; text-decoration:none; transition:background-color .12s ease; }}
  .nav-item svg {{ color:var(--fg2); flex:0 0 auto; }}
  .nav-item:hover {{ background:var(--hover); }}
  .nav-item.on {{ background:var(--accent-soft); color:var(--accent); font-weight:600; }}
  .nav-item.on svg {{ color:var(--accent); }}
  .wrap {{ flex:1 1 auto; min-width:0; max-width:780px; padding:20px 24px 56px; display:flex; flex-direction:column; gap:16px; }}
  .card {{ background:var(--card); border:1px solid var(--bord); border-radius:14px; padding:18px 20px; display:flex; flex-direction:column; gap:12px; scroll-margin-top:90px; }}
  .card.hidden {{ display:none; }}
  .card h2 {{ margin:0 0 2px; font-size:14.5px; font-weight:600; color:var(--accent); }}
  .row {{ display:flex; align-items:center; justify-content:space-between; gap:14px; flex-wrap:wrap; padding-top:10px; border-top:1px solid var(--bord); }}
  .card h2 + .row {{ padding-top:4px; border-top:0; }}
  .row > span:first-child {{ flex:1 1 260px; line-height:1.4; }}
  .radio-row {{ display:flex; align-items:center; gap:10px; padding:5px 0; cursor:pointer; }}
  .radio-row input {{ accent-color:var(--accent); cursor:pointer; width:16px; height:16px; }}
  .path-box {{ font-family:ui-monospace,Consolas,monospace; font-size:12px; padding:6px 10px; background:var(--omni); border:1px solid var(--bord); border-radius:8px; color:var(--fg); word-break:break-all; }}
  .ex-row {{ display:flex; align-items:center; justify-content:space-between; padding:7px 0; border-top:1px solid var(--bord); }}
  .perm-card {{ padding:12px 14px; border:1px solid var(--bord); border-radius:12px; background:var(--omni); display:flex; flex-direction:column; gap:8px; }}
  .perm-card .row {{ border-top:0; padding-top:0; }}
  .perm-grid {{ display:grid; grid-template-columns:repeat(auto-fill,minmax(210px,1fr)); gap:8px; }}
  .perm-chip {{ display:flex; align-items:center; justify-content:space-between; gap:8px; font-size:12.5px; color:var(--fg2); }}
  .perm-sel {{ width:122px; height:28px; font-size:12px; padding:0 6px; }}
  .inp {{ width:320px; height:34px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:8px; padding:0 10px; font:13px system-ui,sans-serif; outline:none; }}
  .inp:focus {{ border-color:var(--accent); background:var(--card); }}
  .btn {{ border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:18px; padding:6px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; display:inline-flex; align-items:center; gap:6px; }}
  .btn:hover {{ background:var(--hover); }}
  .btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .btn.danger {{ color:var(--danger); border-color:var(--danger); }}
  .btn.danger:hover {{ background:var(--danger-soft); }}
  .seg {{ display:inline-flex; gap:3px; padding:3px; background:var(--omni); border:1px solid var(--bord); border-radius:20px; }}
  .seg-btn {{ border:0; background:transparent; color:var(--fg2); border-radius:16px; padding:5px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; display:inline-flex; align-items:center; gap:6px; }}
  .seg-btn.on {{ background:var(--accent); color:var(--accent-fg); font-weight:600; }}
  {switches_css}
  .muted {{ color:var(--fg2); font-size:12px; line-height:1.45; }}
  .linked-box {{ display:flex; align-items:center; justify-content:space-between; gap:10px; flex-wrap:wrap; background:var(--accent-soft); color:var(--accent); padding:11px 14px; border-radius:12px; font-size:12.5px; }}
  .status {{ background:var(--accent-soft); color:var(--accent); padding:10px 14px; border-radius:10px; font-size:12px; }}
  .note {{ background:var(--warn-bg); color:var(--warn-fg); padding:10px 14px; border-radius:10px; font-size:12px; }}
  .sc-ok {{ color:#137333; font-weight:600; font-size:12.5px; }}
  .sc-warn {{ color:var(--warn-fg); font-weight:600; font-size:12.5px; }}
  {swatches_style}
  {part_color_style}
</style></head>
  <body>
  <header>
    <div><h1>Settings</h1><div class="sub">rustchrome://settings &middot; Chrome Profile Mirror, Appearance, Startup &amp; Privacy</div></div>
    <div class="search-box">{SVG_SEARCH}<input class="s-search" id="s-filter" placeholder="Search settings"></div>
  </header>
  <div class="layout">
    <nav class="side" id="s-nav">
      <a class="nav-item on" href="#sec-account" data-sec="sec-account">{ico_user}<span>You &amp; Chrome</span></a>
      <a class="nav-item" href="#sec-autofill" data-sec="sec-autofill">{SVG_KEY}<span>Autofill and passwords</span></a>
      <a class="nav-item" href="#permissions" data-sec="permissions">{ico_shield}<span>Privacy and security</span></a>
      <a class="nav-item" href="#sec-safety" data-sec="sec-safety">{ico_shield}<span>Safety check</span></a>
      <a class="nav-item" href="#sec-performance" data-sec="sec-performance">{ico_gauge}<span>Performance</span></a>
      <a class="nav-item" href="#sec-appearance" data-sec="sec-appearance">{ico_pal}<span>Appearance</span></a>
      <a class="nav-item" href="#sec-search" data-sec="sec-search">{SVG_SEARCH}<span>Search engine</span></a>
      <a class="nav-item" href="#sec-startup" data-sec="sec-startup">{ico_bolt}<span>On startup</span></a>
      <a class="nav-item" href="#sec-downloads" data-sec="sec-downloads">{ico_dl}<span>Downloads</span></a>
      <a class="nav-item" href="#sec-languages" data-sec="sec-languages">{SVG_GLOBE}<span>Languages</span></a>
      <a class="nav-item" href="#sec-default" data-sec="sec-default">{SVG_STAR}<span>Default browser</span></a>
      <a class="nav-item" href="#sec-a11y" data-sec="sec-a11y">{ico_user}<span>Accessibility</span></a>
      <a class="nav-item" href="#sec-system" data-sec="sec-system">{ico_gauge}<span>System</span></a>
      <a class="nav-item" href="#sec-reset" data-sec="sec-reset">{ico_bolt}<span>Reset settings</span></a>
      <a class="nav-item" href="#sec-about" data-sec="sec-about">{ico_shield}<span>About rust-chrome</span></a>
    </nav>
    <div class="wrap">
      {inco_note}
      {hw_restart_note}
      <div class="card" id="sec-account">
        <h2>Account, Sign-In &amp; Chrome Profile Mirror (1-to-1)</h2>
        <div class="row">
          <span>Sign in with your Google Account (stays signed in across Google Search, YouTube, Gmail &amp; OAuth sites in this profile)</span>
          <button class="btn pri" id="s-google-login">{SVG_KEY}<span>Sign in to Google</span></button>
        </div>
        <div class="row">
          <div>
            <div>Save passwords &amp; autofill forms</div>
            <div class="muted">Manage saved logins, DPAPI encrypted vault, and import Chrome Passwords CSV</div>
          </div>
          <div style="display:flex;gap:8px;align-items:center;">
            <button class="btn" id="s-open-pw">Password Manager</button>
            <input type="checkbox" class="rc-tog" id="s-pw" {pw_checked}>
          </div>
        </div>
        <div class="row">
          <span>Desktop shortcut (pin rust-chrome icon to Windows Desktop)</span>
          <button class="btn" id="s-desktop-shortcut">Create Desktop shortcut</button>
        </div>
        {linked_info}
        <div class="row"><span>Auto-sync linked Chrome profile on launch (theme, colors, search, bookmarks &amp; extensions)</span><input type="checkbox" class="rc-tog" id="s-auto-sync" {auto_sync_checked}></div>
        <div class="row">
          <span>Link &amp; mirror a Chrome profile</span>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <select class="inp" style="width:210px;" id="s-chrome-prof">{prof_opts}</select>
            <button class="btn pri" id="s-link-cur">Mirror to Current</button>
            <button class="btn" id="s-link-new">New Linked Profile</button>
          </div>
        </div>
        {sync_banner}
      </div>
      <div class="card" id="sec-autofill">
        <h2>Autofill and passwords</h2>
        <div class="row">
          <div>
            <div>Password Manager</div>
            <div class="muted">View, edit, or import Chrome Passwords (.csv) into the DPAPI vault</div>
          </div>
          <button class="btn pri" id="s-open-pw-2">{SVG_KEY}<span>Open Password Manager</span></button>
        </div>
        <div class="row"><span>Payment methods (save and fill cards toggle)</span><input type="checkbox" class="rc-tog" id="s-pay-af" {pay_checked}></div>
        <div class="row"><span>Addresses and more (save and fill addresses)</span><input type="checkbox" class="rc-tog" id="s-addr-af" {addr_checked}></div>
        <div style="display:flex;flex-direction:column;gap:8px;padding-top:4px;border-top:1px solid var(--bord);">
          <div class="muted">Saved addresses:</div>
          {addr_rows}
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <input class="inp" style="width:150px;" id="af-name" placeholder="Full name">
            <input class="inp" style="width:150px;" id="af-email" placeholder="Email">
            <input class="inp" style="width:120px;" id="af-phone" placeholder="Phone">
            <input class="inp" style="width:180px;" id="af-street" placeholder="Street address">
            <input class="inp" style="width:120px;" id="af-city" placeholder="City">
            <input class="inp" style="width:90px;" id="af-postal" placeholder="Postal">
            <button class="btn pri" id="af-addr-add">Add address</button>
          </div>
        </div>
      </div>
      <div class="card" id="sec-appearance">
        <h2>Appearance</h2>
        <div class="row">
          <span>Theme</span>
          <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;">
            <div class="seg">
              <button class="seg-btn{light_on}" data-mode="light">{SVG_SUN}<span>Light</span></button>
              <button class="seg-btn{dark_on}" data-mode="dark">{SVG_MOON}<span>Dark</span></button>
            </div>
            <button class="btn" id="s-theme-reset">Reset to default</button>
          </div>
        </div>
        <div class="row">
          <span>Chrome color theme</span>
          {swatches_html}
        </div>
        <div class="row">
          <span>Tab &amp; toolbar colors</span>
          <div style="flex:1;max-width:420px;">{part_pickers_html}</div>
        </div>
        <div class="row">
          <span>New Tab wallpaper</span>
          <div style="display:flex;flex-direction:column;gap:8px;align-items:flex-end;flex:1;max-width:420px;">
            {wallpaper_swatches_html}
            <div style="display:flex;gap:6px;">
              <button class="btn" id="s-wp-pick">Upload from file</button>
              <button class="btn" id="s-wp-clear">Remove wallpaper</button>
            </div>
          </div>
        </div>
        <div class="row"><span>Show home button</span><input type="checkbox" class="rc-tog" id="s-show-home" {show_home_checked}></div>
        <div class="row"><span>Show bookmarks bar</span><input type="checkbox" class="rc-tog" id="s-bmbar" {bmbar_checked}></div>
        <div class="row"><span>Vertical tabs (left sidebar)</span><input type="checkbox" class="rc-tog" id="s-vtabs" {vtabs_checked}></div>
        <div class="row"><span>Home page</span><div style="display:flex;gap:6px;"><input class="inp" id="s-home" value="{home}"><button class="btn pri" id="save-home">Save</button></div></div>
        <div class="row"><span>Page zoom</span><select class="inp" style="width:120px;" id="s-zoom">{zoom_opts}</select></div>
        {site_zoom_block}
        <div style="padding-top:8px;border-top:1px solid var(--bord);display:flex;flex-direction:column;gap:8px;">
          <div><strong>Customize fonts</strong> <span class="muted">(applied to web pages)</span></div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
            <label class="muted">Font size <select class="inp" style="width:90px;" id="f-size">{f_size_opts}</select></label>
            <label class="muted">Minimum <select class="inp" style="width:90px;" id="f-min">{f_min_opts}</select></label>
            <label class="muted">Standard <select class="inp" style="width:140px;" id="f-std">{f_std_opts}</select></label>
            <label class="muted">Serif <select class="inp" style="width:150px;" id="f-ser">{f_ser_opts}</select></label>
            <label class="muted">Sans <select class="inp" style="width:130px;" id="f-san">{f_san_opts}</select></label>
            <label class="muted">Fixed-width <select class="inp" style="width:140px;" id="f-mon">{f_mon_opts}</select></label>
            <button class="btn pri" id="f-save">Apply fonts</button>
          </div>
        </div>
      </div>
      <div class="card" id="sec-search">
        <h2>Search engine</h2>
        <div class="row"><span>Search engine used in the address bar</span><select class="inp" id="s-search-preset">{search_opts}</select></div>
        <div class="row"><span>Search URL template (use &#123;&#125; or %s)</span><div style="display:flex;gap:6px;flex-direction:column;align-items:flex-end;"><div style="display:flex;gap:6px;"><input class="inp" id="s-search" value="{search_val}"><button class="btn pri" id="save-search">Save</button></div><div class="muted" id="s-search-msg" style="min-height:14px;"></div></div></div>
        <div style="padding-top:8px;border-top:1px solid var(--bord);display:flex;flex-direction:column;gap:8px;">
          <div><strong>Manage search engines and site search</strong> <span class="muted">(type <code>@keyword query</code> in the address bar)</span></div>
          {site_search_rows}
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <input class="inp" style="width:100px;" id="ss-kw" placeholder="@kw">
            <input class="inp" style="width:130px;" id="ss-name" placeholder="Name">
            <input class="inp" style="width:240px;" id="ss-url" placeholder="https://site.com/search?q=&#123;&#125;">
            <button class="btn pri" id="ss-add">Add shortcut</button>
          </div>
        </div>
      </div>
      <div class="card" id="sec-startup">
        <h2>On startup</h2>
        <label class="radio-row"><input type="radio" name="startup" value="new_tab" {st_newtab_chk}><span>Open the new tab page</span></label>
        <label class="radio-row"><input type="radio" name="startup" value="continue" {st_cont_chk}><span>Continue where you left off</span></label>
        <label class="radio-row"><input type="radio" name="startup" value="specific" {st_spec_chk}><span>Open a specific page or set of pages</span></label>
        <div style="padding-left:26px;display:flex;flex-direction:column;gap:8px;">
          {startup_rows}
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <input class="inp" id="startup-url-inp" placeholder="https://example.com">
            <button class="btn pri" id="startup-add">Add a new page</button>
          </div>
        </div>
      </div>
      <div class="card" id="permissions">
        <h2>Privacy and security</h2>
        <div class="row"><span>Delete browsing data (cookies, cache, history, downloads)</span><button class="btn danger" id="s-clear">Delete browsing data</button></div>
        <div class="row"><span>Block ads and trackers</span><input type="checkbox" class="rc-tog" id="s-ad" {ad_checked}></div>
        <div class="row"><span>Send Global Privacy Control (Sec-GPC: 1)</span><input type="checkbox" class="rc-tog" id="s-gpc" {gpc_checked}></div>
        <div class="row"><span>Send a &ldquo;Do Not Track&rdquo; request (DNT: 1)</span><input type="checkbox" class="rc-tog" id="s-dnt" {dnt_checked}></div>
        <div class="row">
          <div>
            <div>Always use secure connections (HTTPS-First Mode)</div>
            <div class="muted">Automatically upgrades external http:// navigations to https:// when supported</div>
          </div>
          <input type="checkbox" class="rc-tog" id="s-https-first" {https_first_checked}>
        </div>
        <div class="row"><span>Third-party cookies</span><select class="inp" id="s-cookie-mode">{cookie_opts}</select></div>
        <div class="row">
          <div>
            <div>Delete cookies and site data when you close all windows</div>
            <div class="muted">Keep OFF to stay signed in across sessions (Chrome-style)</div>
          </div>
          <input type="checkbox" class="rc-tog" id="s-clear-exit" {clear_exit_checked}>
        </div>
        <div class="row"><span>Strict third-party tracker &amp; Privacy Sandbox protection</span><input type="checkbox" class="rc-tog" id="s-tp" {tp_checked}></div>
        <div class="row">
          <div>
            <div>Hide cookie &amp; GDPR consent banners</div>
            <div class="muted">Automatically hides common cookie consent overlays on websites</div>
          </div>
          <input type="checkbox" class="rc-tog" id="s-cookie-banners" {cookie_banner_checked}>
        </div>
        <div class="row">
          <div>
            <div>Use secure DNS (DNS-over-HTTPS)</div>
            <div class="muted">Encrypts DNS lookups (allows privacy search engines like DuckDuckGo even when ISP DNS blocks them; restart to apply)</div>
          </div>
          <input type="checkbox" class="rc-tog" id="s-doh" {doh_checked}>
        </div>
        <div class="row"><span>Secure DNS provider</span><select class="inp" id="s-doh-provider">{doh_opts}</select></div>
        <div class="row">
          <div>
            <div>Update adblock lists automatically</div>
            <div class="muted">Downloads the lists below from easylist.to, ublockorigin.github.io and raw.githubusercontent.com. When off, the saved copies stay in use and slowly go out of date, so new ads (YouTube included) can get through.</div>
          </div>
          <input type="checkbox" class="rc-tog" id="s-feed-auto" {feed_auto_checked}>
        </div>
        <div style="display:flex;flex-direction:column;gap:6px;">{feed_rows}</div>
        <div class="row"><span class="muted">Download every list now, even when auto-update is off.</span><button class="btn" id="s-feed-update">Update now</button></div>
        <div class="row">
          <div>
            <div>Local filter lists (hosts / Adblock domains)</div>
            <div class="muted">{total_filter_rules} active domains (built-in + custom)</div>
          </div>
          <button class="btn pri" id="s-filter-pick">Import filter list (.txt / hosts)</button>
        </div>
        <div style="display:flex;flex-direction:column;gap:6px;">{filter_rows}</div>
        <div><div class="muted" style="margin-bottom:6px;">Sites with adblock paused:</div>{ex_rows}</div>
        <div><div class="muted" style="margin-bottom:6px;">Permissions &amp; Site Settings (Location, Camera, Microphone, Notifications, Clipboard, Motion sensors, JavaScript, Pop-ups &amp; redirects, Images, Sound):</div><div style="display:flex;flex-direction:column;gap:8px;">{perm_rows}</div></div>
        <div class="row"><span>Security warning bypass list</span><button class="btn" id="s-reset">Reset allowed sites</button></div>
      </div>
      <div class="card" id="sec-safety">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;">
          <div>
            <h2>Safety check</h2>
            <div class="muted">Chrome can help keep you safe from weak passwords, unprotected browsing, and broad extensions</div>
          </div>
          <button class="btn pri" id="s-safety-run">Check now</button>
        </div>
        <div class="row"><div><div>Browser engine updates</div><div>{safety_eng_badge}</div></div><button class="btn" id="s-safety-help">About engine</button></div>
        <div class="row"><div><div>Passwords (local DPAPI vault)</div><div>{safety_pw_badge}</div></div><button class="btn" id="s-safety-pw">Review passwords</button></div>
        <div class="row"><div><div>Safe Browsing &amp; Privacy Shield</div><div>{safety_prot_badge}</div></div>{safety_prot_btn}</div>
        <div class="row"><div><div>Extensions review</div><div>{safety_ext_badge}</div></div><button class="btn" id="s-safety-ext">Review extensions</button></div>
      </div>
      <div class="card" id="sec-performance">
        <h2>Performance &amp; Memory Saver</h2>
        <div class="row">
          <div>
            <div>Put inactive background tabs to sleep</div>
            <div class="muted">Releases the WebView2 Chromium renderer process to free RAM. Active, pinned, internal, and audio-playing tabs are never put to sleep.</div>
          </div>
          <select class="inp" style="width:160px;" id="s-sleep-timeout">{sleep_opts}</select>
        </div>
        <div>
          <div class="muted" style="margin-bottom:6px;">Always keep these sites active:</div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;margin-bottom:8px;">
            <input class="inp" id="sleep-ex-inp" placeholder="mail.google.com">
            <button class="btn pri" id="sleep-ex-add">Add</button>
          </div>
          {sleep_ex_rows}
        </div>
        <div class="row">
          <span>Inspect per-tab WebView &amp; renderer memory</span>
          <button class="btn" id="s-open-tasks">Task manager (Shift+Esc)</button>
        </div>
      </div>
      <div class="card" id="sec-downloads">
        <h2>Downloads</h2>
        <div class="row">
          <div>
            <div>Location</div>
            <div class="path-box" style="margin-top:4px;">{dl_loc_esc}</div>
          </div>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <button class="btn pri" id="s-dl-pick">Change</button>
            <button class="btn" id="s-dl-reset">Reset to default</button>
          </div>
        </div>
        <div class="row"><span>Ask where to save each file before downloading</span><input type="checkbox" class="rc-tog" id="s-dl-ask" {ask_dl_checked}></div>
        <div class="row"><span>Show downloads when they're done</span><input type="checkbox" class="rc-tog" id="s-dl-done" {show_dl_done_checked}></div>
        <div class="muted">Open certain file types automatically after downloading: executable files remain guarded and require manual reveal in Downloads.</div>
      </div>
      <div class="card" id="sec-languages">
        <h2>Languages</h2>
        <div class="row">
          <span>Preferred language <span class="muted">(requires restart)</span></span>
          <select class="inp" id="s-lang">{lang_opts}</select>
        </div>
        <div class="muted">Changing the display language takes effect after restarting rust-chrome.</div>
      </div>
      <div class="card" id="sec-default">
        <h2>Default browser</h2>
        {default_browser_row}
      </div>
      <div class="card" id="sec-a11y">
        <h2>Accessibility</h2>
        <div class="row"><span>Navigate pages with a text cursor (Caret browsing)</span><input type="checkbox" class="rc-tog" id="s-caret" {caret_checked}></div>
        <div class="row"><span>Show a quick highlight on the focused object</span><input type="checkbox" class="rc-tog" id="s-focus-ring" {focus_checked}></div>
      </div>
      <div class="card" id="sec-system">
        <h2>System</h2>
        <div class="row"><span>Use graphics acceleration when available (requires restart)</span><input type="checkbox" class="rc-tog" id="s-hw" {hw_checked}></div>
        <div class="row"><span>Warn before closing a window with multiple tabs</span><input type="checkbox" class="rc-tog" id="s-confirm-close" {confirm_close_checked}></div>
        <div class="row">
          <span>Open your computer&rsquo;s proxy settings</span>
          <button class="btn" id="s-proxy-btn">Open proxy settings</button>
        </div>
      </div>
      <div class="card" id="sec-reset">
        <h2>Reset settings</h2>
        <div class="row">
          <div>
            <div>Restore settings to their original defaults</div>
            <div class="muted">Resets appearance, startup, search engine, fonts, and privacy toggles while keeping your bookmarks, history, extensions, and saved passwords</div>
          </div>
          <button class="btn danger" id="s-reset-all">Reset settings</button>
        </div>
      </div>
      <div class="card" id="sec-about">
        <h2>About rust-chrome</h2>
        <div class="row">
          <div>
            <div><strong>rust-chrome v0.1.0</strong> (Windows x64 Desktop Browser)</div>
            <div class="muted">Engine: {eng_ver_esc}</div>
          </div>
          <button class="btn" id="s-about-rel">View Releases</button>
        </div>
      </div>
    </div>
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  const navLinks = Array.from(document.querySelectorAll('#s-nav .nav-item'));
  navLinks.forEach(a => {{
    a.onclick = () => {{
      navLinks.forEach(x => x.classList.toggle('on', x === a));
    }};
  }});
  const sFilter = document.getElementById('s-filter');
  if (sFilter) {{
    sFilter.oninput = () => {{
      const q = (sFilter.value || '').trim().toLowerCase();
      document.querySelectorAll('.wrap .card').forEach(card => {{
        const match = !q || (card.textContent || '').toLowerCase().includes(q);
        card.classList.toggle('hidden', !match);
      }});
    }};
  }}
  document.querySelectorAll('[data-mode]').forEach(b => {{
    b.onclick = () => post({{ c: 'set_theme', s: b.getAttribute('data-mode') }});
  }});
  document.getElementById('s-theme-reset').onclick = () => post({{ c: 'set_theme_color', s: 'default' }});
  document.querySelectorAll('[data-tc]').forEach(b => {{
    b.onclick = () => post({{ c: 'set_theme_color', s: b.getAttribute('data-tc') }});
  }});
  const tcCustom = document.getElementById('tc-custom');
  if (tcCustom) tcCustom.onchange = () => post({{ c: 'set_theme_color', s: tcCustom.value }});
  document.querySelectorAll('[data-part]').forEach(inp => {{
    inp.onchange = () => post({{ c: 'set_theme_part', s: inp.getAttribute('data-part'), h: inp.value }});
  }});
  const pcReset = document.getElementById('pc-reset');
  if (pcReset) pcReset.onclick = () => {{
    post({{ c: 'set_theme_part', s: 'strip', h: '' }});
    post({{ c: 'set_theme_part', s: 'toolbar', h: '' }});
    post({{ c: 'set_theme_part', s: 'omnibox', h: '' }});
  }};
  document.querySelectorAll('[data-wp]').forEach(b => {{
    b.onclick = () => post({{ c: 'ntp_wallpaper_color', s: b.getAttribute('data-wp') }});
  }});
  const sWpCustom = document.getElementById('wp-custom');
  if (sWpCustom) sWpCustom.onchange = () => post({{ c: 'ntp_wallpaper_color', s: sWpCustom.value }});
  const sWpPick = document.getElementById('s-wp-pick');
  if (sWpPick) sWpPick.onclick = () => post({{ c: 'ntp_wallpaper_pick' }});
  const sWpClear = document.getElementById('s-wp-clear');
  if (sWpClear) sWpClear.onclick = () => post({{ c: 'ntp_wallpaper_clear' }});
  document.getElementById('s-google-login').onclick = () => post({{ c: 'nav', u: 'https://accounts.google.com' }});
  const dskBtn = document.getElementById('s-desktop-shortcut');
  if (dskBtn) dskBtn.onclick = () => post({{ c: 'create_desktop_shortcut' }});
  document.getElementById('s-pw').onchange = () => post({{ c: 'pw_autosave' }});
  const sOpenPw = document.getElementById('s-open-pw');
  if (sOpenPw) sOpenPw.onclick = () => post({{ c: 'passwords' }});
  const sOpenPw2 = document.getElementById('s-open-pw-2');
  if (sOpenPw2) sOpenPw2.onclick = () => post({{ c: 'passwords' }});
  document.getElementById('s-pay-af').onchange = () => post({{ c: 'toggle_autofill_pay' }});
  document.getElementById('s-addr-af').onchange = () => post({{ c: 'toggle_autofill_addr' }});
  document.getElementById('af-addr-add').onclick = () => {{
    const name = (document.getElementById('af-name').value || '').trim();
    if (!name) return;
    post({{
      c: 'add_saved_address',
      name,
      email: (document.getElementById('af-email').value || '').trim(),
      phone: (document.getElementById('af-phone').value || '').trim(),
      s: (document.getElementById('af-street').value || '').trim(),
      city: (document.getElementById('af-city').value || '').trim(),
      postal: (document.getElementById('af-postal').value || '').trim()
    }});
  }};
  document.querySelectorAll('[data-rm-addr]').forEach(b => {{
    b.onclick = () => post({{ c: 'del_saved_address', i: +b.getAttribute('data-rm-addr') }});
  }});
  document.getElementById('f-save').onclick = () => post({{
    c: 'set_fonts',
    i: +document.getElementById('f-size').value,
    min: +document.getElementById('f-min').value,
    s: document.getElementById('f-std').value,
    serif: document.getElementById('f-ser').value,
    sans: document.getElementById('f-san').value,
    mono: document.getElementById('f-mon').value
  }});
  document.getElementById('ss-add').onclick = () => {{
    const g_name = (document.getElementById('ss-kw').value || '').trim();
    const name = (document.getElementById('ss-name').value || '').trim();
    const u = (document.getElementById('ss-url').value || '').trim();
    if (g_name && u) post({{ c: 'add_site_search', g_name, name, u }});
  }};
  document.querySelectorAll('[data-rm-ss]').forEach(b => {{
    b.onclick = () => post({{ c: 'del_site_search', s: b.getAttribute('data-rm-ss') }});
  }});
  document.getElementById('s-dnt').onchange = () => post({{ c: 'toggle_dnt' }});
  document.getElementById('s-https-first').onchange = () => post({{ c: 'toggle_https_first' }});
  document.getElementById('s-cookie-mode').onchange = (e) => post({{ c: 'set_cookie_mode', s: e.target.value }});
  document.getElementById('s-clear-exit').onchange = () => post({{ c: 'toggle_clear_on_exit' }});
  document.getElementById('s-auto-sync').onchange = () => post({{ c: 'auto_sync_chrome' }});
  const sNow = document.getElementById('s-sync-now');
  if (sNow) sNow.onclick = () => post({{ c: 'sync_linked_chrome' }});
  const sUnlink = document.getElementById('s-unlink');
  if (sUnlink) sUnlink.onclick = () => post({{ c: 'unlink_chrome_profile' }});
  const profSel = document.getElementById('s-chrome-prof');
  document.getElementById('s-link-cur').onclick = () => {{ if (profSel.value) post({{ c: 'link_chrome_profile', s: profSel.value, b: false }}); }};
  document.getElementById('s-link-new').onclick = () => {{ if (profSel.value) post({{ c: 'link_chrome_profile', s: profSel.value, b: true }}); }};
  document.getElementById('s-show-home').onchange = () => post({{ c: 'show_home_btn' }});
  document.getElementById('s-bmbar').onchange = () => post({{ c: 'bookmarks_bar' }});
  document.getElementById('s-vtabs').onchange = () => post({{ c: 'vertical_tabs' }});
  document.getElementById('s-zoom').onchange = (e) => post({{ c: 'set_zoom', s: e.target.value }});
  document.querySelectorAll('[data-rm-zoom]').forEach(b => {{
    b.onclick = () => post({{ c: 'clear_site_zoom', s: b.getAttribute('data-rm-zoom') }});
  }});
  document.getElementById('s-hw').onchange = () => post({{ c: 'hw_accel' }});
  document.getElementById('s-ad').onchange = () => post({{ c: 'adblock' }});
  document.getElementById('s-gpc').onchange = () => post({{ c: 'toggle_gpc' }});
  document.getElementById('s-tp').onchange = () => post({{ c: 'toggle_tp_block' }});
  const sCb = document.getElementById('s-cookie-banners');
  if (sCb) sCb.onchange = () => post({{ c: 'toggle_cookie_banners' }});
  const sFeedAuto = document.getElementById('s-feed-auto');
  if (sFeedAuto) sFeedAuto.onchange = () => post({{ c: 'toggle_filter_auto_update' }});
  const sFeedUpd = document.getElementById('s-feed-update');
  if (sFeedUpd) sFeedUpd.onclick = () => {{ sFeedUpd.disabled = true; sFeedUpd.textContent = 'Updating...'; post({{ c: 'update_filter_lists' }}); }};
  const sDoh = document.getElementById('s-doh');
  if (sDoh) sDoh.onchange = () => post({{ c: 'toggle_doh' }});
  const sDohProv = document.getElementById('s-doh-provider');
  if (sDohProv) sDohProv.onchange = (e) => post({{ c: 'set_doh_provider', s: e.target.value }});
  document.getElementById('s-filter-pick').onclick = () => post({{ c: 'pick_filter_list' }});
  document.querySelectorAll('[data-rm-filter]').forEach(b => {{
    b.onclick = () => post({{ c: 'remove_filter_list', s: b.getAttribute('data-rm-filter') }});
  }});
  document.getElementById('s-sleep-timeout').onchange = (e) => post({{ c: 'set_sleep_timeout', i: +e.target.value }});
  const sleepExInp = document.getElementById('sleep-ex-inp');
  const submitSleepEx = () => {{
    const u = (sleepExInp.value || '').trim();
    if (u) post({{ c: 'add_sleep_ex', u }});
  }};
  document.getElementById('sleep-ex-add').onclick = submitSleepEx;
  sleepExInp.addEventListener('keydown', (e) => {{ if (e.key === 'Enter') submitSleepEx(); }});
  document.querySelectorAll('[data-rm-sleep]').forEach(b => {{
    b.onclick = () => post({{ c: 'remove_sleep_ex', s: b.getAttribute('data-rm-sleep') }});
  }});
  document.getElementById('s-open-tasks').onclick = () => post({{ c: 'tasks' }});
  document.getElementById('save-home').onclick = () => post({{ c: 'set_home', u: document.getElementById('s-home').value }});
  const searchInp = document.getElementById('s-search');
  const searchMsg = document.getElementById('s-search-msg');
  const submitSearch = (val) => {{
    const raw = (val || '').trim();
    if (!raw.includes('{{}}') && !raw.includes('%s')) {{
      if (searchMsg) searchMsg.textContent = 'Template must include {{}} or %s (example: https://duckduckgo.com/?q={{}})';
      return;
    }}
    if (searchMsg) searchMsg.textContent = 'Search engine saved.';
    post({{ c: 'set_search', u: raw }});
  }};
  document.getElementById('s-search-preset').onchange = (e) => {{
    if (e.target.value) {{
      searchInp.value = e.target.value;
      submitSearch(e.target.value);
    }} else {{
      if (searchMsg) searchMsg.textContent = 'Edit URL template below and click Save.';
      searchInp.focus();
      searchInp.select();
    }}
  }};
  document.getElementById('save-search').onclick = () => submitSearch(searchInp.value);
  searchInp.addEventListener('keydown', (e) => {{ if (e.key === 'Enter') submitSearch(searchInp.value); }});
  document.querySelectorAll('input[name=startup]').forEach(r => {{
    r.onchange = () => post({{ c: 'set_startup_mode', s: r.value }});
  }});
  const startupInp = document.getElementById('startup-url-inp');
  const submitStartupUrl = () => {{
    const u = (startupInp.value || '').trim();
    if (u) post({{ c: 'add_startup_url', u }});
  }};
  document.getElementById('startup-add').onclick = submitStartupUrl;
  startupInp.addEventListener('keydown', (e) => {{ if (e.key === 'Enter') submitStartupUrl(); }});
  document.querySelectorAll('[data-rm-startup]').forEach(b => {{
    b.onclick = () => post({{ c: 'remove_startup_url', i: +b.getAttribute('data-rm-startup') }});
  }});
  document.getElementById('s-dl-pick').onclick = () => post({{ c: 'pick_dl_dir' }});
  document.getElementById('s-dl-reset').onclick = () => post({{ c: 'reset_dl_dir' }});
  document.getElementById('s-dl-ask').onchange = () => post({{ c: 'ask_dl_location' }});
  document.getElementById('s-dl-done').onchange = () => post({{ c: 'show_dl_done' }});
  document.getElementById('s-lang').onchange = (e) => post({{ c: 'set_lang', s: e.target.value }});
  document.getElementById('s-reset').onclick = () => post({{ c: 'reset_warnings' }});
  const sSafetyRun = document.getElementById('s-safety-run');
  if (sSafetyRun) sSafetyRun.onclick = () => {{
    sSafetyRun.disabled = true;
    sSafetyRun.textContent = 'Checking\u2026';
    setTimeout(() => post({{ c: 'safety_check_run' }}), 180);
  }};
  const sSafetyFix = document.getElementById('s-safety-fix');
  if (sSafetyFix) sSafetyFix.onclick = () => post({{ c: 'safety_fix_protections' }});
  const sSafetyPw = document.getElementById('s-safety-pw');
  if (sSafetyPw) sSafetyPw.onclick = () => post({{ c: 'passwords' }});
  const sSafetyExt = document.getElementById('s-safety-ext');
  if (sSafetyExt) sSafetyExt.onclick = () => post({{ c: 'extensions' }});
  const sSafetyHelp = document.getElementById('s-safety-help');
  if (sSafetyHelp) sSafetyHelp.onclick = () => {{ location.hash = '#sec-about'; }};
  document.getElementById('s-clear').onclick = () => post({{ c: 'cleardata' }});
  document.getElementById('s-default-apps').onclick = () => post({{ c: 'open_default_apps' }});
  const sRegDefault = document.getElementById('s-register-default');
  if (sRegDefault) sRegDefault.onclick = () => post({{ c: 'register_default_browser' }});
  document.getElementById('s-caret').onchange = () => post({{ c: 'toggle_caret' }});
  document.getElementById('s-focus-ring').onchange = () => post({{ c: 'toggle_focus_outline' }});
  document.getElementById('s-confirm-close').onchange = () => post({{ c: 'toggle_confirm_close' }});
  document.getElementById('s-proxy-btn').onclick = () => post({{ c: 'open_proxy_settings' }});
  const resetAllBtn = document.getElementById('s-reset-all');
  if (resetAllBtn) resetAllBtn.onclick = () => {{
    if (!resetAllBtn.dataset.armed) {{
      resetAllBtn.dataset.armed = '1';
      resetAllBtn.textContent = 'Confirm reset settings?';
      return;
    }}
    post({{ c: 'reset_all_settings' }});
  }};
  document.getElementById('s-about-rel').onclick = () => post({{ c: 'nav', u: 'https://github.com/jearemy1/rust-chrome/releases' }});
  document.querySelectorAll('[data-unpause]').forEach(b => {{
    b.onclick = () => post({{ c: 'adblock_unpause', s: b.getAttribute('data-unpause') }});
  }});
  document.querySelectorAll('[data-perm-kind]').forEach(sel => {{
    sel.onchange = () => post({{
      c: 'set_perm',
      u: sel.getAttribute('data-perm-host'),
      k: sel.getAttribute('data-perm-kind'),
      s: sel.value
    }});
  }});
  document.querySelectorAll('[data-perm-reset]').forEach(b => {{
    b.onclick = () => post({{ c: 'reset_perms', u: b.getAttribute('data-perm-reset') }});
  }});
</script>
</body></html>"##
    )
}

pub fn passwords_html(
    creds: &[SavedCredential],
    incognito: bool,
    scan: Option<&ScannedCsvInfo>,
    status: &str,
    pal: &ThemePalette,
) -> String {
    let vars = pal.css_vars();
    let inco_note = if incognito {
        "<div class=\"note\">Incognito mode: saving and auto-filling passwords is paused, and existing vault items cannot be edited in this window.</div>"
    } else {
        ""
    };
    let status_banner = if status.trim().is_empty() {
        String::new()
    } else {
        format!("<div class=\"status\">{}</div>", html_escape(status))
    };
    let import_body = if let Some(sc) = scan {
        let fname = html_escape(&sc.filename);
        let p_esc = html_escape(&sc.path);
        format!(
            "<div class=\"scan-hit\">\
               <div><strong>Detected Chrome export: {fname}</strong><div class=\"muted\">{} total accounts ({} new) &middot; {p_esc}</div></div>\
               <div style=\"display:flex;gap:8px;align-items:center;flex-wrap:wrap;\">\
                 <label style=\"display:inline-flex;align-items:center;gap:6px;font-size:12px;color:var(--fg2);cursor:pointer;\"><input type=\"checkbox\" id=\"pw-clean-csv\" checked> Delete .csv after import</label>\
                 <button class=\"btn pri\" id=\"pw-import-scanned\">Import {} accounts</button>\
                 <button class=\"btn\" id=\"pw-rescan\">Rescan</button>\
                 <button class=\"btn\" id=\"pw-browse-csv\">Choose file&hellip;</button>\
               </div>\
             </div>",
            sc.total_rows, sc.new_rows, sc.total_rows
        )
    } else {
        "<div class=\"row\">\
           <div>\
             <div><strong>2-Step Chrome Import</strong></div>\
             <div class=\"muted\">1. Click <em>Open Chrome Passwords</em> &rarr; <strong>Export passwords</strong> (saves to Downloads). &nbsp;2. Click <strong>Scan Downloads</strong> to import automatically.</div>\
           </div>\
           <div style=\"display:flex;gap:8px;flex-wrap:wrap;\">\
             <button class=\"btn\" id=\"pw-open-chrome\">Open Chrome Passwords</button>\
             <button class=\"btn pri\" id=\"pw-rescan\">Scan Downloads</button>\
             <button class=\"btn\" id=\"pw-browse-csv\">Choose .csv&hellip;</button>\
           </div>\
         </div>".to_string()
    };

    let mut rows_html = String::new();
    for c in creds.iter().rev() {
        let origin_esc = html_escape(&c.origin);
        let name_esc = html_escape(&c.name);
        let user_esc = html_escape(&c.username);
        let pass_esc = html_escape(&c.password);
        let note_esc = html_escape(&c.note);
        let q_esc = html_escape(&format!("{} {} {} {}", c.name, c.origin, c.username, c.note));
        rows_html.push_str(&format!(
            "<div class=\"pw-row\" data-id=\"{}\" data-q=\"{q_esc}\" data-origin=\"{origin_esc}\" data-name=\"{name_esc}\" data-user=\"{user_esc}\" data-note=\"{note_esc}\">\
               <div class=\"pw-ic\">{SVG_KEY}</div>\
               <div class=\"grow\">\
                 <div class=\"t\">{name_esc} <span class=\"muted\">{origin_esc}</span></div>\
                 <div class=\"u\">{user_esc}</div>\
               </div>\
               <input class=\"pw-mask\" type=\"password\" readonly value=\"{pass_esc}\" aria-label=\"Saved password\">\
               <div class=\"acts\">\
                 <button class=\"btn\" data-pw-toggle>Show</button>\
                 <button class=\"btn\" data-pw-copy=\"user\">Copy user</button>\
                 <button class=\"btn\" data-pw-copy=\"pass\">Copy pass</button>\
                 <button class=\"btn\" data-pw-edit=\"{}\">Edit</button>\
                 <button class=\"btn danger\" data-pw-del=\"{}\">Delete</button>\
               </div>\
             </div>",
            c.id, c.id, c.id
        ));
    }
    let empty_cls = if creds.is_empty() { "" } else { " hidden" };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Password Manager</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  header {{ background:var(--tb); display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; padding:16px 28px; border-bottom:1px solid var(--bord); position:sticky; top:0; z-index:4; }}
  h1 {{ margin:0 0 2px; font-size:20px; font-weight:500; }}
  .sub {{ color:var(--fg2); font-size:12px; }}
  .tools {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}
  .search-box {{ position:relative; display:inline-flex; align-items:center; }}
  .search-box svg {{ position:absolute; left:12px; color:var(--fg2); pointer-events:none; }}
  .search {{ height:34px; width:240px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:17px; padding:0 14px 0 34px; font:13px system-ui,sans-serif; outline:none; }}
  .search:focus {{ border-color:var(--accent); background:var(--card); }}
  .wrap {{ max-width:920px; margin:0 auto; padding:20px 24px 48px; display:flex; flex-direction:column; gap:14px; }}
  .card {{ background:var(--card); border:1px solid var(--bord); border-radius:14px; padding:16px 18px; display:flex; flex-direction:column; gap:12px; }}
  .row {{ display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; }}
  .scan-hit {{ display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; background:var(--accent-soft); padding:12px 14px; border-radius:12px; }}
  .btn {{ border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:18px; padding:6px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; }}
  .btn:hover {{ background:var(--hover); }}
  .btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .btn.danger {{ color:var(--danger); border-color:var(--bord); }}
  .btn.danger:hover {{ background:var(--danger-soft); border-color:var(--danger); }}
  .inp {{ height:34px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:8px; padding:0 10px; font:13px system-ui,sans-serif; width:100%; box-sizing:border-box; }}
  .grid {{ display:grid; grid-template-columns:1fr 1fr; gap:10px; }}
  .pw-row {{ display:flex; align-items:center; gap:12px; padding:10px 4px; border-bottom:1px solid var(--bord); flex-wrap:wrap; }}
  .pw-row:last-child {{ border-bottom:0; }}
  .pw-ic {{ width:30px; height:30px; border-radius:8px; background:var(--omni); color:var(--accent); display:inline-flex; align-items:center; justify-content:center; flex:0 0 auto; }}
  .grow {{ flex:1 1 220px; overflow:hidden; }}
  .t {{ font-weight:500; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .u {{ color:var(--fg2); font-size:12.5px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .muted {{ color:var(--fg2); font-size:12px; }}
  .pw-mask {{ width:150px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:8px; padding:5px 8px; font:12.5px monospace; }}
  .acts {{ display:flex; gap:6px; flex-wrap:wrap; }}
  .status {{ background:var(--accent-soft); color:var(--accent); padding:10px 14px; border-radius:10px; font-size:12.5px; }}
  .note {{ background:var(--warn-bg); color:var(--warn-fg); padding:10px 14px; border-radius:10px; font-size:12.5px; }}
  .empty {{ padding:32px 18px; color:var(--fg2); text-align:center; }}
  .hidden {{ display:none !important; }}
</style></head>
<body>
  <header>
    <div><h1>Password Manager</h1><div class="sub">{} saved passwords &middot; Encrypted with Windows DPAPI</div></div>
    <div class="tools">
      <div class="search-box">{SVG_SEARCH}<input class="search" id="pw-search" placeholder="Search passwords"></div>
      <button class="btn pri" id="pw-add-btn">Add password</button>
      <button class="btn" id="pw-export-csv">Export CSV</button>
    </div>
  </header>
  <div class="wrap">
    {inco_note}
    {status_banner}
    <div class="card">
      {import_body}
    </div>
    <div class="card hidden" id="pw-form-card">
      <div class="row"><strong id="pw-form-title">Add password</strong><button class="btn" id="pw-form-cancel">Cancel</button></div>
      <div class="grid">
        <div><div class="muted">Site origin (https://...)</div><input class="inp" id="pw-f-origin" placeholder="https://example.com"></div>
        <div><div class="muted">Site name</div><input class="inp" id="pw-f-name" placeholder="Example"></div>
        <div><div class="muted">Username or email</div><input class="inp" id="pw-f-user" placeholder="you@example.com"></div>
        <div><div class="muted">Password</div><input class="inp" id="pw-f-pass" type="password" placeholder="Password"></div>
      </div>
      <div><div class="muted">Note (optional)</div><input class="inp" id="pw-f-note" placeholder="Optional note"></div>
      <div class="row"><span class="muted" id="pw-f-err"></span><button class="btn pri" id="pw-form-save">Save</button></div>
    </div>
    <div class="card">
      <div class="empty{empty_cls}" id="pw-empty">No saved passwords yet. Import Chrome Passwords (.csv) above or log in to any HTTPS site to save credentials.</div>
      <div id="pw-list">{rows_html}</div>
    </div>
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  let editingId = 0;
  const formCard = document.getElementById('pw-form-card');
  const fOrigin = document.getElementById('pw-f-origin');
  const fName = document.getElementById('pw-f-name');
  const fUser = document.getElementById('pw-f-user');
  const fPass = document.getElementById('pw-f-pass');
  const fNote = document.getElementById('pw-f-note');
  const fErr = document.getElementById('pw-f-err');
  document.getElementById('pw-add-btn').onclick = () => {{
    editingId = 0;
    document.getElementById('pw-form-title').textContent = 'Add password';
    fOrigin.value = ''; fName.value = ''; fUser.value = ''; fPass.value = ''; fNote.value = ''; fErr.textContent = '';
    formCard.classList.remove('hidden');
    fOrigin.focus();
  }};
  document.getElementById('pw-form-cancel').onclick = () => formCard.classList.add('hidden');
  document.getElementById('pw-form-save').onclick = () => {{
    if (!fOrigin.value.trim() || !fUser.value.trim() || !fPass.value) {{
      fErr.textContent = 'Origin, username, and password are required.';
      return;
    }}
    post({{ c: 'pw_upsert', i: editingId, u: fOrigin.value.trim(), g_name: fName.value.trim(), name: fUser.value.trim(), s: fPass.value, note: fNote.value.trim() }});
  }};
  const exBtn = document.getElementById('pw-export-csv');
  if (exBtn) exBtn.onclick = () => post({{ c: 'pw_export_csv' }});
  const openChrome = document.getElementById('pw-open-chrome');
  if (openChrome) openChrome.onclick = () => post({{ c: 'pw_open_chrome_export' }});
  const rescanBtn = document.getElementById('pw-rescan');
  if (rescanBtn) rescanBtn.onclick = () => post({{ c: 'pw_scan_dl' }});
  const browseBtn = document.getElementById('pw-browse-csv');
  if (browseBtn) browseBtn.onclick = () => post({{ c: 'pw_import_csv' }});
  const impScanBtn = document.getElementById('pw-import-scanned');
  if (impScanBtn) impScanBtn.onclick = () => {{
    const clean = !!document.getElementById('pw-clean-csv')?.checked;
    post({{ c: 'pw_import_scanned', b: clean }});
  }};
  const searchEl = document.getElementById('pw-search');
  if (searchEl) searchEl.oninput = () => {{
    const q = (searchEl.value || '').trim().toLowerCase();
    let any = false;
    document.querySelectorAll('.pw-row').forEach(r => {{
      const show = !q || (r.getAttribute('data-q') || '').toLowerCase().includes(q);
      r.classList.toggle('hidden', !show);
      if (show) any = true;
    }});
    document.getElementById('pw-empty').classList.toggle('hidden', any);
  }};
  document.querySelectorAll('[data-pw-toggle]').forEach(b => {{
    b.onclick = () => {{
      const inp = b.closest('.pw-row')?.querySelector('.pw-mask');
      if (!inp) return;
      const show = inp.type === 'password';
      inp.type = show ? 'text' : 'password';
      b.textContent = show ? 'Hide' : 'Show';
    }};
  }});
  document.querySelectorAll('[data-pw-copy]').forEach(b => {{
    b.onclick = () => {{
      const row = b.closest('.pw-row');
      if (!row || !navigator.clipboard) return;
      const what = b.getAttribute('data-pw-copy');
      const val = what === 'user' ? (row.getAttribute('data-user') || '') : (row.querySelector('.pw-mask')?.value || '');
      navigator.clipboard.writeText(val).then(() => {{
        const orig = b.textContent;
        b.textContent = 'Copied';
        setTimeout(() => {{ b.textContent = orig; }}, 1200);
      }}).catch(() => {{}});
    }};
  }});
  document.querySelectorAll('[data-pw-edit]').forEach(b => {{
    b.onclick = () => {{
      const row = b.closest('.pw-row');
      if (!row) return;
      editingId = +b.getAttribute('data-pw-edit');
      document.getElementById('pw-form-title').textContent = 'Edit password';
      fOrigin.value = row.getAttribute('data-origin') || '';
      fName.value = row.getAttribute('data-name') || '';
      fUser.value = row.getAttribute('data-user') || '';
      fPass.value = row.querySelector('.pw-mask')?.value || '';
      fNote.value = row.getAttribute('data-note') || '';
      fErr.textContent = '';
      formCard.classList.remove('hidden');
      fPass.focus();
    }};
  }});
  document.querySelectorAll('[data-pw-del]').forEach(b => {{
    b.onclick = () => post({{ c: 'pw_delete', i: +b.getAttribute('data-pw-del') }});
  }});
</script>
</body></html>"#,
        creds.len()
    )
}

pub fn extensions_html(
    entries: &[ExtensionRecord],
    chrome_profiles: &[ChromeProfileInfo],
    incognito: bool,
    status_msg: &str,
    pal: &ThemePalette,
) -> String {
    let vars = pal.css_vars();
    let mut cards = String::new();
    for ext in entries {
        let id = html_escape(&ext.id);
        let name = html_escape(&ext.name);
        let ver = html_escape(&ext.version);
        let desc = html_escape(&ext.description);
        let path = html_escape(&ext.path);
        let checked = if ext.enabled { "checked" } else { "" };
        let mv = ext.manifest_version;
        let source_badge = ext
            .source
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| format!("<span class=\"badge src\">{}</span>", html_escape(s)))
            .unwrap_or_default();
        let popup_btn = ext
            .popup_path
            .as_deref()
            .filter(|_| ext.enabled)
            .map(|p| {
                let p_esc = html_escape(p);
                format!("<button class=\"btn pri\" data-open-id=\"{id}\" data-open-page=\"{p_esc}\" data-open-popup=\"1\">Open popup</button>")
            })
            .unwrap_or_default();
        let opt_btn = ext
            .options_path
            .as_deref()
            .filter(|_| ext.enabled)
            .map(|p| {
                let p_esc = html_escape(p);
                format!("<button class=\"btn\" data-open-id=\"{id}\" data-open-page=\"{p_esc}\" data-open-popup=\"0\">Options</button>")
            })
            .unwrap_or_default();
        let mode_badge = if ext.enabled && ext.popup_path.is_none() && ext.options_path.is_none() {
            "<span class=\"badge\">Background / action-only</span>"
        } else {
            ""
        };
        let action_btn = if ext.enabled && ext.popup_path.is_none() && !ext.path.is_empty() {
            format!("<button class=\"btn pri\" data-run-action=\"{id}\">Run action</button>")
        } else {
            String::new()
        };
        let ram_badge = match ext.ram_impact.as_str() {
            "all_sites" => "<span class=\"badge ram-high\" title=\"Runs content scripts on all websites (higher per-tab RAM)\">High RAM (all sites)</span>",
            "light" => "<span class=\"badge ram-light\" title=\"Popup/options only — minimal RAM overhead\">Light</span>",
            _ => "<span class=\"badge\" title=\"Background service worker or site-scoped script\">Background</span>",
        };
        let pin_btn = if !incognito && ext.enabled {
            let lbl = if ext.pinned { "Unpin from toolbar" } else { "Pin to toolbar" };
            let cls = if ext.pinned { "btn pri" } else { "btn" };
            format!("<button class=\"{cls}\" data-pin-ext=\"{id}\">{lbl}</button>")
        } else {
            String::new()
        };
        let switches_css = switch_css();
        let initial_ch: String = ext
            .name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_else(|| "E".into());
        let _ = switches_css;
        cards.push_str(&format!(
            "<div class=\"card\"><div class=\"ext-top\"><div class=\"ext-badge\">{initial_ch}</div><div class=\"ext-head\"><div class=\"top\"><span class=\"name\">{name}</span><span class=\"badge\">v{ver}</span><span class=\"badge\">MV{mv}</span>{source_badge}{ram_badge}{mode_badge}</div><div class=\"desc\">{desc}</div></div><label class=\"tog\"><input type=\"checkbox\" class=\"rc-tog\" data-toggle=\"{id}\" {checked}></label></div><div class=\"meta\">ID: {id} &middot; {path}</div><div class=\"acts\">{popup_btn}{action_btn}{opt_btn}{pin_btn}<button class=\"btn danger\" data-rem=\"{id}\">Remove</button></div></div>"
        ));
    }
    let heavy_active = entries
        .iter()
        .filter(|e| e.enabled && e.ram_impact == "all_sites")
        .count();
    let pause_heavy_btn = if !incognito && heavy_active > 0 {
        format!(
            "<button class=\"btn\" id=\"pause-heavy\" title=\"Disable all-sites extensions to save per-tab RAM\">Pause {heavy_active} high-RAM</button>"
        )
    } else {
        String::new()
    };
    let empty = if entries.is_empty() {
        "<div class=\"empty\">No Chrome extensions loaded yet. Click <b>Sync from Chrome</b> above or load an unpacked extension folder containing <code>manifest.json</code>.</div>"
    } else {
        ""
    };
    let status_banner = if status_msg.trim().is_empty() {
        String::new()
    } else {
        let esc = html_escape(status_msg);
        format!("<div class=\"status\">{esc}</div>")
    };
    let mut prof_opts = String::from("<option value=\"\">All Chrome Profiles</option>");
    for p in chrome_profiles {
        let dir_esc = html_escape(&p.dir_name);
        let name_esc = html_escape(&p.display_name);
        prof_opts.push_str(&format!(
            "<option value=\"{dir_esc}\">{name_esc} ({dir_esc}) &middot; {} ext</option>",
            p.extension_count
        ));
    }
    let loader_box = if incognito {
        "<div class=\"status warn\">Extensions are disabled in Incognito sessions. Switch to a regular profile to sync or manage Chrome extensions.</div>".to_string()
    } else {
        format!(
            r#"<div class="sync-bar">
          <div class="sync-info"><b>Sync from Google Chrome</b><span>Import installed extensions directly from your Chrome profiles on this PC.</span></div>
          <select id="chrome-prof">{prof_opts}</select>
          <button class="btn pri" id="sync-chrome">Sync Chrome Extensions</button>
          {pause_heavy_btn}
        </div>
        <div class="loader">
          <input id="ext-path" placeholder="Chrome Web Store URL / ID, unpacked folder path, or .crx / .zip file">
          <button class="btn" id="pick">Browse folder&hellip;</button>
          <button class="btn" id="pick-zip">Install .crx / .zip&hellip;</button>
          <button class="btn pri" id="load">Install</button>
        </div>"#
        )
    };
    let switches_css = switch_css();
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Extensions</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; -webkit-font-smoothing:antialiased; }}
  header {{ background:var(--tb); display:flex; align-items:center; justify-content:space-between; gap:12px; padding:16px 28px; border-bottom:1px solid var(--bord); position:sticky; top:0; z-index:4; }}
  h1 {{ margin:0 0 2px; font-size:20px; font-weight:500; }}
  .sub {{ color:var(--fg2); font-size:12px; }}
  .wrap {{ margin:0 auto; padding:20px 28px 48px; max-width:980px; display:flex; flex-direction:column; gap:14px; }}
  .sync-bar {{ display:flex; align-items:center; gap:10px; flex-wrap:wrap; background:var(--card); border:1px solid var(--bord); border-radius:14px; padding:14px 18px; }}
  .sync-info {{ flex:1 1 240px; display:flex; flex-direction:column; gap:2px; }}
  .sync-info span {{ color:var(--fg2); font-size:12px; }}
  .sync-bar select {{ height:34px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:8px; padding:0 10px; font:12.5px system-ui,sans-serif; }}
  .loader {{ display:flex; gap:8px; flex-wrap:wrap; background:var(--card); border:1px solid var(--bord); border-radius:14px; padding:12px 18px; }}
  .loader input {{ flex:1 1 240px; height:34px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:8px; padding:0 10px; font:13px system-ui,sans-serif; outline:none; }}
  .loader input:focus {{ border-color:var(--accent); background:var(--card); }}
  .status {{ background:var(--accent-soft); color:var(--accent); padding:10px 14px; border-radius:10px; font-size:12.5px; }}
  .status.warn {{ background:var(--warn-bg); color:var(--warn-fg); }}
  .ext-grid {{ display:grid; grid-template-columns:repeat(auto-fill, minmax(410px, 1fr)); gap:12px; }}
  .card {{ background:var(--card); border:1px solid var(--bord); border-radius:14px; padding:16px 18px; display:flex; flex-direction:column; gap:10px; }}
  .ext-top {{ display:flex; align-items:flex-start; gap:12px; }}
  .ext-badge {{ width:36px; height:36px; border-radius:10px; background:var(--accent-soft); color:var(--accent); font:600 16px system-ui,sans-serif; display:flex; align-items:center; justify-content:center; flex:0 0 auto; }}
  .ext-head {{ flex:1 1 auto; min-width:0; display:flex; flex-direction:column; gap:4px; }}
  .top {{ display:flex; align-items:center; gap:6px; flex-wrap:wrap; }}
  .name {{ font-weight:600; font-size:14.5px; }}
  .badge {{ font-size:11px; padding:2px 8px; border-radius:10px; background:var(--omni); color:var(--fg2); }}
  .badge.src {{ background:var(--accent-soft); color:var(--accent); font-weight:500; }}
  .badge.ram-high {{ background:var(--warn-bg); color:var(--warn-fg); font-weight:500; }}
  .badge.ram-light {{ background:var(--accent-soft); color:var(--accent); font-weight:500; }}
  .tog {{ margin-left:auto; display:flex; align-items:center; gap:6px; cursor:pointer; flex:0 0 auto; }}
  {switches_css}
  .desc {{ color:var(--fg2); font-size:12.5px; line-height:1.4; }}
  .meta {{ color:var(--fg2); font-size:11.5px; font-family:ui-monospace,Consolas,monospace; word-break:break-all; opacity:.85; }}
  .acts {{ display:flex; gap:8px; margin-top:auto; padding-top:4px; flex-wrap:wrap; }}
  .btn {{ border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:18px; padding:5px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; white-space:nowrap; }}
  .btn:hover {{ background:var(--hover); }}
  .btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .btn.danger {{ color:var(--danger); border-color:var(--bord); }}
  .btn.danger:hover {{ background:var(--danger-soft); border-color:var(--danger); }}
  .empty {{ padding:48px 24px; text-align:center; color:var(--fg2); background:var(--card); border:1px solid var(--bord); border-radius:14px; }}
  code {{ background:var(--omni); padding:2px 6px; border-radius:4px; }}
</style></head>
<body>
  <header>
    <div>
      <h1>Chrome Extensions</h1>
      <div class="sub">{n} installed &middot; Synced Chrome extensions + unpacked MV2/MV3 via WebView2</div>
    </div>
  </header>
  <div class="wrap">
    {loader_box}
    {status_banner}
    {empty}
    <div class="ext-grid">{cards}</div>
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  const syncBtn = document.getElementById('sync-chrome');
  const profSel = document.getElementById('chrome-prof');
  if (syncBtn && profSel) syncBtn.onclick = () => post({{ c: 'ext_sync_chrome', s: profSel.value }});
  const pauseHeavy = document.getElementById('pause-heavy');
  if (pauseHeavy) pauseHeavy.onclick = () => post({{ c: 'ext_pause_heavy' }});
  const pick = document.getElementById('pick');
  if (pick) pick.onclick = () => post({{ c: 'ext_pick' }});
  const pickZip = document.getElementById('pick-zip');
  if (pickZip) pickZip.onclick = () => post({{ c: 'ext_pick_zip' }});
  const load = document.getElementById('load');
  const inp = document.getElementById('ext-path');
  if (load && inp) {{
    load.onclick = () => {{ if (inp.value.trim()) post({{ c: 'ext_install', u: inp.value.trim() }}); }};
    inp.addEventListener('keydown', e => {{ if (e.key === 'Enter' && inp.value.trim()) post({{ c: 'ext_install', u: inp.value.trim() }}); }});
  }}
  document.querySelectorAll('[data-toggle]').forEach(el => {{
    el.onchange = () => post({{ c: 'ext_toggle', s: el.getAttribute('data-toggle'), b: el.checked }});
  }});
  document.querySelectorAll('[data-rem]').forEach(el => {{
    el.onclick = () => post({{ c: 'ext_remove', s: el.getAttribute('data-rem') }});
  }});
  document.querySelectorAll('[data-open-id]').forEach(el => {{
    el.onclick = () => post({{ c: 'ext_open', s: el.getAttribute('data-open-id'), u: el.getAttribute('data-open-page'), b: el.getAttribute('data-open-popup') === '1' }});
  }});
  document.querySelectorAll('[data-run-action]').forEach(el => {{
    el.onclick = () => post({{ c: 'ext_action', s: el.getAttribute('data-run-action') }});
  }});
  document.querySelectorAll('[data-pin-ext]').forEach(el => {{
    el.onclick = () => post({{ c: 'ext_pin', s: el.getAttribute('data-pin-ext') }});
  }});
</script>
</body></html>"#,
        n = entries.len(),
    )
}

pub fn tasks_html(
    tabs: &[TaskTabEntry],
    exts: &[ExtensionRecord],
    procs: &[(String, u32, u64)],
    pal: &ThemePalette,
) -> String {
    let vars = pal.css_vars();
    let sleeping_cnt = tabs.iter().filter(|t| t.sleeping).count();
    let live_cnt = tabs.len().saturating_sub(sleeping_cnt);
    let total_kb: u64 = procs.iter().map(|p| p.2).sum();
    let total_mb = total_kb / 1024;
    let mut tab_rows = String::new();
    for t in tabs {
        let title = html_escape(if t.title.is_empty() { "New Tab" } else { &t.title });
        let url = html_escape(&t.url);
        let mut status = if t.active {
            "<span class=\"badge ok\">Active</span>".to_string()
        } else if t.sleeping {
            "<span class=\"badge sleep\">Sleeping (~0 MB WebView)</span>".to_string()
        } else if t.audible {
            "<span class=\"badge warn\">Playing audio</span>".to_string()
        } else if t.pinned {
            "<span class=\"badge\">Pinned</span>".to_string()
        } else if t.loading {
            "<span class=\"badge\">Loading&#8230;</span>".to_string()
        } else {
            "<span class=\"badge\">Loaded</span>".to_string()
        };
        if t.is_split {
            status.push_str(" <span class=\"badge\">Split</span>");
        }
        if !t.group_name.is_empty() {
            status.push_str(&format!(
                " <span class=\"badge\">{}</span>",
                html_escape(&t.group_name)
            ));
        }
        let mem_cell = if t.sleeping {
            "~0.0 MB".to_string()
        } else if let Some(kb) = t.mem_kb {
            format!("{:.1} MB", kb as f64 / 1024.0)
        } else {
            "—".to_string()
        };
        let sleep_btn = if t.sleeping {
            format!("<button class=\"btn\" data-wake=\"{}\">Wake</button>", t.id)
        } else if !t.active
            && !t.pinned
            && !t.audible
            && (t.url.starts_with("http://") || t.url.starts_with("https://"))
        {
            format!("<button class=\"btn\" data-sleep=\"{}\">Sleep</button>", t.id)
        } else {
            String::new()
        };
        let close_btn = if !t.pinned {
            format!("<button class=\"btn danger\" data-end=\"{}\">End task</button>", t.id)
        } else {
            String::new()
        };
        tab_rows.push_str(&format!(
            "<tr><td><div class=\"t\">{title}</div><div class=\"u\">{url}</div></td><td>{status}</td><td>{mem_cell}</td><td class=\"acts\"><button class=\"btn\" data-go=\"{}\">Focus</button>{sleep_btn}{close_btn}</td></tr>",
            t.id
        ));
    }
    let mut proc_rows = String::new();
    for (name, pid, kb) in procs {
        let mb = (*kb as f64) / 1024.0;
        proc_rows.push_str(&format!(
            "<tr><td>{}</td><td>{pid}</td><td>{mb:.1} MB</td></tr>",
            html_escape(name)
        ));
    }
    if proc_rows.is_empty() {
        proc_rows = "<tr><td colspan=\"3\" class=\"u\">Process memory snapshot loading (reload page to refresh)&hellip;</td></tr>".into();
    }
    let mut ext_rows = String::new();
    for ex in exts.iter().filter(|e| e.enabled) {
        ext_rows.push_str(&format!(
            "<tr><td>{}</td><td class=\"u\">{}</td><td>Active</td></tr>",
            html_escape(&ex.name),
            html_escape(&ex.id)
        ));
    }
    if ext_rows.is_empty() {
        ext_rows = "<tr><td colspan=\"3\" class=\"u\">No enabled extensions</td></tr>".into();
    }
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Task Manager</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:var(--bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  header {{ background:var(--tb); display:flex; align-items:center; justify-content:space-between; gap:12px; padding:18px 24px; border-bottom:1px solid var(--bord); }}
  h1 {{ margin:0 0 3px; font-size:20px; font-weight:500; }}
  .sub {{ color:var(--fg2); font-size:12px; }}
  .wrap {{ max-width:960px; margin:0 auto; padding:18px 24px 40px; display:flex; flex-direction:column; gap:14px; }}
  .card {{ background:var(--card); border:1px solid var(--bord); border-radius:12px; padding:16px 18px; }}
  .card h2 {{ margin:0 0 10px; font-size:14px; color:var(--accent); }}
  table {{ width:100%; border-collapse:collapse; }}
  th,td {{ text-align:left; padding:8px 10px; border-bottom:1px solid var(--bord); vertical-align:middle; }}
  th {{ color:var(--fg2); font-size:11.5px; text-transform:uppercase; letter-spacing:.4px; }}
  .t {{ font-weight:500; }}
  .u {{ color:var(--fg2); font-size:12px; word-break:break-all; }}
  .acts {{ display:flex; gap:6px; flex-wrap:wrap; }}
  .btn {{ border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:14px; padding:4px 10px; font:12px system-ui,sans-serif; cursor:pointer; }}
  .btn:hover {{ background:var(--hover); }}
  .btn.danger {{ color:var(--danger); border-color:var(--danger); }}
  .badge {{ font-size:11px; padding:2px 8px; border-radius:10px; background:var(--omni); color:var(--fg2); white-space:nowrap; }}
  .badge.ok {{ background:var(--ok-bg); color:var(--ok-fg); }}
  .badge.warn {{ background:var(--warn-bg); color:var(--warn-fg); }}
  .badge.sleep {{ background:var(--accent-soft); color:var(--accent); }}
</style></head>
<body>
  <header>
    <div><h1>Task Manager</h1><div class="sub">rustchrome://tasks &middot; {live_cnt} live WebView(s) &middot; {sleeping_cnt} sleeping &middot; Total RSS ~{total_mb} MB &middot; Shift+Esc</div></div>
    <div class="acts"><button class="btn" id="tm-sc">Shortcut Desktop &amp; Start Menu</button><button class="btn" id="tm-ref">Refresh</button></div>
  </header>
  <div class="wrap">
    <div class="card">
      <h2>Tabs &amp; WebViews</h2>
      <table><thead><tr><th>Task</th><th>Status</th><th>Memory</th><th>Action</th></tr></thead><tbody>{tab_rows}</tbody></table>
    </div>
    <div class="card">
      <h2>Processes (rust-chrome.exe + WebView2 Subprocesses)</h2>
      <div class="u" style="margin-bottom:8px;">In Windows Task Manager, <strong>rust-chrome.exe</strong> is the browser shell and its Chromium GPU/Network/Renderer engines appear as child <strong>msedgewebview2.exe</strong> processes.</div>
      <table><thead><tr><th>Process</th><th>PID</th><th>Memory</th></tr></thead><tbody>{proc_rows}</tbody></table>
    </div>
    <div class="card">
      <h2>Extensions</h2>
      <table><thead><tr><th>Name</th><th>ID</th><th>Status</th></tr></thead><tbody>{ext_rows}</tbody></table>
    </div>
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  document.getElementById('tm-ref').onclick = () => post({{ c: 'tasks' }});
  document.getElementById('tm-sc').onclick = () => post({{ c: 'create_desktop_shortcut' }});
  document.querySelectorAll('[data-go]').forEach(b => {{ b.onclick = () => post({{ c: 'activate', i: +b.getAttribute('data-go') }}); }});
  document.querySelectorAll('[data-sleep]').forEach(b => {{ b.onclick = () => post({{ c: 'sleep_tab', i: +b.getAttribute('data-sleep') }}); }});
  document.querySelectorAll('[data-wake]').forEach(b => {{ b.onclick = () => post({{ c: 'wake_tab', i: +b.getAttribute('data-wake') }}); }});
  document.querySelectorAll('[data-end]').forEach(b => {{ b.onclick = () => post({{ c: 'close', i: +b.getAttribute('data-end') }}); }});
</script>
</body></html>"#
    )
}

pub fn reader_html(article: Option<&ReaderArticle>, pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    let (title, raw_url, blocks) = match article {
        Some(a) => (
            if a.title.trim().is_empty() {
                "Reading mode".to_string()
            } else {
                a.title.clone()
            },
            a.url.clone(),
            a.blocks.clone(),
        ),
        None => (
            "Reading mode".to_string(),
            String::new(),
            vec!["Open a web article and choose Open in reading mode from the menu or Ctrl+K Command Palette.".into()],
        ),
    };
    let title_esc = html_escape(&title);
    let url_esc = html_escape(&raw_url);
    let mut body_html = String::new();
    for b in &blocks {
        let trimmed = b.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("## ") {
            body_html.push_str(&format!("<h2>{}</h2>\n", html_escape(h.trim())));
        } else if let Some(q) = trimmed.strip_prefix("> ") {
            body_html.push_str(&format!("<blockquote>{}</blockquote>\n", html_escape(q.trim())));
        } else {
            body_html.push_str(&format!("<p>{}</p>\n", html_escape(trimmed)));
        }
    }
    let orig_btn = if !raw_url.is_empty() {
        format!("<button class=\"btn pri\" id=\"rd-orig\" data-u=\"{url_esc}\">Open original page</button>")
    } else {
        String::new()
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>{title_esc} - Reading mode</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:var(--bg); color:var(--fg); font:18px/1.7 Georgia,"Times New Roman",serif; transition:background-color .15s ease,color .15s ease; }}
  body[data-font=sans] {{ font-family:system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  body[data-tone=sepia] {{ --bg:#f4ecd8; --tb:#eee2c8; --fg:#3a2f1d; --fg2:#6d5f47; --bord:#d9cbb0; --hover:#e7dac0; }}
  body[data-tone=night] {{ --bg:#191a1c; --tb:#222427; --fg:#e5e7eb; --fg2:#9ca3af; --bord:#34373c; --hover:#2d3035; }}
  .toolbar {{ position:sticky; top:0; background:var(--tb); border-bottom:1px solid var(--bord); padding:10px 24px; display:flex; align-items:center; justify-content:space-between; gap:12px; flex-wrap:wrap; font:13px system-ui,sans-serif; z-index:5; }}
  .grp {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}
  .btn {{ border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:14px; padding:5px 12px; font:12px system-ui,sans-serif; cursor:pointer; }}
  .btn:hover {{ background:var(--hover); }}
  .btn.pri {{ background:var(--accent); color:var(--accent-fg); border-color:var(--accent); font-weight:500; }}
  main {{ max-width:720px; margin:34px auto 80px; padding:0 24px; }}
  h1 {{ font-size:30px; line-height:1.25; margin:0 0 8px; font-weight:700; }}
  .src {{ color:var(--fg2); font:12px system-ui,sans-serif; margin-bottom:24px; word-break:break-all; }}
  h2 {{ font-size:21px; line-height:1.35; margin:28px 0 10px; }}
  p {{ margin:0 0 16px; }}
  blockquote {{ margin:18px 0; padding:10px 16px; border-left:3px solid var(--accent); color:var(--fg2); background:var(--hover); border-radius:0 8px 8px 0; }}
  @media print {{ .toolbar {{ display:none; }} main {{ margin:0; max-width:none; }} }}
</style></head>
<body>
  <div class="toolbar">
    <div class="grp">
      <strong>Reading mode</strong>
      <button class="btn" id="rd-smaller" title="Decrease font size">A-</button>
      <button class="btn" id="rd-larger" title="Increase font size">A+</button>
      <button class="btn" id="rd-font">Sans / Serif</button>
      <button class="btn" data-tone="auto">Auto</button>
      <button class="btn" data-tone="sepia">Sepia</button>
      <button class="btn" data-tone="night">Night</button>
    </div>
    <div class="grp">
      <button class="btn" id="rd-print">Print</button>
      {orig_btn}
    </div>
  </div>
  <main id="rd-main">
    <h1>{title_esc}</h1>
    <div class="src">{url_esc}</div>
    {body_html}
  </main>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  let sz = 18;
  document.getElementById('rd-smaller').onclick = () => {{ sz = Math.max(13, sz - 2); document.body.style.fontSize = sz + 'px'; }};
  document.getElementById('rd-larger').onclick = () => {{ sz = Math.min(28, sz + 2); document.body.style.fontSize = sz + 'px'; }};
  document.getElementById('rd-font').onclick = () => {{ document.body.dataset.font = document.body.dataset.font === 'sans' ? 'serif' : 'sans'; }};
  document.querySelectorAll('[data-tone]').forEach(b => {{
    b.onclick = () => {{
      const t = b.getAttribute('data-tone');
      if (t === 'auto') delete document.body.dataset.tone;
      else document.body.dataset.tone = t;
    }};
  }});
  document.getElementById('rd-print').onclick = () => window.print();
  const orig = document.getElementById('rd-orig');
  if (orig) orig.onclick = () => post({{ c: 'nav', u: orig.getAttribute('data-u') }});
</script>
</body></html>"#
    )
}

pub fn profile_picker_html(
    profiles: &[Profile],
    active_profile: &str,
    show_on_startup: bool,
    pal: &ThemePalette,
) -> String {
    let vars = pal.css_vars();
    let mut cards = String::new();
    let palette_colors = ["#1a73e8", "#1e8e3e", "#a142f4", "#d93025", "#f9ab00", "#00acc1"];
    for (idx, p) in profiles.iter().filter(|p| !p.incognito).enumerate() {
        let name_esc = html_escape(&p.name);
        let initial = p
            .name
            .chars()
            .next()
            .unwrap_or('P')
            .to_uppercase()
            .to_string();
        let initial_esc = html_escape(&initial);
        let bg = palette_colors[idx % palette_colors.len()];
        let active_badge = if p.name == active_profile {
            r#"<span class="badge">Last used</span>"#
        } else {
            ""
        };
        cards.push_str(&format!(
            r#"<button class="p-card" type="button" data-prof="{name_esc}"><div class="av" style="background:{bg}">{initial_esc}</div><div class="p-name">{name_esc}</div>{active_badge}</button>"#
        ));
    }
    let show_checked = if show_on_startup { "checked" } else { "" };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Choose a profile — rust-chrome</title><style>
  {vars}
  html,body{{margin:0;height:100%;}}
  body{{background:var(--bg);color:var(--fg);font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;display:flex;flex-direction:column;justify-content:space-between;-webkit-font-smoothing:antialiased;user-select:none;}}
  .top-bar{{height:34px;display:flex;align-items:center;justify-content:space-between;padding:0 10px 0 16px;-webkit-app-region:drag;}}
  .brand{{font-size:12px;color:var(--fg2);font-weight:500;}}
  .win-btn{{width:34px;height:28px;border:0;background:transparent;color:var(--fg2);border-radius:6px;cursor:pointer;font-size:14px;-webkit-app-region:no-drag;}}
  .win-btn:hover{{background:var(--hov);color:var(--fg);}}
  .main{{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;padding:12px 28px;gap:10px;}}
  h1{{margin:0;font-size:24px;font-weight:500;letter-spacing:-.2px;}}
  .sub{{color:var(--fg2);font-size:13px;margin-bottom:14px;text-align:center;}}
  .grid{{display:flex;flex-wrap:wrap;justify-content:center;gap:14px;max-width:660px;}}
  .p-card{{width:142px;padding:18px 12px 14px;border-radius:14px;border:1px solid var(--bord);background:var(--card);color:var(--fg);display:flex;flex-direction:column;align-items:center;gap:10px;cursor:pointer;transition:transform .12s,border-color .12s,box-shadow .12s;font:inherit;}}
  .p-card:hover{{transform:translateY(-2px);border-color:var(--accent);box-shadow:0 6px 18px rgba(0,0,0,.14);}}
  .av{{width:56px;height:56px;border-radius:50%;color:#fff;font-size:24px;font-weight:600;display:flex;align-items:center;justify-content:center;}}
  .p-name{{font-size:13.5px;font-weight:500;max-width:118px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}}
  .badge{{font-size:10.5px;color:var(--accent);background:var(--accent-soft);padding:2px 8px;border-radius:99px;}}
  .foot{{padding:14px 24px;border-top:1px solid var(--bord);display:flex;align-items:center;justify-content:space-between;gap:12px;background:var(--tb);}}
  .btn{{padding:7px 14px;border-radius:99px;border:1px solid var(--bord);background:var(--card);color:var(--fg);cursor:pointer;font:inherit;font-size:12.5px;}}
  .btn:hover{{background:var(--hov);}}
  label.chk{{display:flex;align-items:center;gap:8px;font-size:12.5px;color:var(--fg2);cursor:pointer;}}
</style></head>
<body>
  <div class="top-bar"><span class="brand">rust-chrome</span><button class="win-btn" id="pk-close" title="Close">&#10005;</button></div>
  <div class="main">
    <h1>Who&#8217;s using rust-chrome?</h1>
    <div class="sub">With rust-chrome profiles you can separate work, personal, and testing sessions.</div>
    <div class="grid">{cards}</div>
  </div>
  <div class="foot">
    <button class="btn" id="pk-guest">Browse as Guest</button>
    <label class="chk"><input type="checkbox" id="pk-startup" {show_checked}>Show on startup</label>
  </div>
<script>
(() => {{
  const post = (o) => window.ipc && window.ipc.postMessage(JSON.stringify(o));
  document.querySelectorAll('.p-card[data-prof]').forEach((btn) => {{
    btn.onclick = () => post({{ c: 'pick_startup_profile', s: btn.getAttribute('data-prof') || '' }});
  }});
  document.getElementById('pk-guest').onclick = () => post({{ c: 'pick_startup_guest' }});
  document.getElementById('pk-startup').onchange = (e) => post({{ c: 'set_profile_picker_on_startup', b: !!e.target.checked }});
  document.getElementById('pk-close').onclick = () => post({{ c: 'win_close' }});
}})();
</script></body></html>"#
    )
}

pub fn help_html(pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Help</title><style>
  {vars}
  html,body{{margin:0;min-height:100%;}}
  body{{background:var(--bg);color:var(--fg);font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;-webkit-font-smoothing:antialiased;}}
  header{{background:var(--tb);padding:16px 28px;border-bottom:1px solid var(--bord);}}
  h1{{margin:0 0 2px;font-size:20px;font-weight:500;}}
  .sub{{color:var(--fg2);font-size:12px;}}
  .wrap{{max-width:740px;margin:0 auto;padding:22px 24px 48px;display:flex;flex-direction:column;gap:14px;}}
  .card{{background:var(--card);border:1px solid var(--bord);border-radius:14px;padding:18px 22px;}}
  .card h2{{margin:0 0 8px;font-size:15px;font-weight:600;color:var(--accent);}}
  .card p{{color:var(--fg2);line-height:1.6;margin:0;}}
  code{{background:var(--omni);padding:2px 6px;border-radius:5px;color:var(--fg);font:12px ui-monospace,Consolas,monospace;}}
</style></head>
<body>
  <header><h1>rust-chrome Help</h1><div class="sub">rustchrome://help &middot; Overview, shortcuts, and security architecture</div></header>
  <div class="wrap">
    <div class="card"><h2>Lightweight Chromium Browser</h2><p>Built on a compact Rust desktop shell paired with the Chromium-based WebView2 engine. Includes multi-window tabs, vertical sidebar, tab groups &amp; sleeping tabs, isolated profiles, Incognito mode, Chrome profile/extension sync, custom Material themes, bookmarks, history, downloads, Privacy Shield adblocking, reader mode, and DevTools.</p></div>
    <div class="card"><h2>Essential Shortcuts</h2><p><code>Ctrl+T</code> new tab &middot; <code>Ctrl+N</code> new window &middot; <code>Ctrl+W</code> close tab &middot; <code>Ctrl+K</code> command palette &middot; <code>Ctrl+Shift+A</code> tab search &middot; <code>Ctrl+Shift+B</code> bookmarks bar &middot; <code>Ctrl+D</code> bookmark tab &middot; <code>Ctrl+Shift+D</code> bookmark all tabs &middot; <code>Ctrl+Shift+O</code> bookmark manager &middot; <code>Ctrl+S</code> save page &middot; <code>Ctrl+L</code> address bar &middot; <code>Ctrl+R</code>/<code>F5</code> reload &middot; <code>Ctrl+Shift+N</code> incognito &middot; <code>Ctrl+J</code> downloads &middot; <code>Ctrl+P</code> print &middot; <code>Ctrl+F</code> find in page &middot; <code>Ctrl+H</code> history &middot; <code>Shift+Esc</code> task manager &middot; <code>F12</code> DevTools.</p></div>
    <div class="card"><h2>Security &amp; Origin Isolation</h2><p>All internal pages run on an isolated <code>rustchrome://</code> origin with strict IPC validation so arbitrary websites cannot access browser controls or user data. Phishing lookalikes, abusive TLDs, and suspicious hosts are stopped before navigation with a <code>rustchrome://warning</code> interstitial.</p></div>
  </div>
</body></html>"#
    )
}

fn render_combo_kbd(combo: &str) -> String {
    combo
        .split('+')
        .map(|part| format!("<kbd>{}</kbd>", html_escape(part.trim())))
        .collect::<Vec<_>>()
        .join("+")
}

pub fn shortcuts_html(settings: &Settings, pal: &ThemePalette) -> String {
    let vars = pal.css_vars();
    let mut custom_rows = String::new();
    for &(id, label, def_combo) in crate::storage::CUSTOMIZABLE_SHORTCUTS {
        let active = settings
            .custom_shortcuts
            .get(id)
            .filter(|s| !s.trim().is_empty())
            .map(String::as_str)
            .unwrap_or(def_combo);
        let is_custom = settings.custom_shortcuts.contains_key(id);
        let kbd_html = render_combo_kbd(active);
        let badge = if is_custom {
            " <span class=\"pill\">Custom</span>"
        } else {
            ""
        };
        let reset_btn = if is_custom {
            format!("<button class=\"btn\" data-sc-reset=\"{id}\">Reset</button>")
        } else {
            String::new()
        };
        custom_rows.push_str(&format!(
            "<tr><td>{kbd_html}{badge}</td><td>{label}</td><td style=\"text-align:right;white-space:nowrap;\"><button class=\"btn\" data-sc-rebind=\"{id}\">Rebind</button> {reset_btn}</td></tr>",
            label = html_escape(label),
        ));
    }
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Keyboard shortcuts</title><style>
  {vars}
  html,body{{margin:0;min-height:100%;}}
  body{{background:var(--bg);color:var(--fg);font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;-webkit-font-smoothing:antialiased;}}
  header{{background:var(--tb);padding:16px 28px;border-bottom:1px solid var(--bord);position:sticky;top:0;z-index:4;}}
  h1{{margin:0 0 2px;font-size:20px;font-weight:500;}}
  .sub{{color:var(--fg2);font-size:12px;}}
  .wrap{{max-width:860px;margin:0 auto;padding:22px 24px 48px;display:grid;grid-template-columns:repeat(auto-fill,minmax(370px,1fr));gap:16px;align-items:start;}}
  .card{{background:var(--card);border:1px solid var(--bord);border-radius:14px;padding:16px 18px;}}
  .card.full{{grid-column:1 / -1;}}
  .card h2{{margin:0 0 10px;font-size:14px;font-weight:600;color:var(--accent);display:flex;align-items:center;justify-content:space-between;gap:8px;}}
  table{{width:100%;border-collapse:collapse;}}
  td{{padding:8px 4px;border-bottom:1px solid var(--bord);font-size:13px;}}
  tr:last-child td{{border-bottom:0;}}
  td:first-child{{color:var(--fg2);padding-right:12px;white-space:nowrap;}}
  kbd{{background:var(--omni);color:var(--fg);border:1px solid var(--bord);border-radius:5px;padding:2px 7px;font:11.5px ui-monospace,Consolas,monospace;box-shadow:inset 0 -1px 0 var(--bord);}}
  .btn{{border:1px solid var(--bord);background:var(--omni);color:var(--fg);border-radius:8px;padding:4px 10px;font:12px system-ui,sans-serif;cursor:pointer;}}
  .btn:hover{{background:var(--hover);}}
  .btn.pri{{background:var(--accent);color:var(--accent-fg);border-color:var(--accent);}}
  .pill{{display:inline-block;margin-left:6px;padding:1px 7px;border-radius:99px;font-size:10.5px;font-weight:600;background:var(--accent-soft);color:var(--accent);}}
</style></head>
<body>
  <header><h1>Keyboard &amp; Mouse Shortcuts</h1><div class="sub">rustchrome://shortcuts &middot; Quick navigation, power controls &amp; custom hotkeys</div></header>
  <div class="wrap">
    <div class="card full"><h2><span>Customize shortcuts</span><button class="btn" id="sc-reset-all">Reset all to defaults</button></h2>
      <div class="sub" style="margin-bottom:8px;">Click <b>Rebind</b> then press a shortcut (e.g. <code>Ctrl+Shift+M</code> or <code>Alt+V</code>). Press <code>Esc</code> alone to cancel.</div>
      <table>{custom_rows}</table>
    </div>
    <div class="card"><h2>Tabs &amp; Windows</h2><table>
      <tr><td><kbd>Ctrl</kbd>+<kbd>T</kbd></td><td>New tab</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>W</kbd></td><td>Close tab</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd></td><td>Reopen closed tab</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd></td><td>Tab search</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>N</kbd></td><td>New window</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd></td><td>New Incognito session</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Tab</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd></td><td>Next / previous tab</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>1</kbd>&#8211;<kbd>9</kbd></td><td>Switch to tab 1&#8211;8 / last tab</td></tr>
    </table></div>
    <div class="card"><h2>Navigation &amp; Mouse</h2><table>
      <tr><td><kbd>Ctrl</kbd>+<kbd>L</kbd></td><td>Focus address bar</td></tr>
      <tr><td><kbd>Alt</kbd>+<kbd>Enter</kbd></td><td>Open address bar URL in new tab</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>R</kbd> / <kbd>F5</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd></td><td>Reload / Hard reload</td></tr>
      <tr><td><kbd>Alt</kbd>+<kbd>Left</kbd> / <kbd>Alt</kbd>+<kbd>Right</kbd></td><td>Back / Forward</td></tr>
      <tr><td><kbd>Mouse MB4</kbd> / <kbd>Mouse MB5</kbd></td><td>Back / Forward</td></tr>
      <tr><td><kbd>Middle-click (MB3)</kbd></td><td>Close tab / Open bookmark or Home in new tab</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd> / <kbd>Ctrl</kbd>+<kbd>0</kbd></td><td>Zoom in / out / reset</td></tr>
      <tr><td><kbd>Esc</kbd></td><td>Close open popup or find bar</td></tr>
    </table></div>
    <div class="card"><h2>Pages, Bookmarks &amp; Tools</h2><table>
      <tr><td><kbd>Ctrl</kbd>+<kbd>K</kbd></td><td>Command palette</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd></td><td>Show/hide bookmarks bar</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>D</kbd></td><td>Bookmark this tab</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd></td><td>Bookmark all tabs&#8230;</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd></td><td>Open bookmark manager</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>H</kbd></td><td>History</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>J</kbd></td><td>Downloads</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>S</kbd></td><td>Save page as&#8230;</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>P</kbd></td><td>Print</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>U</kbd></td><td>View page source</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>F</kbd></td><td>Find in page</td></tr>
      <tr><td><kbd>F11</kbd></td><td>Full screen</td></tr>
      <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd></td><td>Delete browsing data</td></tr>
      <tr><td><kbd>F12</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd></td><td>Developer tools</td></tr>
      <tr><td><kbd>Shift</kbd>+<kbd>Esc</kbd></td><td>Task manager</td></tr>
    </table></div>
  </div>
<script>
(() => {{
  const post = (o) => window.ipc && window.ipc.postMessage(JSON.stringify(o));
  let activeBtn = null;
  let activeAction = '';
  function cancelRebind() {{
    if (activeBtn) {{
      activeBtn.classList.remove('pri');
      activeBtn.textContent = 'Rebind';
    }}
    activeBtn = null;
    activeAction = '';
  }}
  function formatKey(e) {{
    const k = e.key || '';
    const low = k.toLowerCase();
    if (['control','shift','alt','meta'].includes(low)) return '';
    if (k === 'Escape' && !e.shiftKey && !e.ctrlKey && !e.altKey) return 'CANCEL';
    let keyName = '';
    if (/^f([1-9]|1[0-2])$/i.test(k)) keyName = k.toUpperCase();
    else if (k === 'Tab') keyName = 'Tab';
    else if (k === 'Escape') keyName = 'Esc';
    else if (k === 'Delete') keyName = 'Del';
    else if (k === ' ') keyName = 'Space';
    else if (k === 'ArrowLeft') keyName = 'Left';
    else if (k === 'ArrowRight') keyName = 'Right';
    else if (k.length === 1 && /^[a-z0-9]$/i.test(k)) keyName = k.toUpperCase();
    else return '';
    const isFn = /^F([1-9]|1[0-2])$/.test(keyName);
    const isShiftEsc = e.shiftKey && !e.ctrlKey && !e.altKey && keyName === 'Esc';
    if (!e.ctrlKey && !e.altKey && !isFn && !isShiftEsc) return '';
    const parts = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    parts.push(keyName);
    return parts.join('+');
  }}
  document.querySelectorAll('[data-sc-rebind]').forEach(btn => {{
    btn.onclick = () => {{
      const act = btn.getAttribute('data-sc-rebind');
      if (activeBtn === btn) {{ cancelRebind(); return; }}
      cancelRebind();
      activeBtn = btn;
      activeAction = act;
      btn.classList.add('pri');
      btn.textContent = 'Press keys\u2026';
    }};
  }});
  document.querySelectorAll('[data-sc-reset]').forEach(btn => {{
    btn.onclick = () => post({{ c: 'set_shortcut', k: btn.getAttribute('data-sc-reset'), s: '' }});
  }});
  const resetAll = document.getElementById('sc-reset-all');
  if (resetAll) resetAll.onclick = () => post({{ c: 'reset_shortcuts' }});
  window.addEventListener('keydown', (e) => {{
    if (!activeAction) return;
    e.preventDefault();
    e.stopPropagation();
    const combo = formatKey(e);
    if (combo === 'CANCEL') {{ cancelRebind(); return; }}
    if (!combo) return;
    const act = activeAction;
    cancelRebind();
    post({{ c: 'set_shortcut', k: act, s: combo }});
  }}, true);
}})();
</script>
</body></html>"#
    )
}

const DEFAULT_NTP_SITES: &[(&str, &str)] = &[
    ("Google", "https://www.google.com"),
    ("YouTube", "https://www.youtube.com"),
    ("Gmail", "https://mail.google.com"),
    ("Wikipedia", "https://www.wikipedia.org"),
    ("Tokopedia", "https://www.tokopedia.com"),
    ("Shopee", "https://shopee.co.id"),
];

pub fn resolve_ntp_tiles(
    settings: &Settings,
    history: &[HistoryEntry],
    max: usize,
) -> Vec<NtpShortcut> {
    if !settings.ntp_shortcuts.is_empty() {
        return settings.ntp_shortcuts.iter().take(max).cloned().collect();
    }
    let blocked: std::collections::HashSet<String> = settings
        .dismissed_top_sites
        .iter()
        .map(|s| crate::storage::normalize_top_site_host(s))
        .filter(|s| !s.is_empty())
        .collect();
    let sites = crate::storage::top_sites_filtered(history, &settings.dismissed_top_sites, max);
    if sites.is_empty() {
        DEFAULT_NTP_SITES
            .iter()
            .filter(|(_, u)| !blocked.contains(&crate::storage::normalize_top_site_host(u)))
            .take(max)
            .map(|(title, url)| NtpShortcut {
                title: (*title).to_string(),
                url: (*url).to_string(),
            })
            .collect()
    } else {
        sites
            .into_iter()
            .take(max)
            .map(|s| NtpShortcut {
                title: s.label,
                url: s.url,
            })
            .collect()
    }
}

/// Chrome NTP shortcut tiles. Incognito gets none (privacy); a fresh profile
/// falls back to a neutral set since Chrome's own defaults are server-provided.
fn ntp_tiles_html(settings: &Settings, sites: &[TopSite], incognito: bool) -> String {
    if incognito {
        return String::new();
    }
    let blocked: std::collections::HashSet<String> = settings
        .dismissed_top_sites
        .iter()
        .map(|s| crate::storage::normalize_top_site_host(s))
        .filter(|s| !s.is_empty())
        .collect();
    let items: Vec<(String, String)> = if !settings.ntp_shortcuts.is_empty() {
        settings
            .ntp_shortcuts
            .iter()
            .take(9)
            .map(|s| (s.title.clone(), s.url.clone()))
            .collect()
    } else if sites.is_empty() {
        DEFAULT_NTP_SITES
            .iter()
            .filter(|(_, u)| !blocked.contains(&crate::storage::normalize_top_site_host(u)))
            .map(|(l, u)| (l.to_string(), u.to_string()))
            .collect()
    } else {
        sites
            .iter()
            .filter(|s| !blocked.contains(&crate::storage::normalize_top_site_host(&s.url)))
            .take(9)
            .map(|s| (s.label.clone(), s.url.clone()))
            .collect()
    };
    let mut h = String::from("<div class=\"tiles\">");
    let more_svg = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="6" r="1.7"/><circle cx="12" cy="12" r="1.7"/><circle cx="12" cy="18" r="1.7"/></svg>"#;
    for (label, url) in &items {
        let l = html_escape(label);
        let u = html_escape(url);
        let letter: String = label
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect())
            .unwrap_or_default();
        let letter_esc = html_escape(&letter);
        let host = host_of(url);
        let fav_html = if !host.is_empty() {
            let fav_url = format!(
                "https://www.google.com/s2/favicons?domain={}&sz=64",
                html_escape(&host)
            );
            format!(
                "<img class=\"tile-fav\" src=\"{fav_url}\" alt=\"\" referrerpolicy=\"no-referrer\" onerror=\"this.style.display='none';this.nextElementSibling.style.display='inline';\"><span class=\"tile-ch\" style=\"display:none;\">{letter_esc}</span>"
            )
        } else {
            format!("<span class=\"tile-ch\">{letter_esc}</span>")
        };
        h.push_str(&format!(
            "<div class=\"tile\" data-tile=\"{u}\"><button class=\"tile-more\" type=\"button\" data-tile-menu=\"{u}\" data-tile-title=\"{l}\" title=\"More actions\">{more_svg}</button><span class=\"tile-ic\">{fav_html}</span><span class=\"tile-l\">{l}</span></div>"
        ));
    }
    if items.len() < 10 {
        let plus_svg = r#"<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>"#;
        h.push_str(&format!("<div class=\"tile tile-add\" id=\"ntp-add-tile\" title=\"Add shortcut\"><span class=\"tile-ic\">{plus_svg}</span><span class=\"tile-l\">Add shortcut</span></div>"));
    }
    h.push_str("</div>");
    h
}

pub fn start_html(
    incognito: bool,
    guest: bool,
    settings: &Settings,
    chrome_profiles: &[ChromeProfileInfo],
    sites: &[TopSite],
    pal: &ThemePalette,
) -> String {
    let private_mode = incognito || guest;
    let vars = pal.css_vars();
    let wallpaper_style = ntp_wallpaper_style(settings);
    let wallpaper_swatches_html = render_wallpaper_swatches(&settings.ntp_wallpaper_color);
    let part_pickers_html = render_part_color_pickers(settings, pal);
    let search_ph = html_escape(&format!(
        "Search {} or type a URL",
        crate::security::search_engine_name(&settings.search_url)
    ));
    let tiles_html = ntp_tiles_html(settings, sites, private_mode);
    let swatches_style = swatch_css();
    let part_color_style = part_color_css();
    let switches_css = switch_css();
    let swatches_html = render_color_swatches(&settings.theme_color, &pal.seed_hex);
    let light_on = if !pal.dark { " on" } else { "" };
    let dark_on = if pal.dark { " on" } else { "" };
    let bmbar_on = if settings.show_bookmarks_bar { " checked" } else { "" };
    let home_on = if settings.show_home_button { " checked" } else { "" };
    let vtabs_on = if settings.vertical_tabs { " checked" } else { "" };
    let hint = if guest {
        "Pages you view in this window won\u{2019}t appear in browser history and won\u{2019}t leave cookies or other traces when you close all open Guest windows. Downloaded files will still be preserved.".to_string()
    } else if incognito {
        "History, cookies, site data, and form entries are cleared when all Incognito windows close.".to_string()
    } else if let Some(dir) = settings.linked_chrome_profile.as_deref() {
        let label = chrome_profiles
            .iter()
            .find(|p| p.dir_name == dir)
            .map(|p| format!("{} ({})", p.display_name, p.dir_name))
            .unwrap_or_else(|| dir.to_string());
        format!(
            "Mirrored 1-to-1 with Chrome profile <b>{}</b>",
            html_escape(&label)
        )
    } else {
        String::new()
    };
    let inco_cards = if guest {
        r#"<div class="inco-grid">
    <div class="inco-card">
      <h3>What Guest mode isolates</h3>
      <ul><li>Existing profiles, bookmarks, passwords, and extensions are hidden</li><li>Session history and site cookies wipe automatically when Guest closes</li></ul>
    </div>
    <div class="inco-card">
      <h3>Still visible to external parties</h3>
      <ul><li>Websites you visit and accounts you sign into</li><li>Downloaded files remain in your Downloads folder</li></ul>
    </div>
  </div>"#
    } else if incognito {
        r#"<div class="inco-grid">
    <div class="inco-card">
      <h3>What stays private</h3>
      <ul><li>Your browsing history on this device</li><li>Cookies and site data after closing tabs</li><li>Information entered in forms</li></ul>
    </div>
    <div class="inco-card">
      <h3>Still visible to external parties</h3>
      <ul><li>Websites you visit and accounts you sign into</li><li>Your employer, school, or network administrator</li><li>Your internet service provider</li></ul>
    </div>
  </div>"#
    } else {
        ""
    };
    let logo_html = if guest {
        "<div class=\"inco-hero\"><div class=\"inco-ring\"><svg width=\"36\" height=\"36\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><circle cx=\"12\" cy=\"8.5\" r=\"4\"/><path d=\"M4.5 20a7.5 7.5 0 0 1 15 0\"/></svg></div><div class=\"wordmark\">You\u{2019}re browsing as a Guest</div></div>".to_string()
    } else if incognito {
        "<div class=\"inco-hero\"><div class=\"inco-ring\"><svg width=\"36\" height=\"36\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\"><path d=\"M3 11h18M7 11l1.5-5h7L17 11\"/><circle cx=\"8\" cy=\"16.5\" r=\"2.5\"/><circle cx=\"16\" cy=\"16.5\" r=\"2.5\"/><path d=\"M10.5 16.5h3\"/></svg></div><div class=\"wordmark\">You\u{2019}ve gone Incognito</div></div>".to_string()
    } else {
        format!("<div class=\"brand-hero\"><span class=\"brand-mark\">{BRAND_LOGO_SVG}</span><span class=\"wordmark\">rust-chrome</span></div>")
    };
    let title = if guest {
        "Guest"
    } else if incognito {
        "Incognito"
    } else {
        "New Tab"
    };
    let onboarding_card = if !private_mode
        && settings.linked_chrome_profile.is_none()
        && !settings.chrome_onboarding_done
        && !chrome_profiles.is_empty()
    {
        let mut opts = String::new();
        for p in chrome_profiles {
            let dir_esc = html_escape(&p.dir_name);
            let name_esc = html_escape(&p.display_name);
            let tag = if p.is_last_used { " (Last used)" } else { "" };
            let sel = if p.is_last_used { " selected" } else { "" };
            opts.push_str(&format!(
                "<option value=\"{dir_esc}\"{sel}>{name_esc} ({dir_esc}) &middot; {} ext{tag}</option>",
                p.extension_count
            ));
        }
        format!(
            r#"<div class="onboard" id="onboard">
    <div class="ob-top">
      <div class="ob-ic">{SVG_SYNC}</div>
      <div class="ob-head"><b>Bring your Chrome profile here</b><span>Mirrors theme, colors, search engine, bookmarks &amp; extensions 1-to-1 and keeps them synced.</span></div>
    </div>
    <div class="ob-row">
      <select id="ob-prof">{opts}</select>
      <button class="ob-btn pri" id="ob-link">Link &amp; Mirror</button>
      <button class="ob-btn" id="ob-new">New Profile</button>
      <button class="ob-btn ghost" id="ob-skip">Skip</button>
    </div>
  </div>"#
        )
    } else {
        String::new()
    };
    let customize_btn = if private_mode {
        String::new()
    } else {
        format!(
            r#"<div class="top-actions">
    <a class="top-link" href="https://mail.google.com">Gmail</a>
    <a class="top-link" href="https://www.google.com/imghp">Images</a>
    <button class="pill-btn" id="ntp-ext">Extensions</button>
    <button class="pill-btn pri" id="ntp-signin">Sign in</button>
  </div>
  <button class="cust-btn" id="cust-open">{SVG_EDIT}<span>Customize Chrome</span></button>
  <aside class="drawer" id="drawer">
    <div class="d-head">
      <h3>Customize Chrome</h3>
      <button class="d-close" id="cust-close">&times;</button>
    </div>
    <div class="d-sec">
      <div class="d-lbl">Appearance</div>
      <div class="mode-grid">
        <button class="mode-card{light_on}" data-mode="light"><div class="mc-prev mc-light"><span></span></div><div class="mc-lbl">{SVG_SUN}<span>Light</span></div></button>
        <button class="mode-card{dark_on}" data-mode="dark"><div class="mc-prev mc-dark"><span></span></div><div class="mc-lbl">{SVG_MOON}<span>Dark</span></div></button>
      </div>
    </div>
    <div class="d-sec">
      <div class="d-lbl">Color theme</div>
      {swatches_html}
    </div>
    <div class="d-sec">
      <div class="d-lbl">Tab &amp; toolbar colors</div>
      {part_pickers_html}
    </div>
    <div class="d-sec">
      <div class="d-lbl">Wallpaper</div>
      {wallpaper_swatches_html}
      <div style="display:flex;gap:6px;margin-top:9px;">
        <button class="reset-btn" id="wp-pick" style="flex:1;">{SVG_FOLDER}<span style="margin-left:5px;">From file</span></button>
        <button class="reset-btn" id="wp-clear" style="flex:1;">Remove</button>
      </div>
    </div>
    <div class="d-sec">
      <div class="d-lbl">Toolbar &amp; Tabs</div>
      <label class="d-tog"><span>Show bookmarks bar</span><input type="checkbox" class="rc-tog" id="d-bmbar"{bmbar_on}></label>
      <label class="d-tog"><span>Show home button</span><input type="checkbox" class="rc-tog" id="d-home"{home_on}></label>
      <label class="d-tog"><span>Vertical tabs</span><input type="checkbox" class="rc-tog" id="d-vtabs"{vtabs_on}></label>
    </div>
    <div class="d-sec">
      <div class="d-lbl">Shortcuts</div>
      <button class="reset-btn" id="sc-restore" style="width:100%;">Restore default shortcuts</button>
    </div>
    <button class="reset-btn" id="tc-reset">Reset to Default Chrome</button>
  </aside>
  <div class="sc-pop" id="tile-menu">
    <div class="sc-mi" id="tm-edit">Edit shortcut</div>
    <div class="sc-mi" id="tm-remove">Remove</div>
  </div>
  <div class="sc-modal" id="sc-modal">
    <div class="sc-card">
      <h3 id="sc-modal-title">Add shortcut</h3>
      <label class="sc-lbl">Name<input class="sc-inp" id="sc-name" placeholder="Name"></label>
      <label class="sc-lbl">URL<input class="sc-inp" id="sc-url" placeholder="https://example.com"></label>
      <div class="sc-acts">
        <button class="ob-btn" id="sc-cancel">Cancel</button>
        <button class="ob-btn pri" id="sc-done">Done</button>
      </div>
    </div>
  </div>"#
        )
    };
    let hint_html = if hint.is_empty() {
        String::new()
    } else {
        format!("<div class=\"hint\">{hint}</div>")
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>{title}</title><style>
  {vars}
  html,body {{ margin:0; min-height:100%; }}
  body {{
    display:flex; flex-direction:column; align-items:center; justify-content:center; gap:24px;
    background:var(--ntp-bg); color:var(--fg); font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    padding:48px 20px 64px; box-sizing:border-box; -webkit-font-smoothing:antialiased;
    {wallpaper_style}
  }}
  .brand-hero {{ display:flex; align-items:center; gap:13px; user-select:none; margin-bottom:2px; }}
  .brand-mark {{ width:42px; height:42px; display:inline-flex; flex:0 0 auto; filter:drop-shadow(0 2px 6px rgba(0,0,0,.14)); }}
  .brand-mark svg {{ width:100%; height:100%; display:block; }}
  .wordmark {{ font:500 34px system-ui,"Segoe UI",Roboto,Arial,sans-serif; letter-spacing:-0.8px; color:var(--fg); }}
  .inco-hero {{ display:flex; flex-direction:column; align-items:center; gap:14px; text-align:center; user-select:none; }}
  .inco-ring {{ width:72px; height:72px; border-radius:50%; background:var(--card); border:1px solid var(--bord); display:flex; align-items:center; justify-content:center; color:var(--fg); }}
  .inco-grid {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(240px,1fr)); gap:14px; width:min(620px,88vw); }}
  .inco-card {{ background:var(--card); border:1px solid var(--bord); border-radius:14px; padding:14px 18px; }}
  .inco-card h3 {{ margin:0 0 8px; font-size:13px; font-weight:600; color:var(--fg); }}
  .inco-card ul {{ margin:0; padding-left:18px; color:var(--fg2); font-size:12.5px; line-height:1.6; }}
  .search-wrap {{
    position:relative; width:min(580px,84vw); height:48px; border-radius:24px; border:1px solid var(--bord);
    background:var(--card); display:flex; align-items:center; padding:0 18px; gap:12px;
    box-shadow:0 2px 10px rgba(0,0,0,.07); transition:box-shadow .16s ease, border-color .16s ease;
  }}
  .search-wrap:focus-within {{ border-color:var(--accent); box-shadow:0 0 0 3px var(--accent-soft), 0 4px 16px rgba(0,0,0,.12); }}
  .search-wrap svg {{ color:var(--fg2); flex:0 0 auto; }}
  #q {{
    flex:1 1 auto; height:100%; border:0; background:transparent; color:var(--fg);
    font:15px system-ui,"Segoe UI",Roboto,Arial,sans-serif; outline:none;
  }}
  #q::placeholder {{ color:var(--fg2); }}
  .hint {{ color:var(--fg2); font-size:12px; text-align:center; max-width:560px; }}
  .tiles {{ display:grid; grid-template-columns:repeat(5,minmax(88px,1fr)); gap:8px; width:min(560px,88vw); margin-top:2px; }}
  @media (max-width:560px) {{ .tiles {{ grid-template-columns:repeat(3,minmax(88px,1fr)); }} }}
  .tile {{ position:relative; display:flex; flex-direction:column; align-items:center; gap:9px; padding:12px 6px; border-radius:14px; cursor:pointer; text-decoration:none; color:var(--fg); transition:background-color .12s ease; }}
  .tile:hover {{ background:var(--hover); }}
  .tile-more {{ position:absolute; top:5px; right:5px; width:24px; height:24px; border:0; border-radius:50%; background:transparent; color:var(--fg2); cursor:pointer; opacity:0; display:flex; align-items:center; justify-content:center; transition:opacity .12s ease, background-color .12s ease; }}
  .tile:hover .tile-more {{ opacity:.85; }}
  .tile-more:hover {{ background:var(--bord); color:var(--fg); opacity:1; }}
  .tile-ic {{ width:48px; height:48px; border-radius:50%; background:var(--card); border:1px solid var(--bord); display:flex; align-items:center; justify-content:center; font:600 18px system-ui,sans-serif; color:var(--accent); box-shadow:0 1px 3px rgba(0,0,0,.06); }}
  .tile-fav {{ width:24px; height:24px; border-radius:4px; object-fit:contain; }}
  .tile-add .tile-ic {{ color:var(--fg2); background:var(--omni); box-shadow:none; }}
  .tile-l {{ font-size:12px; color:var(--fg); max-width:96px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }}
  .cust-btn {{
    position:fixed; right:18px; bottom:18px; border:1px solid var(--bord); background:var(--card);
    color:var(--accent); border-radius:20px; padding:8px 16px; font:500 12.5px system-ui,sans-serif;
    cursor:pointer; box-shadow:0 2px 10px rgba(0,0,0,.14); display:inline-flex; align-items:center; gap:7px;
  }}
  .cust-btn:hover {{ background:var(--hover); }}
  .top-actions {{ position:fixed; top:14px; right:18px; display:flex; align-items:center; gap:14px; z-index:10; }}
  .top-link {{ color:var(--fg); text-decoration:none; font-size:13px; }}
  .top-link:hover {{ text-decoration:underline; }}
  .pill-btn {{
    border:1px solid var(--bord); background:var(--card); color:var(--fg); border-radius:18px;
    padding:7px 14px; font:500 12.5px system-ui,sans-serif; cursor:pointer;
  }}
  .pill-btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .pill-btn:hover {{ opacity:.92; }}
  .drawer {{
    position:fixed; top:12px; right:12px; bottom:12px; width:320px; background:var(--card);
    border:1px solid var(--bord); border-radius:16px; box-shadow:0 14px 36px rgba(0,0,0,.26);
    padding:18px; display:none; flex-direction:column; gap:18px; z-index:20; overflow:auto;
  }}
  .drawer.open {{ display:flex; }}
  .d-head {{ display:flex; align-items:center; justify-content:space-between; }}
  .d-head h3 {{ margin:0; font-size:16px; font-weight:600; }}
  .d-close {{ border:0; background:transparent; color:var(--fg2); font-size:20px; cursor:pointer; width:30px; height:30px; border-radius:50%; display:inline-flex; align-items:center; justify-content:center; }}
  .d-close:hover {{ background:var(--hover); color:var(--fg); }}
  .d-lbl {{ font-size:11px; font-weight:600; color:var(--fg2); margin-bottom:9px; text-transform:uppercase; letter-spacing:.5px; }}
  .d-tog {{ display:flex; align-items:center; justify-content:space-between; padding:7px 0; font-size:13px; cursor:pointer; }}
  {switches_css}
  .mode-grid {{ display:grid; grid-template-columns:1fr 1fr; gap:10px; }}
  .mode-card {{
    border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:12px;
    padding:8px; font:500 12.5px system-ui,sans-serif; cursor:pointer; display:flex; flex-direction:column; gap:7px; align-items:center;
  }}
  .mode-card.on {{ background:var(--accent-soft); border-color:var(--accent); color:var(--accent); font-weight:600; }}
  .mc-prev {{ width:100%; height:44px; border-radius:8px; border:1px solid var(--bord); position:relative; overflow:hidden; }}
  .mc-prev span {{ position:absolute; left:8px; right:8px; top:12px; bottom:0; border-radius:5px 5px 0 0; }}
  .mc-light {{ background:#dee1e6; }}
  .mc-light span {{ background:#ffffff; border-top:1px solid #dadce0; }}
  .mc-dark {{ background:#202124; }}
  .mc-dark span {{ background:#292a2d; border-top:1px solid #3c4043; }}
  .mc-lbl {{ display:inline-flex; align-items:center; gap:5px; }}
  .reset-btn {{
    margin-top:auto; border:1px solid var(--bord); background:var(--omni); color:var(--fg);
    border-radius:18px; padding:8px 14px; font:12.5px system-ui,sans-serif; cursor:pointer;
  }}
  .reset-btn:hover {{ background:var(--hover); }}
  .sc-pop {{
    position:fixed; display:none; min-width:148px; background:var(--card); border:1px solid var(--bord);
    border-radius:12px; box-shadow:0 8px 24px rgba(0,0,0,.22); padding:5px 0; z-index:25;
  }}
  .sc-pop.open {{ display:block; }}
  .sc-mi {{ padding:7px 14px; font-size:12.5px; cursor:pointer; }}
  .sc-mi:hover {{ background:var(--hover); }}
  .sc-modal {{
    position:fixed; inset:0; background:rgba(0,0,0,.42); display:none;
    align-items:center; justify-content:center; z-index:30;
  }}
  .sc-modal.open {{ display:flex; }}
  .sc-card {{
    width:min(380px,90vw); background:var(--card); border:1px solid var(--bord); border-radius:16px;
    padding:18px 20px; box-shadow:0 12px 32px rgba(0,0,0,.32); display:flex; flex-direction:column; gap:12px;
  }}
  .sc-card h3 {{ margin:0; font-size:16px; font-weight:500; }}
  .sc-lbl {{ display:flex; flex-direction:column; gap:5px; font-size:12px; color:var(--fg2); }}
  .sc-inp {{
    height:34px; border:1px solid var(--bord); border-radius:8px; background:var(--omni);
    color:var(--fg); padding:0 10px; font:13px system-ui,sans-serif; outline:none;
  }}
  .sc-inp:focus {{ border-color:var(--accent); }}
  .sc-acts {{ display:flex; justify-content:flex-end; gap:8px; margin-top:4px; }}
  .onboard {{
    width:min(580px,84vw); background:var(--card); border:1px solid var(--bord); border-radius:16px;
    padding:14px 16px; display:flex; flex-direction:column; gap:10px; box-shadow:0 4px 16px rgba(0,0,0,.1);
  }}
  .ob-top {{ display:flex; align-items:flex-start; gap:11px; }}
  .ob-ic {{ width:32px; height:32px; border-radius:9px; background:var(--accent-soft); color:var(--accent); display:flex; align-items:center; justify-content:center; flex:0 0 auto; }}
  .ob-head {{ display:flex; flex-direction:column; gap:2px; }}
  .ob-head span {{ color:var(--fg2); font-size:12px; line-height:1.4; }}
  .ob-row {{ display:flex; gap:8px; flex-wrap:wrap; align-items:center; }}
  .ob-row select {{ flex:1 1 210px; height:34px; border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:10px; padding:0 10px; font:12.5px system-ui,sans-serif; }}
  .ob-btn {{ border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:18px; padding:7px 14px; font:500 12px system-ui,sans-serif; cursor:pointer; }}
  .ob-btn:hover {{ background:var(--hover); }}
  .ob-btn.pri {{ background:var(--accent); border-color:var(--accent); color:var(--accent-fg); }}
  .ob-btn.ghost {{ border-color:transparent; background:transparent; color:var(--fg2); }}
   {swatches_style}
   {part_color_style}
 </style></head>
 <body>
   <div class="logo">{logo_html}</div>
  <form id="f" class="search-wrap">
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>
    <input id="q" autofocus spellcheck="false" autocomplete="off" placeholder="{search_ph}">
  </form>
  {tiles_html}
  {inco_cards}
  {hint_html}
  {onboarding_card}
  {customize_btn}
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  const q = document.getElementById('q');
  document.getElementById('f').addEventListener('submit', e => {{
    e.preventDefault();
    post({{ c: 'nav', u: q.value }});
  }});
  const tileMenu = document.getElementById('tile-menu');
  const scModal = document.getElementById('sc-modal');
  let activeTileMenu = null;
  let editOrigUrl = '';
  document.querySelectorAll('[data-tile]').forEach(t => {{
    t.onclick = (e) => {{
      if (e.target.closest('[data-tile-menu]')) return;
      post({{ c: 'nav', u: t.getAttribute('data-tile') }});
    }};
  }});
  document.querySelectorAll('[data-tile-menu]').forEach(b => {{
    b.onclick = (e) => {{
      e.stopPropagation();
      if (!tileMenu) return;
      const r = b.getBoundingClientRect();
      activeTileMenu = {{ url: b.getAttribute('data-tile-menu'), title: b.getAttribute('data-tile-title') || '' }};
      tileMenu.style.left = Math.min(Math.max(8, r.left - 110), window.innerWidth - 160) + 'px';
      tileMenu.style.top = (r.bottom + 4) + 'px';
      tileMenu.classList.add('open');
    }};
  }});
  document.addEventListener('click', (e) => {{
    if (tileMenu && !tileMenu.contains(e.target)) tileMenu.classList.remove('open');
  }});
  function openShortcutModal(title, url, orig) {{
    if (!scModal) return;
    editOrigUrl = orig || '';
    document.getElementById('sc-modal-title').textContent = orig ? 'Edit shortcut' : 'Add shortcut';
    document.getElementById('sc-name').value = title || '';
    document.getElementById('sc-url').value = url || '';
    scModal.classList.add('open');
    document.getElementById('sc-name').focus();
  }}
  const addTile = document.getElementById('ntp-add-tile');
  if (addTile) addTile.onclick = () => openShortcutModal('', '', '');
  const tmEdit = document.getElementById('tm-edit');
  if (tmEdit) tmEdit.onclick = () => {{
    if (tileMenu) tileMenu.classList.remove('open');
    if (activeTileMenu) openShortcutModal(activeTileMenu.title, activeTileMenu.url, activeTileMenu.url);
  }};
  const tmRemove = document.getElementById('tm-remove');
  if (tmRemove) tmRemove.onclick = () => {{
    if (tileMenu) tileMenu.classList.remove('open');
    if (activeTileMenu) post({{ c: 'ntp_remove_shortcut', u: activeTileMenu.url }});
  }};
  const scCancel = document.getElementById('sc-cancel');
  if (scCancel) scCancel.onclick = () => scModal.classList.remove('open');
  const scDone = document.getElementById('sc-done');
  if (scDone) scDone.onclick = () => {{
    const name = (document.getElementById('sc-name').value || '').trim();
    const url = (document.getElementById('sc-url').value || '').trim();
    if (!url) return;
    scModal.classList.remove('open');
    post({{ c: 'ntp_save_shortcut', s: editOrigUrl, name, u: url }});
  }};
  const drawer = document.getElementById('drawer');
  const openBtn = document.getElementById('cust-open');
  const closeBtn = document.getElementById('cust-close');
  if (openBtn && drawer) openBtn.onclick = () => drawer.classList.toggle('open');
  if (closeBtn && drawer) closeBtn.onclick = () => drawer.classList.remove('open');
  document.querySelectorAll('[data-mode]').forEach(b => {{
    b.onclick = () => post({{ c: 'set_theme', s: b.getAttribute('data-mode') }});
  }});
  document.querySelectorAll('[data-tc]').forEach(b => {{
    b.onclick = () => post({{ c: 'set_theme_color', s: b.getAttribute('data-tc') }});
  }});
   const tcCustom = document.getElementById('tc-custom');
   if (tcCustom) tcCustom.onchange = () => post({{ c: 'set_theme_color', s: tcCustom.value }});
   document.querySelectorAll('[data-wp]').forEach(b => {{
     b.onclick = () => post({{ c: 'ntp_wallpaper_color', s: b.getAttribute('data-wp') }});
   }});
   const wpCustom = document.getElementById('wp-custom');
   if (wpCustom) wpCustom.onchange = () => post({{ c: 'ntp_wallpaper_color', s: wpCustom.value }});
   const wpPick = document.getElementById('wp-pick');
   if (wpPick) wpPick.onclick = () => post({{ c: 'ntp_wallpaper_pick' }});
   const wpClear = document.getElementById('wp-clear');
   if (wpClear) wpClear.onclick = () => post({{ c: 'ntp_wallpaper_clear' }});
   document.querySelectorAll('[data-part]').forEach(inp => {{
     inp.onchange = () => post({{ c: 'set_theme_part', s: inp.getAttribute('data-part'), h: inp.value }});
   }});
   const pcReset = document.getElementById('pc-reset');
   if (pcReset) pcReset.onclick = () => {{
     post({{ c: 'set_theme_part', s: 'strip', h: '' }});
     post({{ c: 'set_theme_part', s: 'toolbar', h: '' }});
     post({{ c: 'set_theme_part', s: 'omnibox', h: '' }});
   }};
   const dBm = document.getElementById('d-bmbar');
   if (dBm) dBm.onchange = () => post({{ c: 'bookmarks_bar' }});
   const dHome = document.getElementById('d-home');
  if (dHome) dHome.onchange = () => post({{ c: 'show_home_btn' }});
  const dVt = document.getElementById('d-vtabs');
  if (dVt) dVt.onchange = () => post({{ c: 'vertical_tabs' }});
  const scRestore = document.getElementById('sc-restore');
  if (scRestore) scRestore.onclick = () => post({{ c: 'ntp_restore_shortcuts' }});
  const resetBtn = document.getElementById('tc-reset');
  if (resetBtn) resetBtn.onclick = () => post({{ c: 'set_theme_color', s: 'default' }});
  const signInBtn = document.getElementById('ntp-signin');
  if (signInBtn) signInBtn.onclick = () => post({{ c: 'nav', u: 'https://accounts.google.com' }});
  const extBtn = document.getElementById('ntp-ext');
  if (extBtn) extBtn.onclick = () => post({{ c: 'extensions' }});
  const obProf = document.getElementById('ob-prof');
  const obLink = document.getElementById('ob-link');
  const obNew = document.getElementById('ob-new');
  const obSkip = document.getElementById('ob-skip');
  if (obLink && obProf) obLink.onclick = () => post({{ c: 'link_chrome_profile', s: obProf.value, b: false }});
  if (obNew && obProf) obNew.onclick = () => post({{ c: 'link_chrome_profile', s: obProf.value, b: true }});
  if (obSkip) obSkip.onclick = () => post({{ c: 'skip_chrome_onboarding' }});
</script>
</body></html>"#,
    )
}

#[cfg(not(target_os = "windows"))]
pub const HOTKEY_JS: &str = r#"document.addEventListener('keydown', function(e){
    var k = (e.key || '').toLowerCase();
    var mod = e.ctrlKey && !e.shiftKey && !e.altKey;
    var send = function(x){ window.ipc.postMessage(JSON.stringify(x)); };
    if (mod && k === 'l') { e.preventDefault(); send({c:'key', k:'l'}); }
    else if (mod && k === 't') { e.preventDefault(); send({c:'key', k:'t'}); }
    else if (mod && k === 'w') { e.preventDefault(); send({c:'key', k:'w'}); }
    else if ((mod && k === 'r') || e.key === 'F5') { e.preventDefault(); send({c:'key', k:'r'}); }
    else if (e.ctrlKey && e.shiftKey && k === 'r') { e.preventDefault(); send({c:'reload_mode', i:1}); }
    else if (mod && k === 's') { e.preventDefault(); send({c:'save_page'}); }
    else if (mod && k === 'p') { e.preventDefault(); send({c:'print'}); }
    else if (mod && k === 'f') { e.preventDefault(); send({c:'find'}); }
    else if (mod && k === 'd') { e.preventDefault(); send({c:'bookmark'}); }
    else if (e.ctrlKey && e.shiftKey && k === 'd') { e.preventDefault(); send({c:'bookmark_all'}); }
    else if (mod && k === 'h') { e.preventDefault(); send({c:'history'}); }
    else if (mod && k === 'j') { e.preventDefault(); send({c:'downloads'}); }
    else if (e.ctrlKey && e.shiftKey && k === 'o') { e.preventDefault(); send({c:'bookmarks'}); }
    else if (e.ctrlKey && e.shiftKey && k === 't') { e.preventDefault(); send({c:'key', k:'reopen'}); }
    else if (e.ctrlKey && e.shiftKey && k === 'a') { e.preventDefault(); send({c:'key', k:'tab_search'}); }
    else if (mod && k === 'k') { e.preventDefault(); send({c:'key', k:'command_palette'}); }
    else if (e.ctrlKey && e.shiftKey && k === 'b') { e.preventDefault(); send({c:'key', k:'bookmarks_bar'}); }
    else if (e.ctrlKey && e.shiftKey && k === 'n') { e.preventDefault(); send({c:'incognito'}); }
    else if (mod && k === 'n') { e.preventDefault(); send({c:'new_window'}); }
    else if (e.ctrlKey && e.key === 'Tab') { e.preventDefault(); send({c:'key', k: e.shiftKey ? 'prev_tab' : 'next_tab'}); }
    else if (mod && k >= '1' && k <= '9') { e.preventDefault(); send({c:'key', k:'tab_' + k}); }
    else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); send({c:'key', k:'back'}); }
    else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); send({c:'key', k:'forward'}); }
    else if (mod && (k === '=' || k === '+')) { e.preventDefault(); send({c:'key', k:'zoom_in'}); }
    else if (mod && k === '-') { e.preventDefault(); send({c:'key', k:'zoom_out'}); }
    else if (mod && k === '0') { e.preventDefault(); send({c:'key', k:'zoom_reset'}); }
    else if (e.key === 'F11') { e.preventDefault(); send({c:'fullscreen'}); }
    else if (e.ctrlKey && e.shiftKey && e.key === 'Delete') { e.preventDefault(); send({c:'cleardata'}); }
    else if ((e.ctrlKey && e.shiftKey && k === 'i') || e.key === 'F12') { e.preventDefault(); send({c:'key', k:'devtools'}); }
    else if (e.shiftKey && !e.ctrlKey && !e.altKey && e.key === 'Escape') { e.preventDefault(); send({c:'tasks'}); }
  }, true);"#;

pub const HTTP_WARN_JS: &str = r#"(function(){
  if (location.protocol !== 'http:') return;
  function update(){
    var pw = document.querySelector('input[type=password]');
    var msg = pw
      ? '\u26A0 Not secure: this connection is unencrypted. Do not enter passwords or card details.'
      : '\u26A0 Not secure: this connection is unencrypted and can be intercepted or modified.';
    var d = document.getElementById('__rc_http_warn');
    if (!d) {
      d = document.createElement('div');
      d.id = '__rc_http_warn';
      d.style.cssText = 'position:fixed;top:0;left:0;right:0;z-index:2147483647;'
        + 'background:#c5221f;color:#fff;font:600 12px system-ui,sans-serif;'
        + 'padding:7px 14px;text-align:center;';
      (document.body || document.documentElement).appendChild(d);
    }
    if (d.textContent !== msg) d.textContent = msg;
  }
  function boot(){
    update();
    if (!window.__rc_http_mo && (document.body || document.documentElement)) {
      window.__rc_http_mo = new MutationObserver(function(muts){
        for (var i = 0; i < muts.length; i++) {
          var t = muts[i].target;
          if (t && t.id === '__rc_http_warn') continue;
          if (document.querySelector('input[type=password]')) { update(); break; }
        }
      });
      window.__rc_http_mo.observe(document.body || document.documentElement, {childList:true, subtree:true});
    }
  }
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot, {once:true});
  } else { boot(); }
})();"#;

pub fn find_bar_js(dark: bool, accent: &str) -> String {
    let (bg, border, fg, fg2, bad) = if dark {
        ("#292a2d", "#3c4043", "#e8eaed", "#9aa0a6", "#f28b82")
    } else {
        ("#ffffff", "#dadce0", "#202124", "#5f6368", "#c5221f")
    };
    let clean_accent = if accent.starts_with('#')
        && accent.len() == 7
        && accent[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        accent
    } else {
        "#1a73e8"
    };
    format!(
        r#"(function(){{
  var id='__rc_find';
  var stId='__rc_find_style';
  function clearHighlights(){{
    try{{ if(window.CSS&&CSS.highlights){{ CSS.highlights.delete('rc-find-all'); CSS.highlights.delete('rc-find-cur'); }} }}catch(e){{}}
    try{{ var s=window.getSelection(); if(s) s.removeAllRanges(); }}catch(e){{}}
  }}
  var ex=document.getElementById(id);
  if(ex){{
    var exq=ex.querySelector('#__rc_find_q');
    if(exq && document.activeElement!==exq){{ exq.focus(); exq.select(); return; }}
    ex.remove(); var stEl=document.getElementById(stId); if(stEl) stEl.remove(); clearHighlights(); return;
  }}
  if(!document.getElementById(stId)){{
    var st=document.createElement('style');
    st.id=stId;
    st.textContent='::highlight(rc-find-all){{background:rgba(255,213,79,.55);color:#000;}}::highlight(rc-find-cur){{background:#ff9632;color:#000;}}';
    (document.head||document.documentElement).appendChild(st);
  }}
  var d=document.createElement('div');
  d.id=id;
  d.innerHTML='<input id="__rc_find_q" placeholder="Find in page"><span id="__rc_find_cnt"></span><button type="button" id="__rc_find_case" title="Match case" aria-pressed="false">Aa</button><span id="__rc_find_sep"></span><span id="__rc_find_prev" title="Previous (Shift+Enter)">&#8593;</span><span id="__rc_find_next" title="Next (Enter)">&#8595;</span><span id="__rc_find_close" title="Close (Esc)">&#10005;</span>';
  d.style.cssText='position:fixed;top:10px;right:14px;z-index:2147483647;display:flex;gap:5px;align-items:center;background:{bg};border:1px solid {border};border-top:2px solid {clean_accent};border-radius:10px;padding:6px 10px;box-shadow:0 4px 14px rgba(0,0,0,.32);';
  document.documentElement.appendChild(d);
  var q=d.querySelector('#__rc_find_q');
  var cnt=d.querySelector('#__rc_find_cnt');
  var mcBtn=d.querySelector('#__rc_find_case');
  var sep=d.querySelector('#__rc_find_sep');
  q.style.cssText='border:0;outline:none;width:165px;background:transparent;color:{fg};font:13px system-ui,sans-serif;';
  cnt.style.cssText='color:{fg2};font:12px system-ui,sans-serif;min-width:44px;text-align:right;font-variant-numeric:tabular-nums;user-select:none;';
  sep.style.cssText='width:1px;height:16px;background:{border};margin:0 2px;';
  mcBtn.style.cssText='border:1px solid transparent;border-radius:5px;padding:1px 6px;background:transparent;color:{fg2};font:600 12px system-ui,sans-serif;cursor:pointer;';
  var step=d.querySelectorAll('#__rc_find_prev,#__rc_find_next,#__rc_find_close');
  for(var i=0;i<step.length;i++){{ step[i].style.cssText='cursor:pointer;padding:2px 6px;border-radius:4px;color:{fg2};user-select:none;'; }}
  var ranges=[]; var idx=-1; var matchCase=false;
  function setCount(txt, isMiss){{
    cnt.textContent=txt;
    cnt.style.color=isMiss?'{bad}':'{fg2}';
  }}
  function collectRanges(term){{
    ranges=[]; idx=-1;
    clearHighlights();
    if(!term){{ setCount('',false); return; }}
    var needle=matchCase?term:term.toLowerCase();
    var root=document.body||document.documentElement;
    if(!root){{ setCount('0/0',true); return; }}
    var tw=document.createTreeWalker(root,NodeFilter.SHOW_TEXT,{{
      acceptNode:function(n){{
        var p=n.parentElement;
        if(!p) return NodeFilter.FILTER_REJECT;
        var tag=p.tagName;
        if(tag==='SCRIPT'||tag==='STYLE'||tag==='NOSCRIPT'||tag==='TEXTAREA'||p.closest('#__rc_find')) return NodeFilter.FILTER_REJECT;
        var cs=getComputedStyle(p);
        if(cs&&(cs.display==='none'||cs.visibility==='hidden')) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      }}
    }});
    var node;
    while((node=tw.nextNode()) && ranges.length<2000){{
      var raw=node.nodeValue||'';
      var hay=matchCase?raw:raw.toLowerCase();
      var from=0;
      while(from<=hay.length-needle.length){{
        var pos=hay.indexOf(needle,from);
        if(pos<0) break;
        var r=document.createRange();
        r.setStart(node,pos);
        r.setEnd(node,pos+needle.length);
        ranges.push(r);
        from=pos+needle.length;
        if(ranges.length>=2000) break;
      }}
    }}
    if(ranges.length>0){{
      idx=0;
      paintCurrent(false);
    }} else {{
      setCount('0/0',true);
    }}
  }}
  function paintCurrent(back){{
    if(!ranges.length){{ setCount(q.value?'0/0':'',!!q.value); clearHighlights(); return; }}
    setCount((idx+1)+'/'+ranges.length,false);
    var r=ranges[idx];
    if(window.CSS&&CSS.highlights){{
      try{{
        CSS.highlights.set('rc-find-all',new Highlight(...ranges));
        CSS.highlights.set('rc-find-cur',new Highlight(r));
      }}catch(e){{}}
    }} else if(q.value){{
      window.find(q.value,matchCase,!!back,true);
    }}
    try{{
      var s=window.getSelection();
      if(s){{ s.removeAllRanges(); s.addRange(r); }}
      var el=r.startContainer.nodeType===3?r.startContainer.parentElement:r.startContainer;
      if(el&&el.scrollIntoView) el.scrollIntoView({{block:'center',inline:'nearest',behavior:'smooth'}});
    }}catch(e){{}}
  }}
  function go(back){{
    if(!q.value){{ setCount('',false); clearHighlights(); return; }}
    if(!ranges.length){{ collectRanges(q.value); return; }}
    idx=back?(idx-1+ranges.length)%ranges.length:(idx+1)%ranges.length;
    paintCurrent(back);
  }}
  function closeFind(){{ d.remove(); var stEl=document.getElementById(stId); if(stEl) stEl.remove(); clearHighlights(); }}
  mcBtn.onclick=function(){{
    matchCase=!matchCase;
    mcBtn.setAttribute('aria-pressed', matchCase?'true':'false');
    mcBtn.style.borderColor=matchCase?'{clean_accent}':'transparent';
    mcBtn.style.color=matchCase?'{clean_accent}':'{fg2}';
    collectRanges(q.value);
    q.focus();
  }};
  q.addEventListener('input',function(){{ collectRanges(q.value); }});
  d.querySelector('#__rc_find_next').onclick=function(){{go(false);}};
  d.querySelector('#__rc_find_prev').onclick=function(){{go(true);}};
  d.querySelector('#__rc_find_close').onclick=closeFind;
  q.addEventListener('keydown',function(e){{ if(e.key==='Enter'){{e.preventDefault(); go(e.shiftKey);}} if(e.key==='Escape'){{e.preventDefault(); closeFind();}} }});
  q.focus(); q.select();
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_protocol_url_roundtrip() {
        let wv = to_webview_url("rustchrome://history").unwrap();
        assert_eq!(wv, "https://rustchrome.localhost/history");
        assert!(is_internal_webview_url(&wv));
        assert_eq!(from_webview_url(&wv).as_deref(), Some("rustchrome://history"));

        let warn = to_webview_url("rustchrome://warning?token=abc123").unwrap();
        assert_eq!(warn, "https://rustchrome.localhost/warning?token=abc123");
        assert_eq!(
            from_webview_url(&warn).as_deref(),
            Some("rustchrome://warning?token=abc123")
        );
    }

    #[test]
    fn rejects_spoofed_internal_urls() {
        assert!(!is_internal_webview_url("http://rustchrome.localhost/newtab"));
        assert!(!is_internal_webview_url("https://rustchrome.localhost.evil.com/newtab"));
        assert!(!is_internal_webview_url("about:blank"));
    }

    #[test]
    fn warning_html_escapes_xss_payloads() {
        let pal = compute_palette("dark", "teal", false);
        let t = Threat {
            fake: true,
            reason: "bad <img src=x onerror=alert(1)>".into(),
            suggested: Some("https://google.com".into()),
        };
        let html = warning_html("https://evil.com/<script>alert(1)</script>", &t, "tok1", &pal);
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<img src=x"));
        assert!(html.contains("color-scheme:dark"));
    }

    #[test]
    fn downloads_html_escapes_and_guards_executables() {
        let pal = compute_palette("light", "default", false);
        let items = vec![
            DownloadEntry {
                id: 1,
                url: "https://example.com/<bad>.exe".into(),
                filename: "<evil>.exe".into(),
                path: "C:\\Downloads\\evil.exe".into(),
                status: DownloadStatus::Completed,
                dangerous: true,
                danger_kept: false,
                bytes_received: 512,
                total_bytes: 512,
                paused: false,
                speed_bps: 0,
            },
            DownloadEntry {
                id: 2,
                url: "https://example.com/doc.pdf".into(),
                filename: "doc.pdf".into(),
                path: "C:\\Downloads\\doc.pdf".into(),
                status: DownloadStatus::Completed,
                dangerous: false,
                danger_kept: false,
                bytes_received: 1024,
                total_bytes: 1024,
                paused: false,
                speed_bps: 0,
            },
        ];
        let html = downloads_html(&items, &pal);
        assert!(!html.contains("<evil>.exe"));
        assert!(html.contains("&lt;evil&gt;.exe"));
        assert!(!html.contains(r#"data-open="1""#));
        assert!(html.contains(r#"data-rev="1""#));
        assert!(html.contains(r#"data-open="2""#));
        assert!(html.contains("window.updateDownloads"));
    }

    #[test]
    fn downloads_page_uses_chrome_copy() {
        let pal = compute_palette("light", "default", false);
        let html = downloads_html(&[], &pal);
        assert!(html.contains("Files you download appear here"));
        assert!(html.contains("Search download history"));
        assert!(html.contains("Clear all"));
        let items = vec![DownloadEntry {
            id: 7,
            url: "https://example.com/a.zip".into(),
            filename: "a.zip".into(),
            path: "C:\\Downloads\\a.zip".into(),
            status: DownloadStatus::Completed,
            dangerous: false,
            danger_kept: false,
            bytes_received: 10,
            total_bytes: 10,
            paused: false,
            speed_bps: 0,
        }];
        let html = downloads_html(&items, &pal);
        assert!(html.contains(">Show in folder<"));
        assert!(html.contains(">Open<"));
        assert!(!html.contains(">Folder<"));
    }

    #[test]
    fn extensions_and_settings_html_escape_fields() {
        let pal = compute_palette("dark", "purple", false);
        let exts = vec![ExtensionRecord {
            id: "ext1".into(),
            name: "<script>Ext</script>".into(),
            version: "1.0".into(),
            description: "Desc <b>ok</b>".into(),
            manifest_version: 3,
            path: "C:\\ext".into(),
            popup_path: Some("popup.html".into()),
            options_path: Some("options.html".into()),
            enabled: true,
            source: Some("Chrome (<Work>)".into()),
            chrome_id: None,
            ram_impact: "all_sites".into(),
            pinned: true,
        }];
        let profs = vec![ChromeProfileInfo {
            dir_name: "Profile 1".into(),
            display_name: "<User>".into(),
            extension_count: 3,
            is_last_used: true,
        }];
        let html = extensions_html(&exts, &profs, false, "Loaded <ok>", &pal);
        assert!(html.contains("Unpin from toolbar"));
        assert!(!html.contains("<script>Ext</script>"));
        assert!(html.contains("&lt;script&gt;Ext&lt;/script&gt;"));
        assert!(html.contains("Chrome (&lt;Work&gt;)"));
        assert!(html.contains("&lt;User&gt; (Profile 1)"));
        assert!(html.contains(r#"data-open-page="popup.html""#));
        assert!(html.contains(r#"data-open-page="options.html""#));
        assert!(html.contains("Loaded &lt;ok&gt;"));
        assert!(html.contains("color-scheme:dark"));

        let s_html = settings_html(
            &Settings::default(),
            false,
            true,
            &profs,
            "Synced <ok>",
            &SafetyCheckReport {
                engine_version: "Chromium/158.0".into(),
                ..Default::default()
            },
            &pal,
            &[],
        );
        assert!(s_html.contains("rustchrome://settings"));
        assert!(s_html.contains("s-search-preset"));
        assert!(s_html.contains("s-hw"));
        assert!(s_html.contains("s-pw"));
        assert!(s_html.contains("s-auto-sync"));
        assert!(s_html.contains("Synced &lt;ok&gt;"));
        assert!(s_html.contains("tc-custom"));
        assert!(!s_html.contains("Restart rust-chrome"));

        let mut perm_settings = Settings::default();
        perm_settings.permissions.insert(
            "meet.example".into(),
            crate::storage::SitePermissions {
                camera: crate::storage::PermissionState::Allow,
                microphone: crate::storage::PermissionState::Block,
                ..Default::default()
            },
        );
        let p_html = settings_html(
            &perm_settings,
            false,
            true,
            &profs,
            "",
            &SafetyCheckReport {
                engine_version: "Chromium/158.0".into(),
                ..Default::default()
            },
            &pal,
            &[],
        );
        assert!(p_html.contains("Permissions &amp; Site Settings"));
        assert!(p_html.contains("meet.example"));
        assert!(p_html.contains("Reset permissions"));
        assert!(p_html.contains("Ask (default)"));
        assert!(p_html.contains("On startup"));
        assert!(p_html.contains("Open the new tab page"));
        assert!(p_html.contains("Continue where you left off"));
        assert!(p_html.contains("Open a specific page or set of pages"));
        assert!(p_html.contains("Show home button"));
        assert!(p_html.contains("Page zoom"));
        assert!(p_html.contains("Yahoo"));
        assert!(p_html.contains("Ask where to save each file before downloading"));
        assert!(p_html.contains("Show downloads when they're done"));
        assert!(p_html.contains("Languages"));
        assert!(p_html.contains("Send Global Privacy Control (Sec-GPC: 1)"));
        assert!(p_html.contains("Autofill and passwords"));
        assert!(p_html.contains("Customize fonts"));
        assert!(p_html.contains("Manage search engines and site search"));
        assert!(p_html.contains("Always use secure connections (HTTPS-First Mode)"));
        assert!(p_html.contains("Third-party cookies"));
        assert!(p_html.contains("JavaScript"));
        assert!(p_html.contains("Pop-ups &amp; redirects"));
        assert!(p_html.contains("Import filter list (.txt / hosts)"));
        assert!(p_html.contains("Memory Saver"));
        assert!(p_html.contains("Always keep these sites active"));
        assert!(p_html.contains("Default browser"));
        assert!(p_html.contains("Accessibility"));
        assert!(p_html.contains("System"));
        assert!(p_html.contains("Reset settings"));
        assert!(p_html.contains("About rust-chrome"));
        assert!(p_html.contains("Chromium/158.0"));

        let tm = tasks_html(
            &[
                TaskTabEntry {
                    id: 1,
                    title: "Sleeping Site".into(),
                    url: "https://example.org/".into(),
                    active: false,
                    pinned: false,
                    audible: false,
                    loading: false,
                    sleeping: true,
                    mem_kb: None,
                    is_split: false,
                    group_name: "Research".into(),
                },
                TaskTabEntry {
                    id: 2,
                    title: "Active Tab".into(),
                    url: "https://rust-lang.org/".into(),
                    active: true,
                    pinned: false,
                    audible: false,
                    loading: false,
                    sleeping: false,
                    mem_kb: Some(46_080),
                    is_split: true,
                    group_name: String::new(),
                },
            ],
            &[],
            &[("rust-chrome.exe (Browser Shell)".into(), 100, 12_288)],
            &pal,
        );
        assert!(tm.contains("Task Manager"));
        assert!(tm.contains("Sleeping (~0 MB WebView)"));
        assert!(tm.contains("45.0 MB"));
        assert!(tm.contains("Research"));
        assert!(tm.contains("Split"));
        assert!(tm.contains("Wake"));

        let pw_page = passwords_html(
            &[SavedCredential {
                id: 1,
                origin: "https://github.com".into(),
                name: "GitHub".into(),
                username: "alice".into(),
                password: "secret".into(),
                note: String::new(),
                created_at: 1,
                updated_at: 1,
            }],
            false,
            None,
            "Imported 1 account",
            &pal,
        );
        assert!(pw_page.contains("Password Manager"));
        assert!(pw_page.contains("Encrypted with Windows DPAPI"));
        assert!(pw_page.contains("GitHub"));
        assert!(pw_page.contains("Scan Downloads"));
        assert!(pw_page.contains("Imported 1 account"));

        let broken_settings = Settings {
            adblock: false,
            https_first: false,
            ..Settings::default()
        };
        let safety_rep = compute_safety_check(&broken_settings, &[], &[], "Chromium/158.0");
        assert!(!safety_rep.protections_ok);
        let sc_html = settings_html(
            &broken_settings,
            false,
            true,
            &profs,
            "",
            &safety_rep,
            &pal,
            &[],
        );
        assert!(sc_html.contains("Safety check"));
        assert!(sc_html.contains("Turn on protections"));

        let fjs = find_bar_js(true, "#1a73e8");
        assert!(fjs.contains("__rc_find_case"));
        assert!(fjs.contains("Match case"));
        assert!(fjs.contains("aria-pressed"));

        let s_restart = settings_html(
            &Settings {
                hardware_acceleration: false,
                ..Settings::default()
            },
            false,
            true,
            &profs,
            "",
            &SafetyCheckReport {
                engine_version: "Chromium/158.0".into(),
                ..Default::default()
            },
            &pal,
            &[],
        );
        assert!(s_restart.contains("Restart rust-chrome"));

        let ntp = start_html(
            false,
            false,
            &Settings {
                theme_color: "purple".into(),
                search_url: "https://www.bing.com/search?q={}".into(),
                ..Settings::default()
            },
            &profs,
            &[],
            &pal,
        );
        let guest_ntp = start_html(true, true, &Settings::default(), &profs, &[], &pal);
        assert!(guest_ntp.contains("You\u{2019}re browsing as a Guest"));
        assert!(!guest_ntp.contains("Customize Chrome"));
        assert!(ntp.contains("Search Bing or type a URL"));
        assert!(ntp.contains("Customize Chrome"));
        assert!(ntp.contains("Bring your Chrome profile here"));
        assert!(ntp.contains("color-scheme:dark"));
        assert!(ntp.contains("data-tile=\"https://www.google.com\""), "default NTP tiles render on a fresh profile");
        assert!(ntp.contains("Gmail"));
        assert!(ntp.contains("Images"));
        assert!(ntp.contains("Add shortcut"));
        assert!(ntp.contains("Restore default shortcuts"));
        assert!(ntp.contains("data-part=\"strip\""), "part color pickers render on NTP");
        assert!(ntp.contains("data-wp=\"#202124\""), "wallpaper swatches render on NTP");
        assert!(ntp.contains("ntp_wallpaper_pick"), "wallpaper picker wired on NTP");
        assert!(!ntp.contains("background-image:url(\"data:"), "no wallpaper by default");

        let wp = start_html(
            false,
            false,
            &Settings {
                ntp_wallpaper_color: "#0b3d2e".into(),
                ..Settings::default()
            },
            &profs,
            &[],
            &pal,
        );
        assert!(wp.contains("background-color:#0b3d2e;"), "wallpaper color applied to NTP body");

        let err = error_html(
            "https://bad.</script><script>alert(1)</script>.test/",
            "DNS error: host name could not be resolved (ERR_NAME_NOT_RESOLVED)",
            &pal,
        );
        assert!(!err.contains("</script><script>"));
        assert!(!err.contains("<script>alert(1)</script>"));
        assert!(err.contains("&lt;/script&gt;"));
        assert!(err.contains("ERR_NAME_NOT_RESOLVED"));
        assert!(err.contains("can\u{2019}t be reached"));
        assert!(err.contains("Details"));
        assert!(err.contains("typo in"));
    }

    #[test]
    fn error_copy_classifies_chrome_net_errors() {
        let check = |url: &str, reason: &str, title: &str| {
            let c = error_copy(url, reason);
            assert_eq!(c.title, title, "reason: {reason}");
        };
        check(
            "https://asdf.invalid/",
            "Connection timed out (ERR_CONNECTION_TIMED_OUT)",
            "This site can\u{2019}t be reached",
        );
        check(
            "https://x.example/",
            "Connection refused or cannot connect (ERR_CONNECTION_REFUSED)",
            "This site can\u{2019}t be reached",
        );
        check(
            "https://x.example/",
            "No internet / network disconnected (ERR_INTERNET_DISCONNECTED)",
            "No internet connection",
        );
        check(
            "https://x.example/",
            "Invalid HTTP response from server (ERR_INVALID_RESPONSE)",
            "This page isn\u{2019}t working",
        );
        let crash = error_copy("https://x.example/", "Renderer process crashed (ERR_PROCESS_FAILED: 2)");
        assert_eq!(crash.title, "Aw, Snap!");
        assert!(crash.message.contains("Something went wrong"));
        assert!(crash.code.starts_with("ERR_PROCESS_FAILED"));
        let cert = error_copy(
            "https://phishing.test/",
            "Your connection is not private: invalid or expired SSL certificate",
        );
        assert_eq!(cert.title, "Your connection is not private");
        assert!(cert.message.contains("steal your information"));
        assert!(cert.code.is_empty(), "cert reason string carries no ERR_ code");
        assert!(!cert.message.contains("<script>"));
    }

    #[test]
    fn history_and_bookmarks_pages_render_chrome_manager_controls() {
        let pal = compute_palette("light", "default", false);
        let now = crate::storage::unix_now_secs();
        let hist = vec![
            crate::storage::HistoryEntry {
                title: "Yesterday Item".into(),
                url: "https://example.org/y".into(),
                visited_at: now.saturating_sub(86_400),
                group: Some(crate::storage::TabGroup {
                    name: "Research".into(),
                    color: 1,
                }),
            },
            crate::storage::HistoryEntry {
                title: "<script>Today</script>".into(),
                url: "https://example.com/today".into(),
                visited_at: now.saturating_sub(60),
                group: None,
            },
        ];
        let cgroups = vec![crate::storage::ClosedGroup {
            group: crate::storage::TabGroup {
                name: "WorkTabs".into(),
                color: 4,
            },
            tabs: vec![crate::storage::SessionTab {
                url: "https://docs.rs/".into(),
                title: "Docs.rs".into(),
                pinned: false,
                group: None,
            }],
            closed_at: now,
            is_window: false,
        }];
        let h_html = history_html(&hist, &[], &cgroups, &pal);
        assert!(h_html.contains("Search history"));
        assert!(h_html.contains("Delete browsing data"));
        assert!(h_html.contains("By date"));
        assert!(h_html.contains("By group"));
        assert!(h_html.contains("WorkTabs"));
        assert!(h_html.contains("Restore group"));
        assert!(h_html.contains("Research"));
        assert!(h_html.contains("Open group"));
        assert!(h_html.contains("Newest first"));
        assert!(h_html.contains("Oldest first"));
        assert!(h_html.contains("Today"));
        assert!(h_html.contains("Yesterday"));
        assert!(h_html.contains("Previous"));
        assert!(h_html.contains("Next"));
        assert!(!h_html.contains("<script>Today</script>"));
        assert!(h_html.contains("&lt;script&gt;Today&lt;/script&gt;"));

        let bms = vec![crate::storage::Bookmark {
            title: "Docs".into(),
            url: "https://docs.rs/".into(),
            folder: "Rust".into(),
        }];
        let b_html = bookmarks_html(&bms, &["EmptyFolder".into()], &pal);
        assert!(b_html.contains("Bookmark manager"));
        assert!(b_html.contains("Search bookmarks"));
        assert!(b_html.contains("Add folder"));
        assert!(b_html.contains("Sort by name"));
        assert!(b_html.contains("Import bookmarks"));
        assert!(b_html.contains("EmptyFolder"));
        assert!(b_html.contains("Rust"));
        assert!(b_html.contains("Rename"));
        assert!(b_html.contains("Delete"));
        assert!(b_html.contains("data-edit-url="));
        assert!(b_html.contains("rc_bm_folder"));
        assert!(b_html.contains("bm-export-html"));
        assert!(b_html.contains("bm-import-html"));
        let r_html = reader_html(
            Some(&ReaderArticle {
                title: "<Article>".into(),
                url: "https://example.com/post".into(),
                blocks: vec!["## Sub <h>".into(), "> Quote".into(), "Body & text".into()],
            }),
            &pal,
        );
        assert!(!r_html.contains("<Article>"));
        assert!(r_html.contains("&lt;Article&gt;"));
        assert!(r_html.contains("<h2>Sub &lt;h&gt;</h2>"));
        assert!(r_html.contains("<blockquote>Quote</blockquote>"));
    }

    #[test]
    fn shortcuts_and_help_pages_cover_all_registered_hotkeys() {
        let pal = compute_palette("light", "default", false);
        let mut s = Settings::default();
        s.custom_shortcuts.insert("sleep_tab".into(), "Ctrl+Shift+M".into());
        let sc = shortcuts_html(&s, &pal);
        assert!(sc.contains("Customize shortcuts"));
        assert!(sc.contains("data-sc-rebind=\"sleep_tab\""));
        assert!(sc.contains(">M<"));
        for k in [
            ">T<",
            ">W<",
            ">A<",
            ">K<",
            ">B<",
            ">N<",
            ">Tab<",
            ">1<",
            ">9<",
            ">L<",
            ">Enter<",
            ">R<",
            ">F5<",
            ">Left<",
            ">Right<",
            ">Mouse MB4<",
            ">Mouse MB5<",
            ">Middle-click (MB3)<",
            ">H<",
            ">J<",
            ">S<",
            ">D<",
            ">O<",
            ">P<",
            ">F<",
            ">F11<",
            ">Del<",
            ">F12<",
            ">I<",
            ">Esc<",
        ] {
            assert!(sc.contains(k), "shortcuts_html missing hotkey badge {k}");
        }
        let help = help_html(&pal);
        assert!(help.contains("Ctrl+Shift+A"));
        assert!(help.contains("Ctrl+Shift+D"));
        assert!(help.contains("Ctrl+S"));
        assert!(help.contains("Ctrl+J"));
        let find = find_bar_js(true, "#1a73e8");
        assert!(find.contains("__rc_find_cnt"));
        assert!(find.contains("rc-find-cur"));
    }

    #[test]
    fn profile_picker_html_renders_cards_and_escapes_names() {
        let pal = compute_palette("dark", "blue", false);
        let profs = vec![
            Profile {
                name: "Work".into(),
                incognito: false,
            },
            Profile {
                name: "<script>xss</script>".into(),
                incognito: false,
            },
        ];
        let html = profile_picker_html(&profs, "Work", true, &pal);
        assert!(html.contains("Who&#8217;s using rust-chrome?"));
        assert!(html.contains("data-prof=\"Work\""));
        assert!(html.contains("Last used"));
        assert!(!html.contains("<script>xss</script>"));
        assert!(html.contains("&lt;script&gt;xss&lt;/script&gt;"));
    }

    #[test]
    fn history_html_renders_favicons_and_multiple_collapsible_groups() {
        let pal = compute_palette("light", "blue", false);
        let g1 = crate::storage::TabGroup {
            name: "Work".into(),
            color: 1,
        };
        let g2 = crate::storage::TabGroup {
            name: "Docs".into(),
            color: 4,
        };
        let g3 = crate::storage::TabGroup {
            name: "Media".into(),
            color: 2,
        };
        let entries = vec![
            HistoryEntry {
                title: "GitHub".into(),
                url: "https://github.com/jearemy1/rust-chrome".into(),
                visited_at: 1_700_000_000,
                group: Some(g1),
            },
            HistoryEntry {
                title: "Rust Docs".into(),
                url: "https://docs.rs/wry".into(),
                visited_at: 1_700_000_010,
                group: Some(g2),
            },
            HistoryEntry {
                title: "YouTube".into(),
                url: "https://www.youtube.com/".into(),
                visited_at: 1_700_000_020,
                group: Some(g3),
            },
        ];
        let html = history_html(&entries, &[], &[], &pal);
        assert!(html.contains("https://www.google.com/s2/favicons?domain=github.com&sz=32"));
        assert!(html.contains("h-fav-ch"));
        assert!(html.contains("By group (3)"));
        assert!(html.contains("3 tab groups in history"));
        assert!(html.contains("h-grp-toggle-all"));
        assert!(html.contains("data-grp-toggle"));
        assert!(html.contains("1 sites &middot; 1 visits"));
        assert!(html.contains("h-grp-card collapsed"));
    }

    #[test]
    fn human_age_reads_naturally() {
        use std::time::Duration;
        assert_eq!(human_age(Duration::from_secs(5)), "just now");
        assert_eq!(human_age(Duration::from_secs(60)), "1 minute ago");
        assert_eq!(human_age(Duration::from_secs(150)), "2 minutes ago");
        assert_eq!(human_age(Duration::from_secs(3 * 3_600)), "3 hours ago");
        assert_eq!(human_age(Duration::from_secs(47 * 3_600)), "47 hours ago");
        assert_eq!(human_age(Duration::from_secs(2 * 86_400)), "2 days ago");
    }

    #[test]
    fn settings_page_lists_feeds_and_the_auto_update_switch() {
        let feeds = [
            crate::browser::FeedStatus { label: "EasyList", host: "easylist.to".into(), updated: Some(std::time::SystemTime::now()) },
            crate::browser::FeedStatus { label: "uBlock <filters>", host: "ublockorigin.github.io".into(), updated: None },
        ];
        let mut s = Settings::default();
        assert!(s.auto_update_filter_lists, "auto-update is on by default");
        let pal = compute_palette("light", "default", false);
        let html = settings_html(&s, false, true, &[], "", &SafetyCheckReport::default(), &pal, &feeds);
        assert!(html.contains("id=\"s-feed-auto\" checked"));
        assert!(html.contains("EasyList") && html.contains("updated just now"));
        assert!(html.contains("uBlock &lt;filters&gt;") && html.contains("not downloaded yet"));
        assert!(html.contains("toggle_filter_auto_update") && html.contains("update_filter_lists"));
        s.auto_update_filter_lists = false;
        let off = settings_html(&s, false, true, &[], "", &SafetyCheckReport::default(), &pal, &feeds);
        assert!(!off.contains("id=\"s-feed-auto\" checked"));
    }
}
