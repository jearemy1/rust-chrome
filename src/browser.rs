use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Fullscreen, Window, WindowId};
use wry::dpi::{LogicalPosition, LogicalSize as WrySize};
use wry::http::Request as HttpRequest;
#[cfg(target_os = "windows")]
use wry::{WebViewBuilderExtWindows, WebViewExtWindows};
use wry::{PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

use crate::adblock::{COSMETIC_JS, blocked, host_is_whitelisted, should_block_subresource};
use crate::cmd::{Cmd, dispatch_content, dispatch_ui};
use crate::extensions::{
    ExtensionRecord, clean_local_path, extension_page_url, inspect_extension_dir,
    resolve_extension_root,
};
use crate::pages::{
    ErrorEntry, FIND_BAR_JS, HTTP_WARN_JS, InternalState, WarningEntry, from_webview_url,
    handle_protocol_request, initial_builder_url, is_internal_webview_url, to_webview_url,
};
#[cfg(not(target_os = "windows"))]
use crate::pages::HOTKEY_JS;
use crate::security::{
    Sec, assess, host_of, is_nav_url, normalize_with, safe_title, sanitize_bookmark_url,
    sanitize_home_url, sanitize_search_url, threat,
};
use crate::storage::{
    Bookmark, DownloadEntry, DownloadStatus, HistoryEntry, MAX_CLOSED_TABS, MAX_DOWNLOADS,
    MAX_PROFILES, MAX_SESSION_TABS, Profile, SessionState, SessionTab, Settings, data_dir_for,
    extensions_dir_for, is_dangerous_download, is_restorable_closed_url, legacy_history_file,
    load_json, load_profile_json, normalize_loaded_downloads, sanitize_name, save_json,
    save_profile_json, unique_download_path,
};
use crate::ui::ui_html;

const CHROME_H: f64 = 84.0;
const MAX_BOOKMARKS: usize = 500;

struct Tab {
    id: u64,
    title: String,
    url: String,
    pinned: bool,
    loading: bool,
    audible: bool,
    muted: bool,
    ad_blocked: Arc<AtomicUsize>,
    current_host: Arc<Mutex<String>>,
    allow_internal_nav: Arc<AtomicBool>,
    webview: WebView,
}

struct PendingWarning {
    token: String,
    url: String,
}

pub struct App {
    window: Option<Arc<Window>>,
    ui: Option<WebView>,
    ui_overlay: bool,
    ctx: Option<WebContext>,
    tabs: Vec<Tab>,
    active: u64,
    next_id: Arc<AtomicU64>,
    next_token: u64,
    profiles: Vec<Profile>,
    active_profile: String,
    settings: Settings,
    bookmarks: Vec<Bookmark>,
    history: Vec<HistoryEntry>,
    downloads: Vec<DownloadEntry>,
    extensions: Vec<ExtensionRecord>,
    extensions_status: String,
    closed_tabs: Vec<SessionTab>,
    next_dl_id: Arc<AtomicU64>,
    pending_dls: Arc<Mutex<HashMap<String, VecDeque<u64>>>>,
    pending_dls_by_path: Arc<Mutex<HashMap<String, u64>>>,
    proxy: Option<EventLoopProxy<Cmd>>,
    dpr: f64,
    start_pending: bool,
    pending: HashMap<u64, PendingWarning>,
    allowed: Arc<Mutex<HashSet<String>>>,
    adblock_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    env_hw_accel: bool,
    chrome_ua: Option<String>,
    internal: Arc<Mutex<InternalState>>,
}

thread_local! {
    static PENDING_POPUPS: RefCell<HashMap<u64, Tab>> = RefCell::new(HashMap::new());
}

#[derive(Clone)]
struct TabEnv {
    window: Arc<Window>,
    proxy: EventLoopProxy<Cmd>,
    next_id: Arc<AtomicU64>,
    incognito: bool,
    dpr: f64,
    zoom: f64,
    env_hw_accel: bool,
    chrome_ua: Option<String>,
    init_js: String,
    adblock_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    allowed: Arc<Mutex<HashSet<String>>>,
    internal: Arc<Mutex<InternalState>>,
    next_dl_id: Arc<AtomicU64>,
    pending_dls: Arc<Mutex<HashMap<String, VecDeque<u64>>>>,
    pending_dls_by_path: Arc<Mutex<HashMap<String, u64>>>,
}

impl Default for App {
    fn default() -> Self {
        let mut profiles: Vec<Profile> = load_json("accounts.json");
        profiles.retain(|p| !p.incognito);
        if profiles.is_empty() {
            profiles.push(Profile::default());
        }
        let active_profile = profiles[0].name.clone();
        let settings: Settings = load_profile_json(&active_profile, "settings.json", Some("settings.json"));
        let bookmarks: Vec<Bookmark> =
            load_profile_json(&active_profile, "bookmarks.json", Some("bookmarks.json"));
        let legacy_hist = legacy_history_file(&active_profile);
        let history: Vec<HistoryEntry> =
            load_profile_json(&active_profile, "history.json", Some(&legacy_hist));
        let mut downloads: Vec<DownloadEntry> =
            load_profile_json(&active_profile, "downloads.json", None);
        normalize_loaded_downloads(&mut downloads);
        let extensions: Vec<ExtensionRecord> =
            load_profile_json(&active_profile, "extensions.json", None);
        let next_dl = downloads.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let allowed: HashSet<String> = settings.allowed_sites.iter().cloned().collect();
        let adblock_exceptions: HashSet<String> =
            settings.adblock_exceptions.iter().cloned().collect();
        let adblock_flag = Arc::new(AtomicBool::new(settings.adblock));
        let env_hw_accel = settings.hardware_acceleration;
        let internal = Arc::new(Mutex::new(InternalState {
            incognito: false,
            history: history.clone(),
            downloads: downloads.clone(),
            bookmarks: bookmarks.clone(),
            settings: settings.clone(),
            env_hw_accel,
            extensions: extensions.clone(),
            extensions_status: String::new(),
            warnings: HashMap::new(),
            errors: HashMap::new(),
        }));
        Self {
            window: None,
            ui: None,
            ui_overlay: false,
            ctx: None,
            tabs: Vec::new(),
            active: 0,
            next_id: Arc::new(AtomicU64::new(1)),
            next_token: 1,
            profiles,
            active_profile,
            settings,
            bookmarks,
            history,
            downloads,
            extensions,
            extensions_status: String::new(),
            closed_tabs: Vec::new(),
            next_dl_id: Arc::new(AtomicU64::new(next_dl)),
            pending_dls: Arc::new(Mutex::new(HashMap::new())),
            pending_dls_by_path: Arc::new(Mutex::new(HashMap::new())),
            proxy: None,
            dpr: 1.0,
            start_pending: true,
            pending: HashMap::new(),
            allowed: Arc::new(Mutex::new(allowed)),
            adblock_flag,
            adblock_exceptions: Arc::new(Mutex::new(adblock_exceptions)),
            env_hw_accel,
            chrome_ua: None,
            internal,
        }
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: WrySize::new(w.max(1.0), h.max(1.0)).into(),
    }
}

impl App {
    fn size(&self) -> (f64, f64) {
        match &self.window {
            Some(w) => {
                let s = w.inner_size().to_logical::<f64>(self.dpr);
                (s.width, s.height)
            }
            None => (1280.0, 800.0),
        }
    }

    fn raise_ui(&self) {
        #[cfg(target_os = "windows")]
        if let Some(u) = &self.ui {
            use windows::Win32::UI::WindowsAndMessaging::{
                HWND_TOP, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
                SWP_NOSIZE, SetWindowPos,
            };
            unsafe {
                let _ = SetWindowPos(
                    u.hwnd(),
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_ASYNCWINDOWPOS
                        | SWP_NOACTIVATE
                        | SWP_NOMOVE
                        | SWP_NOOWNERZORDER
                        | SWP_NOSIZE,
                );
            }
        }
    }

    fn layout(&self) {
        let (w, h) = self.size();
        let ui_h = if self.ui_overlay { h } else { CHROME_H };
        if let Some(u) = &self.ui {
            let _ = u.set_bounds(rect(0.0, 0.0, w, ui_h));
        }
        for t in &self.tabs {
            let _ = t.webview.set_bounds(rect(0.0, CHROME_H, w, h - CHROME_H));
        }
        self.raise_ui();
    }

    fn tab(&self, id: u64) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tab(self.active)
    }

    fn is_incognito(&self) -> bool {
        self.profiles
            .iter()
            .any(|p| p.incognito && p.name == self.active_profile)
    }

    fn sync_internal_state(&self) {
        if let Ok(mut s) = self.internal.lock() {
            s.incognito = self.is_incognito();
            s.history = self.history.clone();
            s.downloads = self.downloads.clone();
            s.bookmarks = self.bookmarks.clone();
            s.settings = self.settings.clone();
            s.env_hw_accel = self.env_hw_accel;
            s.extensions = self.extensions.clone();
            s.extensions_status = self.extensions_status.clone();
        }
    }

    fn is_active_site_adblock_paused(&self) -> bool {
        let Some(t) = self.active_tab() else {
            return false;
        };
        let host = host_of(&t.url);
        if host.is_empty() {
            return false;
        }
        self.adblock_exceptions
            .lock()
            .map(|ex| host_is_whitelisted(&host, &ex))
            .unwrap_or(false)
    }

    fn active_ad_blocked_count(&self) -> usize {
        self.active_tab()
            .map(|t| t.ad_blocked.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    fn active_download_count(&self) -> usize {
        self.downloads
            .iter()
            .filter(|d| d.status == DownloadStatus::InProgress)
            .count()
    }

    fn sync_badges(&self) {
        let Some(ui) = &self.ui else { return };
        let js = format!(
            "window.updateBadges && window.updateBadges({}, {}, {});",
            self.active_ad_blocked_count(),
            self.active_download_count(),
            self.is_active_site_adblock_paused()
        );
        let _ = ui.evaluate_script(&js);
    }

    fn next_warning_token(&mut self, tab_id: u64) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = self.next_token;
        self.next_token += 1;
        format!("{nanos:x}-{seq:x}-{tab_id:x}")
    }

    fn sync_ui(&self) {
        let Some(ui) = &self.ui else { return };
        let incognito = self.is_incognito();
        let list: Vec<serde_json::Value> = self
            .tabs
            .iter()
            .map(|t| {
                serde_json::json!({
                    "id": t.id,
                    "title": if t.title.is_empty() { "New Tab" } else { t.title.as_str() },
                    "url": t.url,
                    "incognito": incognito,
                    "pinned": t.pinned,
                    "loading": t.loading,
                    "audible": t.audible,
                    "muted": t.muted,
                })
            })
            .collect();
        let url = self.active_tab().map(|t| t.url.clone()).unwrap_or_default();
        let can_back = self
            .active_tab()
            .and_then(|t| t.webview.can_go_back().ok())
            .unwrap_or(false);
        let can_fwd = self
            .active_tab()
            .and_then(|t| t.webview.can_go_forward().ok())
            .unwrap_or(false);
        let bookmarked = self.bookmarks.iter().any(|b| b.url == url);
        let sec = assess(&url);
        let sec_text = match sec {
            Sec::Secure => "secure",
            Sec::Insecure => "insecure",
            Sec::Dangerous => "dangerous",
            Sec::Neutral => "neutral",
        };
        let accounts: Vec<serde_json::Value> = self
            .profiles
            .iter()
            .map(|p| {
                serde_json::json!({
                    "name": p.name,
                    "incognito": p.incognito,
                    "active": p.name == self.active_profile,
                })
            })
            .collect();
        let bookmarks: Vec<serde_json::Value> = self
            .bookmarks
            .iter()
            .map(|b| serde_json::json!({"title": b.title, "url": b.url}))
            .collect();
        let extensions: Vec<serde_json::Value> = if self.is_incognito() {
            Vec::new()
        } else {
            self.extensions
                .iter()
                .map(|e| {
                    serde_json::json!({
                        "id": e.id,
                        "name": e.name,
                        "enabled": e.enabled,
                        "popup_path": e.popup_path,
                    })
                })
                .collect()
        };
        let st = serde_json::json!({
            "tabs": list,
            "activeId": self.active,
            "url": url,
            "canBack": can_back,
            "canFwd": can_fwd,
            "bookmarked": bookmarked,
            "canReopen": !self.is_incognito() && !self.closed_tabs.is_empty(),
            "adBlocked": self.active_ad_blocked_count(),
            "adPaused": self.is_active_site_adblock_paused(),
            "downloadsActive": self.active_download_count(),
            "sec": sec_text,
            "accounts": accounts,
            "bookmarks": bookmarks,
            "extensions": extensions,
            "settings": {
                "theme": self.settings.theme,
                "home": self.settings.home,
                "search_url": self.settings.search_url,
                "adblock": self.settings.adblock,
                "restore_session": self.settings.restore_session,
                "hardware_acceleration": self.settings.hardware_acceleration,
                "env_hw_accel": self.env_hw_accel,
                "zoom": self.settings.zoom,
            },
        });
        let js = format!(
            "window.render && window.render({});",
            serde_json::to_string(&st).unwrap_or_else(|_| "{}".into())
        );
        let _ = ui.evaluate_script(&js);
    }

    fn set_title(&self) {
        let Some(w) = &self.window else { return };
        let t = self
            .active_tab()
            .map(|t| t.title.clone())
            .unwrap_or_else(|| "New Tab".into());
        let host = self
            .active_tab()
            .map(|t| host_of(&t.url))
            .unwrap_or_default();
        let prefix = if self.is_incognito() {
            "Incognito — "
        } else {
            ""
        };
        if host.is_empty() {
            if t.is_empty() || t == "New Tab" {
                w.set_title(&format!("{prefix}rust-chrome"));
            } else {
                w.set_title(&format!("{prefix}{t} — rust-chrome"));
            }
        } else {
            w.set_title(&format!("{prefix}{t} — {host}"));
        }
    }

    fn show_active(&self) {
        for t in &self.tabs {
            let _ = t.webview.set_visible(t.id == self.active);
        }
        self.raise_ui();
    }

    fn init_js(&self) -> String {
        let mut js = String::new();
        if self.settings.adblock {
            js.push_str(COSMETIC_JS);
            js.push('\n');
        }
        #[cfg(not(target_os = "windows"))]
        {
            js.push_str(HOTKEY_JS);
            js.push('\n');
        }
        js.push_str(HTTP_WARN_JS);
        js
    }

    fn new_tab(&mut self, event_loop: &ActiveEventLoop) {
        if self.open_tab(event_loop, None, false, None).is_some() {
            self.save_session();
        }
    }

    fn tab_env(&self) -> Option<TabEnv> {
        Some(TabEnv {
            window: self.window.clone()?,
            proxy: self.proxy.clone()?,
            next_id: self.next_id.clone(),
            incognito: self.is_incognito(),
            dpr: self.dpr,
            zoom: self.settings.zoom,
            env_hw_accel: self.env_hw_accel,
            chrome_ua: self.chrome_ua.clone(),
            init_js: self.init_js(),
            adblock_flag: self.adblock_flag.clone(),
            adblock_exceptions: self.adblock_exceptions.clone(),
            allowed: self.allowed.clone(),
            internal: self.internal.clone(),
            next_dl_id: self.next_dl_id.clone(),
            pending_dls: self.pending_dls.clone(),
            pending_dls_by_path: self.pending_dls_by_path.clone(),
        })
    }

    fn open_tab(
        &mut self,
        event_loop: &ActiveEventLoop,
        target_url: Option<&str>,
        pinned: bool,
        initial_title: Option<&str>,
    ) -> Option<u64> {
        let env = self.tab_env()?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let incognito = env.incognito;
        let first = self.tabs.is_empty();
        let use_start = target_url.is_none() && (first || self.start_pending);

        let mut ctx_taken = self.ctx.take();
        if first || ctx_taken.is_none() {
            let dir = if incognito {
                Some(std::env::temp_dir().join("rust-chrome-incognito"))
            } else {
                Some(data_dir_for(&self.active_profile))
            };
            ctx_taken = Some(WebContext::new(dir));
        }
        let raw_req = target_url
            .filter(|u| !u.trim().is_empty())
            .map(|u| normalize_with(&self.settings.search_url, u))
            .unwrap_or_else(|| self.settings.home.clone());
        let requested = if is_nav_url(&raw_req) {
            raw_req
        } else {
            "rustchrome://newtab".into()
        };
        let (initial_url, display_url, startup_warning) = if use_start {
            (initial_builder_url("newtab"), "rustchrome://newtab".to_string(), None)
        } else if let Some(wv_url) = to_webview_url(&requested) {
            (wv_url, requested, None)
        } else {
            let host = host_of(&requested);
            let is_allowed = self.allowed.lock().map(|a| a.contains(&host)).unwrap_or(false);
            if !is_allowed && let Some(t) = threat(&requested) {
                let token = self.next_warning_token(id);
                if let Ok(mut s) = self.internal.lock() {
                    s.warnings.insert(
                        token.clone(),
                        WarningEntry {
                            url: requested.clone(),
                            threat: t,
                        },
                    );
                }
                let warn_disp = format!("rustchrome://warning?token={token}");
                let warn_wv = to_webview_url(&warn_disp)
                    .unwrap_or_else(|| initial_builder_url("newtab"));
                (warn_wv, warn_disp, Some((token, requested)))
            } else {
                (requested.clone(), requested, None)
            }
        };
        let allow_internal_initial =
            use_start || is_internal_webview_url(&initial_url) || startup_warning.is_some();
        let built = {
            let ctx = ctx_taken.as_mut().unwrap();
            let builder = WebViewBuilder::new_with_web_context(ctx);
            build_tab_from_env(
                env,
                id,
                builder,
                TabInit {
                    initial_url: Some(&initial_url),
                    display_url,
                    allow_internal_initial,
                    pinned,
                    initial_title,
                },
            )
        };
        self.ctx = ctx_taken;

        match built {
            Some(tab) => {
                if let Some((token, orig_url)) = startup_warning {
                    self.pending.insert(
                        id,
                        PendingWarning {
                            token,
                            url: orig_url,
                        },
                    );
                }
                #[cfg(target_os = "windows")]
                if first && !incognito && let Some(proxy) = self.proxy.clone() {
                    init_profile_extensions(
                        &tab.webview,
                        &self.active_profile,
                        &self.extensions,
                        proxy,
                    );
                }
                self.tabs.push(tab);
                self.start_pending = false;
                self.active = id;
                self.show_active();
                self.layout();
                self.sync_ui();
                self.set_title();
                Some(id)
            }
            None => {
                if self.tabs.is_empty() {
                    event_loop.exit();
                }
                None
            }
        }
    }

    fn record_closed_tab(&mut self, tab: &Tab) {
        if self.is_incognito() || !is_restorable_closed_url(&tab.url) {
            return;
        }
        self.closed_tabs.push(SessionTab {
            url: tab.url.clone(),
            title: tab.title.clone(),
            pinned: tab.pinned,
        });
        while self.closed_tabs.len() > MAX_CLOSED_TABS {
            self.closed_tabs.remove(0);
        }
    }

    fn save_session(&self) {
        if self.is_incognito() {
            return;
        }
        let tabs: Vec<SessionTab> = self
            .tabs
            .iter()
            .take(MAX_SESSION_TABS)
            .map(|t| {
                let low = t.url.to_ascii_lowercase();
                let url = if low.starts_with("rustchrome://warning")
                    || low.starts_with("rustchrome://error")
                    || t.url.is_empty()
                    || t.url == "about:blank"
                {
                    "rustchrome://newtab".to_string()
                } else {
                    t.url.clone()
                };
                SessionTab {
                    url,
                    title: t.title.clone(),
                    pinned: t.pinned,
                }
            })
            .collect();
        let active_index = self
            .tabs
            .iter()
            .position(|t| t.id == self.active)
            .unwrap_or(0)
            .min(tabs.len().saturating_sub(1));
        let session = SessionState {
            tabs,
            active_index,
            closed: self.closed_tabs.clone(),
        };
        save_profile_json(&self.active_profile, "session.json", &session);
    }

    fn restore_or_start(&mut self, event_loop: &ActiveEventLoop) {
        if self.is_incognito() {
            self.closed_tabs.clear();
            self.new_tab(event_loop);
            return;
        }
        let session: SessionState = load_profile_json(&self.active_profile, "session.json", None);
        self.closed_tabs = session
            .closed
            .into_iter()
            .rev()
            .take(MAX_CLOSED_TABS)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();

        if self.settings.restore_session && !session.tabs.is_empty() {
            self.start_pending = false;
            for entry in session.tabs.iter().take(MAX_SESSION_TABS) {
                let target = if entry.url == "rustchrome://newtab" {
                    Some("rustchrome://newtab")
                } else {
                    Some(entry.url.as_str())
                };
                self.open_tab(event_loop, target, entry.pinned, Some(&entry.title));
            }
            if !self.tabs.is_empty() {
                let idx = session.active_index.min(self.tabs.len() - 1);
                let active_id = self.tabs[idx].id;
                self.activate(active_id);
                self.save_session();
                return;
            }
        }
        self.new_tab(event_loop);
    }

    fn reopen_closed_tab(&mut self, event_loop: &ActiveEventLoop) {
        if self.is_incognito() {
            return;
        }
        let Some(entry) = self.closed_tabs.pop() else {
            return;
        };
        if self
            .open_tab(
                event_loop,
                Some(&entry.url),
                entry.pinned,
                Some(&entry.title),
            )
            .is_some()
        {
            self.save_session();
        }
    }

    fn close_tab(&mut self, id: u64, event_loop: &ActiveEventLoop) {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else { return };
        let removed = self.tabs.remove(pos);
        self.record_closed_tab(&removed);
        if let Some(p) = self.pending.remove(&id)
            && let Ok(mut state) = self.internal.lock()
        {
            state.warnings.remove(&p.token);
        }
        if self.tabs.is_empty() {
            self.active = 0;
            self.save_session();
            let _ = self.open_tab(event_loop, Some("rustchrome://newtab"), false, None);
            return;
        }
        if self.active == id {
            let next = self.tabs[pos.min(self.tabs.len() - 1)].id;
            self.active = next;
        }
        self.save_session();
        self.show_active();
        self.sync_ui();
        self.set_title();
    }

    fn activate(&mut self, id: u64) {
        if self.tab(id).is_none() {
            return;
        }
        self.active = id;
        self.show_active();
        self.sync_ui();
        self.set_title();
    }

    fn cycle_tab(&mut self, forward: bool) {
        if self.tabs.len() <= 1 {
            return;
        }
        let cur = self.tabs.iter().position(|t| t.id == self.active).unwrap_or(0);
        let next = if forward {
            (cur + 1) % self.tabs.len()
        } else {
            (cur + self.tabs.len() - 1) % self.tabs.len()
        };
        self.activate(self.tabs[next].id);
    }

    fn set_zoom(&mut self, z: f64) {
        let clamped = (z.clamp(0.5, 2.0) * 100.0).round() / 100.0;
        self.settings.zoom = clamped;
        self.persist_settings();
        self.sync_ui();
        for t in &self.tabs {
            let _ = t.webview.zoom(clamped);
        }
    }

    fn key(&mut self, k: &str, event_loop: &ActiveEventLoop) {
        match k {
            "l" => {
                if let Some(ui) = &self.ui {
                    let _ = ui.evaluate_script("window.focusUrl && window.focusUrl();");
                    let _ = ui.focus();
                }
            }
            "t" => self.new_tab(event_loop),
            "w" => self.close_tab(self.active, event_loop),
            "reopen" => self.reopen_closed_tab(event_loop),
            "r" => {
                if let Some(t) = self.active_tab() {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = t.webview.reload();
                }
            }
            "back" => {
                if let Some(t) = self.active_tab() {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = t.webview.go_back();
                }
            }
            "forward" => {
                if let Some(t) = self.active_tab() {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = t.webview.go_forward();
                }
            }
            "next_tab" => self.cycle_tab(true),
            "prev_tab" => self.cycle_tab(false),
            "zoom_in" => self.set_zoom(self.settings.zoom + 0.1),
            "zoom_out" => self.set_zoom(self.settings.zoom - 0.1),
            "zoom_reset" => self.set_zoom(1.0),
            "devtools" => {
                if let Some(t) = self.active_tab() {
                    t.webview.open_devtools();
                }
            }
            "p" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.webview.print();
                }
            }
            "f" => {
                if let Some(t) = self.active_tab() {
                    let _ = t.webview.evaluate_script(FIND_BAR_JS);
                }
            }
            _ => {}
        }
    }

    fn load_profile_state(&mut self, name: &str) {
        let is_default = name == "Default";
        let settings: Settings = load_profile_json(
            name,
            "settings.json",
            if is_default { Some("settings.json") } else { None },
        );
        let bookmarks: Vec<Bookmark> = load_profile_json(
            name,
            "bookmarks.json",
            if is_default { Some("bookmarks.json") } else { None },
        );
        let legacy_hist = legacy_history_file(name);
        let history: Vec<HistoryEntry> =
            load_profile_json(name, "history.json", Some(&legacy_hist));
        let mut downloads: Vec<DownloadEntry> = load_profile_json(name, "downloads.json", None);
        normalize_loaded_downloads(&mut downloads);
        let extensions: Vec<ExtensionRecord> = load_profile_json(name, "extensions.json", None);
        let max_dl_id = downloads.iter().map(|d| d.id).max().unwrap_or(0);
        if self.next_dl_id.load(Ordering::Relaxed) <= max_dl_id {
            self.next_dl_id.store(max_dl_id + 1, Ordering::Relaxed);
        }
        self.settings = settings;
        self.env_hw_accel = self.settings.hardware_acceleration;
        self.bookmarks = bookmarks;
        self.history = history;
        self.downloads = downloads;
        self.extensions = extensions;
        self.extensions_status.clear();
        self.adblock_flag.store(self.settings.adblock, Ordering::Relaxed);
        if let Ok(mut a) = self.allowed.lock() {
            *a = self.settings.allowed_sites.iter().cloned().collect();
        }
        if let Ok(mut ex) = self.adblock_exceptions.lock() {
            *ex = self.settings.adblock_exceptions.iter().cloned().collect();
        }
        if let Ok(mut map) = self.pending_dls.lock() {
            map.clear();
        }
        if let Ok(mut pmap) = self.pending_dls_by_path.lock() {
            pmap.clear();
        }
        self.sync_internal_state();
    }

    fn switch_profile(&mut self, event_loop: &ActiveEventLoop, name: &str) {
        if !self.profiles.iter().any(|p| p.name == name) {
            return;
        }
        if name == self.active_profile {
            return;
        }
        if !self.active_profile.is_empty() {
            self.save_session();
        }
        self.tabs.clear();
        PENDING_POPUPS.with(|m| m.borrow_mut().clear());
        self.pending.clear();
        self.closed_tabs.clear();
        if let Ok(mut s) = self.internal.lock() {
            s.warnings.clear();
        }
        self.ctx = None;
        self.start_pending = true;
        self.active = 0;
        self.active_profile = name.to_string();
        self.load_profile_state(name);
        self.restore_or_start(event_loop);
    }

    fn add_profile(&mut self, event_loop: &ActiveEventLoop, raw: &str) {
        let name = sanitize_name(raw);
        if name.eq_ignore_ascii_case("Incognito") || self.profiles.len() >= MAX_PROFILES {
            return;
        }
        if self.profiles.iter().any(|p| p.name == name) {
            self.switch_profile(event_loop, &name);
            return;
        }
        self.profiles.push(Profile {
            name: name.clone(),
            incognito: false,
        });
        let saved: Vec<Profile> = self
            .profiles
            .iter()
            .filter(|p| !p.incognito)
            .cloned()
            .collect();
        save_json("accounts.json", &saved);
        self.save_session();
        self.leave_incognito();
        self.switch_profile(event_loop, &name);
    }

    fn open_incognito(&mut self, event_loop: &ActiveEventLoop) {
        if self.is_incognito() {
            self.new_tab(event_loop);
            return;
        }
        self.save_session();
        self.tabs.clear();
        PENDING_POPUPS.with(|m| m.borrow_mut().clear());
        self.pending.clear();
        self.closed_tabs.clear();
        if let Ok(mut s) = self.internal.lock() {
            s.warnings.clear();
        }
        self.ctx = None;
        self.start_pending = true;
        self.active = 0;
        self.profiles.retain(|p| !p.incognito);
        self.active_profile = "Incognito".into();
        self.profiles.push(Profile {
            name: "Incognito".into(),
            incognito: true,
        });
        self.history.clear();
        self.downloads.clear();
        self.extensions.clear();
        self.extensions_status.clear();
        self.env_hw_accel = self.settings.hardware_acceleration;
        if let Ok(mut a) = self.allowed.lock() {
            a.clear();
        }
        if let Ok(mut map) = self.pending_dls.lock() {
            map.clear();
        }
        if let Ok(mut pmap) = self.pending_dls_by_path.lock() {
            pmap.clear();
        }
        self.sync_internal_state();
        self.new_tab(event_loop);
    }

    fn leave_incognito(&mut self) {
        let was_incognito = self.is_incognito();
        self.profiles.retain(|p| !p.incognito);
        save_json("accounts.json", &self.profiles);
        if was_incognito {
            self.tabs.clear();
            self.pending.clear();
            self.closed_tabs.clear();
            self.active = 0;
            self.active_profile.clear();
            if let Ok(mut s) = self.internal.lock() {
                s.warnings.clear();
            }
        }
        let dir = std::env::temp_dir().join("rust-chrome-incognito");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn bookmark_add(&mut self) {
        if self.is_incognito() {
            return;
        }
        let Some(t) = self.active_tab() else { return };
        let url = sanitize_bookmark_url(&t.url);
        if url.is_empty() || self.bookmarks.len() >= MAX_BOOKMARKS {
            return;
        }
        if self.bookmarks.iter().any(|b| b.url == url) {
            return;
        }
        self.bookmarks.push(Bookmark {
            title: safe_title(&t.title),
            url,
        });
        save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
        self.sync_ui();
        self.refresh_route_pages("rustchrome://bookmarks");
    }

    fn show_warning(&mut self, id: u64, url: String) {
        let Some(t) = threat(&url) else {
            if let Some(tab) = self.tab(id) {
                let _ = tab.webview.load_url(&url);
            }
            return;
        };
        let token = self.next_warning_token(id);
        if let Some(old) = self.pending.insert(
            id,
            PendingWarning {
                token: token.clone(),
                url: url.clone(),
            },
        ) && let Ok(mut s) = self.internal.lock()
        {
            s.warnings.remove(&old.token);
        }
        if let Ok(mut s) = self.internal.lock() {
            s.warnings.insert(
                token.clone(),
                WarningEntry {
                    url: url.clone(),
                    threat: t,
                },
            );
        }
        if let Some(wv_url) = to_webview_url(&format!("rustchrome://warning?token={token}"))
            && let Some(tab) = self.tab(id)
        {
            tab.allow_internal_nav.store(true, Ordering::Relaxed);
            let _ = tab.webview.load_url(&wv_url);
        }
        self.sync_ui();
    }

    fn show_error_page(&mut self, id: u64, url: String, reason: String) {
        let token = self.next_warning_token(id);
        if let Ok(mut s) = self.internal.lock() {
            if s.errors.len() > 64 {
                s.errors.clear();
            }
            s.errors.insert(token.clone(), ErrorEntry { url, reason });
        }
        if let Some(wv_url) = to_webview_url(&format!("rustchrome://error?token={token}"))
            && let Some(tab) = self.tab(id)
        {
            tab.allow_internal_nav.store(true, Ordering::Relaxed);
            let _ = tab.webview.load_url(&wv_url);
        }
        self.sync_ui();
    }

    fn navigate_internal(&self, id: u64, route: &str) {
        self.sync_internal_state();
        if let Some(wv_url) = to_webview_url(&format!("rustchrome://{route}"))
            && let Some(tab) = self.tab(id)
        {
            tab.allow_internal_nav.store(true, Ordering::Relaxed);
            let _ = tab.webview.load_url(&wv_url);
        }
    }

    fn navigate_to(&mut self, url: &str) {
        let target_url = normalize_with(&self.settings.search_url, url);
        let id = self.active;
        let url_clamped: String = target_url.chars().take(2048).collect();
        if let Some(wv_url) = to_webview_url(&url_clamped) {
            self.sync_internal_state();
            if let Some(tab) = self.tab(id) {
                tab.allow_internal_nav.store(true, Ordering::Relaxed);
                let _ = tab.webview.load_url(&wv_url);
            }
            self.sync_ui();
            return;
        }
        let host = host_of(&url_clamped);
        let is_allowed = self.allowed.lock().map(|a| a.contains(&host)).unwrap_or(false);
        if !is_allowed && threat(&url_clamped).is_some() {
            self.show_warning(id, url_clamped);
            return;
        }
        if let Some(tab) = self.tab(id) {
            let _ = tab.webview.load_url(&url_clamped);
        }
        self.sync_ui();
    }

    fn persist_settings(&self) {
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "settings.json", &self.settings);
        }
    }

    fn persist_downloads(&self) {
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "downloads.json", &self.downloads);
        }
    }

    fn persist_extensions(&self) {
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "extensions.json", &self.extensions);
        }
    }

    fn refresh_route_pages(&self, route_url: &str) {
        self.sync_internal_state();
        for t in &self.tabs {
            if t.url == route_url {
                let _ = t.webview.reload();
            }
        }
    }

    fn refresh_downloads_pages(&self) {
        self.refresh_route_pages("rustchrome://downloads");
        self.sync_badges();
    }

    fn refresh_extensions_pages(&self) {
        self.refresh_route_pages("rustchrome://extensions");
    }

    fn send_omnibox_suggestions(&self, raw_query: &str) {
        let Some(ui) = &self.ui else { return };
        let q = raw_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            let _ = ui.evaluate_script("window.renderSuggestions && window.renderSuggestions([]);");
            return;
        }
        let mut seen = HashSet::new();
        let mut items: Vec<serde_json::Value> = Vec::new();
        let trimmed = raw_query.trim();
        let low_q = trimmed.to_ascii_lowercase();
        if !(low_q.starts_with("http://")
            || low_q.starts_with("https://")
            || low_q.starts_with("rustchrome://")
            || low_q.starts_with("chrome-extension://"))
        {
            let nav_target = normalize_with(&self.settings.search_url, trimmed);
            seen.insert(nav_target.clone());
            let is_direct_url = !trimmed.contains(' ')
                && (trimmed.contains('.') || low_q == "localhost" || low_q.starts_with("localhost:"));
            items.push(serde_json::json!({
                "kind": if is_direct_url { "visit" } else { "search" },
                "title": if is_direct_url {
                    format!("Open {trimmed}")
                } else {
                    format!("Search Google for \"{trimmed}\"")
                },
                "url": nav_target,
            }));
        }
        for b in &self.bookmarks {
            if (b.title.to_ascii_lowercase().contains(&q)
                || b.url.to_ascii_lowercase().contains(&q))
                && seen.insert(b.url.clone())
            {
                items.push(serde_json::json!({
                    "kind": "bookmark",
                    "title": b.title,
                    "url": b.url,
                }));
                if items.len() >= 6 {
                    break;
                }
            }
        }
        if items.len() < 6 {
            for h in self.history.iter().rev() {
                if (h.title.to_ascii_lowercase().contains(&q)
                    || h.url.to_ascii_lowercase().contains(&q))
                    && seen.insert(h.url.clone())
                {
                    items.push(serde_json::json!({
                        "kind": "history",
                        "title": h.title,
                        "url": h.url,
                    }));
                    if items.len() >= 6 {
                        break;
                    }
                }
            }
        }
        let json = serde_json::to_string(&items).unwrap_or_else(|_| "[]".into());
        let _ = ui.evaluate_script(&format!(
            "window.renderSuggestions && window.renderSuggestions({json});"
        ));
    }

    fn open_download(&self, dl_id: u64) {
        let Some(entry) = self.downloads.iter().find(|d| d.id == dl_id) else {
            return;
        };
        if entry.status != DownloadStatus::Completed || entry.dangerous {
            return;
        }
        if is_dangerous_download(&entry.filename) {
            return;
        }
        let path = Path::new(&entry.path);
        if let Ok(canon) = path.canonicalize() {
            let clean = clean_local_path(&canon);
            if is_dangerous_download(&clean.to_string_lossy()) {
                return;
            }
            if clean.is_file() {
                let _ = Command::new("explorer.exe").arg(clean).spawn();
            }
        }
    }

    fn reveal_download(&self, dl_id: u64) {
        let Some(entry) = self.downloads.iter().find(|d| d.id == dl_id) else {
            return;
        };
        let path = Path::new(&entry.path);
        if let Ok(canon) = path.canonicalize() {
            let clean = clean_local_path(&canon);
            let _ = Command::new("explorer.exe")
                .arg(format!("/select,{}", clean.display()))
                .spawn();
        } else if let Some(parent) = path.parent()
            && let Ok(canon_parent) = parent.canonicalize()
            && canon_parent.is_dir()
        {
            let clean_parent = clean_local_path(&canon_parent);
            let _ = Command::new("explorer.exe").arg(clean_parent).spawn();
        }
    }
}

impl ApplicationHandler<Cmd> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("rust-chrome")
            .with_inner_size(LogicalSize::new(1280.0, 820.0))
            .with_min_inner_size(LogicalSize::new(760.0, 480.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => w,
            Err(_) => {
                event_loop.exit();
                return;
            }
        };
        self.dpr = window.scale_factor();
        let (w, _h) = self.size();

        let Some(proxy) = self.proxy.clone() else {
            event_loop.exit();
            return;
        };
        let p = proxy.clone();
        let ui_builder = WebViewBuilder::new()
            .with_bounds(rect(0.0, 0.0, w, CHROME_H))
            .with_transparent(true)
            .with_accept_first_mouse(true)
            .with_hotkeys_zoom(false)
            .with_devtools(false)
            .with_focused(true)
            .with_navigation_handler(|u| u == "about:blank" || u.starts_with("data:text/html"))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |req: HttpRequest<String>| {
                dispatch_ui(&p, req.body());
            })
            .with_html(ui_html());
        #[cfg(target_os = "windows")]
        let ui_builder = ui_builder.with_default_context_menus(false);
        let ui = ui_builder.build_as_child(&window);

        match ui {
            Ok(u) => {
                #[cfg(target_os = "windows")]
                {
                    self.chrome_ua = derive_chrome_user_agent(&u);
                }
                self.ui = Some(u);
                self.window = Some(Arc::new(window));
                self.restore_or_start(event_loop);
            }
            Err(_) => {
                window.set_visible(false);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized(_) => self.layout(),
            WindowEvent::CloseRequested => {
                self.save_session();
                self.leave_incognito();
                event_loop.exit();
            }
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Cmd) {
        enum Nav {
            Back,
            Forward,
            Reload,
        }
        let (target, action) = match event {
            Cmd::Back => (Some(self.active), Nav::Back),
            Cmd::Forward => (Some(self.active), Nav::Forward),
            Cmd::Reload => (Some(self.active), Nav::Reload),
            Cmd::Home => {
                let home = self.settings.home.clone();
                self.navigate_to(&home);
                return;
            }
            Cmd::Nav(url) => {
                self.navigate_to(&url);
                return;
            }
            Cmd::OpenUrlNewTab(url) => {
                let target = normalize_with(&self.settings.search_url, &url);
                let low = target.to_ascii_lowercase();
                if (low.starts_with("http://") || low.starts_with("https://"))
                    && !is_internal_webview_url(&target)
                {
                    let _ = self.open_tab(event_loop, Some(&target), false, None);
                    self.save_session();
                }
                return;
            }
            Cmd::AdoptPopup(id) => {
                let maybe_tab = PENDING_POPUPS.with(|m| m.borrow_mut().remove(&id));
                if let Some(tab) = maybe_tab {
                    self.tabs.push(tab);
                    self.start_pending = false;
                    self.active = id;
                    self.show_active();
                    self.layout();
                    self.sync_ui();
                    self.set_title();
                    self.save_session();
                }
                return;
            }
            Cmd::Proceed(id, token) => {
                let matches = self
                    .pending
                    .get(&id)
                    .is_some_and(|p| p.token == token);
                if matches && let Some(p) = self.pending.remove(&id) {
                    if let Ok(mut s) = self.internal.lock() {
                        s.warnings.remove(&p.token);
                    }
                    let host = host_of(&p.url);
                    if let Ok(mut a) = self.allowed.lock() {
                        a.insert(host.clone());
                    }
                    if !self.is_incognito() && !self.settings.allowed_sites.contains(&host) {
                        self.settings.allowed_sites.push(host);
                        self.persist_settings();
                    }
                    if let Some(t) = self.tab(id) {
                        let _ = t.webview.load_url(&p.url);
                    }
                }
                return;
            }
            Cmd::LinkBlocked(id, url) => {
                let url: String = url.chars().take(2048).collect();
                self.show_warning(id, url);
                return;
            }
            Cmd::Cancel(id, token) => {
                let matches = self
                    .pending
                    .get(&id)
                    .is_some_and(|p| p.token == token);
                if matches && let Some(p) = self.pending.remove(&id) {
                    if let Ok(mut s) = self.internal.lock() {
                        s.warnings.remove(&p.token);
                    }
                    self.navigate_internal(id, "newtab");
                }
                return;
            }
            Cmd::NewTab => {
                self.new_tab(event_loop);
                return;
            }
            Cmd::CloseTab(id) => {
                self.close_tab(id, event_loop);
                return;
            }
            Cmd::ReopenClosedTab => {
                self.reopen_closed_tab(event_loop);
                return;
            }
            Cmd::Activate(id) => {
                self.ui_overlay = false;
                self.activate(id);
                return;
            }
            Cmd::ReloadTab(id) => {
                if let Some(t) = self.tab(id) {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = t.webview.reload();
                }
                return;
            }
            Cmd::Duplicate(id) => {
                let (url, pinned, title) = self
                    .tab(id)
                    .map(|t| (t.url.clone(), t.pinned, t.title.clone()))
                    .unwrap_or_else(|| (self.settings.home.clone(), false, String::new()));
                let target = if url.is_empty() {
                    self.settings.home.clone()
                } else {
                    url
                };
                if self
                    .open_tab(event_loop, Some(&target), pinned, Some(&title))
                    .is_some()
                {
                    self.save_session();
                }
                return;
            }
            Cmd::TogglePin(id) => {
                let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                let now_pinned = !self.tabs[pos].pinned;
                self.tabs[pos].pinned = now_pinned;
                let tab = self.tabs.remove(pos);
                let insert_at = if now_pinned {
                    self.tabs.iter().filter(|t| t.pinned).count()
                } else {
                    self.tabs.len()
                };
                self.tabs.insert(insert_at, tab);
                self.save_session();
                self.sync_ui();
                return;
            }
            Cmd::ToggleMute(id) => {
                #[cfg(target_os = "windows")]
                if let Some(t) = self.tab(id) {
                    toggle_webview_mute(&t.webview);
                }
                #[cfg(not(target_os = "windows"))]
                let _ = id;
                return;
            }
            Cmd::TabAudioChanged(id, audible, muted) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.audible = audible;
                    t.muted = muted;
                }
                self.sync_ui();
                return;
            }
            Cmd::NavigationFailed { id, url, status } => {
                self.show_error_page(id, url, status);
                return;
            }
            Cmd::CloseOthers(id) => {
                let mut kept = Vec::with_capacity(self.tabs.len());
                let mut closed = Vec::new();
                for t in self.tabs.drain(..) {
                    if t.id == id || t.pinned {
                        kept.push(t);
                    } else {
                        closed.push(t);
                    }
                }
                self.tabs = kept;
                for t in &closed {
                    self.record_closed_tab(t);
                }
                if self.tab(self.active).is_none()
                    && let Some(first) = self.tabs.first()
                {
                    self.active = first.id;
                }
                self.save_session();
                self.show_active();
                self.sync_ui();
                self.set_title();
                return;
            }
            Cmd::CloseRight(id) => {
                if let Some(pos) = self.tabs.iter().position(|t| t.id == id) {
                    let mut i = self.tabs.len();
                    let mut closed = Vec::new();
                    while i > pos + 1 {
                        i -= 1;
                        if !self.tabs[i].pinned {
                            closed.push(self.tabs.remove(i));
                        }
                    }
                    for t in closed.iter().rev() {
                        self.record_closed_tab(t);
                    }
                }
                if self.tab(self.active).is_none()
                    && let Some(fallback) = self.tab(id).or_else(|| self.tabs.last())
                {
                    self.active = fallback.id;
                }
                self.save_session();
                self.show_active();
                self.sync_ui();
                self.set_title();
                return;
            }
            Cmd::Key(k) => {
                self.key(&k, event_loop);
                return;
            }
            Cmd::BookmarkAdd => {
                self.bookmark_add();
                return;
            }
            Cmd::BookmarkRemove(i) => {
                if !self.is_incognito() && i < self.bookmarks.len() {
                    self.bookmarks.remove(i);
                    save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://bookmarks");
                }
                return;
            }
            Cmd::AccountSwitch(name) => {
                self.ui_overlay = false;
                self.save_session();
                self.leave_incognito();
                self.switch_profile(event_loop, &name);
                return;
            }
            Cmd::AccountNew(name) => {
                self.ui_overlay = false;
                self.add_profile(event_loop, &name);
                return;
            }
            Cmd::Incognito => {
                self.ui_overlay = false;
                self.open_incognito(event_loop);
                return;
            }
            Cmd::Theme => {
                self.settings.theme = if self.settings.theme == "dark" {
                    "light".into()
                } else {
                    "dark".into()
                };
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                return;
            }
            Cmd::Adblock => {
                self.settings.adblock = !self.settings.adblock;
                self.adblock_flag.store(self.settings.adblock, Ordering::Relaxed);
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                if let Some(t) = self.active_tab() {
                    let _ = t.webview.reload();
                }
                return;
            }
            Cmd::ToggleAdblockSite => {
                let Some(host) = self.active_tab().map(|t| host_of(&t.url)).filter(|h| !h.is_empty()) else {
                    return;
                };
                if let Some(pos) = self
                    .settings
                    .adblock_exceptions
                    .iter()
                    .position(|s| s.eq_ignore_ascii_case(&host))
                {
                    self.settings.adblock_exceptions.remove(pos);
                } else {
                    self.settings.adblock_exceptions.push(host);
                }
                if let Ok(mut ex) = self.adblock_exceptions.lock() {
                    *ex = self.settings.adblock_exceptions.iter().cloned().collect();
                }
                self.persist_settings();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                if let Some(t) = self.active_tab() {
                    let _ = t.webview.reload();
                }
                return;
            }
            Cmd::RemoveAdblockException(site) => {
                let target = site.trim().to_ascii_lowercase();
                let before = self.settings.adblock_exceptions.len();
                self.settings
                    .adblock_exceptions
                    .retain(|s| !s.eq_ignore_ascii_case(&target));
                if self.settings.adblock_exceptions.len() != before {
                    if let Ok(mut ex) = self.adblock_exceptions.lock() {
                        *ex = self.settings.adblock_exceptions.iter().cloned().collect();
                    }
                    self.persist_settings();
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::ToggleRestoreSession => {
                self.settings.restore_session = !self.settings.restore_session;
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                return;
            }
            Cmd::ToggleHardwareAcceleration => {
                self.settings.hardware_acceleration = !self.settings.hardware_acceleration;
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SetHome(u) => {
                if let Some(clean) = sanitize_home_url(&self.settings.search_url, &u) {
                    self.settings.home = clean;
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_ui();
                }
                return;
            }
            Cmd::SetSearch(u) => {
                if let Some(clean) = sanitize_search_url(&u) {
                    self.settings.search_url = clean;
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_ui();
                }
                return;
            }
            Cmd::SetUiOverlay(open) => {
                if self.ui_overlay != open {
                    self.ui_overlay = open;
                    self.layout();
                }
                return;
            }
            Cmd::OmniboxQuery(q) => {
                self.send_omnibox_suggestions(&q);
                return;
            }
            Cmd::ResetWarnings => {
                if let Ok(mut a) = self.allowed.lock() {
                    a.clear();
                }
                if !self.settings.allowed_sites.is_empty() {
                    self.settings.allowed_sites.clear();
                    self.persist_settings();
                }
                self.sync_internal_state();
                self.sync_ui();
                return;
            }
            Cmd::Print => {
                if let Some(t) = self.active_tab() {
                    let _ = t.webview.print();
                }
                return;
            }
            Cmd::Find => {
                if let Some(t) = self.active_tab() {
                    let _ = t.webview.evaluate_script(FIND_BAR_JS);
                }
                return;
            }
            Cmd::Fullscreen => {
                if let Some(w) = &self.window {
                    let fs = w.fullscreen().is_none();
                    w.set_fullscreen(fs.then_some(Fullscreen::Borderless(None)));
                }
                return;
            }
            Cmd::ClearData => {
                if let Some(t) = self.tabs.first() {
                    let _ = t.webview.clear_all_browsing_data();
                }
                self.history.clear();
                self.downloads.retain(|d| d.status == DownloadStatus::InProgress);
                self.closed_tabs.clear();
                self.sync_internal_state();
                if !self.is_incognito() {
                    save_profile_json(&self.active_profile, "history.json", &self.history);
                    self.persist_downloads();
                    self.save_session();
                }
                self.refresh_route_pages("rustchrome://history");
                self.refresh_downloads_pages();
                self.sync_ui();
                return;
            }
            Cmd::ZoomStep(d) => {
                self.set_zoom(self.settings.zoom + d);
                return;
            }
            Cmd::History => {
                self.navigate_internal(self.active, "history");
                return;
            }
            Cmd::Downloads => {
                self.navigate_internal(self.active, "downloads");
                return;
            }
            Cmd::Bookmarks => {
                self.navigate_internal(self.active, "bookmarks");
                return;
            }
            Cmd::Settings => {
                self.navigate_internal(self.active, "settings");
                return;
            }
            Cmd::Extensions => {
                self.navigate_internal(self.active, "extensions");
                return;
            }
            Cmd::Help => {
                self.navigate_internal(self.active, "help");
                return;
            }
            Cmd::Shortcuts => {
                self.navigate_internal(self.active, "shortcuts");
                return;
            }
            Cmd::Exit => {
                self.save_session();
                self.leave_incognito();
                event_loop.exit();
                return;
            }
            Cmd::UrlChanged(id, url) => {
                let url: String = url.chars().take(2048).collect();
                let low = url.to_ascii_lowercase();
                if (low.starts_with("http://") || low.starts_with("https://"))
                    && !is_internal_webview_url(&url)
                {
                    let dup = self.history.last().is_some_and(|e| e.url == url);
                    if !dup && url != "about:blank" && !self.is_incognito() {
                        self.history.push(HistoryEntry {
                            title: String::new(),
                            url: url.clone(),
                        });
                        if self.history.len() > 500 {
                            self.history.remove(0);
                        }
                        self.sync_internal_state();
                        save_profile_json(&self.active_profile, "history.json", &self.history);
                    }
                }
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    if let Ok(mut th) = t.current_host.lock() {
                        *th = host_of(&url);
                    }
                    t.url = url;
                }
                self.save_session();
                if id == self.active {
                    self.set_title();
                }
                self.sync_ui();
                return;
            }
            Cmd::TitleChanged(id, title) => {
                let title = safe_title(&title);
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.title = title.clone();
                    if let Some(h) = self.history.iter_mut().rev().find(|e| e.url == t.url) {
                        h.title = title;
                    }
                }
                self.save_session();
                if id == self.active {
                    self.set_title();
                }
                self.sync_ui();
                return;
            }
            Cmd::LoadStateChanged(id, loading, url) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.loading = loading;
                    if !url.is_empty() && url != "about:blank" {
                        let clamped: String = url.chars().take(2048).collect();
                        let low = clamped.to_ascii_lowercase();
                        if low.starts_with("rustchrome://") || low.starts_with("chrome-extension://") {
                            if let Ok(mut th) = t.current_host.lock() {
                                th.clear();
                            }
                        } else if let Ok(mut th) = t.current_host.lock() {
                            *th = host_of(&clamped);
                        }
                        t.url = clamped;
                    }
                }
                self.sync_ui();
                return;
            }
            Cmd::AdBlocked(id) => {
                if id == self.active {
                    self.sync_badges();
                }
                return;
            }
            Cmd::DownloadStarted {
                id,
                url,
                filename,
                path,
            } => {
                let dangerous = is_dangerous_download(&filename);
                self.downloads.push(DownloadEntry {
                    id,
                    url,
                    filename,
                    path,
                    status: DownloadStatus::InProgress,
                    dangerous,
                });
                while self.downloads.len() > MAX_DOWNLOADS {
                    self.downloads.remove(0);
                }
                self.persist_downloads();
                self.refresh_downloads_pages();
                return;
            }
            Cmd::DownloadCompleted {
                id,
                url,
                path,
                success,
            } => {
                if let Ok(mut map) = self.pending_dls.lock()
                    && let Some(q) = map.get_mut(&url)
                {
                    q.retain(|&x| x != id);
                    if q.is_empty() {
                        map.remove(&url);
                    }
                }
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                    entry.status = if success {
                        DownloadStatus::Completed
                    } else {
                        DownloadStatus::Failed
                    };
                    if let Some(p) = path {
                        entry.path = p;
                    }
                }
                self.persist_downloads();
                self.refresh_downloads_pages();
                return;
            }
            Cmd::OpenDownload(id) => {
                self.open_download(id);
                return;
            }
            Cmd::RevealDownload(id) => {
                self.reveal_download(id);
                return;
            }
            Cmd::ClearDownloads => {
                self.downloads.retain(|d| d.status == DownloadStatus::InProgress);
                self.persist_downloads();
                self.refresh_downloads_pages();
                return;
            }
            Cmd::InstallExtension(path_str) => {
                if self.is_incognito() {
                    return;
                }
                let raw = path_str.trim().trim_matches('"');
                let src_path = Path::new(raw);
                if src_path.is_file()
                    && src_path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                {
                    let profile_name = self.active_profile.clone();
                    let stem = sanitize_name(
                        src_path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("extension"),
                    );
                    let zip_src = clean_local_path(&src_path.canonicalize().unwrap_or_else(|_| src_path.to_path_buf()));
                    let mut dest = extensions_dir_for(&profile_name).join(&stem);
                    if dest.exists() {
                        let ts = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        dest = extensions_dir_for(&profile_name).join(format!("{stem}-{ts}"));
                    }
                    if let Some(proxy) = self.proxy.clone() {
                        std::thread::spawn(move || {
                            if std::fs::create_dir_all(&dest).is_err() {
                                let _ = proxy.send_event(Cmd::ExtensionStatus(
                                    "Failed to create extension directory.".into(),
                                ));
                                return;
                            }
                            let mut cmd = Command::new("powershell.exe");
                            cmd.args([
                                "-NoProfile",
                                "-STA",
                                "-Command",
                                "Expand-Archive -LiteralPath $env:RC_ZIP_SRC -DestinationPath $env:RC_ZIP_DST -Force",
                            ])
                            .env("RC_ZIP_SRC", &zip_src)
                            .env("RC_ZIP_DST", &dest);
                            #[cfg(target_os = "windows")]
                            {
                                use std::os::windows::process::CommandExt;
                                cmd.creation_flags(0x0800_0000);
                            }
                            match cmd.output() {
                                Ok(o) if o.status.success() => {
                                    if let Some(root) = resolve_extension_root(&dest) {
                                        let clean = clean_local_path(&root);
                                        let _ = proxy.send_event(Cmd::InstallExtension(
                                            clean.to_string_lossy().to_string(),
                                        ));
                                    } else {
                                        let _ = std::fs::remove_dir_all(&dest);
                                        let _ = proxy.send_event(Cmd::ExtensionStatus(
                                            "ZIP archive does not contain manifest.json.".into(),
                                        ));
                                    }
                                }
                                _ => {
                                    let _ = std::fs::remove_dir_all(&dest);
                                    let _ = proxy.send_event(Cmd::ExtensionStatus(
                                        "Failed to extract ZIP extension archive.".into(),
                                    ));
                                }
                            }
                        });
                    }
                    return;
                }
                match inspect_extension_dir(src_path) {
                    Ok(info) => {
                        let canon = clean_local_path(
                            &src_path
                                .canonicalize()
                                .unwrap_or_else(|_| src_path.to_path_buf()),
                        );
                        #[cfg(target_os = "windows")]
                        if let Some(tab) = self.tabs.first()
                            && let Some(proxy) = self.proxy.clone()
                        {
                            install_webview_extension(&tab.webview, &canon, info, proxy);
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            let _ = info;
                            self.extensions_status =
                                "Chrome extensions require Windows WebView2 runtime.".into();
                            self.refresh_extensions_pages();
                        }
                    }
                    Err(e) => {
                        self.extensions_status = e;
                        self.refresh_extensions_pages();
                    }
                }
                return;
            }
            Cmd::PickExtensionDir => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'Select unpacked Chrome extension folder (with manifest.json)'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }",
                        proxy,
                    );
                }
                return;
            }
            Cmd::PickExtensionZip => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Chrome Extension ZIP (*.zip)|*.zip'; $f.Title = 'Select Chrome Extension .zip archive'; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $f.FileName }",
                        proxy,
                    );
                }
                return;
            }
            Cmd::ExtensionPicked(Some(dir)) => {
                if let Some(proxy) = &self.proxy {
                    let _ = proxy.send_event(Cmd::InstallExtension(dir));
                }
                return;
            }
            Cmd::ExtensionPicked(None) => {
                return;
            }
            Cmd::ExtensionInstalled(record) => {
                let id = record.id.clone();
                let path = record.path.clone();
                self.extensions.retain(|r| r.id != id && (path.is_empty() || r.path != path));
                self.extensions.push(record);
                self.persist_extensions();
                self.sync_ui();
                self.refresh_extensions_pages();
                return;
            }
            Cmd::ToggleExtension(id, enabled) => {
                if self.is_incognito() {
                    return;
                }
                #[cfg(target_os = "windows")]
                if let Some(tab) = self.tabs.first()
                    && let Some(proxy) = self.proxy.clone()
                {
                    toggle_webview_extension(
                        &tab.webview,
                        id,
                        enabled,
                        self.extensions.clone(),
                        proxy,
                    );
                }
                return;
            }
            Cmd::RemoveExtension(id) => {
                if self.is_incognito() {
                    return;
                }
                let managed_dir = extensions_dir_for(&self.active_profile);
                let cleanup_dir = self
                    .extensions
                    .iter()
                    .find(|e| e.id == id)
                    .map(|e| std::path::PathBuf::from(&e.path))
                    .filter(|p| p.starts_with(&managed_dir))
                    .map(|p| {
                        // Delete only the immediate child directory inside managed extensions/
                        p.ancestors()
                            .find(|a| a.parent() == Some(managed_dir.as_path()))
                            .map(Path::to_path_buf)
                            .unwrap_or(p)
                    });
                #[cfg(target_os = "windows")]
                if let Some(tab) = self.tabs.first()
                    && let Some(proxy) = self.proxy.clone()
                {
                    remove_webview_extension(
                        &tab.webview,
                        id,
                        cleanup_dir,
                        self.extensions.clone(),
                        proxy,
                    );
                }
                #[cfg(not(target_os = "windows"))]
                let _ = cleanup_dir;
                return;
            }
            Cmd::OpenExtensionPage(id, rel_page) => {
                if let Some(url) = extension_page_url(&id, &rel_page) {
                    let _ = self.open_tab(event_loop, Some(&url), false, None);
                    self.save_session();
                }
                return;
            }
            Cmd::ExtensionsSynced(records) => {
                self.extensions = records;
                self.persist_extensions();
                self.sync_ui();
                self.refresh_extensions_pages();
                return;
            }
            Cmd::ExtensionStatus(msg) => {
                self.extensions_status = msg;
                self.refresh_extensions_pages();
                return;
            }
        };
        let Some(id) = target else { return };
        let Some(t) = self.tab(id) else { return };
        t.allow_internal_nav.store(true, Ordering::Relaxed);
        match action {
            Nav::Back => {
                let _ = t.webview.go_back();
            }
            Nav::Forward => {
                let _ = t.webview.go_forward();
            }
            Nav::Reload => {
                let _ = t.webview.reload();
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn derive_chrome_user_agent(wv: &WebView) -> Option<String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings2;
    use webview2_com::take_pwstr;
    use windows_core::{Interface, PWSTR};

    unsafe {
        let s2: ICoreWebView2Settings2 = wv.webview().Settings().ok()?.cast().ok()?;
        let mut p = PWSTR::null();
        s2.UserAgent(&mut p).ok()?;
        let ua = take_pwstr(p);
        let clean = if let Some(idx) = ua.find(" Edg/") {
            ua[..idx].to_string()
        } else {
            ua
        };
        if clean.is_empty() { None } else { Some(clean) }
    }
}

struct TabInit<'a> {
    initial_url: Option<&'a str>,
    display_url: String,
    allow_internal_initial: bool,
    pinned: bool,
    initial_title: Option<&'a str>,
}

fn build_tab_from_env(
    env: TabEnv,
    id: u64,
    mut builder: WebViewBuilder,
    init: TabInit<'_>,
) -> Option<Tab> {
    let TabInit {
        initial_url,
        display_url,
        allow_internal_initial,
        pinned,
        initial_title,
    } = init;
    let win_size = env.window.inner_size().to_logical::<f64>(env.dpr);
    let (w, h) = (win_size.width, win_size.height);
    let ad_blocked = Arc::new(AtomicUsize::new(0));
    let ad_nav = ad_blocked.clone();
    let tab_host = Arc::new(Mutex::new(host_of(&display_url)));
    let tab_host_nav = tab_host.clone();
    let tab_host_sub = tab_host.clone();
    let allow_internal_nav = Arc::new(AtomicBool::new(allow_internal_initial));
    let allow_internal_nav_cb = allow_internal_nav.clone();

    let p1 = env.proxy.clone();
    let p2 = env.proxy.clone();
    let p3 = env.proxy.clone();
    let p4 = env.proxy.clone();
    let p5 = env.proxy.clone();
    let p_dl_start = env.proxy.clone();
    let p_dl_done = env.proxy.clone();
    let internal_arc = env.internal.clone();
    let adblock_arc = env.adblock_flag.clone();
    let adblock_ex_nav = env.adblock_exceptions.clone();
    let adblock_ex_sub = env.adblock_exceptions.clone();
    let allowed_arc = env.allowed.clone();
    let allowed_dl = env.allowed.clone();
    let dl_seq = env.next_dl_id.clone();
    let dl_map_start = env.pending_dls.clone();
    let dl_map_done = env.pending_dls.clone();
    let dl_path_start = env.pending_dls_by_path.clone();
    let dl_path_done = env.pending_dls_by_path.clone();
    let env_for_popup = env.clone();

    if let Some(ua) = env.chrome_ua.as_deref() {
        builder = builder.with_user_agent(ua);
    }

    builder = builder
        .with_bounds(rect(0.0, CHROME_H, w, h - CHROME_H))
        .with_accept_first_mouse(true)
        .with_devtools(true)
        .with_incognito(env.incognito)
        .with_initialization_script(env.init_js)
        .with_custom_protocol("rustchrome".into(), move |_id, req| {
            handle_protocol_request(&internal_arc, req)
        })
        .with_ipc_handler(move |req: HttpRequest<String>| {
            let source_uri = req.uri().to_string();
            dispatch_content(&p1, id, &source_uri, req.body());
        })
        .with_navigation_handler(move |url: String| {
            if is_internal_webview_url(&url) {
                let allowed_nav = allow_internal_nav_cb.swap(false, Ordering::Relaxed)
                    || tab_host_nav.lock().map(|h| h.is_empty()).unwrap_or(false);
                if !allowed_nav {
                    return false;
                }
                ad_nav.store(0, Ordering::Relaxed);
                if let Ok(mut th) = tab_host_nav.lock() {
                    th.clear();
                }
                let display = from_webview_url(&url).unwrap_or(url);
                let _ = p2.send_event(Cmd::UrlChanged(id, display));
                return true;
            }
            allow_internal_nav_cb.store(false, Ordering::Relaxed);
            if url.to_ascii_lowercase().starts_with("chrome-extension://") {
                ad_nav.store(0, Ordering::Relaxed);
                if let Ok(mut th) = tab_host_nav.lock() {
                    th.clear();
                }
                let _ = p2.send_event(Cmd::UrlChanged(id, url));
                return true;
            }
            let host = host_of(&url);
            let site_paused = adblock_ex_nav
                .lock()
                .map(|ex| host_is_whitelisted(&host, &ex))
                .unwrap_or(false);
            if adblock_arc.load(Ordering::Relaxed) && !site_paused && blocked(&url) {
                ad_nav.fetch_add(1, Ordering::Relaxed);
                let _ = p2.send_event(Cmd::AdBlocked(id));
                return false;
            }
            if threat(&url).is_some() {
                let is_allowed = allowed_arc
                    .lock()
                    .map(|a| a.contains(&host))
                    .unwrap_or(false);
                if !is_allowed {
                    let _ = p2.send_event(Cmd::LinkBlocked(id, url));
                    return false;
                }
            }
            ad_nav.store(0, Ordering::Relaxed);
            if let Ok(mut th) = tab_host_nav.lock() {
                *th = host;
            }
            let _ = p2.send_event(Cmd::UrlChanged(id, url));
            true
        })
        .with_on_page_load_handler(move |ev, url| {
            let display = from_webview_url(&url).unwrap_or(url);
            let loading = matches!(ev, PageLoadEvent::Started);
            let _ = p5.send_event(Cmd::LoadStateChanged(id, loading, display));
        })
        .with_document_title_changed_handler(move |title: String| {
            let _ = p3.send_event(Cmd::TitleChanged(id, title));
        })
        .with_new_window_req_handler(move |url: String, features: wry::NewWindowFeatures| {
            let trimmed = url.trim();
            let low = trimmed.to_ascii_lowercase();
            if !(low.starts_with("http://") || low.starts_with("https://"))
                || is_internal_webview_url(trimmed)
            {
                return wry::NewWindowResponse::Deny;
            }
            let clamped: String = trimmed.chars().take(2048).collect();
            let host = host_of(&clamped);
            let is_allowed = env_for_popup
                .allowed
                .lock()
                .map(|a| a.contains(&host))
                .unwrap_or(false);
            if !is_allowed && threat(&clamped).is_some() {
                let _ = p4.send_event(Cmd::OpenUrlNewTab(clamped));
                return wry::NewWindowResponse::Deny;
            }
            #[cfg(target_os = "windows")]
            {
                let popup_id = env_for_popup.next_id.fetch_add(1, Ordering::Relaxed);
                let popup_builder =
                    WebViewBuilder::new().with_environment(features.opener.environment);
                if let Some(tab) = build_tab_from_env(
                    env_for_popup.clone(),
                    popup_id,
                    popup_builder,
                    TabInit {
                        initial_url: None,
                        display_url: clamped.clone(),
                        allow_internal_initial: false,
                        pinned: false,
                        initial_title: None,
                    },
                ) {
                    let core_wv = tab.webview.webview();
                    PENDING_POPUPS.with(|m| {
                        m.borrow_mut().insert(popup_id, tab);
                    });
                    let _ = p4.send_event(Cmd::AdoptPopup(popup_id));
                    return wry::NewWindowResponse::Create { webview: core_wv };
                }
            }
            #[cfg(not(target_os = "windows"))]
            let _ = features;
            let _ = p4.send_event(Cmd::OpenUrlNewTab(clamped));
            wry::NewWindowResponse::Deny
        })
        .with_download_started_handler(move |url: String, path: &mut std::path::PathBuf| {
            if threat(&url).is_some() {
                let host = host_of(&url);
                let is_allowed = allowed_dl.lock().map(|a| a.contains(&host)).unwrap_or(false);
                if !is_allowed {
                    return false;
                }
            }
            let unique = unique_download_path(path);
            *path = unique.clone();
            let dl_id = dl_seq.fetch_add(1, Ordering::Relaxed);
            let filename = unique
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("download")
                .to_string();
            let path_str = unique.to_string_lossy().to_string();
            if let Ok(mut pmap) = dl_path_start.lock() {
                pmap.insert(path_str.clone(), dl_id);
            }
            if let Ok(mut map) = dl_map_start.lock() {
                map.entry(url.clone()).or_default().push_back(dl_id);
            }
            let _ = p_dl_start.send_event(Cmd::DownloadStarted {
                id: dl_id,
                url,
                filename,
                path: path_str,
            });
            true
        })
        .with_download_completed_handler(move |url: String, path: Option<std::path::PathBuf>, success: bool| {
            let path_str = path.map(|p| p.to_string_lossy().to_string());
            let by_path = path_str.as_ref().and_then(|ps| {
                dl_path_done.lock().ok().and_then(|mut m| m.remove(ps))
            });
            let dl_id = by_path
                .or_else(|| {
                    dl_map_done
                        .lock()
                        .ok()
                        .and_then(|mut map| map.get_mut(&url).and_then(|q| q.pop_front()))
                })
                .unwrap_or(0);
            let _ = p_dl_done.send_event(Cmd::DownloadCompleted {
                id: dl_id,
                url,
                path: path_str,
                success,
            });
        });

    #[cfg(target_os = "windows")]
    {
        builder = builder
            .with_https_scheme(true)
            .with_browser_extensions_enabled(!env.incognito);
        if !env.env_hw_accel {
            builder = builder.with_additional_browser_args(
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu",
            );
        }
    }

    if let Some(u) = initial_url {
        builder = builder.with_url(u);
    }

    let wv = builder.build_as_child(&*env.window).ok()?;
    if (env.zoom - 1.0).abs() > 0.001 {
        let _ = wv.zoom(env.zoom);
    }
    #[cfg(target_os = "windows")]
    {
        configure_password_autosave(&wv, !env.incognito);
        attach_accelerators(&wv, env.proxy.clone());
        attach_tab_audio_and_errors(&wv, id, env.proxy.clone());
        attach_subresource_adblock(
            &wv,
            id,
            env.adblock_flag,
            adblock_ex_sub,
            tab_host_sub,
            ad_blocked.clone(),
            env.proxy,
        );
    }
    let title = initial_title
        .filter(|t| !t.trim().is_empty())
        .map(safe_title)
        .unwrap_or_else(|| "New Tab".into());
    Some(Tab {
        id,
        title,
        url: display_url,
        pinned,
        loading: true,
        audible: false,
        muted: false,
        ad_blocked,
        current_host: tab_host,
        allow_internal_nav,
        webview: wv,
    })
}

#[cfg(target_os = "windows")]
fn configure_password_autosave(wv: &WebView, enabled: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_13, ICoreWebView2Profile6, ICoreWebView2Settings4,
    };
    use windows_core::Interface;

    let core = wv.webview();
    unsafe {
        if let Ok(settings) = core.Settings()
            && let Ok(s4) = settings.cast::<ICoreWebView2Settings4>()
        {
            let _ = s4.SetIsPasswordAutosaveEnabled(enabled);
            let _ = s4.SetIsGeneralAutofillEnabled(enabled);
        }
        if let Ok(core13) = core.cast::<ICoreWebView2_13>()
            && let Ok(prof) = core13.Profile()
            && let Ok(p6) = prof.cast::<ICoreWebView2Profile6>()
        {
            let _ = p6.SetIsPasswordAutosaveEnabled(enabled);
            let _ = p6.SetIsGeneralAutofillEnabled(enabled);
        }
    }
}

#[cfg(target_os = "windows")]
fn attach_accelerators(wv: &WebView, proxy: EventLoopProxy<Cmd>) {
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
    };

    let ctrl = wv.controller();
    let mut token: i64 = 0;
    unsafe {
        let _ = ctrl.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut vk: u32 = 0;
                args.VirtualKey(&mut vk)?;
                let ctrl_down = GetKeyState(VK_CONTROL.0 as i32) < 0;
                let shift_down = GetKeyState(VK_SHIFT.0 as i32) < 0;
                let alt_down = GetKeyState(VK_MENU.0 as i32) < 0;
                let mod_only = ctrl_down && !shift_down && !alt_down;

                let cmd = match vk {
                    0x4C if mod_only => Some(Cmd::Key("l".into())), // Ctrl+L
                    0x54 if mod_only => Some(Cmd::Key("t".into())), // Ctrl+T
                    0x57 if mod_only => Some(Cmd::Key("w".into())), // Ctrl+W
                    0x52 if mod_only => Some(Cmd::Key("r".into())), // Ctrl+R
                    0x74 if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Key("r".into())), // F5
                    0x50 if mod_only => Some(Cmd::Print),           // Ctrl+P
                    0x46 if mod_only => Some(Cmd::Find),            // Ctrl+F
                    0x48 if mod_only => Some(Cmd::History),         // Ctrl+H
                    0x4A if mod_only => Some(Cmd::Downloads),       // Ctrl+J
                    0x54 if ctrl_down && shift_down && !alt_down => Some(Cmd::Key("reopen".into())), // Ctrl+Shift+T
                    0x4E if ctrl_down && shift_down && !alt_down => Some(Cmd::Incognito), // Ctrl+Shift+N
                    0x09 if ctrl_down && !alt_down => Some(Cmd::Key(
                        if shift_down { "prev_tab" } else { "next_tab" }.into(),
                    )), // Ctrl(+Shift)+Tab
                    0x25 if alt_down && !ctrl_down => Some(Cmd::Key("back".into())), // Alt+Left
                    0x27 if alt_down && !ctrl_down => Some(Cmd::Key("forward".into())), // Alt+Right
                    0xBB | 0x6B if mod_only => Some(Cmd::Key("zoom_in".into())), // Ctrl++
                    0xBD | 0x6D if mod_only => Some(Cmd::Key("zoom_out".into())), // Ctrl+-
                    0x30 | 0x60 if mod_only => Some(Cmd::Key("zoom_reset".into())), // Ctrl+0
                    0x7A if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Fullscreen), // F11
                    0x49 if ctrl_down && shift_down && !alt_down => {
                        Some(Cmd::Key("devtools".into()))
                    } // Ctrl+Shift+I
                    0x7B if !ctrl_down && !shift_down && !alt_down => {
                        Some(Cmd::Key("devtools".into()))
                    } // F12
                    0x2E if ctrl_down && shift_down && !alt_down => Some(Cmd::ClearData), // Ctrl+Shift+Del
                    _ => None,
                };
                if let Some(c) = cmd {
                    let _ = args.SetHandled(true);
                    let _ = proxy.send_event(c);
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
fn toggle_webview_mute(wv: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::{BOOL, Interface};
    unsafe {
        if let Ok(core8) = wv.webview().cast::<ICoreWebView2_8>() {
            let mut muted = BOOL::default();
            if core8.IsMuted(&mut muted).is_ok() {
                let _ = core8.SetIsMuted(!muted.as_bool());
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn attach_tab_audio_and_errors(wv: &WebView, tab_id: u64, proxy: EventLoopProxy<Cmd>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_ERROR_STATUS, COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET,
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE, COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
        COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, ICoreWebView2NavigationCompletedEventArgs2,
        ICoreWebView2_8,
    };
    use webview2_com::{
        IsDocumentPlayingAudioChangedEventHandler, IsMutedChangedEventHandler,
        NavigationCompletedEventHandler, NavigationStartingEventHandler, take_pwstr,
    };
    use windows_core::{BOOL, Interface, PWSTR};

    let core = wv.webview();
    let latest_nav_id = Arc::new(AtomicU64::new(0));
    let suppressed_nav_id = Arc::new(AtomicU64::new(0));
    let latest_start = latest_nav_id.clone();
    let suppressed_start = suppressed_nav_id.clone();

    unsafe {
        let mut t_start: i64 = 0;
        let _ = core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else {
                    return Ok(());
                };
                let mut nav_id: u64 = 0;
                if args.NavigationId(&mut nav_id).is_ok() && nav_id != 0 {
                    latest_start.store(nav_id, Ordering::Relaxed);
                    let mut canceled = BOOL::default();
                    if args.Cancel(&mut canceled).is_ok() && canceled.as_bool() {
                        suppressed_start.store(nav_id, Ordering::Relaxed);
                    }
                }
                Ok(())
            })),
            &mut t_start,
        );

        if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
            let mut t1: i64 = 0;
            let px1 = proxy.clone();
            let _ = core8.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |wv_opt, _| {
                    if let Some(c) = wv_opt.and_then(|c| c.cast::<ICoreWebView2_8>().ok()) {
                        let mut aud = BOOL::default();
                        let mut mutd = BOOL::default();
                        let _ = c.IsDocumentPlayingAudio(&mut aud);
                        let _ = c.IsMuted(&mut mutd);
                        let _ = px1.send_event(Cmd::TabAudioChanged(
                            tab_id,
                            aud.as_bool(),
                            mutd.as_bool(),
                        ));
                    }
                    Ok(())
                })),
                &mut t1,
            );
            let mut t2: i64 = 0;
            let px2 = proxy.clone();
            let _ = core8.add_IsMutedChanged(
                &IsMutedChangedEventHandler::create(Box::new(move |wv_opt, _| {
                    if let Some(c) = wv_opt.and_then(|c| c.cast::<ICoreWebView2_8>().ok()) {
                        let mut aud = BOOL::default();
                        let mut mutd = BOOL::default();
                        let _ = c.IsDocumentPlayingAudio(&mut aud);
                        let _ = c.IsMuted(&mut mutd);
                        let _ = px2.send_event(Cmd::TabAudioChanged(
                            tab_id,
                            aud.as_bool(),
                            mutd.as_bool(),
                        ));
                    }
                    Ok(())
                })),
                &mut t2,
            );
        }

        let mut t_nav: i64 = 0;
        let _ = core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |wv_opt, args_opt| {
                let Some(args) = args_opt else {
                    return Ok(());
                };
                let mut nav_id: u64 = 0;
                let _ = args.NavigationId(&mut nav_id);
                let cur = latest_nav_id.load(Ordering::Relaxed);
                if cur != 0 && nav_id != cur {
                    return Ok(());
                }
                if nav_id != 0 && suppressed_nav_id.load(Ordering::Relaxed) == nav_id {
                    return Ok(());
                }
                let mut ok = BOOL::default();
                args.IsSuccess(&mut ok)?;
                if ok.as_bool() {
                    return Ok(());
                }
                if let Ok(args2) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                    let mut http_code: i32 = 0;
                    if args2.HttpStatusCode(&mut http_code).is_ok() && http_code > 0 {
                        return Ok(());
                    }
                }
                let mut st = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                args.WebErrorStatus(&mut st)?;
                if st == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
                    || st == COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN
                {
                    return Ok(());
                }
                let uri = if let Some(c) = wv_opt {
                    let mut p = PWSTR::null();
                    c.Source(&mut p)?;
                    take_pwstr(p)
                } else {
                    String::new()
                };
                if uri.is_empty() || uri == "about:blank" || is_internal_webview_url(&uri) {
                    return Ok(());
                }
                let reason = match st {
                    COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => {
                        "DNS error: host name could not be resolved (ERR_NAME_NOT_RESOLVED)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT => {
                        "Connection refused or cannot connect (ERR_CONNECTION_REFUSED)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED => {
                        "Connection was aborted (ERR_CONNECTION_ABORTED)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => {
                        "Connection was reset (ERR_CONNECTION_RESET)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => {
                        "No internet / network disconnected (ERR_INTERNET_DISCONNECTED)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => {
                        "Connection timed out (ERR_CONNECTION_TIMED_OUT)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => {
                        "Server unreachable (ERR_ADDRESS_UNREACHABLE)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => {
                        "Too many redirects or redirect failed (ERR_TOO_MANY_REDIRECTS)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => {
                        "Invalid HTTP response from server (ERR_INVALID_RESPONSE)".into()
                    }
                    COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID
                    | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED => {
                        "Your connection is not private: invalid or expired SSL certificate".into()
                    }
                    _ => format!("Navigation failed (WebView2 status {})", st.0),
                };
                let _ = proxy.send_event(Cmd::NavigationFailed {
                    id: tab_id,
                    url: uri,
                    status: reason,
                });
                Ok(())
            })),
            &mut t_nav,
        );
    }
}

#[cfg(target_os = "windows")]
fn attach_subresource_adblock(
    wv: &WebView,
    tab_id: u64,
    adblock_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    tab_host: Arc<Mutex<String>>,
    blocked_count: Arc<AtomicUsize>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, ICoreWebView2_22,
    };
    use webview2_com::{WebResourceRequestedEventHandler, take_pwstr};
    use windows_core::{HSTRING, Interface, PWSTR};

    let core = wv.webview();
    let env = wv.environment();
    unsafe {
        let http_filter = HSTRING::from("http://*");
        let https_filter = HSTRING::from("https://*");
        if let Ok(core22) = core.cast::<ICoreWebView2_22>() {
            let _ = core22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                &http_filter,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            );
            let _ = core22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                &https_filter,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            );
        } else {
            let _ = core.AddWebResourceRequestedFilter(
                &http_filter,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
            let _ = core.AddWebResourceRequestedFilter(
                &https_filter,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
        }

        let mut token: i64 = 0;
        let status = HSTRING::from("Blocked");
        let headers = HSTRING::from("Content-Type: text/plain");
        let _ = core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let req = args.Request()?;
                let uri = {
                    let mut p = PWSTR::null();
                    req.Uri(&mut p)?;
                    take_pwstr(p)
                };
                let page_host = tab_host.lock().map(|h| h.clone()).unwrap_or_default();
                let mut res_ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                let _ = args.ResourceContext(&mut res_ctx);
                if res_ctx != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                    && !page_host.is_empty()
                    && is_internal_webview_url(&uri)
                {
                    if let Ok(resp) = env.CreateWebResourceResponse(None, 403, &status, &headers) {
                        let _ = args.SetResponse(&resp);
                    }
                    return Ok(());
                }
                if !adblock_flag.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let paused = !page_host.is_empty()
                    && adblock_exceptions
                        .lock()
                        .map(|ex| host_is_whitelisted(&page_host, &ex))
                        .unwrap_or(false);
                if paused {
                    return Ok(());
                }
                if should_block_subresource(&uri) {
                    if let Ok(resp) = env.CreateWebResourceResponse(None, 403, &status, &headers) {
                        let _ = args.SetResponse(&resp);
                    }
                    blocked_count.fetch_add(1, Ordering::Relaxed);
                    let _ = proxy.send_event(Cmd::AdBlocked(tab_id));
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
fn profile7_of(
    wv: &WebView,
) -> Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile7> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_13, ICoreWebView2Profile7};
    use windows_core::Interface;
    unsafe {
        wv.webview()
            .cast::<ICoreWebView2_13>()
            .ok()?
            .Profile()
            .ok()?
            .cast::<ICoreWebView2Profile7>()
            .ok()
    }
}

#[cfg(target_os = "windows")]
fn sync_profile_extensions_list(
    profile7: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile7,
    saved: Vec<ExtensionRecord>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::{ProfileGetBrowserExtensionsCompletedHandler, take_pwstr};
    use windows_core::{BOOL, PWSTR};

    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |err, list_opt| {
        if err.is_err() {
            return Ok(());
        }
        let Some(list) = list_opt else {
            return Ok(());
        };
        unsafe {
            let mut count: u32 = 0;
            list.Count(&mut count)?;
            let mut out = Vec::with_capacity(count as usize);
            for i in 0..count {
                let Ok(ext) = list.GetValueAtIndex(i) else {
                    continue;
                };
                let mut id_p = PWSTR::null();
                let _ = ext.Id(&mut id_p);
                let id = take_pwstr(id_p);
                let mut name_p = PWSTR::null();
                let _ = ext.Name(&mut name_p);
                let name = take_pwstr(name_p);
                let mut en = BOOL::default();
                let _ = ext.IsEnabled(&mut en);
                let enabled = en.as_bool();

                let existing = saved
                    .iter()
                    .find(|r| r.id == id || (!name.is_empty() && r.name == name));
                if let Some(r) = existing {
                    let mut updated = r.clone();
                    updated.id = id;
                    if !updated.path.is_empty()
                        && let Ok(info) = inspect_extension_dir(Path::new(&updated.path))
                    {
                        updated.name = info.name;
                        updated.version = info.version;
                        updated.description = info.description;
                        updated.manifest_version = info.manifest_version;
                        updated.popup_path = info.popup_path;
                        updated.options_path = info.options_path;
                    } else if !name.is_empty() && updated.name.starts_with("__MSG_") {
                        updated.name = name;
                    }
                    updated.enabled = enabled;
                    out.push(updated);
                } else {
                    out.push(ExtensionRecord {
                        id,
                        name: if name.is_empty() { "Chrome Extension".into() } else { name },
                        version: String::new(),
                        description: String::new(),
                        manifest_version: 3,
                        path: String::new(),
                        popup_path: None,
                        options_path: None,
                        enabled,
                    });
                }
            }
            let _ = proxy.send_event(Cmd::ExtensionsSynced(out));
        }
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&handler);
    }
}

#[cfg(target_os = "windows")]
fn init_profile_extensions(
    wv: &WebView,
    profile_name: &str,
    saved: &[ExtensionRecord],
    proxy: EventLoopProxy<Cmd>,
) {
    let Some(profile7) = profile7_of(wv) else {
        return;
    };
    sync_profile_extensions_list(profile7, saved.to_vec(), proxy.clone());

    let ext_root = extensions_dir_for(profile_name);
    if let Ok(entries) = std::fs::read_dir(&ext_root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if let Some(root) = resolve_extension_root(&dir)
                && let Ok(info) = inspect_extension_dir(&root)
            {
                let canon = clean_local_path(&root.canonicalize().unwrap_or(root));
                let canon_str = canon.to_string_lossy().to_string();
                let known = saved.iter().any(|r| r.path == canon_str);
                if !known {
                    install_webview_extension(wv, &canon, info, proxy.clone());
                }
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn install_webview_extension(
    wv: &WebView,
    dir: &Path,
    info: crate::extensions::ManifestInfo,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::{ProfileAddBrowserExtensionCompletedHandler, take_pwstr};
    use windows_core::{BOOL, HSTRING, PWSTR};

    let Some(profile7) = profile7_of(wv) else {
        let _ = proxy.send_event(Cmd::ExtensionStatus(
            "WebView2 Runtime 120+ is required for Chrome extensions.".into(),
        ));
        return;
    };
    let clean_dir = clean_local_path(dir);
    let path_str = clean_dir.to_string_lossy().to_string();
    let hs = HSTRING::from(clean_dir.as_path());
    let px_err = proxy.clone();
    let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |err, ext_opt| {
        if let Err(e) = err {
            let _ = proxy.send_event(Cmd::ExtensionStatus(format!(
                "Failed to load extension: {e}"
            )));
            return Ok(());
        }
        let Some(ext) = ext_opt else {
            let _ = proxy.send_event(Cmd::ExtensionStatus(
                "WebView2 did not return an extension instance.".into(),
            ));
            return Ok(());
        };
        unsafe {
            let mut id_p = PWSTR::null();
            let _ = ext.Id(&mut id_p);
            let id = take_pwstr(id_p);
            let mut en = BOOL::default();
            let _ = ext.IsEnabled(&mut en);
            let record = ExtensionRecord {
                id,
                name: info.name.clone(),
                version: info.version.clone(),
                description: info.description.clone(),
                manifest_version: info.manifest_version,
                path: path_str.clone(),
                popup_path: info.popup_path.clone(),
                options_path: info.options_path.clone(),
                enabled: en.as_bool(),
            };
            let _ = proxy.send_event(Cmd::ExtensionInstalled(record));
            let _ = proxy.send_event(Cmd::ExtensionStatus(format!(
                "Loaded '{}' (v{})",
                info.name, info.version
            )));
        }
        Ok(())
    }));
    unsafe {
        if let Err(e) = profile7.AddBrowserExtension(&hs, &handler) {
            let _ = px_err.send_event(Cmd::ExtensionStatus(format!(
                "Failed to register extension: {e}"
            )));
        }
    }
}

#[cfg(target_os = "windows")]
fn toggle_webview_extension(
    wv: &WebView,
    ext_id: String,
    enabled: bool,
    saved: Vec<ExtensionRecord>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::{
        BrowserExtensionEnableCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
        take_pwstr,
    };
    use windows_core::PWSTR;

    let Some(profile7) = profile7_of(wv) else {
        return;
    };
    let profile_for_sync = profile7.clone();
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |err, list_opt| {
        if err.is_err() {
            return Ok(());
        }
        let Some(list) = list_opt else {
            return Ok(());
        };
        unsafe {
            let mut count: u32 = 0;
            list.Count(&mut count)?;
            for i in 0..count {
                let Ok(ext) = list.GetValueAtIndex(i) else {
                    continue;
                };
                let mut id_p = PWSTR::null();
                let _ = ext.Id(&mut id_p);
                let id = take_pwstr(id_p);
                if id == ext_id {
                    let p_sync = profile_for_sync.clone();
                    let s_clone = saved.clone();
                    let px = proxy.clone();
                    let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                        sync_profile_extensions_list(p_sync.clone(), s_clone.clone(), px.clone());
                        Ok(())
                    }));
                    let _ = ext.Enable(enabled, &done);
                    break;
                }
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&handler);
    }
}

fn pick_windows_path(script: &'static str, proxy: EventLoopProxy<Cmd>) {
    std::thread::spawn(move || {
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-STA", "-Command", script]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let out = cmd.output();
        let picked = out
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());
        let _ = proxy.send_event(Cmd::ExtensionPicked(picked));
    });
}

#[cfg(target_os = "windows")]
fn remove_webview_extension(
    wv: &WebView,
    ext_id: String,
    cleanup_dir: Option<std::path::PathBuf>,
    mut saved: Vec<ExtensionRecord>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::{
        BrowserExtensionRemoveCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
        take_pwstr,
    };
    use windows_core::PWSTR;

    let Some(profile7) = profile7_of(wv) else {
        return;
    };
    let profile_for_sync = profile7.clone();
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |err, list_opt| {
        if err.is_err() {
            return Ok(());
        }
        let Some(list) = list_opt else {
            return Ok(());
        };
        unsafe {
            let mut count: u32 = 0;
            list.Count(&mut count)?;
            for i in 0..count {
                let Ok(ext) = list.GetValueAtIndex(i) else {
                    continue;
                };
                let mut id_p = PWSTR::null();
                let _ = ext.Id(&mut id_p);
                let id = take_pwstr(id_p);
                if id == ext_id {
                    saved.retain(|r| r.id != ext_id);
                    let p_sync = profile_for_sync.clone();
                    let s_clone = saved.clone();
                    let px = proxy.clone();
                    let dir_to_clean = cleanup_dir.clone();
                    let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |_| {
                        if let Some(d) = dir_to_clean.as_ref() {
                            let _ = std::fs::remove_dir_all(d);
                        }
                        let _ = px.send_event(Cmd::ExtensionStatus("Extension removed.".into()));
                        sync_profile_extensions_list(p_sync.clone(), s_clone.clone(), px.clone());
                        Ok(())
                    }));
                    let _ = ext.Remove(&done);
                    break;
                }
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&handler);
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<Cmd>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let mut app = App {
        proxy: Some(proxy),
        ..App::default()
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}
