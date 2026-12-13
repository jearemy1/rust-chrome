use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::security::{host_of, html_escape, safe_title, sanitize_bookmark_url, sanitize_search_url};

pub const MAX_PROFILES: usize = 16;
pub const MAX_ADDRESSES: usize = 20;
pub const MAX_SITE_SEARCHES: usize = 30;
pub const MAX_READING_LIST: usize = 200;
pub const MAX_SAVED_GROUPS: usize = 32;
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

fn default_theme_color() -> String {
    "default".into()
}

fn default_language() -> String {
    "en-US".into()
}

fn default_sleep_timeout() -> u64 {
    900
}

fn default_doh_provider() -> String {
    "cloudflare".into()
}

fn default_font_size() -> u8 {
    16
}

fn default_font_standard() -> String {
    "Segoe UI".into()
}

fn default_font_serif() -> String {
    "Times New Roman".into()
}

fn default_font_sans() -> String {
    "Arial".into()
}

fn default_font_mono() -> String {
    "Consolas".into()
}

fn default_side_panel_tab() -> String {
    "reading".into()
}

pub fn sanitize_side_panel_tab(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bookmarks" | "history" | "reading" => raw.trim().to_ascii_lowercase(),
        _ => "reading".into(),
    }
}

fn default_cookie_mode() -> String {
    "block_incognito".into()
}

pub fn sanitize_font_size(sz: u8) -> u8 {
    sz.clamp(9, 36)
}

pub fn sanitize_min_font_size(sz: u8) -> u8 {
    sz.min(24)
}

pub fn sanitize_font_family(raw: &str, fallback: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-')
        .take(48)
        .collect();
    if clean.trim().is_empty() {
        fallback.to_string()
    } else {
        clean.trim().to_string()
    }
}

pub fn sanitize_cookie_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "allow" => "allow".into(),
        "block_all" => "block_all".into(),
        _ => "block_incognito".into(),
    }
}

pub fn sanitize_site_keyword(raw: &str) -> String {
    let stripped = raw.trim().trim_start_matches('@');
    stripped
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
        .take(24)
        .collect::<String>()
        .to_ascii_lowercase()
}

pub fn resolve_site_search_query(sites: &[SiteSearchEntry], raw_input: &str) -> Option<String> {
    let trimmed = raw_input.trim();
    let (kw_raw, query) = trimmed.split_once(char::is_whitespace)?;
    let q = query.trim();
    if q.is_empty() {
        return None;
    }
    let kw = sanitize_site_keyword(kw_raw);
    if kw.is_empty() {
        return None;
    }
    // Require `@keyword query` or exact shortcut match from user's configured site searches.
    if !kw_raw.starts_with('@') {
        return None;
    }
    let entry = sites.iter().find(|s| s.keyword == kw)?;
    Some(crate::security::search_url_with(&entry.url_template, q))
}

pub fn upgrade_http_if_https_first(url: &str, https_first: bool) -> String {
    if !https_first {
        return url.to_string();
    }
    let Ok(mut parsed) = url::Url::parse(url) else {
        return url.to_string();
    };
    if parsed.scheme() != "http" {
        return url.to_string();
    }
    let host = parsed.host_str().unwrap_or("");
    if host.is_empty()
        || host == "localhost"
        || host == "127.0.0.1"
        || host == "[::1]"
        || host == "rustchrome.localhost"
    {
        return url.to_string();
    }
    let _ = parsed.set_scheme("https");
    parsed.to_string()
}

pub fn sanitize_doh_provider(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "google" => "google".into(),
        "quad9" => "quad9".into(),
        "automatic" => "automatic".into(),
        _ => "cloudflare".into(),
    }
}

pub fn doh_mode_and_template(enabled: bool, provider: &str) -> (&'static str, &'static str) {
    if !enabled {
        return ("off", "");
    }
    match sanitize_doh_provider(provider).as_str() {
        "google" => ("secure", "https://dns.google/dns-query{?dns}"),
        "quad9" => ("secure", "https://dns.quad9.net/dns-query"),
        "automatic" => ("automatic", "https://cloudflare-dns.com/dns-query"),
        _ => ("secure", "https://cloudflare-dns.com/dns-query"),
    }
}

pub fn sanitize_sleep_timeout(secs: u64) -> u64 {
    match secs {
        0 => 0,
        1..=300 => 300,
        301..=900 => 900,
        _ => 1800,
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StartupMode {
    NewTab,
    Continue,
    Specific,
}

impl StartupMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "new_tab" | "newtab" => Some(Self::NewTab),
            "continue" | "restore" => Some(Self::Continue),
            "specific" | "pages" => Some(Self::Specific),
            _ => None,
        }
    }
}

pub fn sanitize_language(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(16)
        .collect();
    if clean.is_empty() {
        default_language()
    } else {
        clean
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionState {
    #[default]
    Ask,
    Allow,
    Block,
}

impl PermissionState {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ask" | "default" => Some(Self::Ask),
            "allow" => Some(Self::Allow),
            "block" | "deny" => Some(Self::Block),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Allow => "allow",
            Self::Block => "block",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SitePermissions {
    #[serde(default)]
    pub location: PermissionState,
    #[serde(default)]
    pub camera: PermissionState,
    #[serde(default)]
    pub microphone: PermissionState,
    #[serde(default)]
    pub notifications: PermissionState,
    #[serde(default)]
    pub clipboard: PermissionState,
    #[serde(default)]
    pub sensors: PermissionState,
    #[serde(default)]
    pub javascript: PermissionState,
    #[serde(default)]
    pub popups: PermissionState,
    #[serde(default)]
    pub images: PermissionState,
    #[serde(default)]
    pub sound: PermissionState,
}

impl SitePermissions {
    pub const KINDS: [(&'static str, &'static str); 10] = [
        ("location", "Location"),
        ("camera", "Camera"),
        ("microphone", "Microphone"),
        ("notifications", "Notifications"),
        ("clipboard", "Clipboard"),
        ("sensors", "Motion sensors"),
        ("javascript", "JavaScript"),
        ("popups", "Pop-ups & redirects"),
        ("images", "Images"),
        ("sound", "Sound"),
    ];

    pub fn is_all_default(&self) -> bool {
        self.location == PermissionState::Ask
            && self.camera == PermissionState::Ask
            && self.microphone == PermissionState::Ask
            && self.notifications == PermissionState::Ask
            && self.clipboard == PermissionState::Ask
            && self.sensors == PermissionState::Ask
            && self.javascript == PermissionState::Ask
            && self.popups == PermissionState::Ask
            && self.images == PermissionState::Ask
            && self.sound == PermissionState::Ask
    }

    pub fn get(&self, kind: &str) -> PermissionState {
        match kind.trim().to_ascii_lowercase().as_str() {
            "location" => self.location,
            "camera" => self.camera,
            "microphone" => self.microphone,
            "notifications" => self.notifications,
            "clipboard" => self.clipboard,
            "sensors" => self.sensors,
            "javascript" => self.javascript,
            "popups" => self.popups,
            "images" => self.images,
            "sound" => self.sound,
            _ => PermissionState::Ask,
        }
    }

    pub fn set(&mut self, kind: &str, state: PermissionState) -> bool {
        match kind.trim().to_ascii_lowercase().as_str() {
            "location" => self.location = state,
            "camera" => self.camera = state,
            "microphone" => self.microphone = state,
            "notifications" => self.notifications = state,
            "clipboard" => self.clipboard = state,
            "sensors" => self.sensors = state,
            "javascript" => self.javascript = state,
            "popups" => self.popups = state,
            "images" => self.images = state,
            "sound" => self.sound = state,
            _ => return false,
        }
        true
    }
}

pub fn normalize_permission_host(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.contains("://") {
        host_of(trimmed)
    } else if let Ok(parsed) = url::Url::parse(&format!("https://{trimmed}")) {
        parsed
            .host_str()
            .unwrap_or_default()
            .trim_end_matches('.')
            .to_ascii_lowercase()
    } else {
        String::new()
    };
    if candidate.is_empty() || candidate.eq_ignore_ascii_case("rustchrome.localhost") {
        None
    } else {
        Some(candidate)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FilterListEntry {
    pub name: String,
    pub domains: usize,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub theme: String,
    #[serde(default = "default_theme_color")]
    pub theme_color: String,
    #[serde(default)]
    pub theme_part_colors: HashMap<String, String>,
    #[serde(default)]
    pub ntp_wallpaper_color: String,
    #[serde(default)]
    pub ntp_wallpaper_image: String,
    pub home: String,
    pub search_url: String,
    pub adblock: bool,
    pub zoom: f64,
    #[serde(default)]
    pub site_zoom: HashMap<String, f64>,
    #[serde(default)]
    pub allowed_sites: Vec<String>,
    #[serde(default)]
    pub restore_session: bool,
    #[serde(default = "default_true")]
    pub hardware_acceleration: bool,
    #[serde(default = "default_true")]
    pub password_autosave: bool,
    #[serde(default)]
    pub adblock_exceptions: Vec<String>,
    #[serde(default)]
    pub linked_chrome_profile: Option<String>,
    #[serde(default = "default_true")]
    pub auto_sync_chrome: bool,
    #[serde(default)]
    pub chrome_onboarding_done: bool,
    #[serde(default)]
    pub synced_prefs_sig: Option<String>,
    #[serde(default)]
    pub chrome_synced: bool,
    #[serde(default)]
    pub chrome_data_synced: bool,
    #[serde(default)]
    pub permissions: HashMap<String, SitePermissions>,
    #[serde(default)]
    pub bookmark_folders: Vec<String>,
    #[serde(default)]
    pub startup_mode: Option<StartupMode>,
    #[serde(default)]
    pub startup_urls: Vec<String>,
    #[serde(default = "default_true")]
    pub show_home_button: bool,
    #[serde(default)]
    pub downloads_location: String,
    #[serde(default)]
    pub ask_download_location: bool,
    #[serde(default = "default_true")]
    pub show_downloads_when_done: bool,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_true")]
    pub send_gpc: bool,
    #[serde(default = "default_true")]
    pub block_third_party_trackers: bool,
    #[serde(default = "default_true")]
    pub block_cookie_banners: bool,
    /// Download the default adblock lists when they go stale. Off: keep using the saved
    /// copies (no requests to the list servers), which slowly go out of date.
    #[serde(default = "default_true")]
    pub auto_update_filter_lists: bool,
    #[serde(default)]
    pub filter_lists: Vec<FilterListEntry>,
    #[serde(default = "default_sleep_timeout")]
    pub sleep_timeout_secs: u64,
    #[serde(default)]
    pub sleep_exceptions: Vec<String>,
    #[serde(default)]
    pub vertical_tabs: bool,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default)]
    pub show_bookmarks_bar: bool,
    #[serde(default)]
    pub dismissed_top_sites: Vec<String>,
    #[serde(default)]
    pub ntp_shortcuts: Vec<NtpShortcut>,
    #[serde(default)]
    pub custom_search_override: bool,
    #[serde(default)]
    pub custom_startup_override: bool,
    #[serde(default = "default_true")]
    pub secure_dns: bool,
    #[serde(default = "default_doh_provider")]
    pub secure_dns_provider: String,
    #[serde(default = "default_true")]
    pub autofill_addresses: bool,
    #[serde(default)]
    pub saved_addresses: Vec<SavedAddress>,
    #[serde(default)]
    pub autofill_payments: bool,
    #[serde(default = "default_font_size")]
    pub font_size: u8,
    #[serde(default)]
    pub min_font_size: u8,
    #[serde(default = "default_font_standard")]
    pub font_standard: String,
    #[serde(default = "default_font_serif")]
    pub font_serif: String,
    #[serde(default = "default_font_sans")]
    pub font_sans: String,
    #[serde(default = "default_font_mono")]
    pub font_mono: String,
    #[serde(default = "default_site_searches")]
    pub site_searches: Vec<SiteSearchEntry>,
    #[serde(default)]
    pub https_first: bool,
    #[serde(default)]
    pub send_dnt: bool,
    #[serde(default = "default_cookie_mode")]
    pub third_party_cookies_mode: String,
    #[serde(default)]
    pub clear_cookies_on_exit: bool,
    #[serde(default)]
    pub caret_browsing: bool,
    #[serde(default)]
    pub show_focus_outline: bool,
    #[serde(default)]
    pub confirm_close_multi_tab: bool,
    #[serde(default = "default_side_panel_tab")]
    pub side_panel_tab: String,
    #[serde(default)]
    pub custom_shortcuts: HashMap<String, String>,
}

pub fn reset_settings_preserving_personal(cur: &Settings) -> Settings {
    Settings {
        linked_chrome_profile: cur.linked_chrome_profile.clone(),
        auto_sync_chrome: false,
        chrome_onboarding_done: cur.chrome_onboarding_done,
        bookmark_folders: cur.bookmark_folders.clone(),
        ..Settings::default()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SavedAddress {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub phone: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub street: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub postal: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ReadingListItem {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub read: bool,
    #[serde(default)]
    pub added_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SavedTabGroup {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub color: u8,
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
    #[serde(default = "default_true")]
    pub pinned_to_bar: bool,
}

pub const MAX_WORKSPACES: usize = 16;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: u8,
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
    #[serde(default)]
    pub active_idx: usize,
}

pub fn sanitize_workspace_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(32)
        .collect();
    if cleaned.is_empty() {
        "Workspace".to_string()
    } else {
        cleaned
    }
}

pub fn ensure_default_workspace(list: &mut Vec<WorkspaceEntry>) -> String {
    list.retain(|w| !w.id.trim().is_empty());
    if list.is_empty() {
        list.push(WorkspaceEntry {
            id: "general".to_string(),
            name: "General".to_string(),
            color: 1,
            tabs: Vec::new(),
            active_idx: 0,
        });
    }
    list[0].id.clone()
}

pub const CUSTOMIZABLE_SHORTCUTS: &[(&str, &str, &str)] = &[
    ("new_tab", "New tab", "Ctrl+T"),
    ("close_tab", "Close active tab", "Ctrl+W"),
    ("reopen_tab", "Reopen closed tab", "Ctrl+Shift+T"),
    ("find", "Find in page", "Ctrl+F"),
    ("bookmarks_bar", "Show/hide bookmarks bar", "Ctrl+Shift+B"),
    ("vertical_tabs", "Toggle vertical tabs", "Ctrl+Shift+S"),
    ("command_palette", "Command palette", "Ctrl+K"),
    ("tab_search", "Search tabs", "Ctrl+Shift+A"),
    ("sleep_tab", "Sleep active tab", "Alt+S"),
    ("copy_clean_link", "Copy clean link", "Ctrl+Shift+C"),
    ("screenshot_visible", "Capture screenshot (Visible)", "Ctrl+Shift+E"),
    ("view_source", "View page source", "Ctrl+U"),
    ("tasks", "Task manager", "Shift+Esc"),
];

pub fn is_valid_shortcut_action(action: &str) -> bool {
    CUSTOMIZABLE_SHORTCUTS.iter().any(|(id, _, _)| *id == action)
}

pub fn sanitize_shortcut_combo(raw: &str) -> Option<String> {
    let parts: Vec<&str> = raw.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut main_key: Option<String> = None;
    for part in parts {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            other => {
                if main_key.is_some() {
                    return None;
                }
                let norm = match other {
                    "tab" => "Tab".to_string(),
                    "esc" | "escape" => "Esc".to_string(),
                    "del" | "delete" => "Del".to_string(),
                    "space" | " " => "Space".to_string(),
                    "left" | "arrowleft" => "Left".to_string(),
                    "right" | "arrowright" => "Right".to_string(),
                    _ if other.len() == 1 && other.chars().all(|c| c.is_ascii_alphanumeric()) => {
                        other.to_ascii_uppercase()
                    }
                    _ if other.starts_with('f')
                        && other[1..]
                            .parse::<u8>()
                            .is_ok_and(|n| (1..=12).contains(&n)) =>
                    {
                        format!("F{}", &other[1..])
                    }
                    _ => return None,
                };
                main_key = Some(norm);
            }
        }
    }
    let key = main_key?;
    let is_fn = key.starts_with('F') && key.len() >= 2 && key[1..].chars().all(|c| c.is_ascii_digit());
    let is_shift_esc = shift && !ctrl && !alt && key == "Esc";
    if !ctrl && !alt && !is_fn && !is_shift_esc {
        return None;
    }
    if (ctrl && alt && key == "Del") || (alt && !ctrl && !shift && key == "F4") {
        return None;
    }
    let mut out = Vec::with_capacity(4);
    if ctrl {
        out.push("Ctrl".to_string());
    }
    if alt {
        out.push("Alt".to_string());
    }
    if shift {
        out.push("Shift".to_string());
    }
    out.push(key);
    Some(out.join("+"))
}

pub fn upsert_reading_list(
    list: &mut Vec<ReadingListItem>,
    raw_url: &str,
    raw_title: &str,
    added_at: u64,
) -> bool {
    let url = sanitize_bookmark_url(raw_url);
    if url.is_empty() {
        return false;
    }
    let clean_title = safe_title(if raw_title.trim().is_empty() {
        &url
    } else {
        raw_title
    });
    if let Some(pos) = list.iter().position(|it| it.url == url) {
        list[pos].title = clean_title;
        list[pos].read = false;
        list[pos].added_at = added_at;
        let item = list.remove(pos);
        list.insert(0, item);
        return true;
    }
    list.insert(
        0,
        ReadingListItem {
            url,
            title: clean_title,
            read: false,
            added_at,
        },
    );
    while list.len() > MAX_READING_LIST {
        list.pop();
    }
    true
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SiteSearchEntry {
    pub keyword: String,
    pub name: String,
    pub url_template: String,
}

fn default_site_searches() -> Vec<SiteSearchEntry> {
    vec![
        SiteSearchEntry {
            keyword: "g".into(),
            name: "Google".into(),
            url_template: "https://www.google.com/search?q={}".into(),
        },
        SiteSearchEntry {
            keyword: "ddg".into(),
            name: "DuckDuckGo".into(),
            url_template: "https://duckduckgo.com/?q={}".into(),
        },
        SiteSearchEntry {
            keyword: "yt".into(),
            name: "YouTube".into(),
            url_template: "https://www.youtube.com/results?search_query={}".into(),
        },
        SiteSearchEntry {
            keyword: "gh".into(),
            name: "GitHub".into(),
            url_template: "https://github.com/search?q={}".into(),
        },
        SiteSearchEntry {
            keyword: "w".into(),
            name: "Wikipedia".into(),
            url_template: "https://en.wikipedia.org/wiki/Special:Search?search={}".into(),
        },
    ]
}

pub fn add_site_search_entry(
    list: &mut Vec<SiteSearchEntry>,
    raw_kw: &str,
    raw_name: &str,
    raw_url: &str,
) -> bool {
    let kw = sanitize_site_keyword(raw_kw);
    let Some(tmpl) = sanitize_search_url(raw_url) else {
        return false;
    };
    if kw.is_empty() {
        return false;
    }
    let clean_name: String = raw_name.trim().chars().take(48).collect();
    let name = if clean_name.is_empty() {
        kw.to_ascii_uppercase()
    } else {
        clean_name
    };
    if let Some(ex) = list.iter_mut().find(|s| s.keyword == kw) {
        ex.name = name;
        ex.url_template = tmpl;
        return true;
    }
    if list.len() >= MAX_SITE_SEARCHES {
        return false;
    }
    list.push(SiteSearchEntry {
        keyword: kw,
        name,
        url_template: tmpl,
    });
    true
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct NtpShortcut {
    pub title: String,
    pub url: String,
}

impl Settings {
    pub fn effective_startup_mode(&self) -> StartupMode {
        self.startup_mode.unwrap_or(if self.restore_session {
            StartupMode::Continue
        } else {
            StartupMode::NewTab
        })
    }
}

pub fn clamp_zoom(z: f64) -> f64 {
    if !z.is_finite() {
        return 1.0;
    }
    (z.clamp(0.5, 2.0) * 100.0).round() / 100.0
}

pub fn normalize_zoom_host(raw: &str) -> Option<String> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.trim().to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "light".into(),
            theme_color: default_theme_color(),
            theme_part_colors: HashMap::new(),
            ntp_wallpaper_color: String::new(),
            ntp_wallpaper_image: String::new(),
            home: "https://www.google.com".into(),
            search_url: "https://www.google.com/search?q={}".into(),
            adblock: true,
            zoom: 1.0,
            site_zoom: HashMap::new(),
            allowed_sites: Vec::new(),
            restore_session: false,
            hardware_acceleration: true,
            password_autosave: true,
            adblock_exceptions: Vec::new(),
            linked_chrome_profile: None,
            auto_sync_chrome: true,
            chrome_onboarding_done: false,
            synced_prefs_sig: None,
            chrome_synced: false,
            chrome_data_synced: false,
            permissions: HashMap::new(),
            bookmark_folders: Vec::new(),
            startup_mode: Some(StartupMode::NewTab),
            startup_urls: Vec::new(),
            show_home_button: true,
            downloads_location: String::new(),
            ask_download_location: false,
            show_downloads_when_done: true,
            language: default_language(),
            send_gpc: true,
            block_third_party_trackers: true,
            block_cookie_banners: true,
            auto_update_filter_lists: true,
            filter_lists: Vec::new(),
            sleep_timeout_secs: default_sleep_timeout(),
            sleep_exceptions: Vec::new(),
            vertical_tabs: false,
            sidebar_collapsed: false,
            show_bookmarks_bar: false,
            dismissed_top_sites: Vec::new(),
            ntp_shortcuts: Vec::new(),
            custom_search_override: false,
            custom_startup_override: false,
            secure_dns: true,
            secure_dns_provider: default_doh_provider(),
            autofill_addresses: true,
            saved_addresses: Vec::new(),
            autofill_payments: false,
            font_size: default_font_size(),
            min_font_size: 0,
            font_standard: default_font_standard(),
            font_serif: default_font_serif(),
            font_sans: default_font_sans(),
            font_mono: default_font_mono(),
            site_searches: default_site_searches(),
            https_first: false,
            send_dnt: false,
            third_party_cookies_mode: default_cookie_mode(),
            clear_cookies_on_exit: false,
            caret_browsing: false,
            show_focus_outline: false,
            confirm_close_multi_tab: false,
            side_panel_tab: default_side_panel_tab(),
            custom_shortcuts: HashMap::new(),
        }
    }
}

pub fn clear_range_cutoff_secs(range: &str, now_secs: u64) -> Option<u64> {
    match range.trim().to_ascii_lowercase().as_str() {
        "hour" => Some(now_secs.saturating_sub(3600)),
        "day" => Some(now_secs.saturating_sub(86_400)),
        "week" => Some(now_secs.saturating_sub(7 * 86_400)),
        "month" => Some(now_secs.saturating_sub(28 * 86_400)),
        _ => None,
    }
}

pub fn prune_history_for_range(history: &mut Vec<HistoryEntry>, range: &str, now_secs: u64) {
    if let Some(cutoff) = clear_range_cutoff_secs(range, now_secs) {
        history.retain(|h| h.visited_at == 0 || h.visited_at < cutoff);
    } else {
        history.clear();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopSite {
    pub label: String,
    pub url: String,
    pub visits: u32,
}

/// Chrome NTP shortcut tiles: the sites the user visits most, one per host.
/// `history` is oldest-first; counts per host keep the newest URL/title for that host,
/// then order by visit count (desc) and recency (asc). Internal pages and non-web
/// schemes are never suggested.
pub fn top_sites(history: &[HistoryEntry], max: usize) -> Vec<TopSite> {
    if max == 0 {
        return Vec::new();
    }
    let mut hosts: Vec<String> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    let mut labeled: Vec<bool> = Vec::new();
    let mut urls: Vec<String> = Vec::new();
    for entry in history.iter().rev() {
        let low = entry.url.to_ascii_lowercase();
        if !(low.starts_with("http://") || low.starts_with("https://")) {
            continue;
        }
        let host = host_of(&entry.url);
        if host.is_empty() {
            continue;
        }
        // Group `www.` subdomains with their bare host: one tile per site, like Chrome.
        let host = host
            .strip_prefix("www.")
            .filter(|h| !h.is_empty())
            .map(|h| h.to_string())
            .unwrap_or(host);
        let title = entry.title.trim();
        let label = if title.is_empty() || title.eq_ignore_ascii_case(&host) {
            host.trim_start_matches("www.").to_string()
        } else {
            title.chars().take(40).collect()
        };
        match hosts.iter().position(|h| h == &host) {
            Some(i) => {
                counts[i] += 1;
                // Newest visit wins the URL; a titled visit can still name the tile.
                if !labeled[i] && !title.is_empty() && !title.eq_ignore_ascii_case(&host) {
                    labels[i] = label;
                    labeled[i] = true;
                }
            }
            None => {
                let is_titled = !title.is_empty() && !title.eq_ignore_ascii_case(&host);
                hosts.push(host);
                counts.push(1);
                labels.push(label);
                labeled.push(is_titled);
                urls.push(entry.url.clone());
            }
        }
    }
    let mut ranked: Vec<usize> = (0..urls.len()).collect();
    ranked.sort_by(|a, b| counts[*b].cmp(&counts[*a]).then(a.cmp(b)));
    ranked
        .into_iter()
        .take(max)
        .map(|i| TopSite {
            label: labels[i].clone(),
            url: urls[i].clone(),
            visits: counts[i],
        })
        .collect()
}

pub fn normalize_top_site_host(url_or_host: &str) -> String {
    let raw = url_or_host.trim();
    let h = if raw.contains("://") {
        host_of(raw)
    } else {
        raw.to_ascii_lowercase()
    };
    h.strip_prefix("www.")
        .filter(|s| !s.is_empty())
        .unwrap_or(&h)
        .to_string()
}

pub fn top_sites_filtered(
    history: &[HistoryEntry],
    dismissed: &[String],
    max: usize,
) -> Vec<TopSite> {
    if max == 0 {
        return Vec::new();
    }
    if dismissed.is_empty() {
        return top_sites(history, max);
    }
    let blocked: std::collections::HashSet<String> = dismissed
        .iter()
        .map(|s| normalize_top_site_host(s))
        .filter(|s| !s.is_empty())
        .collect();
    let candidates = top_sites(history, max.saturating_add(blocked.len()).max(32));
    candidates
        .into_iter()
        .filter(|s| !blocked.contains(&normalize_top_site_host(&s.url)))
        .take(max)
        .collect()
}

fn unescape_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
}

/// Export bookmarks as a standard Netscape `bookmarks.html` file compatible with Chrome/Firefox/Edge.
pub fn export_netscape_bookmarks_html(entries: &[Bookmark]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <!-- This is an automatically generated file.\n\
              It will be read and overwritten.\n\
              DO NOT EDIT! -->\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n\
             <DT><H3 PERSONAL_TOOLBAR_FOLDER=\"true\">Bookmarks bar</H3>\n\
             <DL><p>\n",
    );
    let mut folders: Vec<String> = Vec::new();
    for b in entries {
        let f = sanitize_bookmark_folder(&b.folder);
        if f.is_empty() {
            let t = html_escape(if b.title.trim().is_empty() { &b.url } else { &b.title });
            let u = html_escape(&b.url);
            out.push_str(&format!("        <DT><A HREF=\"{u}\">{t}</A>\n"));
        } else if !folders.iter().any(|x| x == &f) {
            folders.push(f);
        }
    }
    out.push_str("    </DL><p>\n");
    for f in &folders {
        let f_esc = html_escape(f);
        out.push_str(&format!("    <DT><H3>{f_esc}</H3>\n    <DL><p>\n"));
        for b in entries {
            if sanitize_bookmark_folder(&b.folder) == *f {
                let t = html_escape(if b.title.trim().is_empty() { &b.url } else { &b.title });
                let u = html_escape(&b.url);
                out.push_str(&format!("        <DT><A HREF=\"{u}\">{t}</A>\n"));
            }
        }
        out.push_str("    </DL><p>\n");
    }
    out.push_str("</DL><p>\n");
    out
}

/// Parse a Netscape `bookmarks.html` file into sanitized `(bookmarks, folders)`.
pub fn parse_netscape_bookmarks_html(html: &str) -> (Vec<Bookmark>, Vec<String>) {
    let mut bookmarks = Vec::new();
    let mut folders = Vec::new();
    // Stack of `(is_toolbar_root, folder_name)` for open `<DL>` / `<H3>` scopes.
    let mut folder_stack: Vec<String> = Vec::new();
    let mut pending_folder: Option<String> = None;

    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let Some(rel_lt) = html[i..].find('<') else {
            break;
        };
        i += rel_lt;
        let Some(rel_gt) = html[i..].find('>') else {
            break;
        };
        let tag = &html[i + 1..i + rel_gt];
        i += rel_gt + 1;
        let low = tag.trim().to_ascii_lowercase();

        if low.starts_with("dl") && !low.starts_with("dl/") {
            let f = pending_folder.take().unwrap_or_default();
            folder_stack.push(f);
        } else if low.starts_with("/dl") {
            folder_stack.pop();
            pending_folder = None;
        } else if low.starts_with("h3") {
            let inner_end = html[i..]
                .find('<')
                .map(|k| i + k)
                .unwrap_or(html.len());
            let raw_name = unescape_html_entities(&html[i..inner_end]);
            let is_toolbar = low.contains("personal_toolbar_folder=\"true\"")
                || raw_name.trim().eq_ignore_ascii_case("Bookmarks bar")
                || raw_name.trim().eq_ignore_ascii_case("Bookmarks");
            let clean = if is_toolbar {
                String::new()
            } else {
                sanitize_bookmark_folder(&raw_name)
            };
            if !clean.is_empty() && !folders.iter().any(|x| x == &clean) {
                folders.push(clean.clone());
            }
            pending_folder = Some(clean);
            i = inner_end;
        } else if low.starts_with("a ") || low == "a" {
            let href = extract_attr_case_insensitive(tag, "href")
                .map(|s| unescape_html_entities(&s))
                .unwrap_or_default();
            let clean_url = sanitize_bookmark_url(&href);
            let inner_end = html[i..]
                .find('<')
                .map(|k| i + k)
                .unwrap_or(html.len());
            let title_raw = unescape_html_entities(&html[i..inner_end]).trim().to_string();
            i = inner_end;
            if clean_url.is_empty() {
                continue;
            }
            let folder = folder_stack.last().cloned().unwrap_or_default();
            let title = if title_raw.is_empty() {
                clean_url.clone()
            } else {
                title_raw.chars().take(180).collect()
            };
            if !bookmarks.iter().any(|b: &Bookmark| b.url == clean_url) {
                bookmarks.push(Bookmark {
                    title,
                    url: clean_url,
                    folder,
                });
            }
        }
    }
    (bookmarks, folders)
}

fn extract_attr_case_insensitive(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let idx = low.find(&needle)?;
    let rest = tag[idx + needle.len()..].trim_start();
    if let Some(q) = rest.chars().next()
        && (q == '"' || q == '\'')
    {
        let inner = &rest[1..];
        let end = inner.find(q)?;
        return Some(inner[..end].to_string());
    }
    let end = rest
        .find(|c: char| c.is_whitespace())
        .unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

pub const MAX_BOOKMARK_FOLDER: usize = 48;

pub fn sanitize_bookmark_folder(raw: &str) -> String {
    let collapsed: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    collapsed
        .trim()
        .chars()
        .take(MAX_BOOKMARK_FOLDER)
        .collect()
}

pub fn unix_now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Group history entries into Chrome's relative day buckets (`Today`, `Yesterday`,
/// `<n> days ago`, or `Earlier` for legacy entries missing timestamps).
pub fn history_day_bucket(visited_at: u64, now_secs: u64) -> String {
    history_day_bucket_with_offset(visited_at, now_secs, 0)
}

pub fn history_day_bucket_with_offset(
    visited_at: u64,
    now_secs: u64,
    tz_offset_secs: i64,
) -> String {
    if visited_at == 0 {
        return "Earlier".into();
    }
    if visited_at > now_secs {
        return "Today".into();
    }
    let shift = tz_offset_secs.clamp(-50_400, 50_400);
    let local_now = (now_secs as i64).saturating_add(shift).max(0) as u64;
    let local_entry = (visited_at as i64).saturating_add(shift).max(0) as u64;
    let day_now = local_now / 86_400;
    let day_entry = local_entry / 86_400;
    let diff = day_now.saturating_sub(day_entry);
    match diff {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=30 => format!("{diff} days ago"),
        _ => "Earlier".into(),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct HistoryEntry {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub visited_at: u64,
    #[serde(default)]
    pub group: Option<TabGroup>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Profile {
    pub name: String,
    pub incognito: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProfilePickerPrefs {
    #[serde(default = "default_true")]
    pub show_on_startup: bool,
}

impl Default for ProfilePickerPrefs {
    fn default() -> Self {
        Self {
            show_on_startup: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct TabGroup {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: u8,
}

/// Chrome tab-group palette (grey, blue, red, yellow, green, pink, purple, cyan, orange).
pub const TAB_GROUP_COLORS: [(&str, &str); 9] = [
    ("Grey", "#5f6368"),
    ("Blue", "#1a73e8"),
    ("Red", "#d93025"),
    ("Yellow", "#f9ab00"),
    ("Green", "#1e8e3e"),
    ("Pink", "#f06292"),
    ("Purple", "#a142f4"),
    ("Cyan", "#00acc1"),
    ("Orange", "#fa903e"),
];

pub const MAX_GROUP_NAME: usize = 40;

pub fn sanitize_group_name(raw: &str) -> String {
    let trimmed = raw.trim().replace(['\n', '\r', '\t'], " ");
    let clipped: String = trimmed.chars().take(MAX_GROUP_NAME).collect();
    clipped.trim().to_string()
}

pub fn clamp_group_color(color: u8) -> u8 {
    color.min((TAB_GROUP_COLORS.len() - 1) as u8)
}

/// Trait implemented by tab containers that support pin-bounded reordering and group moves.
pub trait ReorderableTab {
    fn is_pinned(&self) -> bool;
    fn tab_group(&self) -> Option<TabGroup>;
    fn set_tab_group(&mut self, group: Option<TabGroup>);
}

impl ReorderableTab for SessionTab {
    fn is_pinned(&self) -> bool {
        self.pinned
    }

    fn tab_group(&self) -> Option<TabGroup> {
        self.group.clone()
    }

    fn set_tab_group(&mut self, group: Option<TabGroup>) {
        self.group = group;
    }
}

/// Reorder a tab inside `tabs` to final index `to_index` while keeping pinned tabs
/// contiguous before unpinned tabs, and optionally updating its `TabGroup`.
/// Returns `true` if either position or group membership changed.
pub fn reorder_tab<T: ReorderableTab>(
    tabs: &mut Vec<T>,
    from_index: usize,
    to_index: usize,
    update_group: bool,
    target_group: Option<TabGroup>,
) -> bool {
    if from_index >= tabs.len() {
        return false;
    }
    let pin_count = tabs.iter().take_while(|t| t.is_pinned()).count();
    let pinned = tabs[from_index].is_pinned();
    let bounded_to = if pinned {
        to_index.min(pin_count.saturating_sub(1))
    } else {
        let min_unpinned = pin_count.min(tabs.len().saturating_sub(1));
        to_index.clamp(min_unpinned, tabs.len().saturating_sub(1))
    };
    let next_group = if pinned {
        None
    } else if update_group {
        target_group.map(|g| TabGroup {
            name: sanitize_group_name(&g.name),
            color: clamp_group_color(g.color),
        })
    } else {
        tabs[from_index].tab_group()
    };
    let group_changed = tabs[from_index].tab_group() != next_group;
    let pos_changed = from_index != bounded_to;
    if !pos_changed && !group_changed {
        return false;
    }
    let mut item = tabs.remove(from_index);
    item.set_tab_group(next_group);
    let insert_at = bounded_to.min(tabs.len());
    tabs.insert(insert_at, item);
    true
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub group: Option<TabGroup>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ClosedGroup {
    pub group: TabGroup,
    pub tabs: Vec<SessionTab>,
    #[serde(default)]
    pub closed_at: u64,
    #[serde(default)]
    pub is_window: bool,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct SessionState {
    #[serde(default)]
    pub tabs: Vec<SessionTab>,
    #[serde(default)]
    pub active_index: usize,
    #[serde(default)]
    pub closed: Vec<SessionTab>,
    #[serde(default)]
    pub closed_groups: Vec<ClosedGroup>,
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
    #[serde(default)]
    pub danger_kept: bool,
    #[serde(default)]
    pub bytes_received: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub speed_bps: u64,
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

pub fn filters_dir_for(name: &str) -> PathBuf {
    data_dir_for(name).join("filters")
}

pub fn sanitize_filter_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("list.txt");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let trimmed = clean.trim_matches('.').to_string();
    if trimmed.is_empty() {
        "custom-filter.txt".into()
    } else {
        trimmed
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tab_eligible_for_auto_sleep(
    is_active: bool,
    pinned: bool,
    audible: bool,
    sleeping: bool,
    loading: bool,
    url: &str,
    exceptions: &std::collections::HashSet<String>,
    timeout_secs: u64,
    idle_secs: u64,
) -> bool {
    if timeout_secs == 0 || idle_secs < timeout_secs {
        return false;
    }
    if is_active || pinned || audible || sleeping || loading {
        return false;
    }
    let trimmed = url.trim();
    let low = trimmed.to_ascii_lowercase();
    if !(low.starts_with("http://") || low.starts_with("https://")) {
        return false;
    }
    let host = host_of(trimmed);
    if host.is_empty() || host == "rustchrome.localhost" {
        return false;
    }
    !crate::adblock::host_is_whitelisted(&host, exceptions)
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
        assert!(!loaded.restore_session);
        assert_eq!(loaded.effective_startup_mode(), StartupMode::NewTab);
        assert!(loaded.hardware_acceleration);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tab_group_names_and_colors_are_bounded() {
        assert_eq!(sanitize_group_name("  Work\n\tstuff  "), "Work  stuff");
        assert_eq!(sanitize_group_name(&"x".repeat(80)).chars().count(), MAX_GROUP_NAME);
        assert_eq!(clamp_group_color(0), 0);
        assert_eq!(clamp_group_color(8), 8);
        assert_eq!(clamp_group_color(200), 8);
        let legacy: SessionTab = serde_json::from_str(r#"{"url":"https://a.com","title":"A"}"#).unwrap();
        assert!(legacy.group.is_none());
        let grouped: SessionTab = serde_json::from_str(
            r#"{"url":"https://a.com","title":"A","group":{"name":"Work","color":3}}"#,
        )
        .unwrap();
        assert_eq!(
            grouped.group,
            Some(TabGroup {
                name: "Work".into(),
                color: 3
            })
        );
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
            danger_kept: false,
            bytes_received: 0,
            total_bytes: 0,
            paused: false,
            speed_bps: 0,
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

    #[test]
    fn top_sites_ranks_hosts_by_visits_and_recency() {
        let h = |title: &str, url: &str| HistoryEntry {
            title: title.into(),
            url: url.into(),
            visited_at: 0,
            group: None,
        };
        let history = vec![
            h("Rust Chrome", "rustchrome://newtab"),
            h("", "https://www.google.com/search?q=a"),
            h("Example", "https://example.com/one"),
            h("", "https://google.com/search?q=b"),
            h("Example two", "https://example.com/two"),
            h("Docs", "https://docs.example.org/page"),
            h("", "https://google.com/"),
        ];
        let sites = top_sites(&history, 8);
        let labels: Vec<&str> = sites.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["google.com", "Example two", "Docs"],
            "one tile per host, most visited first, internal pages skipped"
        );
        assert_eq!(sites[0].visits, 3);
        assert_eq!(sites[1].visits, 2);
        assert_eq!(sites[1].url, "https://example.com/two", "keeps the newest URL");
        assert_eq!(top_sites(&history, 1).len(), 1);
        assert!(top_sites(&[], 8).is_empty());
    }

    #[test]
    fn site_permissions_normalize_roundtrip_and_cleanup() {
        assert_eq!(
            normalize_permission_host("https://Meet.Google.com/abc"),
            Some("meet.google.com".into())
        );
        assert_eq!(
            normalize_permission_host("Example.COM"),
            Some("example.com".into())
        );
        assert_eq!(normalize_permission_host("https://rustchrome.localhost/settings"), None);
        assert_eq!(normalize_permission_host("   "), None);

        assert_eq!(PermissionState::parse("ALLOW"), Some(PermissionState::Allow));
        assert_eq!(PermissionState::parse("deny"), Some(PermissionState::Block));
        assert_eq!(PermissionState::parse("default"), Some(PermissionState::Ask));
        assert_eq!(PermissionState::parse("bogus"), None);

        let mut perms = SitePermissions::default();
        assert!(perms.is_all_default());
        assert!(perms.set("camera", PermissionState::Allow));
        assert!(perms.set("microphone", PermissionState::Block));
        assert!(!perms.set("unknown", PermissionState::Allow));
        assert!(!perms.is_all_default());
        assert_eq!(perms.get("camera"), PermissionState::Allow);
        assert_eq!(perms.get("microphone"), PermissionState::Block);
        assert_eq!(perms.get("location"), PermissionState::Ask);

        let legacy: Settings = serde_json::from_str(
            r#"{"theme":"light","home":"https://www.google.com","search_url":"https://www.google.com/search?q={}","adblock":true,"zoom":1.0}"#,
        )
        .unwrap();
        assert!(legacy.permissions.is_empty());
        assert!(legacy.bookmark_folders.is_empty());
    }

    #[test]
    fn history_day_buckets_and_bookmark_folders() {
        let now = 20_000 * 86_400 + 3_600;
        assert_eq!(history_day_bucket(0, now), "Earlier");
        assert_eq!(history_day_bucket(now - 60, now), "Today");
        assert_eq!(history_day_bucket(now - 86_400, now), "Yesterday");
        assert_eq!(history_day_bucket(now - 3 * 86_400, now), "3 days ago");
        assert_eq!(history_day_bucket(now - 45 * 86_400, now), "Earlier");
        // Midnight crossing in UTC+7: 23:00 UTC yesterday is 06:00 WIB today, 00:30 UTC today is 07:30 WIB today -> same local day!
        let day_base = 20_000 * 86_400;
        assert_eq!(
            history_day_bucket_with_offset(day_base - 3_600, day_base + 1_800, 7 * 3_600),
            "Today"
        );

        assert_eq!(sanitize_bookmark_folder("  Work\nProjects  "), "Work Projects");
        let legacy_bm: Bookmark =
            serde_json::from_str(r#"{"title":"Example","url":"https://example.com"}"#).unwrap();
        assert_eq!(legacy_bm.folder, "");
        let legacy_h: HistoryEntry =
            serde_json::from_str(r#"{"title":"Ex","url":"https://example.com"}"#).unwrap();
        assert_eq!(legacy_h.visited_at, 0);
    }

    #[test]
    fn startup_mode_and_settings_defaults_backward_compatible() {
        assert_eq!(Settings::default().effective_startup_mode(), StartupMode::NewTab);
        let mut s = Settings {
            restore_session: false,
            startup_mode: None,
            ..Settings::default()
        };
        assert_eq!(s.effective_startup_mode(), StartupMode::NewTab);
        s.restore_session = true;
        assert_eq!(s.effective_startup_mode(), StartupMode::Continue);
        s.startup_mode = Some(StartupMode::Specific);
        assert_eq!(s.effective_startup_mode(), StartupMode::Specific);

        let legacy_restore: Settings = serde_json::from_str(
            r#"{"theme":"light","home":"https://www.google.com","search_url":"https://www.google.com/search?q={}","adblock":true,"zoom":1.0,"restore_session":true}"#,
        )
        .unwrap();
        assert_eq!(legacy_restore.effective_startup_mode(), StartupMode::Continue);

        assert_eq!(StartupMode::parse("specific"), Some(StartupMode::Specific));
        assert_eq!(StartupMode::parse("bogus"), None);
        assert_eq!(sanitize_language(" en-GB!@# "), "en-GB");
        assert_eq!(sanitize_language(""), "en-US");

        let legacy: Settings = serde_json::from_str(
            r#"{"theme":"light","home":"https://www.google.com","search_url":"https://www.google.com/search?q={}","adblock":true,"zoom":1.0,"restore_session":false}"#,
        )
        .unwrap();
        assert_eq!(legacy.effective_startup_mode(), StartupMode::NewTab);
        assert!(legacy.show_home_button);
        assert!(legacy.show_downloads_when_done);
        assert!(!legacy.ask_download_location);
        assert_eq!(legacy.language, "en-US");
        assert!(legacy.send_gpc);
        assert!(legacy.block_third_party_trackers);
        assert!(legacy.block_cookie_banners);
        assert!(legacy.filter_lists.is_empty());
        assert_eq!(legacy.sleep_timeout_secs, 900);
        assert!(legacy.sleep_exceptions.is_empty());
        assert!(legacy.site_zoom.is_empty());
    }

    #[test]
    fn per_site_zoom_host_normalization_and_clamp() {
        assert_eq!(normalize_zoom_host("https://GitHub.com/user/repo"), Some("github.com".into()));
        assert_eq!(normalize_zoom_host("http://localhost:3000/test"), Some("localhost".into()));
        assert_eq!(normalize_zoom_host("rustchrome://settings"), None);
        assert_eq!(normalize_zoom_host("about:blank"), None);
        assert!((clamp_zoom(0.1) - 0.5).abs() < f64::EPSILON);
        assert!((clamp_zoom(4.5) - 2.0).abs() < f64::EPSILON);
        assert!((clamp_zoom(f64::NAN) - 1.0).abs() < f64::EPSILON);
        assert!((clamp_zoom(1.156) - 1.16).abs() < f64::EPSILON);
    }

    #[test]
    fn workspaces_and_custom_shortcuts_sanitize_cleanly() {
        let mut ws = Vec::new();
        assert_eq!(ensure_default_workspace(&mut ws), "general");
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].name, "General");
        assert_eq!(sanitize_workspace_name("  Work \n\t Hub  "), "Work Hub");
        assert_eq!(sanitize_workspace_name("   "), "Workspace");

        assert_eq!(sanitize_shortcut_combo("ctrl + shift + t").as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(sanitize_shortcut_combo("alt + s").as_deref(), Some("Alt+S"));
        assert_eq!(sanitize_shortcut_combo("shift+escape").as_deref(), Some("Shift+Esc"));
        assert_eq!(sanitize_shortcut_combo("f11").as_deref(), Some("F11"));
        assert!(sanitize_shortcut_combo("a").is_none());
        assert!(sanitize_shortcut_combo("Ctrl+Alt+Del").is_none());
        assert!(sanitize_shortcut_combo("Alt+F4").is_none());
        assert!(is_valid_shortcut_action("vertical_tabs"));
        assert!(!is_valid_shortcut_action("evil_exec"));
    }

    #[test]
    fn sleeping_tab_guards_protect_active_pinned_audible_internal_and_whitelisted() {
        let mut ex = std::collections::HashSet::new();
        ex.insert("whatsapp.com".into());
        assert!(tab_eligible_for_auto_sleep(
            false,
            false,
            false,
            false,
            false,
            "https://news.ycombinator.com/",
            &ex,
            300,
            301
        ));
        assert!(!tab_eligible_for_auto_sleep(
            true, false, false, false, false, "https://example.com/", &ex, 300, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, true, false, false, false, "https://example.com/", &ex, 300, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, false, true, false, false, "https://example.com/", &ex, 300, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, false, false, true, false, "https://example.com/", &ex, 300, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, false, false, false, true, "https://example.com/", &ex, 300, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, false, false, false, false, "rustchrome://settings", &ex, 300, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, false, false, false, false, "https://web.whatsapp.com/", &ex, 300, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, false, false, false, false, "https://example.com/", &ex, 0, 999
        ));
        assert!(!tab_eligible_for_auto_sleep(
            false, false, false, false, false, "https://example.com/", &ex, 300, 120
        ));
    }

    #[test]
    fn session_state_persists_tabs_pinned_groups_active_and_closed() {
        let dir = std::env::temp_dir().join("rust-chrome-session-roundtrip-test");
        let path = dir.join("session.json");
        let _ = std::fs::remove_dir_all(&dir);
        let session = SessionState {
            tabs: vec![
                SessionTab {
                    url: "https://www.google.com/".into(),
                    title: "Google".into(),
                    pinned: true,
                    group: None,
                },
                SessionTab {
                    url: "https://docs.rs/".into(),
                    title: "Docs.rs".into(),
                    pinned: false,
                    group: Some(TabGroup {
                        name: "Rust".into(),
                        color: 1,
                    }),
                },
            ],
            active_index: 1,
            closed: vec![SessionTab {
                url: "https://example.com/".into(),
                title: "Example".into(),
                pinned: false,
                group: Some(TabGroup {
                    name: "Work".into(),
                    color: 3,
                }),
            }],
            closed_groups: vec![ClosedGroup {
                group: TabGroup {
                    name: "Research".into(),
                    color: 1,
                },
                tabs: vec![SessionTab {
                    url: "https://docs.rs/".into(),
                    title: "Docs.rs".into(),
                    pinned: false,
                    group: Some(TabGroup {
                        name: "Research".into(),
                        color: 1,
                    }),
                }],
                closed_at: 1234,
                is_window: false,
            }],
        };
        save_json_at(&path, &session);
        let loaded: SessionState = load_json_at(&path);
        assert_eq!(loaded.tabs.len(), 2);
        assert!(loaded.tabs[0].pinned);
        assert_eq!(loaded.tabs[1].group.as_ref().map(|g| g.name.as_str()), Some("Rust"));
        assert_eq!(loaded.tabs[1].group.as_ref().map(|g| g.color), Some(1));
        assert_eq!(loaded.active_index, 1);
        assert_eq!(loaded.closed.len(), 1);
        assert_eq!(loaded.closed[0].group.as_ref().map(|g| g.name.as_str()), Some("Work"));
        assert_eq!(loaded.closed_groups.len(), 1);
        assert_eq!(loaded.closed_groups[0].group.name, "Research");
        assert_eq!(loaded.closed_groups[0].tabs.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn vertical_tabs_defaults_and_reorder_respects_pinned_and_groups() {
        let s: Settings = serde_json::from_str(r#"{"theme":"light","home":"x","search_url":"x","adblock":true,"zoom":1.0}"#).unwrap();
        assert!(!s.vertical_tabs);
        assert!(!s.sidebar_collapsed);

        let mut tabs = vec![
            SessionTab { url: "https://pin1".into(), title: "P1".into(), pinned: true, group: None },
            SessionTab { url: "https://a".into(), title: "A".into(), pinned: false, group: None },
            SessionTab { url: "https://b".into(), title: "B".into(), pinned: false, group: Some(TabGroup { name: "Work".into(), color: 1 }) },
            SessionTab { url: "https://c".into(), title: "C".into(), pinned: false, group: None },
        ];
        // Unpinned tab cannot cross ahead of pinned tab 0, enters Work group at index 2.
        let changed = reorder_tab(
            &mut tabs,
            3,
            0,
            true,
            Some(TabGroup { name: " Work ".into(), color: 99 }),
        );
        assert!(changed);
        assert_eq!(tabs[0].url, "https://pin1");
        assert_eq!(tabs[1].url, "https://c");
        assert_eq!(tabs[1].group.as_ref().map(|g| (g.name.as_str(), g.color)), Some(("Work", 8)));

        // Dragging tab out of group clears its group cleanly.
        let changed = reorder_tab(&mut tabs, 1, 3, true, None);
        assert!(changed);
        assert_eq!(tabs[3].url, "https://c");
        assert!(tabs[3].group.is_none());

        // Dropping onto same slot with unchanged group returns false.
        assert!(!reorder_tab(&mut tabs, 3, 3, true, None));
    }

    #[test]
    fn netscape_bookmarks_html_roundtrip_and_dismissed_top_sites() {
        let bms = vec![
            Bookmark {
                title: "Google & Search".into(),
                url: "https://www.google.com/".into(),
                folder: String::new(),
            },
            Bookmark {
                title: "Rust Docs".into(),
                url: "https://docs.rs/".into(),
                folder: "Dev".into(),
            },
        ];
        let html = export_netscape_bookmarks_html(&bms);
        assert!(html.contains("NETSCAPE-Bookmark-file-1"));
        assert!(html.contains("Google &amp; Search"));
        assert!(html.contains("<H3>Dev</H3>"));

        let malicious = format!(
            "{html}\n<DT><A HREF=\"javascript:alert(1)\">XSS</A>\n"
        );
        let (parsed, folders) = parse_netscape_bookmarks_html(&malicious);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "Google & Search");
        assert_eq!(parsed[0].folder, "");
        assert_eq!(parsed[1].folder, "Dev");
        assert_eq!(folders, vec!["Dev".to_string()]);

        let hist = vec![
            HistoryEntry { title: "Google".into(), url: "https://www.google.com/".into(), visited_at: 1, group: None },
            HistoryEntry { title: "Rust".into(), url: "https://www.rust-lang.org/".into(), visited_at: 2, group: None },
        ];
        let filtered = top_sites_filtered(&hist, &["google.com".into()], 8);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].url, "https://www.rust-lang.org/");

        let now = 10_000_000u64;
        let mut h = vec![
            HistoryEntry { title: "Legacy".into(), url: "https://legacy.test".into(), visited_at: 0, group: None },
            HistoryEntry { title: "Old".into(), url: "https://old.test".into(), visited_at: now - 7200, group: None },
            HistoryEntry { title: "Recent".into(), url: "https://recent.test".into(), visited_at: now - 600, group: None },
        ];
        prune_history_for_range(&mut h, "hour", now);
        assert_eq!(h.len(), 2);
        assert_eq!(h[1].url, "https://old.test");
        prune_history_for_range(&mut h, "all", now);
        assert!(h.is_empty());

        let mut sites = default_site_searches();
        assert_eq!(
            resolve_site_search_query(&sites, "@gh rust chrome").as_deref(),
            Some("https://github.com/search?q=rust+chrome")
        );
        assert_eq!(resolve_site_search_query(&sites, "gh rust"), None);
        assert!(add_site_search_entry(&mut sites, "@crates", "Crates.io", "https://crates.io/search?q=%s"));
        assert_eq!(
            resolve_site_search_query(&sites, "@crates wry").as_deref(),
            Some("https://crates.io/search?q=wry")
        );
        assert_eq!(
            upgrade_http_if_https_first("http://example.com/login?a=1", true),
            "https://example.com/login?a=1"
        );
        assert_eq!(
            upgrade_http_if_https_first("http://localhost:8080/test", true),
            "http://localhost:8080/test"
        );

        let mut rl = Vec::new();
        assert!(!upsert_reading_list(&mut rl, "javascript:alert(1)", "XSS", 1));
        assert!(upsert_reading_list(&mut rl, "https://docs.rs", "Docs", 10));
        assert!(upsert_reading_list(&mut rl, "https://rust-lang.org", "Rust", 20));
        assert_eq!(rl.len(), 2);
        assert_eq!(rl[0].title, "Rust");
        assert!(upsert_reading_list(&mut rl, "https://docs.rs", "Docs Updated", 30));
        assert_eq!(rl.len(), 2);
        assert_eq!(rl[0].title, "Docs Updated");
        assert_eq!(sanitize_side_panel_tab("bookmarks"), "bookmarks");
        assert_eq!(sanitize_side_panel_tab("evil"), "reading");
    }
}
