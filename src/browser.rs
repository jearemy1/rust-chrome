use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Fullscreen, Icon, Theme as WinitTheme, Window, WindowId};
use wry::dpi::{LogicalPosition, LogicalSize as WrySize};
use wry::http::Request as HttpRequest;
#[cfg(target_os = "windows")]
use wry::{WebViewBuilderExtWindows, WebViewExtWindows};
use wry::{PageLoadEvent, Rect, Theme as WryTheme, WebContext, WebView, WebViewBuilder};

use crate::adblock::{
    FilterEngine, COSMETIC_JS, GPC_JS, fast_http_host, host_is_whitelisted,
};
use crate::chrome_sync::discover_chrome_data;
use crate::cmd::{
    Cmd, PreparedChromeExt, dispatch_content, dispatch_ext_popup, dispatch_ui_for_window,
};
use crate::extensions::{
    ChromeProfileInfo, ExtensionRecord, chrome_web_store_crx_url, clean_local_path,
    discover_chrome_extensions, ensure_staged_action_hook, extension_page_url,
    inspect_extension_dir, list_chrome_profiles, parse_chrome_store_extension_id,
    resolve_extension_root, stage_chrome_extension_copy, write_crx_as_zip,
};
use crate::pages::{
    ErrorEntry, HTTP_WARN_JS, InternalState, ReaderArticle, TaskTabEntry, WarningEntry,
    find_bar_js, from_webview_url, handle_protocol_request, initial_builder_url,
    is_internal_webview_url, resolve_ntp_tiles, to_webview_url,
};
#[cfg(not(target_os = "windows"))]
use crate::pages::HOTKEY_JS;
use crate::qr::qr_svg;
use crate::security::{
    Sec, assess, encode_query, host_of, is_nav_url, lens_url, normalize_with,
    omnibox_rank, safe_title, sanitize_bookmark_url, sanitize_home_url,
    sanitize_search_url, search_engine_name, search_url_with, threat, translate_label,
    translate_url_to, trunc_label,
};
use crate::storage::{
    Bookmark, DownloadEntry, DownloadStatus, FilterListEntry, HistoryEntry, MAX_CLOSED_TABS,
    MAX_DOWNLOADS, MAX_PROFILES, MAX_SESSION_TABS, NtpShortcut, PermissionState, Profile,
    ReorderableTab, SessionState, SessionTab, Settings, SitePermissions, StartupMode, TabGroup,
    clear_range_cutoff_secs, data_dir_for, doh_mode_and_template, export_netscape_bookmarks_html,
    extensions_dir_for, filters_dir_for, history_day_bucket_with_offset, is_dangerous_download,
    is_restorable_closed_url, legacy_history_file, load_json, load_profile_json,
    normalize_loaded_downloads, normalize_permission_host, normalize_top_site_host,
    parse_netscape_bookmarks_html, prune_history_for_range, reorder_tab, sanitize_bookmark_folder,
    sanitize_doh_provider, sanitize_filter_filename, sanitize_language, sanitize_name,
    sanitize_sleep_timeout, save_json, save_profile_json, tab_eligible_for_auto_sleep,
    unique_download_path, unix_now_secs,
};
use crate::theme::{
    THEME_PRESETS, ThemePalette, compute_palette, sanitize_theme_color, sanitize_theme_name,
};
use crate::ui::{sidebar_html, ui_html};

const CHROME_H: f64 = 84.0;
const NAV_H: f64 = 46.0;
const BM_BAR_H: f64 = 32.0;
const SIDEBAR_W_EXPANDED: f64 = 244.0;
const SIDEBAR_W_COLLAPSED: f64 = 56.0;
const MAX_BOOKMARKS: usize = 500;

struct Tab {
    id: u64,
    title: String,
    url: String,
    favicon: String,
    pinned: bool,
    loading: bool,
    audible: bool,
    muted: bool,
    ad_blocked: Arc<AtomicUsize>,
    blocked_domains: Arc<Mutex<HashMap<String, usize>>>,
    current_host: Arc<Mutex<String>>,
    allow_internal_nav: Arc<AtomicBool>,
    webview: Option<WebView>,
    sleeping: bool,
    last_active_at: Instant,
    group: Option<TabGroup>,
    history_trail: Vec<(String, String)>,
    history_idx: usize,
    pending_step: i32,
}

impl ReorderableTab for Tab {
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

struct PendingWarning {
    token: String,
    url: String,
}

#[derive(Clone)]
struct TabSeed {
    url: String,
    title: String,
    pinned: bool,
    group: Option<TabGroup>,
}

struct BrowserWindow {
    token: u64,
    winit_id: WindowId,
    window: Arc<Window>,
    ui: Option<WebView>,
    sidebar: Option<WebView>,
    sidebar_anim_gen: u64,
    sidebar_anim_wide: bool,
    ui_overlay: bool,
    fullscreen: bool,
    ext_popup: Option<WebView>,
    ext_popup_key: Option<(String, String)>,
    ext_action_runner: Option<WebView>,
    incognito: bool,
    tabs: Vec<Tab>,
    active: u64,
    split_tab: Option<u64>,
    split_ratio: f64,
    dpr: f64,
}

impl BrowserWindow {
    fn size(&self) -> (f64, f64) {
        let s = self.window.inner_size().to_logical::<f64>(self.dpr);
        (s.width, s.height)
    }

    fn top_chrome_h(&self, settings: &Settings) -> f64 {
        if self.fullscreen {
            0.0
        } else {
            let base = if settings.vertical_tabs {
                NAV_H
            } else {
                CHROME_H
            };
            if settings.show_bookmarks_bar {
                base + BM_BAR_H
            } else {
                base
            }
        }
    }

    fn content_left_w(&self, settings: &Settings) -> f64 {
        if self.fullscreen || !settings.vertical_tabs {
            0.0
        } else if settings.sidebar_collapsed || self.sidebar_anim_wide {
            SIDEBAR_W_COLLAPSED
        } else {
            SIDEBAR_W_EXPANDED
        }
    }

    fn sidebar_hwnd_w(&self, settings: &Settings) -> f64 {
        if self.sidebar_anim_wide || !settings.sidebar_collapsed {
            SIDEBAR_W_EXPANDED
        } else {
            SIDEBAR_W_COLLAPSED
        }
    }

    fn active_split_id(&self) -> Option<u64> {
        let sid = self.split_tab?;
        if sid != self.active && self.tabs.iter().any(|t| t.id == sid) {
            Some(sid)
        } else {
            None
        }
    }

    fn content_rect_for_tab(&self, settings: &Settings, tab_id: Option<u64>) -> (f64, f64, f64, f64) {
        let (w, h) = self.size();
        let top = self.top_chrome_h(settings);
        let left = self.content_left_w(settings);
        let avail_w = (w - left).max(1.0);
        let avail_h = (h - top).max(1.0);
        if let Some(sid) = self.active_split_id() {
            let gap = 4.0;
            let left_w = ((avail_w - gap) * self.split_ratio.clamp(0.25, 0.75))
                .round()
                .max(120.0);
            if tab_id == Some(sid) {
                let rx = left + left_w + gap;
                let rw = (w - rx).max(120.0);
                return (rx, top, rw, avail_h);
            }
            return (left, top, left_w, avail_h);
        }
        (left, top, avail_w, avail_h)
    }

    fn raise_ui(&self, settings: &Settings) {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                HWND_TOP, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
                SWP_NOSIZE, SetWindowPos,
            };
            let flags = SWP_ASYNCWINDOWPOS
                | SWP_NOACTIVATE
                | SWP_NOMOVE
                | SWP_NOOWNERZORDER
                | SWP_NOSIZE;
            if settings.vertical_tabs
                && let Some(sb) = &self.sidebar
            {
                unsafe {
                    let _ = SetWindowPos(sb.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, flags);
                }
            }
            if let Some(u) = &self.ui {
                unsafe {
                    let _ = SetWindowPos(u.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, flags);
                }
            }
            if let Some(pop) = &self.ext_popup {
                unsafe {
                    let _ = SetWindowPos(pop.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, flags);
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = settings;
    }

    fn ensure_sidebar(&mut self, settings: &Settings, proxy: EventLoopProxy<Cmd>) {
        if self.sidebar.is_some() {
            return;
        }
        let (w, h) = self.size();
        let top_h = self.top_chrome_h(settings);
        let sb_w = self
            .sidebar_hwnd_w(settings)
            .min((w - 120.0).max(SIDEBAR_W_COLLAPSED));
        let pal = compute_palette(&settings.theme, &settings.theme_color, self.incognito);
        let tok = self.token;
        let p = proxy.clone();
        let builder = WebViewBuilder::new()
            .with_bounds(rect(0.0, top_h, sb_w, (h - top_h).max(1.0)))
            .with_transparent(true)
            .with_accept_first_mouse(true)
            .with_hotkeys_zoom(false)
            .with_devtools(false)
            .with_focused(false)
            .with_navigation_handler(|u| u == "about:blank" || u.starts_with("data:text/html"))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |req: HttpRequest<String>| {
                dispatch_ui_for_window(&p, tok, req.body());
            })
            .with_html(sidebar_html());
        #[cfg(target_os = "windows")]
        let builder = builder
            .with_default_context_menus(false)
            .with_theme(if pal.dark {
                WryTheme::Dark
            } else {
                WryTheme::Light
            });
        if let Ok(sb) = builder.build_as_child(&*self.window) {
            #[cfg(target_os = "windows")]
            attach_accelerators(&sb, proxy, tok);
            self.sidebar = Some(sb);
        }
    }

    fn close_ext_popup(&mut self) {
        self.ext_popup = None;
        self.ext_popup_key = None;
        self.ext_action_runner = None;
    }

    fn layout(&self, settings: &Settings) {
        let (w, h) = self.size();
        if self.fullscreen {
            if let Some(u) = &self.ui {
                let _ = u.set_visible(false);
            }
            if let Some(sb) = &self.sidebar {
                let _ = sb.set_visible(false);
            }
            for t in &self.tabs {
                if let Some(wv) = t.webview.as_ref() {
                    let (bx, by, bw, bh) = self.content_rect_for_tab(settings, Some(t.id));
                    let _ = wv.set_bounds(rect(bx, by, bw, bh));
                }
            }
        } else {
            let top_h = self.top_chrome_h(settings);
            let ui_h = if self.ui_overlay { h } else { top_h };
            if let Some(u) = &self.ui {
                let _ = u.set_visible(true);
                let _ = u.set_bounds(rect(0.0, 0.0, w, ui_h));
            }
            if let Some(sb) = &self.sidebar {
                if settings.vertical_tabs {
                    let sb_w = self.sidebar_hwnd_w(settings);
                    let _ = sb.set_visible(true);
                    let _ = sb.set_bounds(rect(0.0, top_h, sb_w, (h - top_h).max(1.0)));
                } else {
                    let _ = sb.set_visible(false);
                }
            }
            for t in &self.tabs {
                if let Some(wv) = t.webview.as_ref() {
                    let (bx, by, bw, bh) = self.content_rect_for_tab(settings, Some(t.id));
                    let _ = wv.set_bounds(rect(bx, by, bw, bh));
                }
            }
            self.raise_ui(settings);
        }
        if let Some(pop) = &self.ext_popup {
            let top = if self.fullscreen {
                8.0
            } else {
                self.top_chrome_h(settings) + 4.0
            };
            let pw = 360.0_f64.min((w - 16.0).max(240.0));
            let ph = 480.0_f64.min((h - top - 12.0).max(160.0));
            let px = (w - pw - 16.0).max(8.0);
            let _ = pop.set_bounds(rect(px, top, pw, ph));
            #[cfg(target_os = "windows")]
            {
                use windows::Win32::UI::WindowsAndMessaging::{
                    HWND_TOP, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
                    SWP_NOSIZE, SetWindowPos,
                };
                unsafe {
                    let _ = SetWindowPos(
                        pop.hwnd(),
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
    }

    fn show_active(&self, settings: &Settings) {
        let split = self.active_split_id();
        for t in &self.tabs {
            if let Some(wv) = t.webview.as_ref() {
                let vis = t.id == self.active || split == Some(t.id);
                let _ = wv.set_visible(vis);
            }
        }
        self.raise_ui(settings);
    }

    fn tab(&self, id: u64) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    fn tab_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tab(self.active)
    }

    fn any_webview(&self) -> Option<&WebView> {
        self.active_tab()
            .and_then(|t| t.webview.as_ref())
            .or_else(|| self.tabs.iter().find_map(|t| t.webview.as_ref()))
    }

    fn set_title(&self) {
        let t = self
            .active_tab()
            .map(|t| t.title.clone())
            .unwrap_or_else(|| "New Tab".into());
        let host = self
            .active_tab()
            .map(|t| host_of(&t.url))
            .unwrap_or_default();
        let prefix = if self.incognito {
            "Incognito — "
        } else {
            ""
        };
        if host.is_empty() {
            if t.is_empty() || t == "New Tab" {
                self.window.set_title(&format!("{prefix}rust-chrome"));
            } else {
                self.window.set_title(&format!("{prefix}{t} — rust-chrome"));
            }
        } else {
            self.window.set_title(&format!("{prefix}{t} — {host}"));
        }
    }

    fn apply_titlebar_blend(&self, settings: &Settings) {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::Graphics::Dwm::{
                DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
                DwmSetWindowAttribute,
            };
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

            let pal = compute_palette(&settings.theme, &settings.theme_color, self.incognito);
            if let Ok(handle) = self.window.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                let hwnd = HWND(h.hwnd.get() as *mut core::ffi::c_void);
                let dark_val: i32 = if pal.dark { 1 } else { 0 };
                let cap = pal.strip_colorref();
                let txt = pal.fg_colorref();
                unsafe {
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_USE_IMMERSIVE_DARK_MODE,
                        (&raw const dark_val).cast(),
                        std::mem::size_of::<i32>() as u32,
                    );
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_CAPTION_COLOR,
                        (&raw const cap).cast(),
                        std::mem::size_of::<u32>() as u32,
                    );
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_TEXT_COLOR,
                        (&raw const txt).cast(),
                        std::mem::size_of::<u32>() as u32,
                    );
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = settings;
    }

    fn apply_theme(&self, settings: &Settings) {
        self.apply_titlebar_blend(settings);
        let pal = compute_palette(&settings.theme, &settings.theme_color, self.incognito);
        self.window.set_theme(Some(if pal.dark {
            WinitTheme::Dark
        } else {
            WinitTheme::Light
        }));
        #[cfg(target_os = "windows")]
        let wry_theme = if pal.dark {
            WryTheme::Dark
        } else {
            WryTheme::Light
        };
        #[cfg(target_os = "windows")]
        if let Some(ui) = &self.ui {
            let _ = ui.set_theme(wry_theme);
        }
        #[cfg(target_os = "windows")]
        if let Some(sb) = &self.sidebar {
            let _ = sb.set_theme(wry_theme);
        }
        let bg = pal.bg_rgba();
        for t in &self.tabs {
            if let Some(wv) = t.webview.as_ref() {
                #[cfg(target_os = "windows")]
                let _ = wv.set_theme(wry_theme);
                let _ = wv.set_background_color(bg);
            }
        }
    }
}

pub struct App {
    windows: Vec<BrowserWindow>,
    current_win: u64,
    next_win_token: u64,
    normal_ctx: Option<WebContext>,
    incognito_ctx: Option<WebContext>,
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
    start_pending: bool,
    pending: HashMap<u64, PendingWarning>,
    allowed: Arc<Mutex<HashSet<String>>>,
    adblock_flag: Arc<AtomicBool>,
    gpc_flag: Arc<AtomicBool>,
    third_party_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    filter_engine: Arc<RwLock<FilterEngine>>,
    site_permissions: Arc<Mutex<HashMap<String, SitePermissions>>>,
    downloads_location: Arc<Mutex<String>>,
    ask_dl_location: Arc<AtomicBool>,
    language_shared: Arc<Mutex<String>>,
    search_url_shared: Arc<Mutex<String>>,
    env_hw_accel: bool,
    env_language: String,
    chrome_ua: Option<String>,
    chrome_profiles: Vec<ChromeProfileInfo>,
    chrome_sync_status: String,
    process_mem: Vec<(String, u32, u64)>,
    reading_pending_tab: Option<u64>,
    dirty_session: bool,
    dirty_history: bool,
    internal: Arc<Mutex<InternalState>>,
}

thread_local! {
    static PENDING_POPUPS: RefCell<HashMap<u64, Tab>> = RefCell::new(HashMap::new());
    #[cfg(target_os = "windows")]
    static LIVE_DOWNLOADS: RefCell<HashMap<u64, webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
}

#[derive(Clone)]
struct TabEnv {
    window: Arc<Window>,
    win_token: u64,
    proxy: EventLoopProxy<Cmd>,
    next_id: Arc<AtomicU64>,
    incognito: bool,
    content_bounds: (f64, f64, f64, f64),
    zoom: f64,
    palette: ThemePalette,
    env_hw_accel: bool,
    language: String,
    password_autosave: bool,
    chrome_ua: Option<String>,
    init_js: String,
    adblock_flag: Arc<AtomicBool>,
    gpc_flag: Arc<AtomicBool>,
    third_party_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    filter_engine: Arc<RwLock<FilterEngine>>,
    allowed: Arc<Mutex<HashSet<String>>>,
    site_permissions: Arc<Mutex<HashMap<String, SitePermissions>>>,
    downloads_location: Arc<Mutex<String>>,
    ask_dl_location: Arc<AtomicBool>,
    language_shared: Arc<Mutex<String>>,
    search_url_shared: Arc<Mutex<String>>,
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
        let site_permissions = settings.permissions.clone();
        let downloads_location = Arc::new(Mutex::new(settings.downloads_location.clone()));
        let ask_dl_location = Arc::new(AtomicBool::new(settings.ask_download_location));
        let language_shared = Arc::new(Mutex::new(settings.language.clone()));
        let search_url_shared = Arc::new(Mutex::new(settings.search_url.clone()));
        let adblock_flag = Arc::new(AtomicBool::new(settings.adblock));
        let gpc_flag = Arc::new(AtomicBool::new(settings.send_gpc));
        let third_party_flag = Arc::new(AtomicBool::new(settings.block_third_party_trackers));
        let filter_engine = Arc::new(RwLock::new(FilterEngine::new()));
        let env_hw_accel = settings.hardware_acceleration;
        let env_language = settings.language.clone();
        let chrome_profiles = list_chrome_profiles();
        let internal = Arc::new(Mutex::new(InternalState {
            incognito: false,
            history: history.clone(),
            downloads: downloads.clone(),
            bookmarks: bookmarks.clone(),
            settings: settings.clone(),
            env_hw_accel,
            extensions: extensions.clone(),
            extensions_status: String::new(),
            chrome_profiles: chrome_profiles.clone(),
            chrome_sync_status: String::new(),
            tasks: Vec::new(),
            process_mem: Vec::new(),
            reader_article: None,
            warnings: HashMap::new(),
            errors: HashMap::new(),
        }));
        Self {
            windows: Vec::new(),
            current_win: 0,
            next_win_token: 1,
            normal_ctx: None,
            incognito_ctx: None,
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
            start_pending: true,
            pending: HashMap::new(),
            allowed: Arc::new(Mutex::new(allowed)),
            adblock_flag,
            gpc_flag,
            third_party_flag,
            adblock_exceptions: Arc::new(Mutex::new(adblock_exceptions)),
            filter_engine,
            site_permissions: Arc::new(Mutex::new(site_permissions)),
            downloads_location,
            ask_dl_location,
            language_shared,
            search_url_shared,
            env_hw_accel,
            env_language,
            chrome_ua: None,
            chrome_profiles,
            chrome_sync_status: String::new(),
            process_mem: Vec::new(),
            reading_pending_tab: None,
            dirty_session: false,
            dirty_history: false,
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
    fn win(&self) -> Option<&BrowserWindow> {
        self.windows
            .iter()
            .find(|w| w.token == self.current_win)
            .or_else(|| self.windows.first())
    }

    fn win_mut(&mut self) -> Option<&mut BrowserWindow> {
        let target = self.current_win;
        if let Some(pos) = self.windows.iter().position(|w| w.token == target) {
            Some(&mut self.windows[pos])
        } else {
            self.windows.first_mut()
        }
    }

    fn set_current_win_by_tab(&mut self, tab_id: u64) -> bool {
        if let Some(w) = self
            .windows
            .iter()
            .find(|w| w.tabs.iter().any(|t| t.id == tab_id))
        {
            self.current_win = w.token;
            true
        } else {
            false
        }
    }

    fn ensure_ctx(&mut self, incognito: bool) -> &mut WebContext {
        if incognito {
            if self.incognito_ctx.is_none() {
                let dir = std::env::temp_dir().join("rust-chrome-incognito");
                sync_webview_doh_local_state(
                    &dir,
                    self.settings.secure_dns,
                    &self.settings.secure_dns_provider,
                );
                self.incognito_ctx = Some(WebContext::new(Some(dir)));
            }
            self.incognito_ctx.as_mut().unwrap()
        } else {
            if self.normal_ctx.is_none() {
                let dir = data_dir_for(&self.active_profile);
                sync_webview_doh_local_state(
                    &dir,
                    self.settings.secure_dns,
                    &self.settings.secure_dns_provider,
                );
                self.normal_ctx = Some(WebContext::new(Some(dir)));
            }
            self.normal_ctx.as_mut().unwrap()
        }
    }

    fn tab(&self, id: u64) -> Option<&Tab> {
        self.win().and_then(|w| w.tab(id))
    }

    fn tab_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.win_mut().and_then(|w| w.tab_mut(id))
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.win().and_then(|w| w.active_tab())
    }

    fn any_webview(&self) -> Option<&WebView> {
        self.win()
            .and_then(|w| w.any_webview())
            .or_else(|| self.windows.iter().find_map(|w| w.any_webview()))
    }

    fn close_ext_popup(&mut self) {
        if let Some(w) = self.win_mut() {
            w.close_ext_popup();
        }
    }

    fn finish_close_tabs(&mut self, closed: Vec<Tab>) {
        if closed.is_empty() {
            return;
        }
        for t in &closed {
            self.record_closed_tab(t);
            if let Some(p) = self.pending.remove(&t.id)
                && let Ok(mut s) = self.internal.lock()
            {
                s.warnings.remove(&p.token);
            }
        }
        self.clear_status_text();
    }

    fn layout(&self) {
        if let Some(w) = self.win() {
            w.layout(&self.settings);
        }
    }

    fn layout_all(&self) {
        for w in &self.windows {
            w.layout(&self.settings);
        }
    }

    fn is_incognito(&self) -> bool {
        self.win().is_some_and(|w| w.incognito)
    }

    fn active_palette(&self) -> ThemePalette {
        compute_palette(
            &self.settings.theme,
            &self.settings.theme_color,
            self.is_incognito(),
        )
    }

    fn apply_browser_theme(&self) {
        for w in &self.windows {
            w.apply_theme(&self.settings);
        }
    }

    fn refresh_all_internal_pages(&self) {
        self.sync_internal_state();
        for w in &self.windows {
            for t in &w.tabs {
                if t.url.starts_with("rustchrome://")
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = wv.reload();
                }
            }
        }
    }

    fn start_chrome_sync(&mut self, profile_filter: Option<String>) {
        if self.is_incognito() {
            return;
        }
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        let profile_name = self.active_profile.clone();
        let existing = self.extensions.clone();
        self.extensions_status = "Scanning Google Chrome extensions...".into();
        self.refresh_extensions_pages();

        std::thread::spawn(move || {
            let candidates = discover_chrome_extensions(profile_filter.as_deref());
            let discovered = candidates.len();
            if discovered == 0 {
                let _ = proxy.send_event(Cmd::ExtensionStatus(
                    "No Chrome extensions found in Google Chrome User Data.".into(),
                ));
                return;
            }
            let managed_root = extensions_dir_for(&profile_name);
            let mut prepared = Vec::new();
            let mut already_ok = 0usize;
            for cand in candidates {
                let expected_dir = managed_root.join(format!("chrome-{}", cand.chrome_id));
                let expected_clean = clean_local_path(&expected_dir.canonicalize().unwrap_or(expected_dir));
                let expected_str = expected_clean.to_string_lossy().to_string();
                let up_to_date = existing.iter().any(|r| {
                    (r.chrome_id.as_deref() == Some(cand.chrome_id.as_str()) || r.path == expected_str)
                        && r.version == cand.info.version
                        && !r.path.is_empty()
                        && Path::new(&r.path).join("manifest.json").is_file()
                });
                if up_to_date {
                    already_ok += 1;
                    continue;
                }
                if let Ok(staged) = stage_chrome_extension_copy(&cand, &managed_root) {
                    prepared.push(PreparedChromeExt {
                        path: staged.to_string_lossy().to_string(),
                        info: cand.info,
                        chrome_id: cand.chrome_id,
                        source: format!("Chrome ({})", cand.profile_label),
                    });
                }
            }
            let _ = proxy.send_event(Cmd::ChromeExtensionsPrepared {
                prepared,
                already_ok,
                discovered,
            });
        });
    }

    fn start_chrome_data_sync(&mut self, profile_filter: Option<String>, force_apply_prefs: bool) {
        if self.is_incognito() {
            return;
        }
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        let search_template = self.settings.search_url.clone();
        self.chrome_sync_status = "Syncing bookmarks & settings from Chrome...".into();
        self.refresh_route_pages("rustchrome://settings");
        std::thread::spawn(move || {
            let data = discover_chrome_data(
                profile_filter.as_deref(),
                &search_template,
                force_apply_prefs,
            );
            let _ = proxy.send_event(Cmd::ChromeDataReady(data));
        });
    }

    fn flush_dirty_state(&mut self) {
        if self.is_incognito() {
            self.dirty_session = false;
            self.dirty_history = false;
            return;
        }
        if self.dirty_history {
            save_profile_json(&self.active_profile, "history.json", &self.history);
            self.dirty_history = false;
        }
        if self.dirty_session {
            self.save_session();
            self.dirty_session = false;
        }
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
            s.chrome_profiles = self.chrome_profiles.clone();
            s.chrome_sync_status = self.chrome_sync_status.clone();
            s.tasks = self
                .windows
                .iter()
                .flat_map(|w| {
                    w.tabs.iter().map(move |t| TaskTabEntry {
                        id: t.id,
                        title: t.title.clone(),
                        url: t.url.clone(),
                        active: t.id == w.active,
                        pinned: t.pinned,
                        audible: t.audible,
                        loading: t.loading,
                        sleeping: t.sleeping,
                    })
                })
                .collect();
            s.process_mem = self.process_mem.clone();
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

    fn active_blocked_domains(&self) -> Vec<serde_json::Value> {
        let Some(t) = self.active_tab() else {
            return Vec::new();
        };
        let Ok(map) = t.blocked_domains.lock() else {
            return Vec::new();
        };
        let mut pairs: Vec<(&String, &usize)> = map.iter().collect();
        pairs.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        pairs
            .into_iter()
            .take(25)
            .map(|(dom, count)| serde_json::json!({ "domain": dom, "count": count }))
            .collect()
    }

    fn active_download_count(&self) -> usize {
        self.downloads
            .iter()
            .filter(|d| d.status == DownloadStatus::InProgress)
            .count()
    }

    fn active_download_progress(&self) -> f64 {
        let mut active = 0usize;
        let mut recv = 0u64;
        let mut total = 0u64;
        for d in &self.downloads {
            if d.status == DownloadStatus::InProgress {
                active += 1;
                if d.total_bytes > 0 {
                    recv = recv.saturating_add(d.bytes_received.min(d.total_bytes));
                    total = total.saturating_add(d.total_bytes);
                }
            }
        }
        if active == 0 {
            0.0
        } else if total > 0 {
            (recv as f64 / total as f64).clamp(0.02, 1.0)
        } else {
            -1.0
        }
    }

    fn sync_badges(&self) {
        let Some(w) = self.win() else { return };
        let Some(ui) = &w.ui else { return };
        let doms = serde_json::to_string(&self.active_blocked_domains()).unwrap_or_else(|_| "[]".into());
        let js = format!(
            "window.updateBadges && window.updateBadges({}, {}, {}, {doms}, {});",
            self.active_ad_blocked_count(),
            self.active_download_count(),
            self.is_active_site_adblock_paused(),
            self.active_download_progress()
        );
        let _ = ui.evaluate_script(&js);
    }

    fn clear_status_text(&self) {
        if let Some(w) = self.win()
            && let Some(ui) = &w.ui
        {
            let _ = ui.evaluate_script("window.showStatus && window.showStatus('');");
        }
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
        if let Some(w) = self.win() {
            self.sync_win_ui(w);
        }
    }

    fn sync_all_ui(&self) {
        for w in &self.windows {
            self.sync_win_ui(w);
        }
    }

    fn sync_win_ui(&self, win: &BrowserWindow) {
        let Some(ui) = &win.ui else { return };
        let incognito = win.incognito;
        let list: Vec<serde_json::Value> = win
            .tabs
            .iter()
            .map(|t| {
                serde_json::json!({
                    "id": t.id,
                    "title": if t.title.is_empty() { "New Tab" } else { t.title.as_str() },
                    "url": t.url,
                    "favicon": t.favicon,
                    "incognito": incognito,
                    "pinned": t.pinned,
                    "loading": t.loading,
                    "audible": t.audible,
                    "muted": t.muted,
                    "sleeping": t.sleeping,
                    "group": t.group.as_ref().map(|g| {
                        serde_json::json!({ "name": g.name, "color": g.color })
                    }),
                })
            })
            .collect();
        let closed_tabs: Vec<serde_json::Value> = if incognito {
            Vec::new()
        } else {
            self.closed_tabs
                .iter()
                .rev()
                .take(8)
                .map(|s| {
                    serde_json::json!({
                        "title": s.title,
                        "url": s.url,
                        "pinned": s.pinned,
                    })
                })
                .collect()
        };
        let url = win.active_tab().map(|t| t.url.clone()).unwrap_or_default();
        let url_scheme = url
            .split_once(':')
            .map(|(s, _)| s.to_ascii_lowercase())
            .unwrap_or_default();
        let (back_history, forward_history) = if let Some(t) = win.active_tab() {
            let mut b = Vec::new();
            for idx in (0..t.history_idx).rev().take(8) {
                if let Some((u, ttl)) = t.history_trail.get(idx) {
                    b.push(serde_json::json!({
                        "title": ttl,
                        "url": u,
                        "steps": (t.history_idx - idx) as i32,
                    }));
                }
            }
            let mut f = Vec::new();
            for idx in (t.history_idx + 1)..t.history_trail.len() {
                if f.len() >= 8 {
                    break;
                }
                if let Some((u, ttl)) = t.history_trail.get(idx) {
                    f.push(serde_json::json!({
                        "title": ttl,
                        "url": u,
                        "steps": (idx - t.history_idx) as i32,
                    }));
                }
            }
            (b, f)
        } else {
            (Vec::new(), Vec::new())
        };
        let can_back = win
            .active_tab()
            .and_then(|t| t.webview.as_ref()?.can_go_back().ok())
            .unwrap_or(false);
        let can_fwd = win
            .active_tab()
            .and_then(|t| t.webview.as_ref()?.can_go_forward().ok())
            .unwrap_or(false);
        let bookmarked = !incognito && self.bookmarks.iter().any(|b| b.url == url);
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
            .filter(|p| !p.incognito)
            .map(|p| {
                serde_json::json!({
                    "name": p.name,
                    "incognito": false,
                    "active": !incognito && p.name == self.active_profile,
                })
            })
            .collect();
        let bookmarks: Vec<serde_json::Value> = if incognito {
            Vec::new()
        } else {
            self.bookmarks
                .iter()
                .enumerate()
                .map(|(idx, b)| {
                    serde_json::json!({
                        "idx": idx,
                        "title": b.title,
                        "url": b.url,
                        "folder": b.folder,
                    })
                })
                .collect()
        };
        let extensions: Vec<serde_json::Value> = if incognito {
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
                        "options_path": e.options_path,
                        "source": e.source,
                    })
                })
                .collect()
        };
        let palette = compute_palette(&self.settings.theme, &self.settings.theme_color, incognito);
        let presets: Vec<serde_json::Value> = THEME_PRESETS
            .iter()
            .map(|(id, label, hex)| serde_json::json!({"id": id, "label": label, "hex": hex}))
            .collect();
        let active_host = normalize_permission_host(&url).unwrap_or_default();
        let active_perms = if active_host.is_empty() {
            SitePermissions::default()
        } else {
            self.site_permissions
                .lock()
                .ok()
                .and_then(|m| m.get(&active_host).copied())
                .unwrap_or_default()
        };
        let ad_blocked_win = win
            .active_tab()
            .map(|t| t.ad_blocked.load(Ordering::Relaxed))
            .unwrap_or(0);
        let blocked_doms_win: Vec<serde_json::Value> = win
            .active_tab()
            .and_then(|t| t.blocked_domains.lock().ok())
            .map(|map| {
                let mut pairs: Vec<(&String, &usize)> = map.iter().collect();
                pairs.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
                pairs
                    .into_iter()
                    .take(25)
                    .map(|(dom, count)| serde_json::json!({ "domain": dom, "count": count }))
                    .collect()
            })
            .unwrap_or_default();
        let ad_paused_win = {
            let host = host_of(&url);
            !host.is_empty()
                && self
                    .adblock_exceptions
                    .lock()
                    .map(|ex| host_is_whitelisted(&host, &ex))
                    .unwrap_or(false)
        };
        let settings_json = serde_json::json!({
            "theme": self.settings.theme,
            "theme_color": self.settings.theme_color,
            "home": self.settings.home,
            "search_url": self.settings.search_url,
            "adblock": self.settings.adblock,
            "send_gpc": self.settings.send_gpc,
            "block_third_party_trackers": self.settings.block_third_party_trackers,
            "show_home_button": self.settings.show_home_button,
            "restore_session": self.settings.restore_session,
            "hardware_acceleration": self.settings.hardware_acceleration,
            "password_autosave": self.settings.password_autosave,
            "sleep_timeout_secs": self.settings.sleep_timeout_secs,
            "linked_chrome_profile": self.settings.linked_chrome_profile,
            "auto_sync_chrome": self.settings.auto_sync_chrome,
            "env_hw_accel": self.env_hw_accel,
            "zoom": self.settings.zoom,
            "vertical_tabs": self.settings.vertical_tabs,
            "sidebar_collapsed": self.settings.sidebar_collapsed,
            "show_bookmarks_bar": self.settings.show_bookmarks_bar,
        });
        let split_tab_id = win.active_split_id().unwrap_or(0);
        let other_windows: Vec<serde_json::Value> = self
            .windows
            .iter()
            .filter(|ow| ow.token != win.token && ow.incognito == win.incognito)
            .map(|ow| {
                let ot = ow
                    .active_tab()
                    .map(|t| if t.title.is_empty() { "New Tab" } else { t.title.as_str() })
                    .unwrap_or("Window");
                serde_json::json!({
                    "token": ow.token,
                    "title": ot,
                    "tabCount": ow.tabs.len(),
                })
            })
            .collect();
        let st = serde_json::json!({
            "tabs": list,
            "activeId": win.active,
            "splitTabId": split_tab_id,
            "incognito": incognito,
            "otherWindows": other_windows,
            "url": url,
            "urlScheme": url_scheme,
            "host": active_host,
            "backHistory": back_history,
            "forwardHistory": forward_history,
            "permissions": active_perms,
            "canBack": can_back,
            "canFwd": can_fwd,
            "bookmarked": bookmarked,
            "canReopen": !incognito && !self.closed_tabs.is_empty(),
            "closedTabs": closed_tabs,
            "adBlocked": ad_blocked_win,
            "adPaused": ad_paused_win,
            "blockedDomains": blocked_doms_win,
            "filterCount": self.filter_engine.read().map(|e| e.total_domains()).unwrap_or(0),
            "downloadsActive": self.active_download_count(),
            "dlProgress": self.active_download_progress(),
            "downloads": self.downloads.iter().rev().take(30).collect::<Vec<_>>(),
            "sec": sec_text,
            "accounts": accounts,
            "bookmarks": bookmarks,
            "bookmarkFolders": self.settings.bookmark_folders,
            "extensions": extensions,
            "palette": palette,
            "themePresets": presets,
            "chromeProfiles": self.chrome_profiles,
            "settings": settings_json,
        });
        let js = format!(
            "window.render && window.render({});",
            serde_json::to_string(&st).unwrap_or_else(|_| "{}".into())
        );
        let _ = ui.evaluate_script(&js);
        if self.settings.vertical_tabs
            && let Some(sb) = &win.sidebar
        {
            let sb_st = serde_json::json!({
                "tabs": list,
                "activeId": win.active,
                "splitTabId": split_tab_id,
                "palette": palette,
                "theme": self.settings.theme,
                "collapsed": self.settings.sidebar_collapsed,
                "canReopen": !incognito && !self.closed_tabs.is_empty(),
            });
            let sb_js = format!(
                "window.renderSidebar && window.renderSidebar({});",
                serde_json::to_string(&sb_st).unwrap_or_else(|_| "{}".into())
            );
            let _ = sb.evaluate_script(&sb_js);
        }
    }

    fn set_title(&self) {
        if let Some(w) = self.win() {
            w.set_title();
        }
    }

    fn show_active(&self) {
        if let Some(w) = self.win() {
            w.show_active(&self.settings);
        }
    }

    fn init_js(&self) -> String {
        let mut js = String::new();
        #[cfg(not(target_os = "windows"))]
        {
            if self.settings.adblock {
                js.push_str(COSMETIC_JS);
                js.push('\n');
            }
            if self.settings.send_gpc {
                js.push_str(GPC_JS);
                js.push('\n');
            }
            js.push_str(HOTKEY_JS);
            js.push('\n');
        }
        js.push_str(HTTP_WARN_JS);
        js.push('\n');
        js.push_str(EXT_BRIDGE_JS);
        js
    }

    fn new_tab(&mut self, event_loop: &ActiveEventLoop) {
        if self.open_tab(event_loop, None, false, None).is_some() {
            self.save_session();
        }
    }

    fn tab_env(&self) -> Option<TabEnv> {
        let w = self.win()?;
        let content_bounds = w.content_rect_for_tab(&self.settings, None);
        Some(TabEnv {
            window: w.window.clone(),
            win_token: w.token,
            proxy: self.proxy.clone()?,
            next_id: self.next_id.clone(),
            incognito: w.incognito,
            content_bounds,
            zoom: self.settings.zoom,
            palette: compute_palette(&self.settings.theme, &self.settings.theme_color, w.incognito),
            env_hw_accel: self.env_hw_accel,
            language: self.env_language.clone(),
            password_autosave: !self.is_incognito() && self.settings.password_autosave,
            chrome_ua: self.chrome_ua.clone(),
            init_js: self.init_js(),
            adblock_flag: self.adblock_flag.clone(),
            gpc_flag: self.gpc_flag.clone(),
            third_party_flag: self.third_party_flag.clone(),
            adblock_exceptions: self.adblock_exceptions.clone(),
            filter_engine: self.filter_engine.clone(),
            allowed: self.allowed.clone(),
            site_permissions: self.site_permissions.clone(),
            downloads_location: self.downloads_location.clone(),
            ask_dl_location: self.ask_dl_location.clone(),
            language_shared: self.language_shared.clone(),
            search_url_shared: self.search_url_shared.clone(),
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
        let use_start = target_url.is_none();
        let init_exts_now = !incognito && self.normal_ctx.is_none();

        let raw_req = target_url
            .filter(|u| !u.trim().is_empty())
            .map(|u| normalize_with(&self.settings.search_url, u))
            .unwrap_or_else(|| "rustchrome://newtab".into());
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
            let ctx = self.ensure_ctx(incognito);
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
                if init_exts_now
                    && let Some(proxy) = self.proxy.clone()
                    && let Some(wv) = tab.webview.as_ref()
                {
                    init_profile_extensions(
                        wv,
                        &self.active_profile,
                        &self.extensions,
                        proxy,
                    );
                    if let Some(linked_dir) = self.settings.linked_chrome_profile.clone()
                        && self.settings.auto_sync_chrome
                    {
                        self.start_chrome_sync(Some(linked_dir.clone()));
                        self.start_chrome_data_sync(Some(linked_dir), false);
                    }
                }
                if let Some(w) = self.win_mut() {
                    w.tabs.push(tab);
                    w.active = id;
                }
                self.start_pending = false;
                self.show_active();
                self.layout();
                self.sync_ui();
                self.set_title();
                Some(id)
            }
            None => {
                if self.windows.len() <= 1 && self.win().is_none_or(|w| w.tabs.is_empty()) {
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
            group: tab.group.clone(),
        });
        while self.closed_tabs.len() > MAX_CLOSED_TABS {
            self.closed_tabs.remove(0);
        }
    }

    fn save_session_for(&self, w: &BrowserWindow) {
        if w.incognito {
            return;
        }
        let tabs: Vec<SessionTab> = w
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
                    group: t.group.clone(),
                }
            })
            .collect();
        let active_index = w
            .tabs
            .iter()
            .position(|t| t.id == w.active)
            .unwrap_or(0)
            .min(tabs.len().saturating_sub(1));
        let session = SessionState {
            tabs,
            active_index,
            closed: self.closed_tabs.clone(),
        };
        save_profile_json(&self.active_profile, "session.json", &session);
    }

    fn save_session(&self) {
        if let Some(w) = self
            .win()
            .filter(|w| !w.incognito)
            .or_else(|| self.windows.iter().find(|w| !w.incognito))
        {
            self.save_session_for(w);
        }
    }

    fn restore_or_start(&mut self, event_loop: &ActiveEventLoop) {
        if self.is_incognito() {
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

        match self.settings.effective_startup_mode() {
            StartupMode::Continue if !session.tabs.is_empty() => {
                self.start_pending = false;
                for entry in session.tabs.iter().take(MAX_SESSION_TABS) {
                    let target = if entry.url == "rustchrome://newtab" {
                        Some("rustchrome://newtab")
                    } else {
                        Some(entry.url.as_str())
                    };
                    self.open_tab(event_loop, target, entry.pinned, Some(&entry.title));
                    if let Some(g) = entry.group.clone()
                        && let Some(w) = self.win_mut()
                        && let Some(last) = w.tabs.last_mut()
                    {
                        last.group = Some(g);
                    }
                }
                if let Some(active_id) = self.win().and_then(|w| {
                    if w.tabs.is_empty() {
                        None
                    } else {
                        Some(w.tabs[session.active_index.min(w.tabs.len() - 1)].id)
                    }
                }) {
                    self.activate(active_id);
                    self.save_session();
                    return;
                }
            }
            StartupMode::Specific if !self.settings.startup_urls.is_empty() => {
                self.start_pending = false;
                let urls: Vec<String> = self.settings.startup_urls.clone();
                for u in urls {
                    self.open_tab(event_loop, Some(&u), false, None);
                }
                if let Some(first_id) = self.win().and_then(|w| w.tabs.first().map(|t| t.id)) {
                    self.activate(first_id);
                    self.save_session();
                    return;
                }
            }
            _ => {}
        }
        self.new_tab(event_loop);
    }

    fn reopen_closed_tab(&mut self, event_loop: &ActiveEventLoop) {
        self.reopen_closed_at(event_loop, 0);
    }

    fn reopen_closed_at(&mut self, event_loop: &ActiveEventLoop, ui_idx: usize) {
        if self.is_incognito() {
            return;
        }
        let Some(vec_idx) = self.closed_tabs.len().checked_sub(1 + ui_idx) else {
            return;
        };
        let entry = self.closed_tabs.remove(vec_idx);
        if self
            .open_tab(
                event_loop,
                Some(&entry.url),
                entry.pinned,
                Some(&entry.title),
            )
            .is_some()
        {
            if let Some(g) = entry.group.clone()
                && let Some(w) = self.win_mut()
                && let Some(last) = w.tabs.last_mut()
            {
                last.group = Some(g);
            }
            self.save_session();
            self.sync_ui();
        }
    }

    fn close_tab(&mut self, id: u64, event_loop: &ActiveEventLoop) {
        self.close_ext_popup();
        let Some((pos, became_empty, win_winit_id)) = self.win_mut().and_then(|w| {
            let pos = w.tabs.iter().position(|t| t.id == id)?;
            let removed = w.tabs.remove(pos);
            let split_was_closed = w.split_tab == Some(id);
            if split_was_closed {
                w.split_tab = None;
            }
            let empty = w.tabs.is_empty();
            if empty {
                w.active = 0;
                w.split_tab = None;
            } else if w.active == id {
                if let Some(sid) = w.split_tab.take()
                    && w.tabs.iter().any(|t| t.id == sid)
                {
                    w.active = sid;
                } else {
                    w.active = w.tabs[pos.min(w.tabs.len() - 1)].id;
                }
            }
            Some((removed, empty, w.winit_id))
        }) else {
            return;
        };
        self.record_closed_tab(&pos);
        if let Some(p) = self.pending.remove(&id)
            && let Ok(mut state) = self.internal.lock()
        {
            state.warnings.remove(&p.token);
        }
        if became_empty {
            if self.windows.len() > 1 {
                self.close_window(event_loop, win_winit_id, false);
                return;
            }
            self.save_session();
            let _ = self.open_tab(event_loop, Some("rustchrome://newtab"), false, None);
            return;
        }
        self.save_session();
        self.show_active();
        self.layout();
        self.sync_ui();
        self.set_title();
    }

    fn put_tab_to_sleep(&mut self, id: u64, manual: bool) {
        let can_sleep = self.win_mut().is_some_and(|w| {
            if id == w.active || w.split_tab == Some(id) {
                return false;
            }
            let Some(pos) = w.tabs.iter().position(|t| t.id == id) else {
                return false;
            };
            let t = &w.tabs[pos];
            if t.sleeping || t.pinned || t.audible || (!manual && t.loading) {
                return false;
            }
            let low = t.url.trim().to_ascii_lowercase();
            if !(low.starts_with("http://") || low.starts_with("https://")) {
                return false;
            }
            w.tabs[pos].webview = None;
            w.tabs[pos].sleeping = true;
            w.tabs[pos].loading = false;
            true
        });
        if !can_sleep {
            return;
        }
        if let Some(p) = self.pending.remove(&id)
            && let Ok(mut s) = self.internal.lock()
        {
            s.warnings.remove(&p.token);
        }
        self.sync_internal_state();
        self.sync_ui();
        self.refresh_route_pages("rustchrome://tasks");
    }

    fn wake_tab(&mut self, id: u64) {
        let Some((url, title, pinned, should_wake)) = self
            .tab(id)
            .map(|t| (t.url.clone(), t.title.clone(), t.pinned, t.sleeping || t.webview.is_none()))
        else {
            return;
        };
        if !should_wake {
            return;
        }
        let Some(mut env) = self.tab_env() else {
            return;
        };
        if let Some(w) = self.win() {
            env.content_bounds = w.content_rect_for_tab(&self.settings, Some(id));
        }
        let target_wv_url = to_webview_url(&url).unwrap_or_else(|| url.clone());
        let allow_internal_initial = is_internal_webview_url(&target_wv_url);
        let built = {
            let ctx = self.ensure_ctx(env.incognito);
            let builder = WebViewBuilder::new_with_web_context(ctx);
            build_tab_from_env(
                env,
                id,
                builder,
                TabInit {
                    initial_url: Some(&target_wv_url),
                    display_url: url,
                    allow_internal_initial,
                    pinned,
                    initial_title: Some(&title),
                },
            )
        };
        if let Some(fresh) = built
            && let Some(tab) = self.tab_mut(id)
        {
            tab.webview = fresh.webview;
            tab.favicon.clear();
            tab.current_host = fresh.current_host;
            tab.allow_internal_nav = fresh.allow_internal_nav;
            tab.ad_blocked = fresh.ad_blocked;
            tab.blocked_domains = fresh.blocked_domains;
            tab.sleeping = false;
            tab.loading = true;
            tab.last_active_at = Instant::now();
        }
        self.layout();
        self.show_active();
        self.sync_internal_state();
        self.sync_ui();
        self.refresh_route_pages("rustchrome://tasks");
    }

    fn activate(&mut self, id: u64) {
        if self.tab(id).is_none() {
            return;
        }
        if let Some(w) = self.win_mut() {
            let old_id = w.active;
            if old_id != id {
                if let Some(old_t) = w.tab_mut(old_id) {
                    old_t.last_active_at = Instant::now();
                }
                if w.split_tab == Some(id) {
                    w.split_tab = Some(old_id);
                }
            }
            w.active = id;
            if let Some(new_t) = w.tab_mut(id) {
                new_t.last_active_at = Instant::now();
            }
            w.window.focus_window();
        }
        self.wake_tab(id);
        self.layout();
        self.show_active();
        self.sync_ui();
        self.set_title();
        self.refresh_route_pages("rustchrome://tasks");
    }

    fn cycle_tab(&mut self, forward: bool) {
        let Some(next_id) = self.win().and_then(|w| {
            if w.tabs.len() <= 1 {
                return None;
            }
            let cur = w.tabs.iter().position(|t| t.id == w.active).unwrap_or(0);
            let next = if forward {
                (cur + 1) % w.tabs.len()
            } else {
                (cur + w.tabs.len() - 1) % w.tabs.len()
            };
            Some(w.tabs[next].id)
        }) else {
            return;
        };
        self.activate(next_id);
    }

    fn set_zoom(&mut self, z: f64) {
        let clamped = (z.clamp(0.5, 2.0) * 100.0).round() / 100.0;
        self.settings.zoom = clamped;
        self.persist_settings();
        self.sync_all_ui();
        for w in &self.windows {
            for t in &w.tabs {
                if let Some(wv) = t.webview.as_ref() {
                    let _ = wv.zoom(clamped);
                }
            }
        }
    }

    fn key(&mut self, k: &str, event_loop: &ActiveEventLoop) {
        match k {
            "l" => {
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let _ = ui.evaluate_script("window.focusUrl && window.focusUrl();");
                    let _ = ui.focus();
                }
            }
            "t" => self.new_tab(event_loop),
            "w" => {
                if let Some(id) = self.win().map(|w| w.active) {
                    self.close_tab(id, event_loop);
                }
            }
            "reopen" => self.reopen_closed_tab(event_loop),
            "r" => {
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = wv.reload();
                }
            }
            "back" => {
                if let Some(w) = self.win_mut()
                    && let Some(t) = w.tabs.iter_mut().find(|t| t.id == w.active)
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    t.pending_step = -1;
                    let _ = wv.go_back();
                }
            }
            "forward" => {
                if let Some(w) = self.win_mut()
                    && let Some(t) = w.tabs.iter_mut().find(|t| t.id == w.active)
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    t.pending_step = 1;
                    let _ = wv.go_forward();
                }
            }
            "next_tab" => self.cycle_tab(true),
            "prev_tab" => self.cycle_tab(false),
            "tab_1" | "tab_2" | "tab_3" | "tab_4" | "tab_5" | "tab_6" | "tab_7" | "tab_8"
            | "tab_9" => {
                let n = k
                    .strip_prefix("tab_")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1);
                let target_id = self.win().and_then(|w| {
                    if n >= 9 {
                        w.tabs.last().map(|t| t.id)
                    } else {
                        w.tabs.get(n.saturating_sub(1)).map(|t| t.id)
                    }
                });
                if let Some(tid) = target_id {
                    self.activate(tid);
                }
            }
            "tab_search" => {
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let _ = ui.evaluate_script(
                        "window.toggleTabSearch && window.toggleTabSearch();",
                    );
                }
            }
            "command_palette" => {
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let _ = ui.evaluate_script(
                        "window.toggleCommandPalette && window.toggleCommandPalette();",
                    );
                }
            }
            "bookmarks_bar" => {
                if let Some(px) = &self.proxy {
                    let _ = px.send_event(Cmd::ToggleBookmarksBar);
                }
            }
            "zoom_in" => self.set_zoom(self.settings.zoom + 0.1),
            "zoom_out" => self.set_zoom(self.settings.zoom - 0.1),
            "zoom_reset" => self.set_zoom(1.0),
            "devtools" => {
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    wv.open_devtools();
                }
            }
            "p" => {
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.print();
                }
            }
            "f" => {
                let pal = self.active_palette();
                let js = find_bar_js(pal.dark, &pal.accent);
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.evaluate_script(&js);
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
        self.env_language = self.settings.language.clone();
        self.bookmarks = bookmarks;
        self.history = history;
        self.downloads = downloads;
        self.extensions = extensions;
        self.extensions_status.clear();
        self.chrome_sync_status.clear();
        self.adblock_flag.store(self.settings.adblock, Ordering::Relaxed);
        self.gpc_flag.store(self.settings.send_gpc, Ordering::Relaxed);
        self.third_party_flag
            .store(self.settings.block_third_party_trackers, Ordering::Relaxed);
        if let Ok(mut fe) = self.filter_engine.write() {
            *fe = FilterEngine::new();
        }
        if !self.settings.filter_lists.is_empty()
            && let Some(proxy) = self.proxy.clone()
        {
            spawn_filter_reload(
                &self.active_profile,
                None,
                None,
                String::new(),
                proxy,
            );
        }
        if let Ok(mut a) = self.allowed.lock() {
            *a = self.settings.allowed_sites.iter().cloned().collect();
        }
        if let Ok(mut ex) = self.adblock_exceptions.lock() {
            *ex = self.settings.adblock_exceptions.iter().cloned().collect();
        }
        if let Ok(mut sp) = self.site_permissions.lock() {
            *sp = self.settings.permissions.clone();
        }
        if let Ok(mut dl) = self.downloads_location.lock() {
            *dl = self.settings.downloads_location.clone();
        }
        self.ask_dl_location
            .store(self.settings.ask_download_location, Ordering::Relaxed);
        if let Ok(mut lang) = self.language_shared.lock() {
            *lang = self.settings.language.clone();
        }
        if let Ok(mut su) = self.search_url_shared.lock() {
            *su = self.settings.search_url.clone();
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
        if !self.profiles.iter().any(|p| !p.incognito && p.name == name) {
            return;
        }
        if name == self.active_profile {
            return;
        }
        self.flush_dirty_state();
        self.save_session();
        // Close extra normal windows so the target profile gets a clean primary window.
        let extra_normal: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|w| !w.incognito)
            .skip(1)
            .map(|w| w.winit_id)
            .collect();
        for wid in extra_normal {
            self.close_window(event_loop, wid, false);
        }
        if let Some(pos) = self.windows.iter().position(|w| !w.incognito) {
            self.current_win = self.windows[pos].token;
            self.windows[pos].close_ext_popup();
            self.windows[pos].split_tab = None;
            self.windows[pos].tabs.clear();
            self.windows[pos].active = 0;
        }
        PENDING_POPUPS.with(|m| m.borrow_mut().clear());
        #[cfg(target_os = "windows")]
        LIVE_DOWNLOADS.with(|m| m.borrow_mut().clear());
        self.pending.clear();
        self.closed_tabs.clear();
        if let Ok(mut s) = self.internal.lock() {
            s.warnings.clear();
        }
        self.normal_ctx = None;
        self.start_pending = true;
        self.active_profile = name.to_string();
        self.load_profile_state(name);
        self.apply_browser_theme();
        if self.windows.iter().any(|w| !w.incognito) {
            self.restore_or_start(event_loop);
        } else {
            self.spawn_window(event_loop, false, Vec::new(), 0);
        }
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
        self.switch_profile(event_loop, &name);
    }

    fn open_incognito(&mut self, event_loop: &ActiveEventLoop) {
        self.spawn_window(event_loop, true, Vec::new(), 0);
    }

    fn cleanup_incognito_storage(&mut self) {
        if !self.windows.iter().any(|w| w.incognito) {
            self.incognito_ctx = None;
            let dir = std::env::temp_dir().join("rust-chrome-incognito");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn leave_incognito(&mut self) {
        self.profiles.retain(|p| !p.incognito);
        let saved: Vec<Profile> = self.profiles.clone();
        save_json("accounts.json", &saved);
        self.cleanup_incognito_storage();
    }

    fn confirm_exit_ok(&self) -> bool {
        let active_dls = self.active_download_count();
        if active_dls == 0 {
            return true;
        }
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
            };
            use windows_core::HSTRING;

            let msg = if active_dls == 1 {
                "1 download is still in progress. Exit rust-chrome anyway?".to_string()
            } else {
                format!("{active_dls} downloads are still in progress. Exit rust-chrome anyway?")
            };
            let title = HSTRING::from("Exit rust-chrome?");
            let body = HSTRING::from(msg);
            let res = unsafe {
                MessageBoxW(None, &body, &title, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2)
            };
            res == IDYES
        }
        #[cfg(not(target_os = "windows"))]
        {
            true
        }
    }

    fn rename_profile(&mut self, event_loop: &ActiveEventLoop, raw_old: &str, raw_new: &str) {
        let old = sanitize_name(raw_old);
        let new = sanitize_name(raw_new);
        if old.is_empty()
            || new.is_empty()
            || old == new
            || old.eq_ignore_ascii_case("Incognito")
            || new.eq_ignore_ascii_case("Incognito")
            || self.profiles.iter().any(|p| p.name == new)
        {
            return;
        }
        let Some(pos) = self
            .profiles
            .iter()
            .position(|p| !p.incognito && p.name == old)
        else {
            return;
        };
        let was_active = self.active_profile == old;
        if was_active {
            self.flush_dirty_state();
            self.save_session();
            let extra_normal: Vec<WindowId> = self
                .windows
                .iter()
                .filter(|w| !w.incognito)
                .skip(1)
                .map(|w| w.winit_id)
                .collect();
            for wid in extra_normal {
                self.close_window(event_loop, wid, false);
            }
            if let Some(pos_w) = self.windows.iter().position(|w| !w.incognito) {
                self.current_win = self.windows[pos_w].token;
                self.windows[pos_w].close_ext_popup();
                self.windows[pos_w].split_tab = None;
                self.windows[pos_w].tabs.clear();
                self.windows[pos_w].active = 0;
            }
            PENDING_POPUPS.with(|m| m.borrow_mut().clear());
            #[cfg(target_os = "windows")]
            LIVE_DOWNLOADS.with(|m| m.borrow_mut().clear());
            self.pending.clear();
            self.closed_tabs.clear();
            self.normal_ctx = None;
            self.start_pending = true;
        }
        let old_dir = data_dir_for(&old);
        let new_dir = data_dir_for(&new);
        if old_dir.exists() && !new_dir.exists() {
            if let Some(parent) = new_dir.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if std::fs::rename(&old_dir, &new_dir).is_err() && was_active {
                self.restore_or_start(event_loop);
                return;
            }
        }
        self.profiles[pos].name = new.clone();
        let saved: Vec<Profile> = self
            .profiles
            .iter()
            .filter(|p| !p.incognito)
            .cloned()
            .collect();
        save_json("accounts.json", &saved);
        if was_active {
            self.active_profile = new.clone();
            self.load_profile_state(&new);
            self.apply_browser_theme();
            self.restore_or_start(event_loop);
        } else {
            self.sync_ui();
        }
    }

    fn delete_profile(&mut self, event_loop: &ActiveEventLoop, raw_name: &str) {
        let name = sanitize_name(raw_name);
        if name.eq_ignore_ascii_case("Incognito") {
            return;
        }
        let non_inco: Vec<String> = self
            .profiles
            .iter()
            .filter(|p| !p.incognito)
            .map(|p| p.name.clone())
            .collect();
        if non_inco.len() <= 1 || !non_inco.iter().any(|n| n == &name) {
            return;
        }
        let fallback = non_inco.iter().find(|n| *n != &name).cloned().unwrap();
        if !self.is_incognito() && self.active_profile == name {
            self.switch_profile(event_loop, &fallback);
        }
        self.profiles.retain(|p| p.incognito || p.name != name);
        let saved: Vec<Profile> = self
            .profiles
            .iter()
            .filter(|p| !p.incognito)
            .cloned()
            .collect();
        save_json("accounts.json", &saved);
        let _ = std::fs::remove_dir_all(data_dir_for(&name));
        self.sync_ui();
    }

    fn bookmark_add(&mut self) {
        if self.is_incognito() {
            return;
        }
        let Some(t) = self.active_tab() else { return };
        let url = sanitize_bookmark_url(&t.url);
        if url.is_empty() {
            return;
        }
        if self.bookmarks.iter().any(|b| b.url == url) {
            if let Some(w) = self.win()
                && let Some(ui) = &w.ui
            {
                let _ = ui.evaluate_script("window.openBookmarkPop && window.openBookmarkPop(false);");
            }
            return;
        }
        if self.bookmarks.len() >= MAX_BOOKMARKS {
            return;
        }
        self.bookmarks.push(Bookmark {
            title: safe_title(&t.title),
            url,
            folder: String::new(),
        });
        save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
        self.sync_all_ui();
        self.refresh_route_pages("rustchrome://bookmarks");
        if let Some(w) = self.win()
            && let Some(ui) = &w.ui
        {
            let _ = ui.evaluate_script("window.openBookmarkPop && window.openBookmarkPop(true);");
        }
    }

    fn show_warning(&mut self, id: u64, url: String) {
        let Some(t) = threat(&url) else {
            if let Some(tab) = self.tab(id)
                && let Some(wv) = tab.webview.as_ref()
            {
                let _ = wv.load_url(&url);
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
            && let Some(wv) = tab.webview.as_ref()
        {
            tab.allow_internal_nav.store(true, Ordering::Relaxed);
            let _ = wv.load_url(&wv_url);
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
            && let Some(wv) = tab.webview.as_ref()
        {
            tab.allow_internal_nav.store(true, Ordering::Relaxed);
            let _ = wv.load_url(&wv_url);
        }
        self.sync_ui();
    }

    fn navigate_internal(&self, id: u64, route: &str) {
        self.sync_internal_state();
        if let Some(wv_url) = to_webview_url(&format!("rustchrome://{route}"))
            && let Some(tab) = self.tab(id)
            && let Some(wv) = tab.webview.as_ref()
        {
            tab.allow_internal_nav.store(true, Ordering::Relaxed);
            let _ = wv.load_url(&wv_url);
        }
    }

    fn navigate_to(&mut self, url: &str) {
        let target_url = normalize_with(&self.settings.search_url, url);
        let Some(id) = self.win().map(|w| w.active) else { return };
        let url_clamped: String = target_url.chars().take(2048).collect();
        if let Some(wv_url) = to_webview_url(&url_clamped) {
            self.sync_internal_state();
            if let Some(tab) = self.tab(id)
                && let Some(wv) = tab.webview.as_ref()
            {
                tab.allow_internal_nav.store(true, Ordering::Relaxed);
                let _ = wv.load_url(&wv_url);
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
        if let Some(tab) = self.tab(id)
            && let Some(wv) = tab.webview.as_ref()
        {
            let _ = wv.load_url(&url_clamped);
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
        let hash_prefix = format!("{route_url}#");
        for w in &self.windows {
            for t in &w.tabs {
                if (t.url == route_url || t.url.starts_with(&hash_prefix))
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = wv.reload();
                }
            }
        }
    }

    fn refresh_downloads_pages(&self) {
        self.refresh_route_pages("rustchrome://downloads");
        self.sync_downloads_ui(false);
    }

    fn sync_downloads_ui(&self, auto_open_bubble: bool) {
        self.sync_internal_state();
        let json = serde_json::to_string(&self.downloads).unwrap_or_else(|_| "[]".into());
        let ui_js = format!(
            "window.updateDownloads && window.updateDownloads({json}, {}, {}, {});",
            self.active_download_count(),
            auto_open_bubble,
            self.active_download_progress()
        );
        let page_js = format!("window.updateDownloads && window.updateDownloads({json});");
        for w in &self.windows {
            if let Some(ui) = &w.ui {
                let _ = ui.evaluate_script(&ui_js);
            }
            for t in &w.tabs {
                if t.url == "rustchrome://downloads"
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.evaluate_script(&page_js);
                }
            }
        }
        self.sync_badges();
    }

    fn refresh_extensions_pages(&self) {
        self.refresh_route_pages("rustchrome://extensions");
    }

    fn send_omnibox_suggestions(&self, raw_query: &str) {
        let Some(cur_w) = self.win() else { return };
        let Some(ui) = &cur_w.ui else { return };
        let q = raw_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            let _ = ui.evaluate_script("window.renderSuggestions && window.renderSuggestions([]);");
            return;
        }
        let mut seen = HashSet::new();
        let mut items: Vec<serde_json::Value> = Vec::new();
        let trimmed = raw_query.trim();
        let low_q = trimmed.to_ascii_lowercase();
        let is_schemed = low_q.starts_with("http://")
            || low_q.starts_with("https://")
            || low_q.starts_with("rustchrome://")
            || low_q.starts_with("chrome-extension://");

        // 1) Default navigation / search row (Chrome always pins it to the top).
        if !is_schemed {
            let nav_target = normalize_with(&self.settings.search_url, trimmed);
            seen.insert(nav_target.clone());
            let is_direct_url = !trimmed.contains(' ')
                && (trimmed.contains('.') || low_q == "localhost" || low_q.starts_with("localhost:"));
            items.push(serde_json::json!({
                "kind": if is_direct_url { "visit" } else { "search" },
                "title": if is_direct_url {
                    format!("Open {trimmed}")
                } else {
                    format!(
                        "Search {} for \"{trimmed}\"",
                        search_engine_name(&self.settings.search_url)
                    )
                },
                "url": nav_target,
            }));
        }

        // 2) Open tabs ("Switch to this tab") — exclude the active tab.
        let mut tabs: Vec<(u8, serde_json::Value)> = Vec::new();
        for w in &self.windows {
            for t in &w.tabs {
                if w.token == cur_w.token && t.id == cur_w.active {
                    continue;
                }
                let Some(rank) = omnibox_rank(trimmed, &t.title, &t.url) else {
                    continue;
                };
                if !seen.insert(t.url.clone()) {
                    continue;
                }
                tabs.push((
                    rank,
                    serde_json::json!({
                        "kind": "tab",
                        "id": t.id,
                        "title": t.title,
                        "url": t.url,
                    }),
                ));
                if tabs.len() >= 8 {
                    break;
                }
            }
        }
        tabs.sort_by_key(|(r, _)| *r);
        for (_, v) in tabs {
            items.push(v);
            if items.len() >= 8 {
                break;
            }
        }

        // 3) Bookmarks.
        if items.len() < 8 {
            let mut bookmarks: Vec<(u8, serde_json::Value)> = Vec::new();
            for b in &self.bookmarks {
                let Some(rank) = omnibox_rank(trimmed, &b.title, &b.url) else {
                    continue;
                };
                if !seen.insert(b.url.clone()) {
                    continue;
                }
                bookmarks.push((
                    rank,
                    serde_json::json!({
                        "kind": "bookmark",
                        "title": b.title,
                        "url": b.url,
                    }),
                ));
            }
            bookmarks.sort_by_key(|(r, _)| *r);
            for (_, v) in bookmarks {
                items.push(v);
                if items.len() >= 8 {
                    break;
                }
            }
        }

        // 4) History (most recent first).
        if items.len() < 8 {
            let mut history: Vec<(u8, serde_json::Value)> = Vec::new();
            for h in self.history.iter().rev() {
                let Some(rank) = omnibox_rank(trimmed, &h.title, &h.url) else {
                    continue;
                };
                if !seen.insert(h.url.clone()) {
                    continue;
                }
                history.push((
                    rank,
                    serde_json::json!({
                        "kind": "history",
                        "title": h.title,
                        "url": h.url,
                    }),
                ));
            }
            history.sort_by_key(|(r, _)| *r);
            for (_, v) in history {
                items.push(v);
                if items.len() >= 8 {
                    break;
                }
            }
        }

        items.truncate(8);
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
    fn spawn_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        incognito: bool,
        seeds: Vec<TabSeed>,
        active_idx: usize,
    ) -> Option<u64> {
        let pal = compute_palette(&self.settings.theme, &self.settings.theme_color, incognito);
        let title = if incognito {
            "Incognito — rust-chrome"
        } else {
            "rust-chrome"
        };
        let attrs = Window::default_attributes()
            .with_title(title)
            .with_window_icon(load_window_icon())
            .with_inner_size(LogicalSize::new(1280.0, 820.0))
            .with_min_inner_size(LogicalSize::new(760.0, 480.0))
            .with_theme(Some(if pal.dark {
                WinitTheme::Dark
            } else {
                WinitTheme::Light
            }));
        let window = event_loop.create_window(attrs).ok()?;
        let dpr = window.scale_factor();
        let w = window.inner_size().to_logical::<f64>(dpr).width;
        let proxy = self.proxy.clone()?;
        let tok = self.next_win_token;
        self.next_win_token += 1;
        let p = proxy.clone();
        let base_h = if self.settings.vertical_tabs {
            NAV_H
        } else {
            CHROME_H
        };
        let top_h = if self.settings.show_bookmarks_bar {
            base_h + BM_BAR_H
        } else {
            base_h
        };
        let ui_builder = WebViewBuilder::new()
            .with_bounds(rect(0.0, 0.0, w, top_h))
            .with_transparent(true)
            .with_accept_first_mouse(true)
            .with_hotkeys_zoom(false)
            .with_devtools(false)
            .with_focused(true)
            .with_navigation_handler(|u| u == "about:blank" || u.starts_with("data:text/html"))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |req: HttpRequest<String>| {
                dispatch_ui_for_window(&p, tok, req.body());
            })
            .with_html(ui_html());
        #[cfg(target_os = "windows")]
        let ui_builder = ui_builder
            .with_default_context_menus(false)
            .with_theme(if pal.dark {
                WryTheme::Dark
            } else {
                WryTheme::Light
            });
        let u = match ui_builder.build_as_child(&window) {
            Ok(u) => u,
            Err(_) => {
                window.set_visible(false);
                return None;
            }
        };
        #[cfg(target_os = "windows")]
        {
            if self.chrome_ua.is_none() {
                self.chrome_ua = derive_chrome_user_agent(&u);
            }
            attach_ui_clipboard_permission(&u);
            attach_accelerators(&u, proxy.clone(), tok);
        }
        let winit_id = window.id();
        let mut bw = BrowserWindow {
            token: tok,
            winit_id,
            window: Arc::new(window),
            ui: Some(u),
            sidebar: None,
            sidebar_anim_gen: 0,
            sidebar_anim_wide: false,
            ui_overlay: false,
            fullscreen: false,
            ext_popup: None,
            ext_popup_key: None,
            ext_action_runner: None,
            incognito,
            tabs: Vec::new(),
            active: 0,
            split_tab: None,
            split_ratio: 0.5,
            dpr,
        };
        if self.settings.vertical_tabs {
            bw.ensure_sidebar(&self.settings, proxy);
        }
        bw.apply_titlebar_blend(&self.settings);
        let is_first_window = self.windows.is_empty();
        self.windows.push(bw);
        self.current_win = tok;

        if !seeds.is_empty() {
            let mut opened_ids = Vec::with_capacity(seeds.len());
            for seed in &seeds {
                if let Some(tid) = self.open_tab(
                    event_loop,
                    Some(&seed.url),
                    seed.pinned,
                    Some(&seed.title),
                ) {
                    if let Some(g) = seed.group.clone()
                        && let Some(t) = self.tab_mut(tid)
                    {
                        t.group = Some(g);
                    }
                    opened_ids.push(tid);
                }
            }
            if let Some(&act_id) = opened_ids
                .get(active_idx.min(opened_ids.len().saturating_sub(1)))
            {
                self.activate(act_id);
            }
        } else if is_first_window && !incognito {
            self.restore_or_start(event_loop);
        } else if incognito {
            let _ = self.open_tab(event_loop, Some("rustchrome://newtab"), false, None);
        } else {
            self.new_tab(event_loop);
        }
        if is_first_window {
            self.sync_internal_state();
        }
        self.sync_ui();
        self.layout();
        self.set_title();
        Some(tok)
    }

    fn close_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        winit_id: WindowId,
        confirm_last: bool,
    ) {
        let Some(pos) = self.windows.iter().position(|w| w.winit_id == winit_id) else {
            return;
        };
        if confirm_last && self.windows.len() == 1 && !self.confirm_exit_ok() {
            return;
        }
        let mut removed = self.windows.remove(pos);
        removed.close_ext_popup();
        if !removed.incognito && !self.windows.iter().any(|w| !w.incognito) {
            self.save_session_for(&removed);
        }
        for t in &removed.tabs {
            if let Some(p) = self.pending.remove(&t.id)
                && let Ok(mut s) = self.internal.lock()
            {
                s.warnings.remove(&p.token);
            }
        }
        self.cleanup_incognito_storage();
        self.current_win = self.windows.first().map(|w| w.token).unwrap_or(0);
        if self.windows.is_empty() {
            self.flush_dirty_state();
            self.leave_incognito();
            event_loop.exit();
        } else {
            self.sync_internal_state();
            self.sync_all_ui();
        }
    }
}

fn cmd_tab_id(cmd: &Cmd) -> Option<u64> {
    match cmd {
        Cmd::Proceed(id, _)
        | Cmd::Cancel(id, _)
        | Cmd::ReloadTab(id)
        | Cmd::Duplicate(id)
        | Cmd::TogglePin(id)
        | Cmd::ToggleMute(id)
        | Cmd::TabAudioChanged(id, _, _)
        | Cmd::StatusTextChanged { id, .. }
        | Cmd::GroupNewTab(id)
        | Cmd::GroupAssign { id, .. }
        | Cmd::GroupRemoveTab(id)
        | Cmd::NavigationFailed { id, .. }
        | Cmd::CloseOthers(id)
        | Cmd::CloseLeft(id)
        | Cmd::CloseRight(id)
        | Cmd::CloseTab(id)
        | Cmd::Activate(id)
        | Cmd::SleepTab(id)
        | Cmd::WakeTab(id)
        | Cmd::UrlChanged(id, _)
        | Cmd::TitleChanged(id, _)
        | Cmd::FaviconChanged(id, _)
        | Cmd::LoadStateChanged(id, _, _)
        | Cmd::HistoryStackChanged(id)
        | Cmd::AdBlocked(id)
        | Cmd::ReadingModeData { id, .. }
        | Cmd::MoveTab { id, .. }
        | Cmd::MoveTabToNewWindow(id)
        | Cmd::MoveTabToWindow { id, .. }
        | Cmd::SplitWithTab(id) => Some(*id),
        _ => None,
    }
}

impl ApplicationHandler<Cmd> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !self.windows.is_empty() {
            return;
        }
        let Some(proxy) = self.proxy.clone() else {
            event_loop.exit();
            return;
        };
        if self.spawn_window(event_loop, false, Vec::new(), 0).is_none() {
            event_loop.exit();
            return;
        }
        if !self.settings.filter_lists.is_empty() {
            spawn_filter_reload(
                &self.active_profile,
                None,
                None,
                String::new(),
                proxy.clone(),
            );
        }
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            if proxy.send_event(Cmd::SleepSweep).is_err() {
                break;
            }
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Focused(true) => {
                if let Some(w) = self.windows.iter().find(|w| w.winit_id == id) {
                    self.current_win = w.token;
                }
            }
            WindowEvent::Resized(_) => {
                if let Some(w) = self.windows.iter().find(|w| w.winit_id == id) {
                    w.layout(&self.settings);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: btn @ (MouseButton::Back | MouseButton::Forward),
                ..
            } => {
                if let Some(tok) = self.windows.iter().find(|w| w.winit_id == id).map(|w| w.token) {
                    let cmd = if btn == MouseButton::Back {
                        Cmd::Back
                    } else {
                        Cmd::Forward
                    };
                    self.user_event(event_loop, Cmd::ForWindow(tok, Box::new(cmd)));
                }
            }
            WindowEvent::CloseRequested => {
                self.close_window(event_loop, id, true);
            }
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Cmd) {
        let event = match event {
            Cmd::ForWindow(tok, inner) => {
                if !self.windows.iter().any(|w| w.token == tok) {
                    return;
                }
                self.current_win = tok;
                *inner
            }
            other => {
                if let Some(tid) = cmd_tab_id(&other) {
                    self.set_current_win_by_tab(tid);
                }
                other
            }
        };
        enum Nav {
            Back,
            Forward,
            Reload,
        }
        let active_id_cur = self.win().map(|w| w.active);
        let (target, action) = match event {
            Cmd::ForWindow(_, _) => return,
            Cmd::Back => (active_id_cur, Nav::Back),
            Cmd::Forward => (active_id_cur, Nav::Forward),
            Cmd::Reload => (active_id_cur, Nav::Reload),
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
            Cmd::OpenUrlIncognito(url) => {
                let target = normalize_with(&self.settings.search_url, &url);
                let low = target.to_ascii_lowercase();
                let blocked = threat(&target).is_some()
                    && !self
                        .allowed
                        .lock()
                        .map(|a| a.contains(&host_of(&target)))
                        .unwrap_or(false);
                if (low.starts_with("http://") || low.starts_with("https://"))
                    && !is_internal_webview_url(&target)
                    && !blocked
                {
                    if !self.is_incognito() {
                        self.open_incognito(event_loop);
                    }
                    let _ = self.open_tab(event_loop, Some(&target), false, None);
                    self.save_session();
                }
                return;
            }
            Cmd::AdoptPopup(id) => {
                let maybe_tab = PENDING_POPUPS.with(|m| m.borrow_mut().remove(&id));
                if let Some(tab) = maybe_tab {
                    if let Some(w) = self.win_mut() {
                        w.tabs.push(tab);
                        w.active = id;
                    }
                    self.start_pending = false;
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
                    if let Some(t) = self.tab(id)
                        && let Some(wv) = t.webview.as_ref()
                    {
                        let _ = wv.load_url(&p.url);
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
            Cmd::ReopenClosedAt(idx) => {
                self.reopen_closed_at(event_loop, idx);
                return;
            }
            Cmd::Activate(id) => {
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = false;
                }
                self.close_ext_popup();
                self.clear_status_text();
                self.activate(id);
                return;
            }
            Cmd::ReloadTab(id) => {
                if let Some(t) = self.tab(id)
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    let _ = wv.reload();
                } else {
                    self.wake_tab(id);
                }
                return;
            }
            Cmd::StopTab => {
                if let Some(w) = self.win_mut()
                    && let Some(t) = w.tabs.iter_mut().find(|t| t.id == w.active)
                {
                    t.loading = false;
                    if let Some(wv) = t.webview.as_ref() {
                        #[cfg(target_os = "windows")]
                        unsafe {
                            let _ = wv.webview().Stop();
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            let _ = wv.evaluate_script("window.stop();");
                        }
                    }
                }
                self.sync_ui();
                return;
            }
            Cmd::Duplicate(id) => {
                let Some((pos, url, pinned, title, group)) = self.win().and_then(|w| {
                    w.tabs.iter().position(|t| t.id == id).map(|p| {
                        let t = &w.tabs[p];
                        (p, t.url.clone(), t.pinned, t.title.clone(), t.group.clone())
                    })
                }) else {
                    return;
                };
                let target = if url.is_empty() {
                    self.settings.home.clone()
                } else {
                    url
                };
                if self
                    .open_tab(event_loop, Some(&target), pinned, Some(&title))
                    .is_some()
                    && let Some(w) = self.win_mut()
                    && let Some(mut new_tab) = w.tabs.pop()
                {
                    new_tab.group = group;
                    let insert_at = (pos + 1).min(w.tabs.len());
                    w.tabs.insert(insert_at, new_tab);
                    self.save_session();
                    self.show_active();
                    self.sync_ui();
                }
                return;
            }
            Cmd::TogglePin(id) => {
                let changed = self.win_mut().is_some_and(|w| {
                    let Some(pos) = w.tabs.iter().position(|t| t.id == id) else {
                        return false;
                    };
                    let now_pinned = !w.tabs[pos].pinned;
                    w.tabs[pos].pinned = now_pinned;
                    if now_pinned {
                        w.tabs[pos].group = None;
                    }
                    let tab = w.tabs.remove(pos);
                    let insert_at = w.tabs.iter().filter(|t| t.pinned).count();
                    w.tabs.insert(insert_at, tab);
                    true
                });
                if changed {
                    self.save_session();
                    self.sync_ui();
                }
                return;
            }
            Cmd::ToggleMute(id) => {
                #[cfg(target_os = "windows")]
                if let Some(t) = self.tab(id)
                    && let Some(wv) = t.webview.as_ref()
                {
                    toggle_webview_mute(wv);
                }
                #[cfg(not(target_os = "windows"))]
                let _ = id;
                return;
            }
            Cmd::TabAudioChanged(id, audible, muted) => {
                if let Some(t) = self.tab_mut(id) {
                    t.audible = audible;
                    t.muted = muted;
                }
                self.sync_ui();
                return;
            }
            Cmd::StatusTextChanged { id, text } => {
                if let Some(w) = self.win()
                    && id == w.active
                    && let Some(ui) = &w.ui
                {
                    let js = format!(
                        "window.showStatus && window.showStatus({});",
                        serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".into())
                    );
                    let _ = ui.evaluate_script(&js);
                }
                return;
            }
            Cmd::GroupNewTab(id) => {
                if let Some(t) = self.tab_mut(id) {
                    t.group = Some(TabGroup { name: String::new(), color: 0 });
                }
                self.save_session();
                self.sync_ui();
                return;
            }
            Cmd::GroupAssign { id, group } => {
                if let Some(t) = self.tab_mut(id) {
                    t.group = Some(group);
                }
                self.save_session();
                self.sync_ui();
                return;
            }
            Cmd::GroupRemoveTab(id) => {
                if let Some(t) = self.tab_mut(id) {
                    t.group = None;
                }
                self.save_session();
                self.sync_ui();
                return;
            }
            Cmd::GroupUpdate { group, name, color } => {
                if let Some(w) = self.win_mut() {
                    for t in w.tabs.iter_mut() {
                        if t.group.as_ref() == Some(&group) {
                            t.group = Some(TabGroup { name: name.clone(), color });
                        }
                    }
                }
                self.save_session();
                self.sync_ui();
                return;
            }
            Cmd::GroupClose(group) => {
                let to_close: Vec<u64> = self
                    .win()
                    .map(|w| {
                        w.tabs
                            .iter()
                            .filter(|t| t.group.as_ref() == Some(&group) && !t.pinned)
                            .map(|t| t.id)
                            .collect()
                    })
                    .unwrap_or_default();
                for cid in to_close {
                    self.close_tab(cid, event_loop);
                }
                return;
            }
            Cmd::NewTabInGroup(group) => {
                if let Some(new_id) =
                    self.open_tab(event_loop, Some("rustchrome://newtab"), false, None)
                {
                    if let Some(w) = self.win_mut() {
                        let target_slot = w
                            .tabs
                            .iter()
                            .rposition(|t| t.group.as_ref() == Some(&group))
                            .map(|i| i + 1);
                        if let Some(t) = w.tab_mut(new_id) {
                            t.group = Some(group.clone());
                        }
                        if let Some(slot) = target_slot
                            && let Some(from) = w.tabs.iter().position(|t| t.id == new_id)
                            && slot < from
                        {
                            reorder_tab(&mut w.tabs, from, slot, true, Some(group));
                        }
                    }
                    self.save_session();
                    self.sync_ui();
                }
                return;
            }
            Cmd::GroupUngroup(group) => {
                if let Some(w) = self.win_mut() {
                    for t in w.tabs.iter_mut() {
                        if t.group.as_ref() == Some(&group) {
                            t.group = None;
                        }
                    }
                }
                self.save_session();
                self.sync_ui();
                return;
            }
            Cmd::TabSearch => {
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let _ = ui.evaluate_script(
                        "window.toggleTabSearch && window.toggleTabSearch();",
                    );
                }
                return;
            }
            Cmd::NavigationFailed { id, url, status } => {
                self.show_error_page(id, url, status);
                return;
            }
            Cmd::CloseOthers(id) => {
                let closed = if let Some(w) = self.win_mut() {
                    let mut kept = Vec::with_capacity(w.tabs.len());
                    let mut closed = Vec::new();
                    for t in w.tabs.drain(..) {
                        if t.id == id || t.pinned {
                            kept.push(t);
                        } else {
                            closed.push(t);
                        }
                    }
                    w.tabs = kept;
                    if let Some(sid) = w.split_tab
                        && !w.tabs.iter().any(|t| t.id == sid)
                    {
                        w.split_tab = None;
                    }
                    if w.tab(w.active).is_none()
                        && let Some(first) = w.tabs.first()
                    {
                        w.active = first.id;
                    }
                    closed
                } else {
                    Vec::new()
                };
                self.finish_close_tabs(closed);
                self.save_session();
                self.show_active();
                self.layout();
                self.sync_ui();
                self.set_title();
                return;
            }
            Cmd::CloseLeft(id) => {
                let closed = if let Some(w) = self.win_mut() {
                    let mut closed = Vec::new();
                    if let Some(pos) = w.tabs.iter().position(|t| t.id == id) {
                        let mut i = pos;
                        while i > 0 {
                            i -= 1;
                            if !w.tabs[i].pinned {
                                closed.push(w.tabs.remove(i));
                            }
                        }
                        closed.reverse();
                    }
                    if let Some(sid) = w.split_tab
                        && !w.tabs.iter().any(|t| t.id == sid)
                    {
                        w.split_tab = None;
                    }
                    if w.tab(w.active).is_none()
                        && let Some(fallback) = w.tab(id).or_else(|| w.tabs.first())
                    {
                        w.active = fallback.id;
                    }
                    closed
                } else {
                    Vec::new()
                };
                self.finish_close_tabs(closed);
                self.save_session();
                self.show_active();
                self.layout();
                self.sync_ui();
                self.set_title();
                return;
            }
            Cmd::CloseRight(id) => {
                let closed = if let Some(w) = self.win_mut() {
                    let mut closed = Vec::new();
                    if let Some(pos) = w.tabs.iter().position(|t| t.id == id) {
                        let mut i = w.tabs.len();
                        while i > pos + 1 {
                            i -= 1;
                            if !w.tabs[i].pinned {
                                closed.push(w.tabs.remove(i));
                            }
                        }
                        closed.reverse();
                    }
                    if let Some(sid) = w.split_tab
                        && !w.tabs.iter().any(|t| t.id == sid)
                    {
                        w.split_tab = None;
                    }
                    if w.tab(w.active).is_none()
                        && let Some(fallback) = w.tab(id).or_else(|| w.tabs.last())
                    {
                        w.active = fallback.id;
                    }
                    closed
                } else {
                    Vec::new()
                };
                self.finish_close_tabs(closed);
                self.save_session();
                self.show_active();
                self.layout();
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
            Cmd::BookmarkRename {
                idx,
                title,
                url,
                folder,
            } => {
                if !self.is_incognito() && idx < self.bookmarks.len() {
                    let clean_title = safe_title(&title);
                    let clean_url = sanitize_bookmark_url(&url);
                    let clean_folder = sanitize_bookmark_folder(&folder);
                    if !clean_title.trim().is_empty() {
                        self.bookmarks[idx].title = clean_title;
                    }
                    if !clean_url.is_empty() {
                        self.bookmarks[idx].url = clean_url;
                    }
                    self.bookmarks[idx].folder = clean_folder.clone();
                    if !clean_folder.is_empty()
                        && !self
                            .settings
                            .bookmark_folders
                            .iter()
                            .any(|f| f == &clean_folder)
                        && self.settings.bookmark_folders.len() < 64
                    {
                        self.settings.bookmark_folders.push(clean_folder);
                        self.persist_settings();
                    }
                    save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://bookmarks");
                }
                return;
            }
            Cmd::BookmarkAddFolder(raw_name) => {
                if !self.is_incognito() {
                    let clean = sanitize_bookmark_folder(&raw_name);
                    if !clean.is_empty()
                        && !clean.eq_ignore_ascii_case("Bookmarks bar")
                        && !self.settings.bookmark_folders.iter().any(|f| f == &clean)
                        && self.settings.bookmark_folders.len() < 64
                    {
                        self.settings.bookmark_folders.push(clean);
                        self.persist_settings();
                        self.sync_ui();
                        self.refresh_route_pages("rustchrome://bookmarks");
                    }
                }
                return;
            }
            Cmd::BookmarkAddEntry { title, url, folder } => {
                if !self.is_incognito() {
                    let clean_url = sanitize_bookmark_url(&url);
                    if !clean_url.is_empty() && self.bookmarks.len() < MAX_BOOKMARKS {
                        let clean_title = safe_title(if title.trim().is_empty() {
                            &clean_url
                        } else {
                            &title
                        });
                        let clean_folder = sanitize_bookmark_folder(&folder);
                        if !clean_folder.is_empty()
                            && !clean_folder.eq_ignore_ascii_case("Bookmarks bar")
                            && !self.settings.bookmark_folders.iter().any(|f| f == &clean_folder)
                            && self.settings.bookmark_folders.len() < 64
                        {
                            self.settings.bookmark_folders.push(clean_folder.clone());
                            self.persist_settings();
                        }
                        self.bookmarks.push(Bookmark {
                            title: clean_title,
                            url: clean_url,
                            folder: clean_folder,
                        });
                        save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
                        self.sync_internal_state();
                        self.sync_ui();
                        self.refresh_route_pages("rustchrome://bookmarks");
                    }
                }
                return;
            }
            Cmd::BookmarkRenameFolder { old, new } => {
                if !self.is_incognito() {
                    let old_clean = sanitize_bookmark_folder(&old);
                    let new_clean = sanitize_bookmark_folder(&new);
                    if !old_clean.is_empty()
                        && !new_clean.is_empty()
                        && !new_clean.eq_ignore_ascii_case("Bookmarks bar")
                    {
                        for f in &mut self.settings.bookmark_folders {
                            if f == &old_clean {
                                *f = new_clean.clone();
                            }
                        }
                        if !self
                            .settings
                            .bookmark_folders
                            .iter()
                            .any(|f| f == &new_clean)
                            && self.settings.bookmark_folders.len() < 64
                        {
                            self.settings.bookmark_folders.push(new_clean.clone());
                        }
                        let mut bm_changed = false;
                        for b in &mut self.bookmarks {
                            if b.folder == old_clean {
                                b.folder = new_clean.clone();
                                bm_changed = true;
                            }
                        }
                        self.persist_settings();
                        if bm_changed {
                            save_profile_json(
                                &self.active_profile,
                                "bookmarks.json",
                                &self.bookmarks,
                            );
                        }
                        self.sync_ui();
                        self.refresh_route_pages("rustchrome://bookmarks");
                    }
                }
                return;
            }
            Cmd::BookmarkDeleteFolder(raw_name) => {
                if !self.is_incognito() {
                    let clean = sanitize_bookmark_folder(&raw_name);
                    if !clean.is_empty() {
                        self.settings.bookmark_folders.retain(|f| f != &clean);
                        let old_len = self.bookmarks.len();
                        self.bookmarks.retain(|b| b.folder != clean);
                        self.persist_settings();
                        if self.bookmarks.len() != old_len {
                            save_profile_json(
                                &self.active_profile,
                                "bookmarks.json",
                                &self.bookmarks,
                            );
                        }
                        self.sync_ui();
                        self.refresh_route_pages("rustchrome://bookmarks");
                    }
                }
                return;
            }
            Cmd::BookmarkSortByName(target) => {
                if !self.is_incognito() {
                    if target == "__all__" {
                        self.bookmarks.sort_by(|a, b| {
                            a.title
                                .to_ascii_lowercase()
                                .cmp(&b.title.to_ascii_lowercase())
                                .then_with(|| a.url.cmp(&b.url))
                        });
                    } else {
                        let clean = sanitize_bookmark_folder(&target);
                        let indices: Vec<usize> = self
                            .bookmarks
                            .iter()
                            .enumerate()
                            .filter(|(_, b)| b.folder == clean)
                            .map(|(i, _)| i)
                            .collect();
                        let mut sorted: Vec<Bookmark> =
                            indices.iter().map(|&i| self.bookmarks[i].clone()).collect();
                        sorted.sort_by(|a, b| {
                            a.title
                                .to_ascii_lowercase()
                                .cmp(&b.title.to_ascii_lowercase())
                                .then_with(|| a.url.cmp(&b.url))
                        });
                        for (slot, item) in indices.into_iter().zip(sorted) {
                            self.bookmarks[slot] = item;
                        }
                    }
                    save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://bookmarks");
                }
                return;
            }
            Cmd::HistoryDeleteItem { idx, ts, url } => {
                if !self.is_incognito() {
                    let target = if !url.is_empty() {
                        if idx < self.history.len()
                            && self.history[idx].url == url
                            && self.history[idx].visited_at == ts
                        {
                            Some(idx)
                        } else {
                            self.history
                                .iter()
                                .rposition(|e| e.url == url && e.visited_at == ts)
                                .or_else(|| self.history.iter().rposition(|e| e.url == url))
                        }
                    } else if idx < self.history.len() {
                        Some(idx)
                    } else {
                        None
                    };
                    if let Some(pos) = target {
                        self.history.remove(pos);
                        self.dirty_history = false;
                        save_profile_json(&self.active_profile, "history.json", &self.history);
                        self.refresh_route_pages("rustchrome://history");
                        self.sync_ui();
                    }
                }
                return;
            }
            Cmd::HistoryStackChanged(id) => {
                if self.win().is_some_and(|w| id == w.active) {
                    self.sync_ui();
                }
                return;
            }
            Cmd::HistoryDeleteDay { bucket, tz_offset } => {
                if !self.is_incognito() {
                    let now = unix_now_secs();
                    let before = self.history.len();
                    self.history.retain(|e| {
                        history_day_bucket_with_offset(e.visited_at, now, tz_offset) != bucket
                    });
                    if self.history.len() != before {
                        self.dirty_history = false;
                        save_profile_json(&self.active_profile, "history.json", &self.history);
                        self.refresh_route_pages("rustchrome://history");
                        self.sync_ui();
                    }
                }
                return;
            }
            Cmd::AccountSwitch(name) => {
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = false;
                }
                self.save_session();
                self.switch_profile(event_loop, &name);
                return;
            }
            Cmd::AccountNew(name) => {
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = false;
                }
                self.add_profile(event_loop, &name);
                return;
            }
            Cmd::AccountRename { old, new } => {
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = false;
                }
                self.rename_profile(event_loop, &old, &new);
                return;
            }
            Cmd::AccountDelete(name) => {
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = false;
                }
                self.delete_profile(event_loop, &name);
                return;
            }
            Cmd::BookmarkAllTabs => {
                if !self.is_incognito() {
                    let mut folder = String::from("Open tabs");
                    let mut n = 2usize;
                    while self.settings.bookmark_folders.iter().any(|f| f == &folder) {
                        folder = format!("Open tabs {n}");
                        n += 1;
                    }
                    let mut added = 0usize;
                    let win_tabs: Vec<(String, String)> = self
                        .win()
                        .map(|w| w.tabs.iter().map(|t| (t.url.clone(), t.title.clone())).collect())
                        .unwrap_or_default();
                    for (raw_url, raw_title) in win_tabs {
                        if self.bookmarks.len() >= MAX_BOOKMARKS {
                            break;
                        }
                        let url = sanitize_bookmark_url(&raw_url);
                        if url.is_empty() {
                            continue;
                        }
                        if !self
                            .bookmarks
                            .iter()
                            .any(|b| b.url == url && b.folder == folder)
                        {
                            self.bookmarks.push(Bookmark {
                                title: safe_title(&raw_title),
                                url,
                                folder: folder.clone(),
                            });
                            added += 1;
                        }
                    }
                    if added > 0 {
                        if self.settings.bookmark_folders.len() < 64 {
                            self.settings.bookmark_folders.push(folder.clone());
                            self.persist_settings();
                        }
                        save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
                        self.sync_all_ui();
                        self.refresh_route_pages("rustchrome://bookmarks");
                        if let Some(w) = self.win()
                            && let Some(ui) = &w.ui
                        {
                            let msg = format!("Bookmarked {added} tab(s) to {folder}");
                            let js = format!(
                                "window.showStatus && window.showStatus({});",
                                serde_json::to_string(&msg).unwrap_or_else(|_| "\"\"".into())
                            );
                            let _ = ui.evaluate_script(&js);
                        }
                    }
                }
                return;
            }
            Cmd::SavePage => {
                #[cfg(target_os = "windows")]
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                    && let Some(proxy) = self.proxy.clone()
                {
                    use webview2_com::ExecuteScriptCompletedHandler;
                    use windows_core::HSTRING;

                    let url = t.url.clone();
                    let title = t.title.clone();
                    let core = wv.webview();
                    unsafe {
                        let _ = core.ExecuteScript(
                            &HSTRING::from("document.documentElement.outerHTML"),
                            &ExecuteScriptCompletedHandler::create(Box::new(move |err, res| {
                                if err.is_ok() {
                                    let html = serde_json::from_str::<String>(&res).unwrap_or(res);
                                    let _ = proxy.send_event(Cmd::SavePageReady { title, url, html });
                                }
                                Ok(())
                            })),
                        );
                    }
                }
                return;
            }
            Cmd::SavePageReady { title, url, html } => {
                let raw_name = if !title.trim().is_empty() {
                    title
                } else {
                    let h = host_of(&url);
                    if h.is_empty() { "page".into() } else { h }
                };
                let safe_stem: String = raw_name
                    .chars()
                    .map(|c| {
                        if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                            || c.is_control()
                        {
                            '_'
                        } else {
                            c
                        }
                    })
                    .take(80)
                    .collect();
                let filename = format!("{}.html", safe_stem.trim());
                let base_dir = if !self.settings.downloads_location.is_empty()
                    && Path::new(&self.settings.downloads_location).is_dir()
                {
                    std::path::PathBuf::from(&self.settings.downloads_location)
                } else {
                    std::env::var_os("USERPROFILE")
                        .map(|p| std::path::PathBuf::from(p).join("Downloads"))
                        .filter(|p| p.is_dir())
                        .unwrap_or_else(std::env::temp_dir)
                };
                let default_path = base_dir.join(filename);
                let px = self.proxy.clone();
                let Some(active_id) = self.win().map(|w| w.active) else { return };
                std::thread::spawn(move || {
                    if let Some(chosen) = pick_save_file_sync(&default_path) {
                        let full = if html.trim_start().to_ascii_lowercase().starts_with("<!doctype") {
                            html
                        } else {
                            format!("<!doctype html>\n{html}")
                        };
                        if std::fs::write(&chosen, full).is_ok()
                            && let Some(p) = px
                        {
                            let _ = p.send_event(Cmd::StatusTextChanged {
                                id: active_id,
                                text: format!("Saved {}", chosen.display()),
                            });
                        }
                    }
                });
                return;
            }
            Cmd::ReloadMode(mode) => {
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    match mode {
                        0 => {
                            let _ = wv.reload();
                        }
                        #[cfg(target_os = "windows")]
                        1 | 2 => {
                            use windows_core::HSTRING;
                            let core = wv.webview();
                            unsafe {
                                if mode == 2 {
                                    let _ = core.CallDevToolsProtocolMethod(
                                        &HSTRING::from("Network.clearBrowserCache"),
                                        &HSTRING::from("{}"),
                                        None,
                                    );
                                }
                                let _ = core.CallDevToolsProtocolMethod(
                                    &HSTRING::from("Page.reload"),
                                    &HSTRING::from("{\"ignoreCache\":true}"),
                                    None,
                                );
                            }
                        }
                        #[cfg(not(target_os = "windows"))]
                        _ => {
                            let _ = wv.reload();
                        }
                        #[cfg(target_os = "windows")]
                        _ => {
                            let _ = wv.reload();
                        }
                    }
                }
                return;
            }
            Cmd::HistoryGoSteps(steps) => {
                if let Some(w) = self.win_mut()
                    && let Some(t) = w.tabs.iter_mut().find(|t| t.id == w.active)
                    && let Some(wv) = t.webview.as_ref()
                {
                    t.allow_internal_nav.store(true, Ordering::Relaxed);
                    t.pending_step = steps;
                    let js = format!("history.go({steps});");
                    let _ = wv.evaluate_script(&js);
                }
                return;
            }
            Cmd::Incognito => {
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = false;
                }
                self.layout();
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
                self.apply_browser_theme();
                self.refresh_all_internal_pages();
                self.sync_all_ui();
                return;
            }
            Cmd::SetThemeMode(mode) => {
                self.settings.theme = sanitize_theme_name(&mode);
                self.persist_settings();
                self.apply_browser_theme();
                self.refresh_all_internal_pages();
                self.sync_all_ui();
                return;
            }
            Cmd::SetThemeColor(color) => {
                self.settings.theme_color = sanitize_theme_color(&color);
                self.persist_settings();
                self.apply_browser_theme();
                self.refresh_all_internal_pages();
                self.sync_all_ui();
                return;
            }
            Cmd::Adblock => {
                self.settings.adblock = !self.settings.adblock;
                self.adblock_flag.store(self.settings.adblock, Ordering::Relaxed);
                #[cfg(target_os = "windows")]
                for w in &self.windows {
                    for t in &w.tabs {
                        if let Some(wv) = t.webview.as_ref() {
                            configure_tracking_prevention(
                                wv,
                                self.settings.adblock,
                                self.settings.block_third_party_trackers,
                            );
                        }
                    }
                }
                self.persist_settings();
                self.sync_internal_state();
                self.sync_all_ui();
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.reload();
                }
                return;
            }
            Cmd::ToggleGpc => {
                self.settings.send_gpc = !self.settings.send_gpc;
                self.gpc_flag.store(self.settings.send_gpc, Ordering::Relaxed);
                self.persist_settings();
                self.sync_internal_state();
                self.sync_all_ui();
                self.refresh_route_pages("rustchrome://settings");
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.reload();
                }
                return;
            }
            Cmd::ToggleThirdPartyBlock => {
                self.settings.block_third_party_trackers = !self.settings.block_third_party_trackers;
                self.third_party_flag
                    .store(self.settings.block_third_party_trackers, Ordering::Relaxed);
                #[cfg(target_os = "windows")]
                for w in &self.windows {
                    for t in &w.tabs {
                        if let Some(wv) = t.webview.as_ref() {
                            configure_tracking_prevention(
                                wv,
                                self.settings.adblock,
                                self.settings.block_third_party_trackers,
                            );
                        }
                    }
                }
                self.persist_settings();
                self.sync_internal_state();
                self.sync_all_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleSecureDns => {
                self.settings.secure_dns = !self.settings.secure_dns;
                sync_webview_doh_local_state(
                    &data_dir_for(&self.active_profile),
                    self.settings.secure_dns,
                    &self.settings.secure_dns_provider,
                );
                self.persist_settings();
                self.chrome_sync_status = if self.settings.secure_dns {
                    format!(
                        "Secure DNS (DoH: {}) saved — restart rust-chrome to apply to active network processes.",
                        self.settings.secure_dns_provider
                    )
                } else {
                    "Secure DNS disabled — restart rust-chrome to apply to active network processes.".into()
                };
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SetSecureDnsProvider(raw) => {
                let clean = sanitize_doh_provider(&raw);
                self.settings.secure_dns_provider = clean.clone();
                sync_webview_doh_local_state(
                    &data_dir_for(&self.active_profile),
                    self.settings.secure_dns,
                    &clean,
                );
                self.persist_settings();
                self.chrome_sync_status = format!(
                    "Secure DNS provider set to {clean} — restart rust-chrome to apply to active network processes."
                );
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::PickFilterList => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Filter Lists (*.txt;hosts;*.*)|*.txt;hosts;*.*'; $f.Title = 'Import Local Filter List (hosts / Adblock domains)'; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $f.FileName }",
                        proxy,
                        Cmd::FilterListPicked,
                    );
                }
                return;
            }
            Cmd::FilterListPicked(Some(src)) => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    spawn_filter_reload(
                        &self.active_profile,
                        Some(std::path::PathBuf::from(src)),
                        None,
                        "Imported filter list".into(),
                        proxy,
                    );
                }
                return;
            }
            Cmd::FilterListPicked(None) => {
                return;
            }
            Cmd::RemoveFilterList(name) => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    spawn_filter_reload(
                        &self.active_profile,
                        None,
                        Some(name),
                        "Removed filter list".into(),
                        proxy,
                    );
                }
                return;
            }
            Cmd::FilterEngineReady {
                engine,
                lists,
                status,
            } => {
                if let Ok(mut fe) = self.filter_engine.write() {
                    *fe = engine;
                }
                if !self.is_incognito() && self.settings.filter_lists != lists {
                    self.settings.filter_lists = lists;
                    self.persist_settings();
                }
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                if !status.is_empty()
                    && let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let js = format!(
                        "window.showStatus && window.showStatus({});",
                        serde_json::to_string(&status).unwrap_or_else(|_| "\"\"".into())
                    );
                    let _ = ui.evaluate_script(&js);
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
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.reload();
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
                self.settings.startup_mode = Some(if self.settings.restore_session {
                    StartupMode::Continue
                } else {
                    StartupMode::NewTab
                });
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleShowHomeButton => {
                self.settings.show_home_button = !self.settings.show_home_button;
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SetStartupMode(raw) => {
                if let Some(mode) = StartupMode::parse(&raw) {
                    self.settings.startup_mode = Some(mode);
                    self.settings.restore_session = mode == StartupMode::Continue;
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::AddStartupUrl(raw) => {
                if let Some(clean) = sanitize_home_url(&self.settings.search_url, &raw)
                    && !self.settings.startup_urls.iter().any(|u| u == &clean)
                    && self.settings.startup_urls.len() < 16
                {
                    self.settings.startup_urls.push(clean);
                    self.settings.startup_mode = Some(StartupMode::Specific);
                    self.settings.restore_session = false;
                    self.persist_settings();
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::RemoveStartupUrl(idx) => {
                if idx < self.settings.startup_urls.len() {
                    self.settings.startup_urls.remove(idx);
                    self.persist_settings();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::PickDownloadsDir => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'Select Downloads folder'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }",
                        proxy,
                        Cmd::DownloadsDirPicked,
                    );
                }
                return;
            }
            Cmd::DownloadsDirPicked(Some(raw)) => {
                let clean = clean_local_path(Path::new(&raw));
                let clean_str = clean.to_string_lossy().to_string();
                if !clean_str.is_empty() && clean.is_dir() {
                    self.settings.downloads_location = clean_str.clone();
                    if let Ok(mut dl) = self.downloads_location.lock() {
                        *dl = clean_str;
                    }
                    self.persist_settings();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::DownloadsDirPicked(None) => {
                return;
            }
            Cmd::ResetDownloadsDir => {
                self.settings.downloads_location.clear();
                if let Ok(mut dl) = self.downloads_location.lock() {
                    dl.clear();
                }
                self.persist_settings();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleAskDownloadLocation => {
                self.settings.ask_download_location = !self.settings.ask_download_location;
                self.ask_dl_location
                    .store(self.settings.ask_download_location, Ordering::Relaxed);
                self.persist_settings();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleShowDownloadsWhenDone => {
                self.settings.show_downloads_when_done = !self.settings.show_downloads_when_done;
                self.persist_settings();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SetLanguage(lang) => {
                let clean = sanitize_language(&lang);
                self.settings.language = clean.clone();
                if let Ok(mut ls) = self.language_shared.lock() {
                    *ls = clean;
                }
                self.persist_settings();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SetZoomLevel(z) => {
                self.set_zoom(z);
                self.refresh_route_pages("rustchrome://settings");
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
            Cmd::TogglePasswordAutosave => {
                self.settings.password_autosave = !self.settings.password_autosave;
                let enabled_setting = self.settings.password_autosave;
                #[cfg(target_os = "windows")]
                for w in &self.windows {
                    let enabled = !w.incognito && enabled_setting;
                    for t in &w.tabs {
                        if let Some(wv) = t.webview.as_ref() {
                            configure_password_autosave(wv, enabled);
                        }
                    }
                }
                let _ = enabled_setting;
                self.persist_settings();
                self.sync_internal_state();
                self.sync_all_ui();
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
                    self.settings.search_url = clean.clone();
                    self.settings.custom_search_override = true;
                    if let Ok(mut su) = self.search_url_shared.lock() {
                        *su = clean;
                    }
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_route_pages("rustchrome://newtab");
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::SetUiOverlay(open) => {
                if open {
                    self.close_ext_popup();
                }
                let mut changed = false;
                if let Some(w) = self.win_mut()
                    && w.ui_overlay != open
                {
                    w.ui_overlay = open;
                    changed = true;
                }
                if changed {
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
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.print();
                }
                return;
            }
            Cmd::Find => {
                let pal = self.active_palette();
                let js = find_bar_js(pal.dark, &pal.accent);
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.evaluate_script(&js);
                }
                return;
            }
            Cmd::Fullscreen => {
                if let Some(w) = self.win_mut() {
                    let fs = w.window.fullscreen().is_none();
                    w.fullscreen = fs;
                    if fs {
                        w.ui_overlay = false;
                        w.close_ext_popup();
                    }
                    w.window
                        .set_fullscreen(fs.then_some(Fullscreen::Borderless(None)));
                    if fs
                        && let Some(t) = w.active_tab()
                        && let Some(wv) = t.webview.as_ref()
                    {
                        let _ = wv.evaluate_script(
                            "(function(){var o=document.getElementById('__rc_fs_toast');if(o)o.remove();var d=document.createElement('div');d.id='__rc_fs_toast';d.textContent='To exit full screen, press F11';d.style.cssText='position:fixed;top:18px;left:50%;transform:translateX(-50%);z-index:2147483647;background:rgba(32,33,36,.92);color:#fff;padding:10px 18px;border-radius:8px;font:13px system-ui,sans-serif;box-shadow:0 4px 16px rgba(0,0,0,.35);pointer-events:none;transition:opacity .35s;';document.documentElement.appendChild(d);setTimeout(function(){d.style.opacity='0';setTimeout(function(){d.remove();},350);},3000);})();",
                        );
                    }
                }
                self.layout();
                return;
            }
            Cmd::ClearData => {
                let mut opened = false;
                if let Some(w) = self.win_mut()
                    && let Some(ui) = &w.ui
                {
                    w.ui_overlay = true;
                    let _ = ui.evaluate_script(
                        "window.openClearDataModal && window.openClearDataModal();",
                    );
                    opened = true;
                }
                if opened {
                    self.layout();
                }
                return;
            }
            Cmd::ClearDataOptions {
                range,
                history,
                cookies,
                cache,
            } => {
                #[cfg(target_os = "windows")]
                if let Some(wv) = self.any_webview() {
                    clear_webview_browsing_data(wv, &range, history, cookies, cache);
                }
                if history {
                    prune_history_for_range(&mut self.history, &range, unix_now_secs());
                    if clear_range_cutoff_secs(&range, unix_now_secs()).is_none() {
                        self.closed_tabs.clear();
                        self.downloads
                            .retain(|d| d.status == DownloadStatus::InProgress);
                        if !self.is_incognito() {
                            self.persist_downloads();
                            self.save_session();
                        }
                    }
                    if !self.is_incognito() {
                        save_profile_json(&self.active_profile, "history.json", &self.history);
                    }
                }
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://history");
                self.refresh_downloads_pages();
                self.refresh_route_pages("rustchrome://newtab");
                self.sync_all_ui();
                return;
            }
            Cmd::SetSitePermission { host, kind, state } => {
                if let Some(norm_host) = normalize_permission_host(&host)
                    && let Some(parsed) = PermissionState::parse(&state)
                {
                    let mut valid = false;
                    if let Ok(mut sp) = self.site_permissions.lock() {
                        let mut entry = sp.get(&norm_host).copied().unwrap_or_default();
                        if entry.set(&kind, parsed) {
                            valid = true;
                            if entry.is_all_default() {
                                sp.remove(&norm_host);
                            } else {
                                sp.insert(norm_host.clone(), entry);
                            }
                            self.settings.permissions = sp.clone();
                        }
                    }
                    if valid {
                        #[cfg(target_os = "windows")]
                        if let Some(wv) = self.any_webview() {
                            apply_webview_permission(wv, &norm_host, &kind, parsed);
                        }
                        self.persist_settings();
                        self.refresh_route_pages("rustchrome://settings");
                        self.sync_ui();
                    }
                }
                return;
            }
            Cmd::ResetSitePermissions(host) => {
                if let Some(norm_host) = normalize_permission_host(&host) {
                    if let Ok(mut sp) = self.site_permissions.lock() {
                        sp.remove(&norm_host);
                        self.settings.permissions = sp.clone();
                    }
                    #[cfg(target_os = "windows")]
                    if let Some(wv) = self.any_webview() {
                        for (kind, _) in SitePermissions::KINDS {
                            apply_webview_permission(
                                wv,
                                &norm_host,
                                kind,
                                PermissionState::Ask,
                            );
                        }
                    }
                    self.persist_settings();
                    self.refresh_route_pages("rustchrome://settings");
                    self.sync_ui();
                }
                return;
            }
            Cmd::ClearSiteData(host) => {
                if let Some(norm_host) = normalize_permission_host(&host) {
                    #[cfg(target_os = "windows")]
                    if let Some(wv) = self.any_webview() {
                        clear_cookies_for_host(wv, &norm_host);
                    }
                    for w in &self.windows {
                        for t in &w.tabs {
                            if host_of(&t.url) == norm_host
                                && let Some(wv) = t.webview.as_ref()
                            {
                                let _ = wv.evaluate_script(
                                    "(function(){try{localStorage.clear();}catch(e){}try{sessionStorage.clear();}catch(e){}try{if(window.caches)caches.keys().then(function(ks){ks.forEach(function(k){caches.delete(k);});});}catch(e){}try{if(window.indexedDB&&indexedDB.databases)indexedDB.databases().then(function(ds){ds.forEach(function(d){if(d.name)indexedDB.deleteDatabase(d.name);});});}catch(e){}})();",
                                );
                            }
                        }
                    }
                }
                return;
            }
            Cmd::SiteSettings => {
                self.chrome_profiles = list_chrome_profiles();
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "settings#permissions");
                }
                return;
            }
            Cmd::ZoomStep(d) => {
                self.set_zoom(self.settings.zoom + d);
                return;
            }
            Cmd::History => {
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "history");
                }
                return;
            }
            Cmd::Downloads => {
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "downloads");
                }
                return;
            }
            Cmd::Bookmarks => {
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "bookmarks");
                }
                return;
            }
            Cmd::Settings => {
                self.chrome_profiles = list_chrome_profiles();
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "settings");
                }
                return;
            }
            Cmd::Extensions => {
                self.chrome_profiles = list_chrome_profiles();
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "extensions");
                }
                return;
            }
            Cmd::SyncChromeData(profile_filter) => {
                if self.is_incognito() {
                    return;
                }
                self.settings.chrome_data_synced = true;
                self.persist_settings();
                self.start_chrome_data_sync(profile_filter, true);
                return;
            }
            Cmd::LinkChromeProfile {
                chrome_dir,
                create_new,
            } => {
                if self.chrome_profiles.is_empty() {
                    self.chrome_profiles = list_chrome_profiles();
                }
                let Some(prof) = self
                    .chrome_profiles
                    .iter()
                    .find(|p| p.dir_name == chrome_dir)
                    .cloned()
                else {
                    return;
                };
                if create_new {
                    let target_name = sanitize_name(&prof.display_name);
                    if !target_name.eq_ignore_ascii_case("Incognito") {
                        self.add_profile(event_loop, &target_name);
                    }
                }
                if self.is_incognito() {
                    return;
                }
                self.settings.linked_chrome_profile = Some(prof.dir_name.clone());
                self.settings.auto_sync_chrome = true;
                self.settings.chrome_onboarding_done = true;
                self.settings.chrome_synced = true;
                self.settings.chrome_data_synced = true;
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                self.start_chrome_sync(Some(prof.dir_name.clone()));
                self.start_chrome_data_sync(Some(prof.dir_name), true);
                return;
            }
            Cmd::UnlinkChromeProfile => {
                if self.is_incognito() {
                    return;
                }
                self.settings.linked_chrome_profile = None;
                self.settings.synced_prefs_sig = None;
                self.chrome_sync_status = "Chrome profile link removed.".into();
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                self.refresh_route_pages("rustchrome://newtab");
                return;
            }
            Cmd::ToggleAutoSyncChrome => {
                self.settings.auto_sync_chrome = !self.settings.auto_sync_chrome;
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SkipChromeOnboarding => {
                if self.is_incognito() {
                    return;
                }
                self.settings.chrome_onboarding_done = true;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://newtab");
                self.sync_ui();
                return;
            }
            Cmd::SyncLinkedChromeNow => {
                if self.is_incognito() {
                    return;
                }
                let linked = self.settings.linked_chrome_profile.clone();
                if linked.is_some() {
                    self.start_chrome_sync(linked.clone());
                }
                self.start_chrome_data_sync(linked, true);
                return;
            }
            Cmd::ChromeDataReady(data) => {
                if self.is_incognito() {
                    return;
                }
                let mut added_bm = 0usize;
                let mut folder_added = false;
                for b in data.bookmarks {
                    if self.bookmarks.len() >= MAX_BOOKMARKS {
                        break;
                    }
                    if !self.bookmarks.iter().any(|cur| cur.url == b.url) {
                        if !b.folder.is_empty()
                            && !self.settings.bookmark_folders.iter().any(|f| f == &b.folder)
                            && self.settings.bookmark_folders.len() < 64
                        {
                            self.settings.bookmark_folders.push(b.folder.clone());
                            folder_added = true;
                        }
                        self.bookmarks.push(b);
                        added_bm += 1;
                    }
                }
                if added_bm > 0 {
                    save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
                    self.refresh_route_pages("rustchrome://bookmarks");
                }

                let should_apply_prefs = data.force_apply_prefs
                    || self.settings.synced_prefs_sig.as_deref() != Some(data.prefs_sig.as_str());
                let mut settings_changed = folder_added;
                let mut theme_changed = false;

                if should_apply_prefs {
                    if let Some(t) = data.theme {
                        let clean = sanitize_theme_name(&t);
                        if self.settings.theme != clean {
                            self.settings.theme = clean;
                            theme_changed = true;
                            settings_changed = true;
                        }
                    }
                    if let Some(c) = data.theme_color {
                        let clean = sanitize_theme_color(&c);
                        if self.settings.theme_color != clean {
                            self.settings.theme_color = clean;
                            theme_changed = true;
                            settings_changed = true;
                        }
                    }
                    if (data.force_apply_prefs || !self.settings.custom_search_override)
                        && let Some(s) = data.search_url
                        && let Some(clean) = sanitize_search_url(&s)
                    {
                        if self.settings.search_url != clean {
                            self.settings.search_url = clean.clone();
                            settings_changed = true;
                        }
                        if data.force_apply_prefs && self.settings.custom_search_override {
                            self.settings.custom_search_override = false;
                            settings_changed = true;
                        }
                        if let Ok(mut su) = self.search_url_shared.lock() {
                            *su = clean;
                        }
                    }
                    if let Some(h) = data.home
                        && self.settings.home != h
                    {
                        self.settings.home = h;
                        settings_changed = true;
                    }
                    if let Some(mode) = data.startup_mode
                        && self.settings.startup_mode != Some(mode)
                    {
                        self.settings.startup_mode = Some(mode);
                        settings_changed = true;
                    }
                    if !data.startup_urls.is_empty()
                        && self.settings.startup_urls != data.startup_urls
                    {
                        self.settings.startup_urls = data.startup_urls;
                        settings_changed = true;
                    }
                    if let Some(r) = data.restore_session
                        && self.settings.restore_session != r
                    {
                        self.settings.restore_session = r;
                        settings_changed = true;
                    }
                    if let Some(pw) = data.password_autosave
                        && self.settings.password_autosave != pw
                    {
                        self.settings.password_autosave = pw;
                        #[cfg(target_os = "windows")]
                        for w in &self.windows {
                            for t in &w.tabs {
                                if let Some(wv) = t.webview.as_ref() {
                                    configure_password_autosave(wv, pw);
                                }
                            }
                        }
                        settings_changed = true;
                    }
                    if self.settings.synced_prefs_sig.as_deref() != Some(data.prefs_sig.as_str()) {
                        self.settings.synced_prefs_sig = Some(data.prefs_sig);
                        self.persist_settings();
                    }
                }
                if settings_changed {
                    self.persist_settings();
                }
                if theme_changed {
                    self.apply_browser_theme();
                    self.refresh_all_internal_pages();
                }

                let mut synced_parts = Vec::new();
                if added_bm > 0 {
                    synced_parts.push(format!("+{added_bm} bookmark(s)"));
                }
                if theme_changed {
                    synced_parts.push("theme/color".into());
                }
                if settings_changed && !theme_changed {
                    synced_parts.push("settings".into());
                } else if settings_changed {
                    synced_parts.push("preferences".into());
                }
                self.chrome_sync_status = if data.profiles_scanned == 0 {
                    "No Google Chrome profile data found.".into()
                } else if synced_parts.is_empty() {
                    format!(
                        "Synced with Chrome ({} profile): already up to date.",
                        data.profile_dir.as_deref().unwrap_or("All")
                    )
                } else {
                    format!(
                        "Synced from Chrome ({}): {}.",
                        data.profile_dir.as_deref().unwrap_or("All"),
                        synced_parts.join(", ")
                    )
                };
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                self.refresh_route_pages("rustchrome://newtab");
                return;
            }
            Cmd::Help => {
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "help");
                }
                return;
            }
            Cmd::Shortcuts => {
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "shortcuts");
                }
                return;
            }
            Cmd::CreateDesktopShortcut => {
                match std::env::current_exe()
                    .map_err(|e| e.to_string())
                    .and_then(|p| create_desktop_shortcut_for_exe(&p))
                {
                    Ok(lnk) => {
                        self.chrome_sync_status =
                            format!("Desktop shortcut created: {}", lnk.display());
                    }
                    Err(e) => {
                        self.chrome_sync_status = format!("Desktop shortcut failed: {e}");
                    }
                }
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::Tasks => {
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "tasks");
                }
                if let Some(proxy) = self.proxy.clone() {
                    spawn_process_mem_snapshot(proxy);
                }
                return;
            }
            Cmd::TasksMemSnapshot(rows) => {
                self.process_mem = rows;
                self.refresh_route_pages("rustchrome://tasks");
                return;
            }
            Cmd::SetSleepTimeout(secs) => {
                self.settings.sleep_timeout_secs = sanitize_sleep_timeout(secs);
                self.persist_settings();
                self.sync_internal_state();
                self.sync_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::AddSleepException(raw) => {
                let norm = normalize_permission_host(&raw).unwrap_or_else(|| {
                    raw.trim().trim_end_matches('.').to_ascii_lowercase()
                });
                if !norm.is_empty()
                    && !self
                        .settings
                        .sleep_exceptions
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case(&norm))
                    && self.settings.sleep_exceptions.len() < 128
                {
                    self.settings.sleep_exceptions.push(norm);
                    self.persist_settings();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::RemoveSleepException(site) => {
                let target = site.trim().to_ascii_lowercase();
                let before = self.settings.sleep_exceptions.len();
                self.settings
                    .sleep_exceptions
                    .retain(|s| !s.eq_ignore_ascii_case(&target));
                if self.settings.sleep_exceptions.len() != before {
                    self.persist_settings();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::SleepTab(id) => {
                self.put_tab_to_sleep(id, true);
                return;
            }
            Cmd::WakeTab(id) => {
                self.wake_tab(id);
                return;
            }
            Cmd::ToggleVerticalTabs => {
                self.settings.vertical_tabs = !self.settings.vertical_tabs;
                let proxy = self.proxy.clone();
                for w in &mut self.windows {
                    w.sidebar_anim_wide = false;
                    w.sidebar_anim_gen = w.sidebar_anim_gen.wrapping_add(1);
                    if self.settings.vertical_tabs
                        && let Some(px) = proxy.clone()
                    {
                        w.ensure_sidebar(&self.settings, px);
                    }
                }
                self.persist_settings();
                self.sync_internal_state();
                self.layout_all();
                self.sync_all_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleSidebarCollapsed => {
                if !self.settings.vertical_tabs {
                    return;
                }
                self.settings.sidebar_collapsed = !self.settings.sidebar_collapsed;
                let proxy = self.proxy.clone();
                if let Some(w) = self.win_mut() {
                    w.sidebar_anim_wide = true;
                    w.sidebar_anim_gen = w.sidebar_anim_gen.wrapping_add(1);
                    let anim_gen = w.sidebar_anim_gen;
                    let win_tok = w.token;
                    if let Some(px) = proxy {
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(170));
                            let _ = px.send_event(Cmd::ForWindow(
                                win_tok,
                                Box::new(Cmd::SidebarAnimDone(anim_gen)),
                            ));
                        });
                    } else {
                        w.sidebar_anim_wide = false;
                    }
                }
                self.persist_settings();
                self.layout_all();
                self.sync_all_ui();
                return;
            }
            Cmd::SidebarAnimDone(anim_gen) => {
                let mut need_layout = false;
                if let Some(w) = self.win_mut()
                    && anim_gen == w.sidebar_anim_gen
                    && w.sidebar_anim_wide
                {
                    w.sidebar_anim_wide = false;
                    need_layout = true;
                }
                if need_layout {
                    self.layout();
                }
                return;
            }
            Cmd::OpenTabMenu { id, x, y } => {
                let Some(w) = self.win_mut() else { return };
                w.ui_overlay = true;
                self.layout();
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let top_h = w.top_chrome_h(&self.settings);
                    let menu_y = if self.settings.vertical_tabs {
                        y + top_h
                    } else {
                        y
                    };
                    let js = format!(
                        "window.openTabMenuAt && window.openTabMenuAt({id}, {x:.1}, {menu_y:.1});"
                    );
                    let _ = ui.evaluate_script(&js);
                }
                return;
            }
            Cmd::OpenGroupMenu { group, x, y } => {
                let Some(w) = self.win_mut() else { return };
                w.ui_overlay = true;
                self.layout();
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let top_h = w.top_chrome_h(&self.settings);
                    let menu_y = if self.settings.vertical_tabs {
                        y + top_h
                    } else {
                        y
                    };
                    let gj = serde_json::to_string(&group).unwrap_or_else(|_| "{}".into());
                    let js = format!(
                        "window.openGroupMenuAt && window.openGroupMenuAt({gj}, {x:.1}, {menu_y:.1});"
                    );
                    let _ = ui.evaluate_script(&js);
                }
                return;
            }
            Cmd::MoveTab {
                id,
                to_index,
                update_group,
                group,
            } => {
                let changed = self
                    .win_mut()
                    .and_then(|w| {
                        let from = w.tabs.iter().position(|t| t.id == id)?;
                        Some(reorder_tab(&mut w.tabs, from, to_index, update_group, group))
                    })
                    .unwrap_or(false);
                if changed {
                    self.save_session();
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://tasks");
                }
                return;
            }
            Cmd::NewWindow => {
                let inco = self.is_incognito();
                self.spawn_window(event_loop, inco, Vec::new(), 0);
                return;
            }
            Cmd::MoveTabToNewWindow(id) => {
                let extracted = self.win_mut().and_then(|w| {
                    if w.tabs.len() <= 1 {
                        return None;
                    }
                    let pos = w.tabs.iter().position(|t| t.id == id)?;
                    let removed = w.tabs.remove(pos);
                    if w.split_tab == Some(id) {
                        w.split_tab = None;
                    }
                    if w.active == id {
                        if let Some(sid) = w.split_tab.take()
                            && w.tabs.iter().any(|t| t.id == sid)
                        {
                            w.active = sid;
                        } else {
                            w.active = w.tabs[pos.min(w.tabs.len() - 1)].id;
                        }
                    }
                    let seed = TabSeed {
                        url: removed.url,
                        title: removed.title,
                        pinned: removed.pinned,
                        group: removed.group,
                    };
                    Some((w.incognito, w.winit_id, seed))
                });
                if let Some((inco, _src_wid, seed)) = extracted {
                    if let Some(p) = self.pending.remove(&id)
                        && let Ok(mut s) = self.internal.lock()
                    {
                        s.warnings.remove(&p.token);
                    }
                    self.close_ext_popup();
                    self.show_active();
                    self.layout();
                    self.sync_ui();
                    self.set_title();
                    self.spawn_window(event_loop, inco, vec![seed], 0);
                    self.save_session();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://tasks");
                }
                return;
            }
            Cmd::MoveGroupToNewWindow(group) => {
                let extracted = self.win_mut().and_then(|w| {
                    let matching: Vec<u64> = w
                        .tabs
                        .iter()
                        .filter(|t| t.group.as_ref() == Some(&group))
                        .map(|t| t.id)
                        .collect();
                    if matching.is_empty() {
                        return None;
                    }
                    let mut seeds = Vec::with_capacity(matching.len());
                    let mut active_idx = 0usize;
                    let mut removed_ids = Vec::with_capacity(matching.len());
                    let old_active = w.active;
                    let mut i = 0;
                    while i < w.tabs.len() {
                        if w.tabs[i].group.as_ref() == Some(&group) {
                            let t = w.tabs.remove(i);
                            if t.id == old_active {
                                active_idx = seeds.len();
                            }
                            if w.split_tab == Some(t.id) {
                                w.split_tab = None;
                            }
                            removed_ids.push(t.id);
                            seeds.push(TabSeed {
                                url: t.url,
                                title: t.title,
                                pinned: t.pinned,
                                group: t.group,
                            });
                        } else {
                            i += 1;
                        }
                    }
                    let empty = w.tabs.is_empty();
                    if empty {
                        w.active = 0;
                        w.split_tab = None;
                    } else if removed_ids.contains(&w.active) {
                        if let Some(sid) = w.split_tab.take()
                            && w.tabs.iter().any(|t| t.id == sid)
                        {
                            w.active = sid;
                        } else {
                            w.active = w.tabs[0].id;
                        }
                    }
                    Some((w.incognito, w.winit_id, empty, removed_ids, seeds, active_idx))
                });
                if let Some((inco, src_wid, empty, removed_ids, seeds, active_idx)) = extracted {
                    for rid in removed_ids {
                        if let Some(p) = self.pending.remove(&rid)
                            && let Ok(mut s) = self.internal.lock()
                        {
                            s.warnings.remove(&p.token);
                        }
                    }
                    self.close_ext_popup();
                    if !empty {
                        self.show_active();
                        self.layout();
                        self.sync_ui();
                        self.set_title();
                    }
                    self.spawn_window(event_loop, inco, seeds, active_idx);
                    if empty {
                        self.close_window(event_loop, src_wid, false);
                    }
                    self.save_session();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://tasks");
                }
                return;
            }
            Cmd::SplitWithTab(id) => {
                if let Some(w) = self.win_mut()
                    && w.tabs.iter().any(|t| t.id == id)
                {
                    if w.active == id {
                        if let Some(other) = w.tabs.iter().find(|t| t.id != id).map(|t| t.id) {
                            w.split_tab = Some(other);
                        }
                    } else {
                        w.split_tab = Some(id);
                    }
                }
                if let Some(sid) = self.win().and_then(|w| w.active_split_id()) {
                    self.wake_tab(sid);
                }
                self.show_active();
                self.layout();
                self.sync_ui();
                return;
            }
            Cmd::SplitNewTab => {
                let prev_active = self.win().map(|w| w.active).filter(|&id| id != 0);
                if let Some(new_id) = self.open_tab(event_loop, None, false, None) {
                    if let Some(old) = prev_active
                        && old != new_id
                        && let Some(w) = self.win_mut()
                    {
                        w.active = old;
                        w.split_tab = Some(new_id);
                    }
                    self.show_active();
                    self.layout();
                    self.save_session();
                    self.sync_ui();
                    self.set_title();
                }
                return;
            }
            Cmd::SplitSwap => {
                if let Some(w) = self.win_mut()
                    && let Some(sid) = w.active_split_id()
                {
                    let old = w.active;
                    w.active = sid;
                    w.split_tab = Some(old);
                }
                self.show_active();
                self.layout();
                self.sync_ui();
                self.set_title();
                return;
            }
            Cmd::SplitClose => {
                if let Some(w) = self.win_mut() {
                    w.split_tab = None;
                }
                self.show_active();
                self.layout();
                self.sync_ui();
                return;
            }
            Cmd::SetSplitRatio(r) => {
                if r.is_finite()
                    && let Some(w) = self.win_mut()
                {
                    w.split_ratio = r.clamp(0.25, 0.75);
                }
                self.layout();
                return;
            }
            Cmd::MoveTabToWindow { id, target_win } => {
                let target_ok = self.win().is_some_and(|src| {
                    src.token != target_win
                        && self
                            .windows
                            .iter()
                            .any(|tw| tw.token == target_win && tw.incognito == src.incognito)
                });
                if !target_ok {
                    return;
                }
                let extracted = self.win_mut().and_then(|w| {
                    let pos = w.tabs.iter().position(|t| t.id == id)?;
                    let removed = w.tabs.remove(pos);
                    if w.split_tab == Some(id) {
                        w.split_tab = None;
                    }
                    let empty = w.tabs.is_empty();
                    if empty {
                        w.active = 0;
                        w.split_tab = None;
                    } else if w.active == id {
                        if let Some(sid) = w.split_tab.take()
                            && w.tabs.iter().any(|t| t.id == sid)
                        {
                            w.active = sid;
                        } else {
                            w.active = w.tabs[pos.min(w.tabs.len() - 1)].id;
                        }
                    }
                    Some((
                        w.winit_id,
                        empty,
                        TabSeed {
                            url: removed.url,
                            title: removed.title,
                            pinned: removed.pinned,
                            group: removed.group,
                        },
                    ))
                });
                if let Some((src_wid, empty, seed)) = extracted {
                    if let Some(p) = self.pending.remove(&id)
                        && let Ok(mut s) = self.internal.lock()
                    {
                        s.warnings.remove(&p.token);
                    }
                    self.close_ext_popup();
                    if empty {
                        self.close_window(event_loop, src_wid, false);
                    } else {
                        self.show_active();
                        self.layout();
                        self.set_title();
                    }
                    self.current_win = target_win;
                    if let Some(new_tid) = self.open_tab(
                        event_loop,
                        Some(&seed.url),
                        seed.pinned,
                        Some(&seed.title),
                    ) {
                        if let Some(g) = seed.group
                            && let Some(t) = self.tab_mut(new_tid)
                        {
                            t.group = Some(g);
                        }
                        self.activate(new_tid);
                    }
                    self.save_session();
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_route_pages("rustchrome://tasks");
                }
                return;
            }
            Cmd::OpenUrlsNewWindow(urls) => {
                let seeds: Vec<TabSeed> = urls
                    .into_iter()
                    .take(25)
                    .map(|u| sanitize_bookmark_url(&u))
                    .filter(|u| !u.is_empty() && is_nav_url(u))
                    .map(|u| TabSeed {
                        url: u,
                        title: String::new(),
                        pinned: false,
                        group: None,
                    })
                    .collect();
                if !seeds.is_empty() {
                    let inco = self.is_incognito();
                    self.spawn_window(event_loop, inco, seeds, 0);
                }
                return;
            }
            Cmd::NtpSaveShortcut {
                orig_url,
                title,
                url,
            } => {
                if self.is_incognito() {
                    return;
                }
                let clean_url = sanitize_bookmark_url(&url);
                if clean_url.is_empty() {
                    return;
                }
                let clean_title = safe_title(if title.trim().is_empty() {
                    &clean_url
                } else {
                    &title
                });
                if self.settings.ntp_shortcuts.is_empty() {
                    self.settings.ntp_shortcuts =
                        resolve_ntp_tiles(&self.settings, &self.history, 9);
                }
                let orig = orig_url.trim();
                if !orig.is_empty()
                    && let Some(slot) = self
                        .settings
                        .ntp_shortcuts
                        .iter_mut()
                        .find(|s| s.url == orig)
                {
                    slot.title = clean_title;
                    slot.url = clean_url;
                } else if self.settings.ntp_shortcuts.len() < 10 {
                    self.settings.ntp_shortcuts.push(NtpShortcut {
                        title: clean_title,
                        url: clean_url,
                    });
                }
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://newtab");
                return;
            }
            Cmd::NtpRemoveShortcut(raw_url) => {
                if self.is_incognito() {
                    return;
                }
                if self.settings.ntp_shortcuts.is_empty() {
                    self.settings.ntp_shortcuts =
                        resolve_ntp_tiles(&self.settings, &self.history, 9);
                }
                let target = raw_url.trim();
                self.settings.ntp_shortcuts.retain(|s| s.url != target);
                let host = normalize_top_site_host(target);
                if !host.is_empty()
                    && !self
                        .settings
                        .dismissed_top_sites
                        .iter()
                        .any(|h| h.eq_ignore_ascii_case(&host))
                    && self.settings.dismissed_top_sites.len() < 64
                {
                    self.settings.dismissed_top_sites.push(host);
                }
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://newtab");
                return;
            }
            Cmd::NtpRestoreShortcuts => {
                if !self.is_incognito() {
                    self.settings.ntp_shortcuts.clear();
                    self.settings.dismissed_top_sites.clear();
                    self.persist_settings();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://newtab");
                }
                return;
            }
            Cmd::ToggleBookmarksBar => {
                self.settings.show_bookmarks_bar = !self.settings.show_bookmarks_bar;
                self.persist_settings();
                self.sync_internal_state();
                self.layout_all();
                self.sync_all_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ExportBookmarksHtml => {
                if self.is_incognito() {
                    return;
                }
                let html = export_netscape_bookmarks_html(&self.bookmarks);
                let base_dir = std::env::var_os("USERPROFILE")
                    .map(|p| std::path::PathBuf::from(p).join("Documents"))
                    .filter(|p| p.is_dir())
                    .unwrap_or_else(std::env::temp_dir);
                let default_path = base_dir.join("bookmarks.html");
                std::thread::spawn(move || {
                    if let Some(chosen) = pick_save_file_sync(&default_path) {
                        let _ = std::fs::write(&chosen, html);
                    }
                });
                return;
            }
            Cmd::ImportBookmarksHtml => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Bookmarks HTML (*.html;*.htm)|*.html;*.htm|All Files (*.*)|*.*'; $f.Title = 'Import Bookmarks HTML'; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $f.FileName }",
                        proxy,
                        Cmd::BookmarksHtmlImported,
                    );
                }
                return;
            }
            Cmd::BookmarksHtmlImported(Some(path)) => {
                if !self.is_incognito()
                    && let Ok(meta) = std::fs::metadata(&path)
                    && meta.len() <= 4 * 1024 * 1024
                    && let Ok(raw) = std::fs::read_to_string(&path)
                {
                    let (parsed_bms, parsed_folders) = parse_netscape_bookmarks_html(&raw);
                    let mut changed = false;
                    for f in parsed_folders {
                        let clean = sanitize_bookmark_folder(&f);
                        if !clean.is_empty()
                            && !self.settings.bookmark_folders.iter().any(|x| x == &clean)
                            && self.settings.bookmark_folders.len() < 64
                        {
                            self.settings.bookmark_folders.push(clean);
                            changed = true;
                        }
                    }
                    for bm in parsed_bms {
                        if self.bookmarks.len() >= MAX_BOOKMARKS {
                            break;
                        }
                        if !self.bookmarks.iter().any(|x| x.url == bm.url) {
                            self.bookmarks.push(bm);
                            changed = true;
                        }
                    }
                    if changed {
                        self.persist_settings();
                        save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
                        self.sync_internal_state();
                        self.sync_ui();
                        self.refresh_route_pages("rustchrome://bookmarks");
                    }
                }
                return;
            }
            Cmd::BookmarksHtmlImported(None) => {
                return;
            }
            Cmd::DismissTopSite(raw) => {
                if self.is_incognito() {
                    return;
                }
                let host = normalize_top_site_host(&raw);
                if !host.is_empty()
                    && !self
                        .settings
                        .dismissed_top_sites
                        .iter()
                        .any(|h| h.eq_ignore_ascii_case(&host))
                    && self.settings.dismissed_top_sites.len() < 64
                {
                    self.settings.dismissed_top_sites.push(host);
                    self.persist_settings();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://newtab");
                }
                return;
            }
            Cmd::CommandPalette => {
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let _ = ui.evaluate_script(
                        "window.toggleCommandPalette && window.toggleCommandPalette();",
                    );
                }
                return;
            }
            Cmd::ReadingMode => {
                #[cfg(target_os = "windows")]
                if let Some(t) = self.active_tab()
                    && !t.url.starts_with("rustchrome://reader")
                    && let Some(wv) = t.webview.as_ref()
                    && let Some(proxy) = self.proxy.clone()
                {
                    use webview2_com::ExecuteScriptCompletedHandler;
                    use windows_core::HSTRING;

                    let id = t.id;
                    let url = t.url.clone();
                    let fallback_title = t.title.clone();
                    let core = wv.webview();
                    self.reading_pending_tab = Some(id);
                    let extract_js = "(function(){var root=document.querySelector('article,main,[role=main]')||document.body;var out=[];if(root){root.querySelectorAll('h1,h2,h3,p,blockquote,li').forEach(function(el){if(out.length>=220)return;var txt=(el.innerText||'').replace(/\\s+/g,' ').trim();if(txt.length<20&&el.tagName!=='H1'&&el.tagName!=='H2'&&el.tagName!=='H3')return;var tag=el.tagName;if(tag==='H2'||tag==='H3')out.push('## '+txt);else if(tag==='BLOCKQUOTE')out.push('> '+txt);else out.push(txt);});}if(!out.length&&document.body){var raw=(document.body.innerText||'').split(/\\n+/).map(function(s){return s.trim();}).filter(function(s){return s.length>20;}).slice(0,120);out=raw;}return JSON.stringify({title:document.title||'',blocks:out});})();";
                    unsafe {
                        let _ = core.ExecuteScript(
                            &HSTRING::from(extract_js),
                            &ExecuteScriptCompletedHandler::create(Box::new(move |err, res| {
                                if err.is_ok() {
                                    let inner = serde_json::from_str::<String>(&res).unwrap_or(res);
                                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&inner)
                                    {
                                        let title = v
                                            .get("title")
                                            .and_then(|x| x.as_str())
                                            .filter(|s| !s.trim().is_empty())
                                            .unwrap_or(&fallback_title)
                                            .chars()
                                            .take(200)
                                            .collect();
                                        let blocks: Vec<String> = v
                                            .get("blocks")
                                            .and_then(|x| x.as_array())
                                            .map(|arr| {
                                                arr.iter()
                                                    .filter_map(|b| b.as_str())
                                                    .take(220)
                                                    .map(|s| s.chars().take(4000).collect())
                                                    .collect()
                                            })
                                            .unwrap_or_default();
                                        let _ = proxy.send_event(Cmd::ReadingModeData {
                                            id,
                                            title,
                                            url,
                                            blocks,
                                        });
                                    }
                                }
                                Ok(())
                            })),
                        );
                    }
                }
                return;
            }
            Cmd::ReadingModeData {
                id,
                title,
                url,
                blocks,
            } => {
                if self.reading_pending_tab == Some(id) {
                    self.reading_pending_tab = None;
                    if let Ok(mut s) = self.internal.lock() {
                        s.reader_article = Some(ReaderArticle { title, url, blocks });
                    }
                    self.navigate_internal(id, "reader");
                }
                return;
            }
            Cmd::ShowQrCode(custom_text) => {
                let text = custom_text.unwrap_or_else(|| {
                    self.active_tab()
                        .map(|t| t.url.clone())
                        .unwrap_or_default()
                });
                let svg = qr_svg(&text).unwrap_or_default();
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = true;
                }
                self.layout();
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let t_js = serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".into());
                    let s_js = serde_json::to_string(&svg).unwrap_or_else(|_| "\"\"".into());
                    let js = format!("window.openQrModal && window.openQrModal({t_js}, {s_js});");
                    let _ = ui.evaluate_script(&js);
                }
                return;
            }
            Cmd::PasteClipboard { and_go } => {
                #[cfg(target_os = "windows")]
                if let Some(txt) = read_clipboard_text_win32()
                    && let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let j_txt = serde_json::to_string(&txt).unwrap_or_else(|_| "\"\"".into());
                    let js = format!(
                        "window.applyClipboardText && window.applyClipboardText({j_txt}, {and_go});"
                    );
                    let _ = ui.evaluate_script(&js);
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = and_go;
                }
                return;
            }
            Cmd::KeepDangerousDownload(id) => {
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                    entry.danger_kept = true;
                    self.persist_downloads();
                    self.sync_downloads_ui(false);
                    self.refresh_route_pages("rustchrome://downloads");
                }
                return;
            }
            Cmd::DiscardDangerousDownload(id) => {
                if let Some(pos) = self.downloads.iter().position(|d| d.id == id) {
                    let removed = self.downloads.remove(pos);
                    if !removed.path.is_empty() {
                        let p = Path::new(&removed.path);
                        if p.is_file() {
                            let _ = std::fs::remove_file(p);
                        }
                    }
                    self.persist_downloads();
                    self.sync_downloads_ui(false);
                    self.refresh_route_pages("rustchrome://downloads");
                }
                return;
            }
            Cmd::SleepSweep => {
                let timeout = self.settings.sleep_timeout_secs;
                if timeout == 0 {
                    return;
                }
                let ex: HashSet<String> = self
                    .settings
                    .sleep_exceptions
                    .iter()
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
                let saved_win = self.current_win;
                let mut to_sleep: Vec<(u64, u64)> = Vec::new();
                for w in &self.windows {
                    for t in &w.tabs {
                        let is_visible = t.id == w.active || w.split_tab == Some(t.id);
                        if tab_eligible_for_auto_sleep(
                            is_visible,
                            t.pinned,
                            t.audible,
                            t.sleeping,
                            t.loading,
                            &t.url,
                            &ex,
                            timeout,
                            t.last_active_at.elapsed().as_secs(),
                        ) {
                            to_sleep.push((w.token, t.id));
                        }
                    }
                }
                for (wtok, sid) in to_sleep {
                    self.current_win = wtok;
                    self.put_tab_to_sleep(sid, false);
                }
                if self.windows.iter().any(|w| w.token == saved_win) {
                    self.current_win = saved_win;
                }
                return;
            }
            Cmd::Exit => {
                if !self.confirm_exit_ok() {
                    return;
                }
                for w in &mut self.windows {
                    w.close_ext_popup();
                }
                self.flush_dirty_state();
                self.save_session();
                self.leave_incognito();
                event_loop.exit();
                return;
            }
            Cmd::UrlChanged(id, url) => {
                let url: String = url.chars().take(2048).collect();
                let low = url.to_ascii_lowercase();
                let mut rolled = false;
                if (low.starts_with("http://") || low.starts_with("https://"))
                    && !is_internal_webview_url(&url)
                {
                    let dup = self.history.last().is_some_and(|e| e.url == url);
                    if !dup && url != "about:blank" && !self.is_incognito() {
                        self.history.push(HistoryEntry {
                            title: String::new(),
                            url: url.clone(),
                            visited_at: unix_now_secs(),
                        });
                        if self.history.len() > 500 {
                            self.history.remove(0);
                            rolled = true;
                        }
                        self.dirty_history = true;
                    }
                }
                if let Some(t) = self.tab_mut(id) {
                    if let Ok(mut th) = t.current_host.lock() {
                        *th = host_of(&url);
                    }
                    if url != "about:blank" {
                        let step = t.pending_step;
                        t.pending_step = 0;
                        if step != 0 {
                            let target_idx = (t.history_idx as isize + step as isize)
                                .clamp(0, t.history_trail.len().saturating_sub(1) as isize)
                                as usize;
                            t.history_idx = target_idx;
                            if let Some(entry) = t.history_trail.get_mut(target_idx) {
                                entry.0 = url.clone();
                            }
                        } else if t
                            .history_trail
                            .get(t.history_idx)
                            .is_none_or(|(u, _)| u != &url)
                        {
                            if t.history_idx + 1 < t.history_trail.len() {
                                t.history_trail.truncate(t.history_idx + 1);
                            }
                            t.history_trail.push((url.clone(), String::new()));
                            if t.history_trail.len() > 64 {
                                t.history_trail.remove(0);
                            }
                            t.history_idx = t.history_trail.len().saturating_sub(1);
                        }
                    }
                    let old_host = host_of(&t.url);
                    let new_host = host_of(&url);
                    if low.starts_with("rustchrome://") || (!new_host.is_empty() && new_host != old_host) {
                        t.favicon.clear();
                    }
                    t.url = url;
                }
                self.dirty_session = true;
                if rolled {
                    self.refresh_route_pages("rustchrome://history");
                }
                if self.win().is_some_and(|w| w.active == id) {
                    self.clear_status_text();
                    self.set_title();
                }
                self.sync_ui();
                return;
            }
            Cmd::FaviconChanged(id, uri) => {
                let clean = sanitize_favicon_uri(&uri);
                if let Some(t) = self.tab_mut(id)
                    && t.favicon != clean
                {
                    t.favicon = clean;
                    self.sync_ui();
                }
                return;
            }
            Cmd::TitleChanged(id, title) => {
                let title = safe_title(&title);
                let mut matched_url = None;
                if let Some(t) = self.tab_mut(id) {
                    t.title = title.clone();
                    if let Some(entry) = t.history_trail.get_mut(t.history_idx)
                        && entry.0 == t.url
                    {
                        entry.1 = title.clone();
                    }
                    matched_url = Some(t.url.clone());
                }
                if let Some(tab_url) = matched_url
                    && let Some(h) = self.history.iter_mut().rev().find(|e| e.url == tab_url)
                {
                    h.title = title;
                    self.dirty_history = true;
                }
                self.dirty_session = true;
                if self.win().is_some_and(|w| w.active == id) {
                    self.set_title();
                }
                self.sync_ui();
                return;
            }
            Cmd::LoadStateChanged(id, loading, url) => {
                if let Some(t) = self.tab_mut(id) {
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
                if !loading {
                    self.flush_dirty_state();
                    self.sync_internal_state();
                }
                self.sync_ui();
                return;
            }
            Cmd::AdBlocked(id) => {
                if self.win().is_some_and(|w| w.active == id) {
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
                    danger_kept: false,
                    bytes_received: 0,
                    total_bytes: 0,
                    paused: false,
                    speed_bps: 0,
                });
                while self.downloads.len() > MAX_DOWNLOADS {
                    self.downloads.remove(0);
                }
                self.persist_downloads();
                self.sync_downloads_ui(true);
                return;
            }
            Cmd::DownloadProgress {
                id,
                received,
                total,
                paused,
                speed_bps,
            } => {
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                    entry.bytes_received = received;
                    if total > 0 {
                        entry.total_bytes = total;
                    }
                    entry.paused = paused;
                    entry.speed_bps = if paused { 0 } else { speed_bps };
                }
                self.sync_downloads_ui(false);
                return;
            }
            Cmd::DownloadCompleted {
                id,
                url,
                path,
                success,
            } => {
                let paused_interrupt = if !success {
                    #[cfg(target_os = "windows")]
                    {
                        LIVE_DOWNLOADS.with(|m| {
                            m.borrow().get(&id).is_some_and(|op| unsafe {
                                let mut can_resume = windows_core::BOOL::default();
                                op.CanResume(&mut can_resume).is_ok() && can_resume.as_bool()
                            })
                        })
                    }
                    #[cfg(not(target_os = "windows"))]
                    false
                } else {
                    false
                };
                if paused_interrupt {
                    if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                        entry.status = DownloadStatus::InProgress;
                        entry.paused = true;
                        entry.speed_bps = 0;
                    }
                    self.sync_downloads_ui(false);
                    return;
                }
                #[cfg(target_os = "windows")]
                LIVE_DOWNLOADS.with(|m| {
                    m.borrow_mut().remove(&id);
                });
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
                    entry.paused = false;
                    entry.speed_bps = 0;
                    if success && entry.total_bytes > 0 {
                        entry.bytes_received = entry.total_bytes;
                    }
                    if let Some(p) = path {
                        entry.path = p;
                    }
                }
                self.persist_downloads();
                let danger_modal_json = if success {
                    self.downloads
                        .iter()
                        .find(|d| d.id == id && d.dangerous && !d.danger_kept)
                        .and_then(|d| {
                            serde_json::to_string(&serde_json::json!({
                                "id": d.id,
                                "filename": d.filename,
                                "url": d.url,
                            }))
                            .ok()
                        })
                } else {
                    None
                };
                let auto_open = success && danger_modal_json.is_none() && self.settings.show_downloads_when_done;
                self.sync_downloads_ui(auto_open);
                if let Some(dl_json) = danger_modal_json {
                    if let Some(w) = self.win_mut() {
                        w.ui_overlay = true;
                    }
                    self.layout();
                    if let Some(w) = self.win()
                        && let Some(ui) = &w.ui
                    {
                        let js = format!(
                            "window.openDownloadSafetyModal && window.openDownloadSafetyModal({dl_json});"
                        );
                        let _ = ui.evaluate_script(&js);
                    }
                }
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
            Cmd::PauseDownload(id) => {
                #[cfg(target_os = "windows")]
                LIVE_DOWNLOADS.with(|m| {
                    if let Some(op) = m.borrow().get(&id) {
                        unsafe {
                            let _ = op.Pause();
                        }
                    }
                });
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                    entry.paused = true;
                    entry.speed_bps = 0;
                }
                self.sync_downloads_ui(false);
                return;
            }
            Cmd::ResumeDownload(id) => {
                #[cfg(target_os = "windows")]
                LIVE_DOWNLOADS.with(|m| {
                    if let Some(op) = m.borrow().get(&id) {
                        unsafe {
                            let _ = op.Resume();
                        }
                    }
                });
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                    entry.paused = false;
                    entry.status = DownloadStatus::InProgress;
                }
                self.sync_downloads_ui(false);
                return;
            }
            Cmd::CancelDownload(id) => {
                #[cfg(target_os = "windows")]
                LIVE_DOWNLOADS.with(|m| {
                    if let Some(op) = m.borrow_mut().remove(&id) {
                        unsafe {
                            let _ = op.Cancel();
                        }
                    }
                });
                if let Some(entry) = self.downloads.iter_mut().find(|d| d.id == id) {
                    entry.status = DownloadStatus::Failed;
                    entry.paused = false;
                    entry.speed_bps = 0;
                }
                self.persist_downloads();
                self.sync_downloads_ui(false);
                return;
            }
            Cmd::RemoveDownload(id) => {
                #[cfg(target_os = "windows")]
                LIVE_DOWNLOADS.with(|m| {
                    if let Some(op) = m.borrow_mut().remove(&id) {
                        unsafe {
                            let _ = op.Cancel();
                        }
                    }
                });
                self.downloads.retain(|d| d.id != id);
                self.persist_downloads();
                self.sync_downloads_ui(false);
                return;
            }
            Cmd::RetryDownload(id) => {
                if let Some(url) = self.downloads.iter().find(|d| d.id == id).map(|d| d.url.clone())
                {
                    let clean = url.trim().to_string();
                    if is_nav_url(&clean)
                        && let Some(t) = self.active_tab()
                        && let Some(wv) = t.webview.as_ref()
                    {
                        let _ = wv.load_url(&clean);
                    }
                }
                return;
            }
            Cmd::ClearDownloads => {
                self.downloads.retain(|d| d.status == DownloadStatus::InProgress);
                self.persist_downloads();
                self.sync_downloads_ui(false);
                return;
            }
            Cmd::InstallExtension(path_str) => {
                if self.is_incognito() {
                    return;
                }
                let raw = path_str.trim().trim_matches('"');
                let src_path = Path::new(raw);
                if !src_path.exists()
                    && let Some(store_id) = parse_chrome_store_extension_id(raw)
                {
                    let Some(crx_url) = chrome_web_store_crx_url(&store_id) else {
                        return;
                    };
                    let profile_name = self.active_profile.clone();
                    let dest = extensions_dir_for(&profile_name).join(format!("store-{store_id}"));
                    self.extensions_status =
                        format!("Downloading Chrome Web Store extension {store_id}...");
                    self.refresh_extensions_pages();
                    if let Some(proxy) = self.proxy.clone() {
                        std::thread::spawn(move || {
                            let ts = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_nanos())
                                .unwrap_or(0);
                            let temp_crx =
                                std::env::temp_dir().join(format!("rc-store-{store_id}-{ts}.crx"));
                            let temp_zip =
                                std::env::temp_dir().join(format!("rc-store-{store_id}-{ts}.zip"));
                            let mut cmd = Command::new("powershell.exe");
                            cmd.args([
                                "-NoProfile",
                                "-STA",
                                "-Command",
                                "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -Uri $env:RC_CRX_URL -OutFile $env:RC_CRX_DST -MaximumRedirection 5 -TimeoutSec 45 -UseBasicParsing",
                            ])
                            .env("RC_CRX_URL", &crx_url)
                            .env("RC_CRX_DST", &temp_crx);
                            #[cfg(target_os = "windows")]
                            {
                                use std::os::windows::process::CommandExt;
                                cmd.creation_flags(0x0800_0000);
                            }
                            let dl_ok = cmd.output().is_ok_and(|o| o.status.success())
                                && temp_crx.is_file();
                            if !dl_ok {
                                let _ = std::fs::remove_file(&temp_crx);
                                let _ = proxy.send_event(Cmd::ExtensionStatus(format!(
                                    "Failed to download Chrome Web Store extension {store_id}."
                                )));
                                return;
                            }
                            let unwrap_res = write_crx_as_zip(&temp_crx, &temp_zip);
                            let _ = std::fs::remove_file(&temp_crx);
                            if let Err(e) = unwrap_res {
                                let _ = std::fs::remove_file(&temp_zip);
                                let _ = proxy.send_event(Cmd::ExtensionStatus(e));
                                return;
                            }
                            if dest.exists() {
                                let _ = std::fs::remove_dir_all(&dest);
                            }
                            let extract_res = extract_zip_into_dir(&temp_zip, &dest);
                            let _ = std::fs::remove_file(&temp_zip);
                            match extract_res {
                                Ok(root) => {
                                    let _ = proxy.send_event(Cmd::ExtensionStoreReady {
                                        dir: root.to_string_lossy().to_string(),
                                        store_id,
                                    });
                                }
                                Err(e) => {
                                    let _ = proxy.send_event(Cmd::ExtensionStatus(e));
                                }
                            }
                        });
                    }
                    return;
                }
                let ext_kind = src_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase());
                if src_path.is_file() && matches!(ext_kind.as_deref(), Some("zip" | "crx")) {
                    let is_crx = ext_kind.as_deref() == Some("crx");
                    let profile_name = self.active_profile.clone();
                    let stem = sanitize_name(
                        src_path
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("extension"),
                    );
                    let src_file = clean_local_path(
                        &src_path
                            .canonicalize()
                            .unwrap_or_else(|_| src_path.to_path_buf()),
                    );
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
                            let ts = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_nanos())
                                .unwrap_or(0);
                            let temp_zip = if is_crx {
                                let tz = std::env::temp_dir()
                                    .join(format!("rc-crx-{stem}-{ts}.zip"));
                                if let Err(e) = write_crx_as_zip(&src_file, &tz) {
                                    let _ = proxy.send_event(Cmd::ExtensionStatus(e));
                                    return;
                                }
                                Some(tz)
                            } else {
                                None
                            };
                            let zip_path = temp_zip.as_deref().unwrap_or(&src_file);
                            let res = extract_zip_into_dir(zip_path, &dest);
                            if let Some(tz) = &temp_zip {
                                let _ = std::fs::remove_file(tz);
                            }
                            match res {
                                Ok(root) => {
                                    let _ = proxy.send_event(Cmd::InstallExtension(
                                        root.to_string_lossy().to_string(),
                                    ));
                                }
                                Err(e) => {
                                    let _ = proxy.send_event(Cmd::ExtensionStatus(e));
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
                        if let Some(wv) = self.any_webview()
                            && let Some(proxy) = self.proxy.clone()
                        {
                            install_webview_extension(wv, &canon, info, None, None, proxy);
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
            Cmd::ExtensionStoreReady { dir, store_id } => {
                if self.is_incognito() {
                    return;
                }
                let src_path = Path::new(&dir);
                match inspect_extension_dir(src_path) {
                    Ok(info) => {
                        let canon = clean_local_path(
                            &src_path
                                .canonicalize()
                                .unwrap_or_else(|_| src_path.to_path_buf()),
                        );
                        #[cfg(target_os = "windows")]
                        if let Some(wv) = self.any_webview()
                            && let Some(proxy) = self.proxy.clone()
                        {
                            install_webview_extension(
                                wv,
                                &canon,
                                info,
                                Some((store_id, "Chrome Web Store".into())),
                                None,
                                proxy,
                            );
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            let _ = (info, store_id);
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
                        Cmd::ExtensionPicked,
                    );
                }
                return;
            }
            Cmd::PickExtensionZip => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Chrome Extensions (*.crx;*.zip)|*.crx;*.zip'; $f.Title = 'Select Chrome Extension .crx or .zip package'; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $f.FileName }",
                        proxy,
                        Cmd::ExtensionPicked,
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
                if let Some(wv) = self.any_webview()
                    && let Some(proxy) = self.proxy.clone()
                {
                    toggle_webview_extension(
                        wv,
                        id,
                        enabled,
                        self.extensions.clone(),
                        proxy,
                    );
                }
                return;
            }
            Cmd::PauseHeavyExtensions => {
                if self.is_incognito() {
                    return;
                }
                let heavy_ids: HashSet<String> = self
                    .extensions
                    .iter()
                    .filter(|r| r.enabled)
                    .filter(|r| {
                        r.ram_impact == "all_sites"
                            || (r.ram_impact.is_empty()
                                && !r.path.is_empty()
                                && inspect_extension_dir(Path::new(&r.path))
                                    .is_ok_and(|info| info.ram_impact == "all_sites"))
                    })
                    .map(|r| r.id.clone())
                    .collect();
                if heavy_ids.is_empty() {
                    self.extensions_status = "No active high-RAM (all-sites) extensions to pause.".into();
                    self.refresh_extensions_pages();
                    return;
                }
                #[cfg(target_os = "windows")]
                if let Some(wv) = self.any_webview()
                    && let Some(proxy) = self.proxy.clone()
                {
                    let count = heavy_ids.len();
                    toggle_webview_extensions_batch(
                        wv,
                        heavy_ids,
                        false,
                        self.extensions.clone(),
                        Some(format!("Paused {count} high-RAM (all-sites) extension(s).")),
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
                if let Some(wv) = self.any_webview()
                    && let Some(proxy) = self.proxy.clone()
                {
                    remove_webview_extension(
                        wv,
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
            Cmd::CloseExtPopup => {
                self.close_ext_popup();
                return;
            }
            Cmd::OpenExtensionPage { id, path, popup } => {
                let Some(url) = extension_page_url(&id, &path) else {
                    return;
                };
                if !popup {
                    self.close_ext_popup();
                    let _ = self.open_tab(event_loop, Some(&url), false, None);
                    self.save_session();
                    return;
                }
                let key = (id, path);
                let Some((window, (w, h), top, win_token, inco, already_open)) =
                    self.win().map(|bw| {
                        let already = bw.ext_popup_key.as_ref() == Some(&key)
                            && bw.ext_popup.is_some();
                        let top = if bw.fullscreen {
                            8.0
                        } else {
                            bw.top_chrome_h(&self.settings) + 4.0
                        };
                        (bw.window.clone(), bw.size(), top, bw.token, bw.incognito, already)
                    })
                else {
                    return;
                };
                if already_open {
                    self.close_ext_popup();
                    return;
                }
                let pw = 360.0_f64.min((w - 16.0).max(240.0));
                let ph = 480.0_f64.min((h - top - 12.0).max(160.0));
                let px = (w - pw - 16.0).max(8.0);
                let pal = compute_palette(&self.settings.theme, &self.settings.theme_color, inco);
                let p_nav = self.proxy.clone();
                let p_nav2 = self.proxy.clone();
                let p_ipc = self.proxy.clone();
                let ipc_url = url.clone();
                let env_hw_accel = self.env_hw_accel;
                let env_language = self.env_language.clone();
                let build_res = {
                    let ctx = self.ensure_ctx(inco);
                    let mut b = WebViewBuilder::new_with_web_context(ctx)
                        .with_url(&url)
                        .with_bounds(rect(px, top, pw, ph))
                        .with_accept_first_mouse(true)
                        .with_devtools(true)
                        .with_incognito(inco)
                        .with_initialization_script(EXT_BRIDGE_JS)
                        .with_ipc_handler(move |req: HttpRequest<String>| {
                            if let Some(ref px) = p_ipc {
                                let src = req.uri().to_string();
                                let effective = if src.to_ascii_lowercase().starts_with("chrome-extension://") {
                                    src
                                } else {
                                    ipc_url.clone()
                                };
                                dispatch_ext_popup(px, win_token, &effective, req.body());
                            }
                        })
                        .with_navigation_handler(move |nav_url: String| {
                            let low = nav_url.trim().to_ascii_lowercase();
                            if low.starts_with("chrome-extension://")
                                || low == "about:blank"
                                || low.starts_with("data:")
                                || low.starts_with("blob:")
                            {
                                return true;
                            }
                            if (low.starts_with("http://") || low.starts_with("https://"))
                                && !is_internal_webview_url(&nav_url)
                                && let Some(ref px) = p_nav2
                            {
                                let _ = px.send_event(Cmd::ForWindow(
                                    win_token,
                                    Box::new(Cmd::OpenUrlNewTab(nav_url)),
                                ));
                                let _ = px.send_event(Cmd::ForWindow(
                                    win_token,
                                    Box::new(Cmd::CloseExtPopup),
                                ));
                            }
                            false
                        })
                        .with_new_window_req_handler(move |new_url: String, _| {
                            let low = new_url.trim().to_ascii_lowercase();
                            if (low.starts_with("http://")
                                || low.starts_with("https://")
                                || low.starts_with("chrome-extension://"))
                                && !is_internal_webview_url(&new_url)
                                && let Some(ref px) = p_nav
                            {
                                let _ = px.send_event(Cmd::ForWindow(
                                    win_token,
                                    Box::new(Cmd::OpenUrlNewTab(new_url)),
                                ));
                                let _ = px.send_event(Cmd::ForWindow(
                                    win_token,
                                    Box::new(Cmd::CloseExtPopup),
                                ));
                            }
                            wry::NewWindowResponse::Deny
                        });
                    #[cfg(target_os = "windows")]
                    {
                        b = b
                            .with_https_scheme(true)
                            .with_theme(if pal.dark {
                                WryTheme::Dark
                            } else {
                                WryTheme::Light
                            })
                            .with_background_color(pal.bg_rgba())
                            .with_browser_extensions_enabled(!inco)
                            .with_additional_browser_args(browser_additional_args(
                                env_hw_accel,
                                &env_language,
                            ));
                    }
                    b.build_as_child(&*window)
                };
                match build_res {
                    Ok(wv) => {
                        #[cfg(target_os = "windows")]
                        {
                            attach_permission_handler(&wv, self.site_permissions.clone());
                            if let Some(proxy) = self.proxy.clone() {
                                use webview2_com::Microsoft::Web::WebView2::Win32::{
                                    COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
                                };
                                use webview2_com::{
                                    AcceleratorKeyPressedEventHandler,
                                    WindowCloseRequestedEventHandler,
                                };
                                let core = wv.webview();
                                let ctrl = wv.controller();
                                let px_c = proxy.clone();
                                let mut tok1: i64 = 0;
                                unsafe {
                                    let _ = core.add_WindowCloseRequested(
                                        &WindowCloseRequestedEventHandler::create(Box::new(
                                            move |_, _| {
                                                let _ = px_c.send_event(Cmd::ForWindow(
                                                    win_token,
                                                    Box::new(Cmd::CloseExtPopup),
                                                ));
                                                Ok(())
                                            },
                                        )),
                                        &mut tok1,
                                    );
                                    let mut tok2: i64 = 0;
                                    let _ = ctrl.add_AcceleratorKeyPressed(
                                        &AcceleratorKeyPressedEventHandler::create(Box::new(
                                            move |_, args_opt| {
                                                if let Some(args) = args_opt {
                                                    let mut kind =
                                                        COREWEBVIEW2_KEY_EVENT_KIND::default();
                                                    let _ = args.KeyEventKind(&mut kind);
                                                    if kind
                                                        == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                                                    {
                                                        let mut vk: u32 = 0;
                                                        let _ = args.VirtualKey(&mut vk);
                                                        if vk == 0x1B {
                                                            let _ = proxy.send_event(
                                                                Cmd::ForWindow(
                                                                    win_token,
                                                                    Box::new(Cmd::CloseExtPopup),
                                                                ),
                                                            );
                                                        }
                                                    }
                                                }
                                                Ok(())
                                            },
                                        )),
                                        &mut tok2,
                                    );
                                }
                            }
                        }
                        if let Some(bw) = self.win_mut() {
                            bw.ext_popup_key = Some(key);
                            bw.ext_popup = Some(wv);
                            let _ = bw.ext_popup.as_ref().map(|w| w.focus());
                        }
                        if let Some(bw) = self.win() {
                            bw.raise_ui(&self.settings);
                        }
                    }
                    Err(e) => {
                        self.extensions_status = format!("Could not open extension page: {e}");
                        self.refresh_extensions_pages();
                    }
                }
                return;
            }
            Cmd::CloseActionRunner => {
                if let Some(bw) = self.win_mut() {
                    bw.ext_action_runner = None;
                }
                return;
            }
            Cmd::RunExtensionAction(ext_id) => {
                if self.is_incognito() {
                    return;
                }
                let Some(ext) = self
                    .extensions
                    .iter()
                    .find(|e| e.enabled && e.id == ext_id)
                    .cloned()
                else {
                    return;
                };
                if let Some(pop) = ext.popup_path.clone()
                    && let Some(proxy) = &self.proxy
                {
                    let _ = proxy.send_event(Cmd::OpenExtensionPage {
                        id: ext.id,
                        path: pop,
                        popup: true,
                    });
                    return;
                }
                let staged = !ext.path.is_empty() && Path::new(&ext.path).is_dir();
                if staged && ensure_staged_action_hook(Path::new(&ext.path)).unwrap_or(false)
                    && Path::new(&ext.path).join("rc_action_runner.html").is_file()
                    && let Some((window, win_token)) = self.win().map(|bw| (bw.window.clone(), bw.token))
                {
                    let active_tab_json = self
                        .win()
                        .and_then(|w| {
                            let idx = w.tabs.iter().position(|t| t.id == w.active)?;
                            let t = &w.tabs[idx];
                            Some(ext_tab_json(t, idx, w.token, true))
                        })
                        .unwrap_or_else(|| serde_json::json!({"active": true, "url": ""}));
                    let encoded_tab = encode_query(&active_tab_json.to_string());
                    let Some(base_url) = extension_page_url(&ext.id, "rc_action_runner.html") else {
                        return;
                    };
                    let runner_url = format!("{base_url}?tab={encoded_tab}");
                    let env_hw_accel = self.env_hw_accel;
                    let env_language = self.env_language.clone();
                    let p_ipc = self.proxy.clone();
                    let ipc_url = base_url.clone();
                    let built = {
                        let ctx = self.ensure_ctx(false);
                        let mut b = WebViewBuilder::new_with_web_context(ctx)
                            .with_url(&runner_url)
                            .with_bounds(rect(0.0, 0.0, 1.0, 1.0))
                            .with_visible(false)
                            .with_devtools(false)
                            .with_ipc_handler(move |req: HttpRequest<String>| {
                                if let Some(ref px) = p_ipc {
                                    dispatch_ext_popup(px, win_token, &ipc_url, req.body());
                                }
                            });
                        #[cfg(target_os = "windows")]
                        {
                            b = b
                                .with_https_scheme(true)
                                .with_browser_extensions_enabled(true)
                                .with_additional_browser_args(browser_additional_args(
                                    env_hw_accel,
                                    &env_language,
                                ));
                        }
                        b.build_as_child(&*window).ok()
                    };
                    if let Some(wv) = built {
                        if let Some(bw) = self.win_mut() {
                            bw.ext_action_runner = Some(wv);
                        }
                        if let Some(proxy) = self.proxy.clone() {
                            std::thread::spawn(move || {
                                std::thread::sleep(std::time::Duration::from_millis(1600));
                                let _ = proxy.send_event(Cmd::ForWindow(
                                    win_token,
                                    Box::new(Cmd::CloseActionRunner),
                                ));
                            });
                        }
                        self.extensions_status = format!("Triggered action for '{}'.", ext.name);
                        self.refresh_extensions_pages();
                        return;
                    }
                }
                if let Some(opt) = ext.options_path
                    && let Some(proxy) = &self.proxy
                {
                    let _ = proxy.send_event(Cmd::OpenExtensionPage {
                        id: ext.id,
                        path: opt,
                        popup: false,
                    });
                } else {
                    self.extensions_status = format!(
                        "'{}' runs automatically in the background (no action page).",
                        ext.name
                    );
                    self.refresh_extensions_pages();
                }
                return;
            }
            Cmd::ExtBridgeReply {
                target_tab_id,
                req_id,
                ok,
                payload,
            } => {
                if req_id == 0 {
                    return;
                }
                let js = format!(
                    "window.__rcExtReply && window.__rcExtReply({req_id}, {}, {});",
                    if ok { "true" } else { "false" },
                    payload
                );
                if target_tab_id == 0 {
                    if let Some(pop) = self.win().and_then(|w| w.ext_popup.as_ref()) {
                        let _ = pop.evaluate_script(&js);
                    }
                } else if let Some(wv) = self.tab(target_tab_id).and_then(|t| t.webview.as_ref()) {
                    let _ = wv.evaluate_script(&js);
                }
                return;
            }
            Cmd::ExtBridgeRequest {
                source_tab_id,
                ext_id,
                req_id,
                op,
                args,
            } => {
                let win_tok = self.current_win;
                let reply = |proxy: &Option<EventLoopProxy<Cmd>>,
                             ok: bool,
                             payload: serde_json::Value| {
                    if req_id == 0 {
                        return;
                    }
                    if let Some(px) = proxy {
                        let _ = px.send_event(Cmd::ForWindow(
                            win_tok,
                            Box::new(Cmd::ExtBridgeReply {
                                target_tab_id: source_tab_id,
                                req_id,
                                ok,
                                payload,
                            }),
                        ));
                    }
                };
                let allowed_ext = !self.is_incognito()
                    && self.extensions.iter().any(|e| {
                        e.enabled
                            && (e.id.eq_ignore_ascii_case(&ext_id)
                                || e.chrome_id
                                    .as_deref()
                                    .is_some_and(|c| c.eq_ignore_ascii_case(&ext_id)))
                    });
                if !allowed_ext {
                    reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "Extension is not enabled in this profile" }),
                    );
                    return;
                }
                if op == "action.done" {
                    if let Some(bw) = self.win_mut() {
                        bw.ext_action_runner = None;
                    }
                    let count = args.get("count").and_then(|x| x.as_u64()).unwrap_or(0);
                    let err = args.get("error").and_then(|x| x.as_str()).unwrap_or("");
                    if count > 0 {
                        self.extensions_status = format!("Action triggered ({count} listener).");
                    } else if !err.is_empty() {
                        self.extensions_status = format!("Action bridge note: {err}");
                    }
                    self.refresh_extensions_pages();
                    return;
                }
                self.handle_ext_bridge_op(event_loop, source_tab_id, req_id, &op, &args);
                return;
            }
            Cmd::SyncChromeExtensions(profile_filter) => {
                if self.is_incognito() {
                    return;
                }
                self.settings.chrome_synced = true;
                self.persist_settings();
                self.start_chrome_sync(profile_filter);
                return;
            }
            Cmd::ChromeExtensionsPrepared {
                prepared,
                already_ok,
                discovered,
            } => {
                if self.is_incognito() {
                    return;
                }
                if prepared.is_empty() {
                    self.extensions_status = if discovered == 0 {
                        "No Chrome extensions found in Google Chrome User Data.".into()
                    } else {
                        format!(
                            "Chrome sync: all {already_ok} extension(s) are already up to date."
                        )
                    };
                    self.refresh_extensions_pages();
                    return;
                }
                #[cfg(target_os = "windows")]
                if self.any_webview().is_some()
                    && let Some(proxy) = self.proxy.clone()
                {
                    let tracker = Arc::new(ChromeSyncProgress {
                        remaining: AtomicUsize::new(prepared.len()),
                        loaded: AtomicUsize::new(0),
                        failed: AtomicUsize::new(0),
                        already_ok,
                    });
                    self.extensions_status =
                        format!("Installing {} extension(s) from Chrome...", prepared.len());
                    self.refresh_extensions_pages();
                    if let Some(wv) = self.any_webview() {
                        for item in prepared {
                            install_webview_extension(
                                wv,
                                Path::new(&item.path),
                                item.info,
                                Some((item.chrome_id, item.source)),
                                Some(tracker.clone()),
                                proxy.clone(),
                            );
                        }
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = (prepared, already_ok, discovered);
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
        let Some(t) = self.tab_mut(id) else { return };
        t.allow_internal_nav.store(true, Ordering::Relaxed);
        let Some(wv) = t.webview.as_ref() else { return };
        match action {
            Nav::Back => {
                t.pending_step = -1;
                let _ = wv.go_back();
            }
            Nav::Forward => {
                t.pending_step = 1;
                let _ = wv.go_forward();
            }
            Nav::Reload => {
                let _ = wv.reload();
            }
        }
    }
}

impl App {
    fn handle_ext_bridge_op(
        &mut self,
        event_loop: &ActiveEventLoop,
        source_tab_id: u64,
        req_id: u64,
        op: &str,
        args: &serde_json::Value,
    ) {
        let win_tok = self.current_win;
        let send_reply = |proxy: &Option<EventLoopProxy<Cmd>>, ok: bool, payload: serde_json::Value| {
            if req_id == 0 {
                return;
            }
            if let Some(px) = proxy {
                let _ = px.send_event(Cmd::ForWindow(
                    win_tok,
                    Box::new(Cmd::ExtBridgeReply {
                        target_tab_id: source_tab_id,
                        req_id,
                        ok,
                        payload,
                    }),
                ));
            }
        };

        match op {
            "tabs.query" => {
                let want_active = args.get("active").and_then(|x| x.as_bool());
                let want_pinned = args.get("pinned").and_then(|x| x.as_bool());
                let want_cur_win = args.get("currentWindow").and_then(|x| x.as_bool());
                let want_win_id = args.get("windowId").and_then(|x| x.as_u64());
                let want_url = args.get("url").and_then(|x| x.as_str());
                let mut out = Vec::new();
                for w in &self.windows {
                    if w.incognito {
                        continue;
                    }
                    if let Some(wid) = want_win_id
                        && w.token != wid
                    {
                        continue;
                    }
                    if want_cur_win == Some(true) && w.token != win_tok {
                        continue;
                    }
                    for (idx, t) in w.tabs.iter().enumerate() {
                        let is_act = t.id == w.active;
                        if let Some(a) = want_active
                            && is_act != a
                        {
                            continue;
                        }
                        if let Some(p) = want_pinned
                            && t.pinned != p
                        {
                            continue;
                        }
                        if let Some(pat) = want_url
                            && !ext_url_matches(&t.url, pat)
                        {
                            continue;
                        }
                        out.push(ext_tab_json(t, idx, w.token, is_act));
                    }
                }
                send_reply(&self.proxy, true, serde_json::Value::Array(out));
            }
            "tabs.get" => {
                let target_id = args.get("tabId").and_then(|x| x.as_u64());
                let found = self.win().and_then(|w| {
                    let pos = if let Some(tid) = target_id {
                        w.tabs.iter().position(|t| t.id == tid)?
                    } else {
                        w.tabs.iter().position(|t| t.id == w.active)?
                    };
                    let t = &w.tabs[pos];
                    Some(ext_tab_json(t, pos, w.token, t.id == w.active))
                });
                match found {
                    Some(val) => send_reply(&self.proxy, true, val),
                    None => send_reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "Tab not found" }),
                    ),
                }
            }
            "tabs.getCurrent" => {
                if source_tab_id == 0 {
                    send_reply(&self.proxy, true, serde_json::Value::Null);
                    return;
                }
                let found = self.win().and_then(|w| {
                    let pos = w.tabs.iter().position(|t| t.id == source_tab_id)?;
                    let t = &w.tabs[pos];
                    Some(ext_tab_json(t, pos, w.token, t.id == w.active))
                });
                send_reply(
                    &self.proxy,
                    true,
                    found.unwrap_or(serde_json::Value::Null),
                );
            }
            "tabs.create" => {
                let raw_url = args
                    .get("url")
                    .and_then(|x| x.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                let pinned = args.get("pinned").and_then(|x| x.as_bool()).unwrap_or(false);
                let url_opt = if raw_url.is_empty() {
                    None
                } else if is_nav_url(raw_url)
                    || raw_url.to_ascii_lowercase().starts_with("chrome-extension://")
                {
                    Some(raw_url)
                } else {
                    send_reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "URL scheme not allowed" }),
                    );
                    return;
                };
                if let Some(new_id) = self.open_tab(event_loop, url_opt, pinned, None) {
                    self.save_session();
                    let tab_val = self
                        .win()
                        .and_then(|w| {
                            let pos = w.tabs.iter().position(|t| t.id == new_id)?;
                            Some(ext_tab_json(&w.tabs[pos], pos, w.token, new_id == w.active))
                        })
                        .unwrap_or_else(|| serde_json::json!({ "id": new_id }));
                    send_reply(&self.proxy, true, tab_val);
                } else {
                    send_reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "Failed to open tab" }),
                    );
                }
            }
            "tabs.update" => {
                let target_id = args
                    .get("tabId")
                    .and_then(|x| x.as_u64())
                    .or_else(|| self.win().map(|w| w.active));
                let Some(tid) = target_id else {
                    send_reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "No target tab" }),
                    );
                    return;
                };
                if let Some(url) = args.get("url").and_then(|x| x.as_str()).map(str::trim) {
                    if is_nav_url(url)
                        || url.to_ascii_lowercase().starts_with("chrome-extension://")
                    {
                        if let Some(wv) = self.tab(tid).and_then(|t| t.webview.as_ref()) {
                            let _ = wv.load_url(url);
                        }
                    } else {
                        send_reply(
                            &self.proxy,
                            false,
                            serde_json::json!({ "error": "URL scheme not allowed" }),
                        );
                        return;
                    }
                }
                if args.get("active").and_then(|x| x.as_bool()) == Some(true) {
                    self.activate(tid);
                }
                if let Some(pin) = args.get("pinned").and_then(|x| x.as_bool())
                    && let Some(t) = self.tab_mut(tid)
                {
                    t.pinned = pin;
                    self.dirty_session = true;
                    self.sync_ui();
                }
                let val = self
                    .win()
                    .and_then(|w| {
                        let pos = w.tabs.iter().position(|t| t.id == tid)?;
                        Some(ext_tab_json(&w.tabs[pos], pos, w.token, tid == w.active))
                    })
                    .unwrap_or(serde_json::Value::Null);
                send_reply(&self.proxy, true, val);
            }
            "tabs.reload" => {
                let target_id = args
                    .get("tabId")
                    .and_then(|x| x.as_u64())
                    .or_else(|| self.win().map(|w| w.active));
                if let Some(tid) = target_id
                    && let Some(wv) = self.tab(tid).and_then(|t| t.webview.as_ref())
                {
                    let _ = wv.reload();
                }
                send_reply(&self.proxy, true, serde_json::Value::Null);
            }
            "tabs.remove" => {
                let mut ids = Vec::new();
                if let Some(one) = args.get("tabIds").and_then(|x| x.as_u64()) {
                    ids.push(one);
                } else if let Some(arr) = args.get("tabIds").and_then(|x| x.as_array()) {
                    for x in arr {
                        if let Some(id) = x.as_u64() {
                            ids.push(id);
                        }
                    }
                }
                for tid in ids {
                    self.close_tab(tid, event_loop);
                }
                send_reply(&self.proxy, true, serde_json::Value::Null);
            }
            "windows.getCurrent" | "windows.getLastFocused" => {
                let populate = args
                    .get("populate")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                if let Some(w) = self.win() {
                    send_reply(&self.proxy, true, ext_window_json(w, populate, true));
                } else {
                    send_reply(&self.proxy, true, serde_json::Value::Null);
                }
            }
            "windows.getAll" => {
                let populate = args
                    .get("populate")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                let arr: Vec<serde_json::Value> = self
                    .windows
                    .iter()
                    .filter(|w| !w.incognito)
                    .map(|w| ext_window_json(w, populate, w.token == win_tok))
                    .collect();
                send_reply(&self.proxy, true, serde_json::Value::Array(arr));
            }
            "tabs.captureVisibleTab" => {
                #[cfg(target_os = "windows")]
                if let Some(wv) = self.active_tab().and_then(|t| t.webview.as_ref())
                    && let Some(proxy) = self.proxy.clone()
                {
                    let ctx = ExtReplyCtx {
                        win_tok,
                        tab_id: source_tab_id,
                        req_id,
                        proxy,
                    };
                    ext_capture_visible_tab(wv, ctx);
                    return;
                }
                send_reply(
                    &self.proxy,
                    false,
                    serde_json::json!({ "error": "Active tab WebView unavailable" }),
                );
            }
            "cookies.getAll" | "cookies.get" | "cookies.set" | "cookies.remove" => {
                #[cfg(target_os = "windows")]
                if let Some(tab) = self.active_tab()
                    && let Some(wv) = tab.webview.as_ref()
                    && let Some(proxy) = self.proxy.clone()
                {
                    let ctx = ExtReplyCtx {
                        win_tok,
                        tab_id: source_tab_id,
                        req_id,
                        proxy,
                    };
                    ext_cookies_op(wv, &tab.url, ctx, op, args);
                    return;
                }
                send_reply(
                    &self.proxy,
                    false,
                    serde_json::json!({ "error": "Active tab WebView unavailable" }),
                );
            }
            _ => {
                send_reply(
                    &self.proxy,
                    false,
                    serde_json::json!({ "error": format!("Unsupported bridge operation: {op}") }),
                );
            }
        }
    }
}

const EXT_BRIDGE_JS: &str = r#"(() => {
  if (location.protocol !== 'chrome-extension:' || !window.ipc || window.__rcExtBridgeReady) return;
  window.__rcExtBridgeReady = true;
  let seq = 1;
  const pending = new Map();
  const clearErr = () => {
    try { if (window.chrome && chrome.runtime) chrome.runtime.lastError = undefined; } catch (_) {}
  };
  const setErr = (msg) => {
    try { if (window.chrome && chrome.runtime) chrome.runtime.lastError = { message: msg }; } catch (_) {}
  };
  window.__rcExtReply = (id, ok, payload) => {
    const p = pending.get(id);
    if (!p) return;
    pending.delete(id);
    clearTimeout(p.t);
    if (ok) p.resolve(payload);
    else p.reject(new Error((payload && payload.error) ? payload.error : String(payload || 'Extension bridge error')));
  };
  const invoke = (op, args, cb) => {
    const id = seq++;
    const p = new Promise((resolve, reject) => {
      const t = setTimeout(() => {
        pending.delete(id);
        reject(new Error('Extension bridge timeout: ' + op));
      }, 15000);
      pending.set(id, { resolve, reject, t });
      try {
        window.ipc.postMessage(JSON.stringify({ c: 'ext_bridge', req_id: id, op, args: args || {} }));
      } catch (e) {
        pending.delete(id);
        clearTimeout(t);
        reject(e);
      }
    });
    if (typeof cb === 'function') {
      return p.then(res => { clearErr(); cb(res); return res; }, err => { setErr(err.message); cb(undefined); });
    }
    return p;
  };
  const ensureNs = (name) => {
    if (!window.chrome) window.chrome = {};
    if (!window.chrome[name]) {
      try { window.chrome[name] = {}; } catch (_) {}
    }
    return window.chrome[name];
  };
  const patchFn = (nsName, fnName, impl) => {
    const ns = ensureNs(nsName);
    if (!ns) return;
    try { ns[fnName] = impl; return; } catch (_) {}
    try { Object.defineProperty(ns, fnName, { value: impl, configurable: true, writable: true }); } catch (_) {}
  };
  patchFn('tabs', 'query', (info, cb) => invoke('tabs.query', info || {}, cb));
  patchFn('tabs', 'get', (tabId, cb) => invoke('tabs.get', { tabId }, cb));
  patchFn('tabs', 'getCurrent', (cb) => invoke('tabs.getCurrent', {}, cb));
  patchFn('tabs', 'create', (props, cb) => invoke('tabs.create', props || {}, cb));
  patchFn('tabs', 'update', (a, b, c) => {
    if (typeof a === 'number') return invoke('tabs.update', Object.assign({ tabId: a }, b || {}), c);
    return invoke('tabs.update', a || {}, typeof b === 'function' ? b : c);
  });
  patchFn('tabs', 'reload', (a, b, c) => {
    if (typeof a === 'number') return invoke('tabs.reload', Object.assign({ tabId: a }, typeof b === 'object' ? b : {}), typeof b === 'function' ? b : c);
    if (typeof a === 'function') return invoke('tabs.reload', {}, a);
    return invoke('tabs.reload', a || {}, b);
  });
  patchFn('tabs', 'remove', (tabIds, cb) => invoke('tabs.remove', { tabIds }, cb));
  patchFn('tabs', 'captureVisibleTab', (a, b, c) => {
    if (typeof a === 'function') return invoke('tabs.captureVisibleTab', {}, a);
    if (typeof b === 'function') return invoke('tabs.captureVisibleTab', typeof a === 'object' ? a : {}, b);
    return invoke('tabs.captureVisibleTab', typeof b === 'object' ? b : {}, c);
  });
  patchFn('windows', 'getCurrent', (a, b) => invoke('windows.getCurrent', typeof a === 'object' ? a : {}, typeof a === 'function' ? a : b));
  patchFn('windows', 'getLastFocused', (a, b) => invoke('windows.getLastFocused', typeof a === 'object' ? a : {}, typeof a === 'function' ? a : b));
  patchFn('windows', 'getAll', (a, b) => invoke('windows.getAll', typeof a === 'object' ? a : {}, typeof a === 'function' ? a : b));
  patchFn('cookies', 'getAll', (details, cb) => invoke('cookies.getAll', details || {}, cb));
  patchFn('cookies', 'get', (details, cb) => invoke('cookies.get', details || {}, cb));
  patchFn('cookies', 'set', (details, cb) => invoke('cookies.set', details || {}, cb));
  patchFn('cookies', 'remove', (details, cb) => invoke('cookies.remove', details || {}, cb));
})();
"#;

fn ext_tab_json(t: &Tab, index: usize, win_id: u64, active: bool) -> serde_json::Value {
    serde_json::json!({
        "id": t.id,
        "index": index,
        "windowId": win_id,
        "active": active,
        "highlighted": active,
        "pinned": t.pinned,
        "incognito": false,
        "status": if t.loading { "loading" } else { "complete" },
        "title": t.title,
        "url": t.url,
        "favIconUrl": t.favicon,
        "audible": t.audible,
        "mutedInfo": { "muted": t.muted },
    })
}

fn ext_window_json(w: &BrowserWindow, populate: bool, focused: bool) -> serde_json::Value {
    let (width, height) = w.size();
    let mut obj = serde_json::json!({
        "id": w.token,
        "focused": focused,
        "incognito": w.incognito,
        "type": "normal",
        "state": if w.fullscreen { "fullscreen" } else { "normal" },
        "width": width as i64,
        "height": height as i64,
    });
    if populate {
        let tabs: Vec<serde_json::Value> = w
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| ext_tab_json(t, i, w.token, t.id == w.active))
            .collect();
        obj["tabs"] = serde_json::Value::Array(tabs);
    }
    obj
}

fn ext_url_matches(tab_url: &str, pattern: &str) -> bool {
    let pat = pattern.trim();
    if pat.is_empty() || pat == "<all_urls>" || pat == "*://*/*" {
        return true;
    }
    if let Some(prefix) = pat.strip_suffix('*') {
        return tab_url.starts_with(prefix);
    }
    tab_url == pat
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(target_os = "windows")]
#[derive(Clone)]
struct ExtReplyCtx {
    win_tok: u64,
    tab_id: u64,
    req_id: u64,
    proxy: EventLoopProxy<Cmd>,
}

#[cfg(target_os = "windows")]
impl ExtReplyCtx {
    fn send(&self, ok: bool, payload: serde_json::Value) {
        let _ = self.proxy.send_event(Cmd::ForWindow(
            self.win_tok,
            Box::new(Cmd::ExtBridgeReply {
                target_tab_id: self.tab_id,
                req_id: self.req_id,
                ok,
                payload,
            }),
        ));
    }
}

#[cfg(target_os = "windows")]
fn ext_capture_visible_tab(wv: &WebView, ctx: ExtReplyCtx) {
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::{
        CreateStreamOnHGlobal, GetHGlobalFromStream,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    unsafe {
        let Ok(stream) = CreateStreamOnHGlobal(HGLOBAL::default(), true) else {
            ctx.send(false, serde_json::json!({ "error": "Failed to allocate capture stream" }));
            return;
        };
        let st_read = stream.clone();
        let ctx_done = ctx.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |err| {
            if let Err(e) = err {
                ctx_done.send(false, serde_json::json!({ "error": format!("Capture failed: {e}") }));
                return Ok(());
            }
            let Ok(hglob) = GetHGlobalFromStream(&st_read) else {
                ctx_done.send(false, serde_json::json!({ "error": "Could not read capture stream" }));
                return Ok(());
            };
            let sz = GlobalSize(hglob);
            let ptr = GlobalLock(hglob) as *const u8;
            if ptr.is_null() || sz == 0 {
                if !ptr.is_null() {
                    let _ = GlobalUnlock(hglob);
                }
                ctx_done.send(false, serde_json::json!({ "error": "Empty screenshot capture" }));
                return Ok(());
            }
            let bytes = std::slice::from_raw_parts(ptr, sz);
            let data_url = format!("data:image/png;base64,{}", encode_base64(bytes));
            let _ = GlobalUnlock(hglob);
            ctx_done.send(true, serde_json::Value::String(data_url));
            Ok(())
        }));
        if let Err(e) = wv
            .webview()
            .CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler)
        {
            ctx.send(false, serde_json::json!({ "error": format!("CapturePreview error: {e}") }));
        }
    }
}

#[cfg(target_os = "windows")]
fn resolve_cookie_target_url(args: &serde_json::Value, active_url: &str) -> Option<String> {
    if let Some(u) = args.get("url").and_then(|x| x.as_str()).map(str::trim)
        && is_nav_url(u)
    {
        return Some(u.to_string());
    }
    if let Some(dom) = args.get("domain").and_then(|x| x.as_str()) {
        let clean = dom.trim().trim_start_matches('.');
        if !clean.is_empty() && !clean.contains('/') && !clean.contains(' ') {
            return Some(format!("https://{clean}/"));
        }
    }
    if is_nav_url(active_url) {
        return Some(active_url.to_string());
    }
    None
}

#[cfg(target_os = "windows")]
fn ext_cookies_op(
    wv: &WebView,
    active_url: &str,
    ctx: ExtReplyCtx,
    op: &str,
    args: &serde_json::Value,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_COOKIE_SAME_SITE_KIND, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
        COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE, COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
        ICoreWebView2_2,
    };
    use webview2_com::{GetCookiesCompletedHandler, take_pwstr};
    use windows_core::{BOOL, HSTRING, Interface, PWSTR};

    let Some(target_url) = resolve_cookie_target_url(args, active_url) else {
        if op == "cookies.getAll" {
            ctx.send(true, serde_json::Value::Array(Vec::new()));
        } else {
            ctx.send(false, serde_json::json!({ "error": "A valid http(s) URL is required for cookie access" }));
        }
        return;
    };

    unsafe {
        let Ok(core2) = wv.webview().cast::<ICoreWebView2_2>() else {
            ctx.send(false, serde_json::json!({ "error": "WebView2 ICoreWebView2_2 unavailable" }));
            return;
        };
        let Ok(cm) = core2.CookieManager() else {
            ctx.send(false, serde_json::json!({ "error": "CookieManager unavailable" }));
            return;
        };

        if op == "cookies.set" {
            let name = args.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let value = args.get("value").and_then(|x| x.as_str()).unwrap_or("");
            let parsed = url::Url::parse(&target_url).ok();
            let domain = args
                .get("domain")
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| parsed.as_ref().and_then(|u| u.host_str()).map(str::to_string))
                .unwrap_or_default();
            let path = args
                .get("path")
                .and_then(|x| x.as_str())
                .filter(|s| s.starts_with('/'))
                .unwrap_or("/");
            let Ok(cookie) = cm.CreateCookie(
                &HSTRING::from(name),
                &HSTRING::from(value),
                &HSTRING::from(domain.as_str()),
                &HSTRING::from(path),
            ) else {
                ctx.send(false, serde_json::json!({ "error": "Failed to create cookie" }));
                return;
            };
            if let Some(exp) = args.get("expirationDate").and_then(|x| x.as_f64()) {
                let _ = cookie.SetExpires(exp);
            }
            if let Some(http_only) = args.get("httpOnly").and_then(|x| x.as_bool()) {
                let _ = cookie.SetIsHttpOnly(http_only);
            }
            if let Some(secure) = args.get("secure").and_then(|x| x.as_bool()) {
                let _ = cookie.SetIsSecure(secure);
            }
            if let Some(ss) = args.get("sameSite").and_then(|x| x.as_str()) {
                let kind = match ss {
                    "strict" => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
                    "lax" => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
                    "no_restriction" | "none" => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
                    _ => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
                };
                let _ = cookie.SetSameSite(kind);
            }
            if let Err(e) = cm.AddOrUpdateCookie(&cookie) {
                ctx.send(false, serde_json::json!({ "error": format!("AddOrUpdateCookie failed: {e}") }));
                return;
            }
            ctx.send(
                true,
                serde_json::json!({
                    "name": name,
                    "value": value,
                    "domain": domain,
                    "path": path,
                    "storeId": "0"
                }),
            );
            return;
        }

        if op == "cookies.remove" {
            let name = args.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let _ = cm.DeleteCookies(&HSTRING::from(name), &HSTRING::from(target_url.as_str()));
            ctx.send(
                true,
                serde_json::json!({
                    "url": target_url,
                    "name": name,
                    "storeId": "0"
                }),
            );
            return;
        }

        let want_name = args
            .get("name")
            .and_then(|x| x.as_str())
            .map(str::to_string);
        let want_domain = args
            .get("domain")
            .and_then(|x| x.as_str())
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase());
        let want_path = args
            .get("path")
            .and_then(|x| x.as_str())
            .map(str::to_string);
        let want_secure = args.get("secure").and_then(|x| x.as_bool());
        let want_session = args.get("session").and_then(|x| x.as_bool());
        let single = op == "cookies.get";
        let ctx_done = ctx.clone();
        let handler = GetCookiesCompletedHandler::create(Box::new(move |err, list_opt| {
            if let Err(e) = err {
                ctx_done.send(false, serde_json::json!({ "error": format!("GetCookies failed: {e}") }));
                return Ok(());
            }
            let mut out = Vec::new();
            if let Some(list) = list_opt {
                let mut count: u32 = 0;
                list.Count(&mut count)?;
                for i in 0..count {
                    let Ok(ck) = list.GetValueAtIndex(i) else {
                        continue;
                    };
                    let mut p = PWSTR::null();
                    let _ = ck.Name(&mut p);
                    let cname = take_pwstr(p);
                    let mut vp = PWSTR::null();
                    let _ = ck.Value(&mut vp);
                    let cval = take_pwstr(vp);
                    let mut dp = PWSTR::null();
                    let _ = ck.Domain(&mut dp);
                    let cdom = take_pwstr(dp);
                    let mut pp = PWSTR::null();
                    let _ = ck.Path(&mut pp);
                    let cpath = take_pwstr(pp);
                    let mut exp: f64 = 0.0;
                    let _ = ck.Expires(&mut exp);
                    let mut http_only = BOOL::default();
                    let _ = ck.IsHttpOnly(&mut http_only);
                    let mut secure = BOOL::default();
                    let _ = ck.IsSecure(&mut secure);
                    let mut session = BOOL::default();
                    let _ = ck.IsSession(&mut session);
                    let mut ss = COREWEBVIEW2_COOKIE_SAME_SITE_KIND::default();
                    let _ = ck.SameSite(&mut ss);

                    if let Some(ref wn) = want_name
                        && &cname != wn
                    {
                        continue;
                    }
                    if let Some(ref wd) = want_domain {
                        let nd = cdom.trim_start_matches('.').to_ascii_lowercase();
                        if &nd != wd && !nd.ends_with(&format!(".{wd}")) {
                            continue;
                        }
                    }
                    if let Some(ref wp) = want_path
                        && &cpath != wp
                    {
                        continue;
                    }
                    if let Some(ws) = want_secure
                        && secure.as_bool() != ws
                    {
                        continue;
                    }
                    if let Some(wsess) = want_session
                        && session.as_bool() != wsess
                    {
                        continue;
                    }

                    let ss_str = match ss {
                        k if k == COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT => "strict",
                        k if k == COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX => "lax",
                        _ => "no_restriction",
                    };
                    let host_only = !cdom.starts_with('.');
                    let mut item = serde_json::json!({
                        "name": cname,
                        "value": cval,
                        "domain": cdom,
                        "hostOnly": host_only,
                        "path": cpath,
                        "secure": secure.as_bool(),
                        "httpOnly": http_only.as_bool(),
                        "sameSite": ss_str,
                        "session": session.as_bool(),
                        "storeId": "0",
                    });
                    if !session.as_bool() && exp > 0.0 {
                        item["expirationDate"] = serde_json::json!(exp);
                    }
                    out.push(item);
                }
            }
            let payload = if single {
                out.into_iter().next().unwrap_or(serde_json::Value::Null)
            } else {
                serde_json::Value::Array(out)
            };
            ctx_done.send(true, payload);
            Ok(())
        }));
        if let Err(e) = cm.GetCookies(&HSTRING::from(target_url.as_str()), &handler) {
            ctx.send(false, serde_json::json!({ "error": format!("GetCookies error: {e}") }));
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

#[cfg(target_os = "windows")]
fn browser_additional_args(env_hw_accel: bool, env_language: &str) -> String {
    let disabled_features = "msWebOOUI,msPdfOOUI,msSmartScreenProtection,PrivacySandboxSettings4,PrivacySandboxAdsAPIsOverride,BrowsingTopics,InterestFeedV2,AttributionReportingCrossAppWeb,Fledge";
    let mut args: Vec<String> = vec![
        format!("--disable-features={disabled_features}"),
        "--no-pings".into(),
        "--disable-background-networking".into(),
    ];
    if !env_hw_accel {
        args.push("--disable-gpu".into());
    }
    let lang = sanitize_language(env_language);
    if !lang.eq_ignore_ascii_case("en-US") {
        args.push(format!("--lang={lang}"));
    }
    args.join(" ")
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
    let (bx, by, bw, bh) = env.content_bounds;
    let ad_blocked = Arc::new(AtomicUsize::new(0));
    let ad_nav = ad_blocked.clone();
    let blocked_domains = Arc::new(Mutex::new(HashMap::new()));
    let blocked_nav = blocked_domains.clone();
    let blocked_sub = blocked_domains.clone();
    let tab_host = Arc::new(Mutex::new(host_of(&display_url)));
    let tab_host_nav = tab_host.clone();
    let tab_host_sub = tab_host.clone();
    let allow_internal_nav = Arc::new(AtomicBool::new(allow_internal_initial));
    #[cfg(not(target_os = "windows"))]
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
    let gpc_arc = env.gpc_flag.clone();
    let adblock_ex_nav = env.adblock_exceptions.clone();
    let adblock_ex_sub = env.adblock_exceptions.clone();
    let filter_nav = env.filter_engine.clone();
    let filter_sub = env.filter_engine.clone();
    let allowed_arc = env.allowed.clone();
    let allowed_dl = env.allowed.clone();
    let dl_seq = env.next_dl_id.clone();
    let dl_map_start = env.pending_dls.clone();
    let dl_map_done = env.pending_dls.clone();
    let dl_path_start = env.pending_dls_by_path.clone();
    let dl_path_done = env.pending_dls_by_path.clone();
    let dl_dir_pref = env.downloads_location.clone();
    let dl_ask_pref = env.ask_dl_location.clone();
    let env_for_popup = env.clone();

    if let Some(ua) = env.chrome_ua.as_deref() {
        builder = builder.with_user_agent(ua);
    }

    builder = builder
        .with_bounds(rect(bx, by, bw, bh))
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
                #[cfg(target_os = "windows")]
                {
                    return true;
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let allowed_nav = allow_internal_nav_cb.swap(false, Ordering::Relaxed)
                        || tab_host_nav.lock().map(|h| h.is_empty()).unwrap_or(false);
                    if !allowed_nav {
                        return false;
                    }
                    ad_nav.store(0, Ordering::Relaxed);
                    if let Ok(mut bd) = blocked_nav.lock() {
                        bd.clear();
                    }
                    if let Ok(mut th) = tab_host_nav.lock() {
                        th.clear();
                    }
                    let display = from_webview_url(&url).unwrap_or(url);
                    let _ = p2.send_event(Cmd::UrlChanged(id, display));
                    return true;
                }
            }
            #[cfg(not(target_os = "windows"))]
            allow_internal_nav_cb.store(false, Ordering::Relaxed);
            if url.to_ascii_lowercase().starts_with("chrome-extension://") {
                ad_nav.store(0, Ordering::Relaxed);
                if let Ok(mut bd) = blocked_nav.lock() {
                    bd.clear();
                }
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
            if adblock_arc.load(Ordering::Relaxed)
                && !site_paused
                && let Some(matched) = filter_nav.read().ok().and_then(|fe| fe.match_subresource(&url))
            {
                ad_nav.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut bd) = blocked_nav.lock()
                    && (bd.contains_key(&matched) || bd.len() < 200)
                {
                    *bd.entry(matched).or_insert(0) += 1;
                }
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
            if let Ok(mut bd) = blocked_nav.lock() {
                bd.clear();
            }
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
            let is_blank_popup = low.is_empty() || low == "about:blank";
            if !(is_blank_popup || low.starts_with("http://") || low.starts_with("https://"))
                || is_internal_webview_url(trimmed)
            {
                return wry::NewWindowResponse::Deny;
            }
            let clamped: String = if is_blank_popup {
                "about:blank".into()
            } else {
                trimmed.chars().take(2048).collect()
            };
            let host = host_of(&clamped);
            let is_allowed = env_for_popup
                .allowed
                .lock()
                .map(|a| a.contains(&host))
                .unwrap_or(false);
            let win_tok_popup = env_for_popup.win_token;
            if !is_allowed && threat(&clamped).is_some() {
                let _ = p4.send_event(Cmd::ForWindow(
                    win_tok_popup,
                    Box::new(Cmd::OpenUrlNewTab(clamped)),
                ));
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
                ) && let Some(core_wv) = tab.webview.as_ref().map(|w| w.webview())
                {
                    PENDING_POPUPS.with(|m| {
                        m.borrow_mut().insert(popup_id, tab);
                    });
                    let _ = p4.send_event(Cmd::ForWindow(
                        win_tok_popup,
                        Box::new(Cmd::AdoptPopup(popup_id)),
                    ));
                    return wry::NewWindowResponse::Create { webview: core_wv };
                }
            }
            #[cfg(not(target_os = "windows"))]
            let _ = features;
            if !is_blank_popup {
                let _ = p4.send_event(Cmd::ForWindow(
                    win_tok_popup,
                    Box::new(Cmd::OpenUrlNewTab(clamped)),
                ));
            }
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
            if let Ok(dir) = dl_dir_pref.lock()
                && !dir.is_empty()
                && Path::new(dir.as_str()).is_dir()
                && let Some(name) = path.file_name()
            {
                *path = Path::new(dir.as_str()).join(name);
            }
            let mut unique = unique_download_path(path);
            if dl_ask_pref.load(Ordering::Relaxed) {
                if let Some(chosen) = pick_save_file_sync(&unique) {
                    unique = chosen;
                } else {
                    return false;
                }
            }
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
            .with_theme(if env.palette.dark {
                WryTheme::Dark
            } else {
                WryTheme::Light
            })
            .with_background_color(env.palette.bg_rgba())
            .with_browser_extensions_enabled(!env.incognito)
            .with_additional_browser_args(browser_additional_args(env.env_hw_accel, &env.language));
    }

    if let Some(u) = initial_url {
        builder = builder.with_url(u);
    }

    let dl_track_path = env.pending_dls_by_path.clone();
    let dl_track_url = env.pending_dls.clone();
    let p_dl_prog = env.proxy.clone();
    let pw_autosave = env.password_autosave;
    let shield_on = env.adblock_flag.load(Ordering::Relaxed);
    let tp_strict = env.third_party_flag.load(Ordering::Relaxed);
    #[cfg(target_os = "windows")]
    let (guard_allow, guard_ad, guard_bd, guard_host, guard_proxy) = (
        allow_internal_nav.clone(),
        ad_blocked.clone(),
        blocked_domains.clone(),
        tab_host.clone(),
        env.proxy.clone(),
    );

    let wv = builder.build_as_child(&*env.window).ok()?;
    if (env.zoom - 1.0).abs() > 0.001 {
        let _ = wv.zoom(env.zoom);
    }
    #[cfg(target_os = "windows")]
    {
        configure_password_autosave(&wv, pw_autosave);
        configure_tracking_prevention(&wv, shield_on, tp_strict);
        attach_tab_internal_nav_guard(
            &wv,
            id,
            guard_allow,
            guard_ad,
            guard_bd,
            guard_host,
            guard_proxy,
        );
        attach_accelerators(&wv, env.proxy.clone(), env.win_token);
        attach_tab_focus_close_ext_popup(&wv, env.proxy.clone(), env.win_token);
        attach_tab_audio_and_errors(&wv, id, env.proxy.clone());
        attach_favicon_handler(&wv, id, env.proxy.clone());
        attach_status_bar(&wv, id, env.proxy.clone());
        attach_context_menu(
            &wv,
            env.proxy.clone(),
            env.language_shared,
            env.search_url_shared,
        );
        attach_permission_handler(&wv, env.site_permissions);
        attach_download_tracker(&wv, dl_track_path, dl_track_url, p_dl_prog);
        attach_subresource_adblock(
            &wv,
            id,
            env.adblock_flag,
            gpc_arc,
            adblock_ex_sub,
            filter_sub,
            tab_host_sub,
            ad_blocked.clone(),
            blocked_sub,
            env.proxy,
        );
    }
    let title = initial_title
        .filter(|t| !t.trim().is_empty())
        .map(safe_title)
        .unwrap_or_else(|| "New Tab".into());
    let initial_trail = if !display_url.is_empty() && display_url != "about:blank" {
        vec![(display_url.clone(), title.clone())]
    } else {
        Vec::new()
    };
    Some(Tab {
        id,
        title,
        url: display_url,
        favicon: String::new(),
        pinned,
        loading: true,
        audible: false,
        muted: false,
        ad_blocked,
        blocked_domains,
        current_host: tab_host,
        allow_internal_nav,
        webview: Some(wv),
        sleeping: false,
        last_active_at: Instant::now(),
        group: None,
        history_trail: initial_trail,
        history_idx: 0,
        pending_step: 0,
    })
}

#[cfg(target_os = "windows")]
fn configure_tracking_prevention(wv: &WebView, shields_on: bool, strict: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
        ICoreWebView2_13, ICoreWebView2Profile3,
    };
    use windows_core::Interface;

    let core = wv.webview();
    let level = if !shields_on {
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE
    } else if strict {
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
    } else {
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
    };
    unsafe {
        if let Ok(core13) = core.cast::<ICoreWebView2_13>()
            && let Ok(prof) = core13.Profile()
            && let Ok(p3) = prof.cast::<ICoreWebView2Profile3>()
        {
            let _ = p3.SetPreferredTrackingPreventionLevel(level);
        }
    }
}

fn spawn_process_mem_snapshot(proxy: EventLoopProxy<Cmd>) {
    std::thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new("powershell.exe");
            cmd.args([
                "-NoProfile",
                "-Command",
                "Get-Process rust-chrome,msedgewebview2 -ErrorAction SilentlyContinue | Sort-Object WorkingSet64 -Descending | ForEach-Object { \"$($_.ProcessName)|$($_.Id)|$([math]::Round($_.WorkingSet64/1024))\" }",
            ]);
            cmd.creation_flags(0x0800_0000);
            if let Ok(out) = cmd.output()
                && out.status.success()
            {
                let mut rows = Vec::new();
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    let parts: Vec<&str> = line.trim().split('|').collect();
                    if parts.len() == 3
                        && let (Ok(pid), Ok(kb)) = (parts[1].parse::<u32>(), parts[2].parse::<u64>())
                    {
                        rows.push((parts[0].to_string(), pid, kb));
                    }
                }
                let _ = proxy.send_event(Cmd::TasksMemSnapshot(rows));
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = proxy;
    });
}

fn spawn_filter_reload(
    profile: &str,
    import_path: Option<std::path::PathBuf>,
    remove_name: Option<String>,
    status_prefix: String,
    proxy: EventLoopProxy<Cmd>,
) {
    let dir = filters_dir_for(profile);
    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&dir);
        if let Some(src) = import_path
            && let Ok(raw) = std::fs::read(&src)
        {
            let capped = &raw[..raw.len().min(15 * 1024 * 1024)];
            let text = String::from_utf8_lossy(capped);
            let name = sanitize_filter_filename(src.to_string_lossy().as_ref());
            let dest = dir.join(&name);
            let _ = std::fs::write(&dest, text.as_bytes());
        }
        if let Some(rm) = remove_name {
            let safe = sanitize_filter_filename(&rm);
            let _ = std::fs::remove_file(dir.join(safe));
        }
        let mut texts = Vec::new();
        let mut lists = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let Ok(content) = std::fs::read_to_string(&p) else {
                    continue;
                };
                let mut set = HashSet::new();
                crate::adblock::parse_filter_list_into(
                    &content,
                    &mut set,
                    crate::adblock::MAX_CUSTOM_FILTER_DOMAINS,
                );
                let name = p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("list.txt")
                    .to_string();
                lists.push(FilterListEntry {
                    name,
                    domains: set.len(),
                });
                texts.push(content);
            }
        }
        let engine = FilterEngine::from_custom_texts(&texts);
        let status = if status_prefix.is_empty() {
            String::new()
        } else {
            format!("{status_prefix} ({} custom domains active)", engine.custom_domains())
        };
        let _ = proxy.send_event(Cmd::FilterEngineReady {
            engine,
            lists,
            status,
        });
    });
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
fn attach_tab_internal_nav_guard(
    wv: &WebView,
    tab_id: u64,
    allow_internal_nav: Arc<AtomicBool>,
    ad_blocked: Arc<AtomicUsize>,
    blocked_domains: Arc<Mutex<HashMap<String, usize>>>,
    tab_host: Arc<Mutex<String>>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_NAVIGATION_KIND, COREWEBVIEW2_NAVIGATION_KIND_BACK_OR_FORWARD,
        COREWEBVIEW2_NAVIGATION_KIND_RELOAD, ICoreWebView2NavigationStartingEventArgs3,
    };
    use webview2_com::{NavigationStartingEventHandler, take_pwstr};
    use windows_core::{Interface, PWSTR};

    let core = wv.webview();
    let mut tok: i64 = 0;
    unsafe {
        let _ = core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else {
                    return Ok(());
                };
                let mut uri_p = PWSTR::null();
                if args.Uri(&mut uri_p).is_err() {
                    return Ok(());
                }
                let uri = take_pwstr(uri_p);
                if !is_internal_webview_url(&uri) {
                    allow_internal_nav.store(false, Ordering::Relaxed);
                    return Ok(());
                }
                let nav_kind = args
                    .cast::<ICoreWebView2NavigationStartingEventArgs3>()
                    .ok()
                    .and_then(|a3| {
                        let mut k = COREWEBVIEW2_NAVIGATION_KIND::default();
                        a3.NavigationKind(&mut k).ok().map(|_| k)
                    });
                let history_or_reload = matches!(
                    nav_kind,
                    Some(k)
                        if k == COREWEBVIEW2_NAVIGATION_KIND_BACK_OR_FORWARD
                            || k == COREWEBVIEW2_NAVIGATION_KIND_RELOAD
                );
                let allowed_nav = allow_internal_nav.swap(false, Ordering::Relaxed)
                    || tab_host.lock().map(|h| h.is_empty()).unwrap_or(false)
                    || history_or_reload;
                if !allowed_nav {
                    let _ = args.SetCancel(true);
                    return Ok(());
                }
                ad_blocked.store(0, Ordering::Relaxed);
                if let Ok(mut bd) = blocked_domains.lock() {
                    bd.clear();
                }
                if let Ok(mut th) = tab_host.lock() {
                    th.clear();
                }
                let display = from_webview_url(&uri).unwrap_or(uri);
                let _ = proxy.send_event(Cmd::UrlChanged(tab_id, display));
                Ok(())
            })),
            &mut tok,
        );
    }
}

#[cfg(target_os = "windows")]
fn attach_tab_focus_close_ext_popup(wv: &WebView, proxy: EventLoopProxy<Cmd>, win_token: u64) {
    use webview2_com::FocusChangedEventHandler;
    let ctrl = wv.controller();
    let mut token: i64 = 0;
    unsafe {
        let _ = ctrl.add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                let _ = proxy.send_event(Cmd::ForWindow(
                    win_token,
                    Box::new(Cmd::CloseExtPopup),
                ));
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
fn attach_accelerators(wv: &WebView, proxy: EventLoopProxy<Cmd>, win_token: u64) {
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
                    0x52 if ctrl_down && shift_down && !alt_down => Some(Cmd::ReloadMode(1)), // Ctrl+Shift+R
                    0x74 if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Key("r".into())), // F5
                    0x53 if mod_only => Some(Cmd::SavePage),        // Ctrl+S
                    0x50 if mod_only => Some(Cmd::Print),           // Ctrl+P
                    0x46 if mod_only => Some(Cmd::Find),            // Ctrl+F
                    0x44 if mod_only => Some(Cmd::BookmarkAdd),     // Ctrl+D
                    0x44 if ctrl_down && shift_down && !alt_down => Some(Cmd::BookmarkAllTabs), // Ctrl+Shift+D
                    0x48 if mod_only => Some(Cmd::History),         // Ctrl+H
                    0x4A if mod_only => Some(Cmd::Downloads),       // Ctrl+J
                    0x4F if ctrl_down && shift_down && !alt_down => Some(Cmd::Bookmarks), // Ctrl+Shift+O
                    0x54 if ctrl_down && shift_down && !alt_down => Some(Cmd::Key("reopen".into())), // Ctrl+Shift+T
                    0x4E if mod_only => Some(Cmd::NewWindow),       // Ctrl+N
                    0x4E if ctrl_down && shift_down && !alt_down => Some(Cmd::Incognito), // Ctrl+Shift+N
                    0x41 if ctrl_down && shift_down && !alt_down => Some(Cmd::TabSearch), // Ctrl+Shift+A
                    0x4B if mod_only => Some(Cmd::CommandPalette), // Ctrl+K
                    0x42 if ctrl_down && shift_down && !alt_down => Some(Cmd::ToggleBookmarksBar), // Ctrl+Shift+B
                    0x09 if ctrl_down && !alt_down => Some(Cmd::Key(
                        if shift_down { "prev_tab" } else { "next_tab" }.into(),
                    )), // Ctrl(+Shift)+Tab
                    0x25 if alt_down && !ctrl_down => Some(Cmd::Key("back".into())), // Alt+Left
                    0x27 if alt_down && !ctrl_down => Some(Cmd::Key("forward".into())), // Alt+Right
                    0xA6 if !ctrl_down && !shift_down && !alt_down => {
                        Some(Cmd::Key("back".into()))
                    } // BrowserBack (mouse/media key)
                    0xA7 if !ctrl_down && !shift_down && !alt_down => {
                        Some(Cmd::Key("forward".into()))
                    } // BrowserForward (mouse/media key)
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
                    0x1B if shift_down && !ctrl_down && !alt_down => Some(Cmd::Tasks),   // Shift+Esc
                    0x31..=0x39 if mod_only => {
                        let digit = (vk - 0x30) as u8;
                        Some(Cmd::Key(format!("tab_{digit}")))
                    }
                    _ => None,
                };
                if let Some(c) = cmd {
                    let _ = args.SetHandled(true);
                    let _ = proxy.send_event(Cmd::ForWindow(win_token, Box::new(c)));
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

fn sanitize_favicon_uri(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() || t.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return String::new();
    }
    let low = t.to_ascii_lowercase();
    let ok_http = (low.starts_with("https://") || low.starts_with("http://")) && t.len() <= 1024;
    let ok_data = low.starts_with("data:image/") && t.len() <= 8192;
    if ok_http || ok_data {
        t.to_string()
    } else {
        String::new()
    }
}

#[cfg(target_os = "windows")]
fn attach_favicon_handler(wv: &WebView, tab_id: u64, proxy: EventLoopProxy<Cmd>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_15;
    use webview2_com::{FaviconChangedEventHandler, take_pwstr};
    use windows_core::{Interface, PWSTR};

    let Ok(core15) = wv.webview().cast::<ICoreWebView2_15>() else {
        return;
    };
    unsafe {
        let mut token: i64 = 0;
        let _ = core15.add_FaviconChanged(
            &FaviconChangedEventHandler::create(Box::new(move |wv_opt, _| {
                if let Some(c) = wv_opt.and_then(|c| c.cast::<ICoreWebView2_15>().ok()) {
                    let mut p = PWSTR::null();
                    if c.FaviconUri(&mut p).is_ok() {
                        let uri = sanitize_favicon_uri(&take_pwstr(p));
                        let _ = proxy.send_event(Cmd::FaviconChanged(tab_id, uri));
                    }
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
fn attach_status_bar(wv: &WebView, tab_id: u64, proxy: EventLoopProxy<Cmd>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_12;
    use webview2_com::{StatusBarTextChangedEventHandler, take_pwstr};
    use windows_core::{Interface, PWSTR};

    let Ok(core12) = wv.webview().cast::<ICoreWebView2_12>() else {
        return;
    };
    unsafe {
        let mut token: i64 = 0;
        let _ = core12.add_StatusBarTextChanged(
            &StatusBarTextChangedEventHandler::create(Box::new(move |wv_opt, _| {
                if let Some(c) = wv_opt.and_then(|c| c.cast::<ICoreWebView2_12>().ok()) {
                    let mut p = PWSTR::null();
                    if c.StatusBarText(&mut p).is_ok() {
                        let text = take_pwstr(p);
                        let text: String = text.chars().take(2048).collect();
                        let _ = proxy.send_event(Cmd::StatusTextChanged { id: tab_id, text });
                    }
                }
                Ok(())
            })),
            &mut token,
        );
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
        HistoryChangedEventHandler, IsDocumentPlayingAudioChangedEventHandler,
        IsMutedChangedEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
        ProcessFailedEventHandler, SourceChangedEventHandler, WindowCloseRequestedEventHandler,
        take_pwstr,
    };
    use windows_core::{BOOL, Interface, PWSTR};

    let core = wv.webview();
    let latest_nav_id = Arc::new(AtomicU64::new(0));
    let suppressed_nav_id = Arc::new(AtomicU64::new(0));
    let latest_start = latest_nav_id.clone();
    let suppressed_start = suppressed_nav_id.clone();

    unsafe {
        let mut t_close: i64 = 0;
        let px_close = proxy.clone();
        let _ = core.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                let _ = px_close.send_event(Cmd::CloseTab(tab_id));
                Ok(())
            })),
            &mut t_close,
        );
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
        let mut t_src: i64 = 0;
        let px_src = proxy.clone();
        let _ = core.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |wv_opt, args_opt| {
                let Some(c) = wv_opt else {
                    return Ok(());
                };
                let mut is_new_doc = BOOL::from(true);
                if let Some(args) = args_opt {
                    let _ = args.IsNewDocument(&mut is_new_doc);
                }
                let mut p = PWSTR::null();
                if c.Source(&mut p).is_err() {
                    return Ok(());
                }
                let raw = take_pwstr(p);
                let display = from_webview_url(&raw).unwrap_or(raw);
                if !display.is_empty() && (display != "about:blank" || !is_new_doc.as_bool()) {
                    let _ = px_src.send_event(Cmd::UrlChanged(tab_id, display));
                }
                Ok(())
            })),
            &mut t_src,
        );
        let mut t_hist: i64 = 0;
        let px_hist = proxy.clone();
        let _ = core.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |_, _| {
                let _ = px_hist.send_event(Cmd::HistoryStackChanged(tab_id));
                Ok(())
            })),
            &mut t_hist,
        );
        let mut t_fail: i64 = 0;
        let px_fail = proxy.clone();
        let _ = core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |wv_opt, args_opt| {
                let mut kind_val: i32 = 0;
                if let Some(args) = args_opt {
                    let mut k = Default::default();
                    if args.ProcessFailedKind(&mut k).is_ok() {
                        kind_val = k.0;
                    }
                }
                let uri = if let Some(c) = wv_opt {
                    let mut p = PWSTR::null();
                    if c.Source(&mut p).is_ok() {
                        let raw = take_pwstr(p);
                        from_webview_url(&raw).unwrap_or(raw)
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                if !uri.is_empty() && uri != "about:blank" {
                    let _ = px_fail.send_event(Cmd::NavigationFailed {
                        id: tab_id,
                        url: uri,
                        status: format!("Renderer process crashed (ERR_PROCESS_FAILED: {kind_val})"),
                    });
                }
                Ok(())
            })),
            &mut t_fail,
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
/// Chrome-branded context-menu items that WebView2's default menu omits.
///
/// WebView2 already renders Chromium's own context menu (so Back/Forward, Reload,
/// Save as, Print, View page source, Inspect, Copy link address, Save image as …
/// are covered natively). We keep that menu enabled and only append the items
/// Chrome ships on top of it, as recorded in `rea-notes/context-menu.md`:
/// "Open link in incognito window", "Search image with Google",
/// `Search Google for "<selection>"` and "Translate to Indonesian".
fn attach_context_menu(
    wv: &WebView,
    proxy: EventLoopProxy<Cmd>,
    language: Arc<Mutex<String>>,
    search_url: Arc<Mutex<String>>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT, ICoreWebView2_11,
        ICoreWebView2Environment9,
    };
    use webview2_com::{
        ContextMenuRequestedEventHandler, CustomItemSelectedEventHandler, take_pwstr,
    };
    use windows_core::{BOOL, HSTRING, Interface, PWSTR};

    let core = wv.webview();
    let env = wv.environment();
    let px = proxy.clone();
    unsafe {
        let Ok(core11) = core.cast::<ICoreWebView2_11>() else {
            return;
        };
        let Ok(env9) = env.cast::<ICoreWebView2Environment9>() else {
            return;
        };
        let mut token: i64 = 0;
        let _ = core11.add_ContextMenuRequested(
            &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let target = args.ContextMenuTarget()?;
                let items = args.MenuItems()?;

                let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
                let _ = target.Kind(&mut kind);
                let mut has_link = BOOL::default();
                let _ = target.HasLinkUri(&mut has_link);
                let read = |f: &dyn Fn(*mut PWSTR) -> windows_core::Result<()>| {
                    let mut p = PWSTR::null();
                    if f(&mut p).is_err() {
                        return String::new();
                    }
                    take_pwstr(p)
                };
                let link = if has_link.as_bool() {
                    read(&|p| target.LinkUri(p))
                } else {
                    String::new()
                };
                let src = if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE {
                    read(&|p| target.SourceUri(p))
                } else {
                    String::new()
                };
                let sel = if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT {
                    read(&|p| target.SelectionText(p))
                } else {
                    String::new()
                };
                let page = read(&|p| target.PageUri(p));

                let mut pending: Vec<(String, Cmd)> = Vec::new();
                if !link.is_empty() {
                    pending.push((
                        "Open link in incognito window".into(),
                        Cmd::OpenUrlIncognito(link.clone()),
                    ));
                }
                if !src.is_empty() {
                    pending.push((
                        "Search image with Google".into(),
                        Cmd::OpenUrlNewTab(lens_url(&src)),
                    ));
                }
                if !sel.trim().is_empty() {
                    let search_tmpl = search_url
                        .lock()
                        .map(|s| s.clone())
                        .unwrap_or_else(|_| "https://www.google.com/search?q={}".into());
                    let eng = search_engine_name(&search_tmpl);
                    pending.push((
                        format!("Search {eng} for \"{}\"", trunc_label(&sel, 32)),
                        Cmd::OpenUrlNewTab(search_url_with(&search_tmpl, &sel)),
                    ));
                }
                let page_web = page.starts_with("http://") || page.starts_with("https://");
                if page_web {
                    let lang = language
                        .lock()
                        .map(|s| s.clone())
                        .unwrap_or_else(|_| "en-US".into());
                    pending.push((
                        translate_label(&lang),
                        Cmd::OpenUrlNewTab(translate_url_to(&page, &lang)),
                    ));
                }
                if pending.is_empty() {
                    return Ok(());
                }

                let mut count = 0u32;
                let _ = items.Count(&mut count);
                if let Ok(sep) = env9.CreateContextMenuItem(
                    &HSTRING::from(""),
                    None,
                    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
                ) {
                    let _ = items.InsertValueAtIndex(count, &sep);
                    count += 1;
                }
                for (label, cmd) in pending {
                    let Ok(item) = env9.CreateContextMenuItem(
                        &HSTRING::from(label.as_str()),
                        None,
                        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                    ) else {
                        continue;
                    };
                    let p = px.clone();
                    let mut t: i64 = 0;
                    let _ = item.add_CustomItemSelected(
                        &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                            let _ = p.send_event(cmd.clone());
                            Ok(())
                        })),
                        &mut t,
                    );
                    let _ = items.InsertValueAtIndex(count, &item);
                    count += 1;
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
fn attach_download_tracker(
    wv: &WebView,
    pending_by_path: Arc<Mutex<HashMap<String, u64>>>,
    pending_by_url: Arc<Mutex<HashMap<String, VecDeque<u64>>>>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, ICoreWebView2_4,
    };
    use webview2_com::{
        BytesReceivedChangedEventHandler, DownloadStartingEventHandler, take_pwstr,
    };
    use windows_core::{Interface, PWSTR};

    let Ok(wv4) = wv.webview().cast::<ICoreWebView2_4>() else {
        return;
    };
    unsafe {
        let mut token: i64 = 0;
        let _ = wv4.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else {
                    return Ok(());
                };
                let op = args.DownloadOperation()?;
                let result_path = {
                    let mut p = PWSTR::null();
                    if args.ResultFilePath(&mut p).is_ok() {
                        take_pwstr(p)
                    } else {
                        String::new()
                    }
                };
                let uri = {
                    let mut p = PWSTR::null();
                    if op.Uri(&mut p).is_ok() {
                        take_pwstr(p)
                    } else {
                        String::new()
                    }
                };
                let by_path = pending_by_path
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&result_path).copied());
                let dl_id = by_path.or_else(|| {
                    pending_by_url
                        .lock()
                        .ok()
                        .and_then(|m| m.get(&uri).and_then(|q| q.back().copied()))
                });
                let Some(dl_id) = dl_id else {
                    return Ok(());
                };
                LIVE_DOWNLOADS.with(|m| {
                    m.borrow_mut().insert(dl_id, op.clone());
                });

                let mut init_total: i64 = 0;
                let _ = op.TotalBytesToReceive(&mut init_total);
                let total_init = init_total.max(0) as u64;
                if total_init > 0 {
                    let _ = proxy.send_event(Cmd::DownloadProgress {
                        id: dl_id,
                        received: 0,
                        total: total_init,
                        paused: false,
                        speed_bps: 0,
                    });
                }

                let px = proxy.clone();
                let last_tick = RefCell::new((0u64, Instant::now()));
                let mut t_bytes: i64 = 0;
                let _ = op.add_BytesReceivedChanged(
                    &BytesReceivedChangedEventHandler::create(Box::new(move |op_opt, _| {
                        let Some(op) = op_opt else {
                            return Ok(());
                        };
                        let mut recv: i64 = 0;
                        let mut tot: i64 = 0;
                        let _ = op.BytesReceived(&mut recv);
                        let _ = op.TotalBytesToReceive(&mut tot);
                        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                        let _ = op.State(&mut state);
                        let recv_u = recv.max(0) as u64;
                        let tot_u = tot.max(0) as u64;
                        let now = Instant::now();
                        let mut guard = last_tick.borrow_mut();
                        let elapsed = now.duration_since(guard.1).as_secs_f64();
                        if elapsed >= 0.18 || (tot_u > 0 && recv_u >= tot_u) {
                            let delta = recv_u.saturating_sub(guard.0);
                            let speed_bps = if elapsed > 0.05 {
                                (delta as f64 / elapsed) as u64
                            } else {
                                0
                            };
                            *guard = (recv_u, now);
                            let _ = px.send_event(Cmd::DownloadProgress {
                                id: dl_id,
                                received: recv_u,
                                total: tot_u,
                                paused: state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
                                speed_bps,
                            });
                        }
                        Ok(())
                    })),
                    &mut t_bytes,
                );
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
#[allow(clippy::too_many_arguments)]
fn attach_subresource_adblock(
    wv: &WebView,
    tab_id: u64,
    adblock_flag: Arc<AtomicBool>,
    gpc_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    filter_engine: Arc<RwLock<FilterEngine>>,
    tab_host: Arc<Mutex<String>>,
    blocked_count: Arc<AtomicUsize>,
    blocked_domains: Arc<Mutex<HashMap<String, usize>>>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, ICoreWebView2_2, ICoreWebView2_22,
    };
    use webview2_com::{DOMContentLoadedEventHandler, WebResourceRequestedEventHandler, take_pwstr};
    use windows_core::{HSTRING, Interface, PWSTR};

    let core = wv.webview();
    let env = wv.environment();
    unsafe {
        if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
            let ad_flag_dom = adblock_flag.clone();
            let gpc_dom = gpc_flag.clone();
            let ad_ex_dom = adblock_exceptions.clone();
            let host_dom = tab_host.clone();
            let mut dom_tok: i64 = 0;
            let _ = core2.add_DOMContentLoaded(
                &DOMContentLoadedEventHandler::create(Box::new(move |wv_opt, _| {
                    let Some(c) = wv_opt else {
                        return Ok(());
                    };
                    if gpc_dom.load(Ordering::Relaxed) {
                        let gpc_s = HSTRING::from(GPC_JS);
                        let _ = c.ExecuteScript(&gpc_s, None);
                    }
                    if !ad_flag_dom.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    let page_host = host_dom.lock().map(|h| h.clone()).unwrap_or_default();
                    let paused = !page_host.is_empty()
                        && ad_ex_dom
                            .lock()
                            .map(|ex| host_is_whitelisted(&page_host, &ex))
                            .unwrap_or(false);
                    if !paused {
                        let script = HSTRING::from(COSMETIC_JS);
                        let _ = c.ExecuteScript(&script, None);
                    }
                    Ok(())
                })),
                &mut dom_tok,
            );
        }
        let core22 = core.cast::<ICoreWebView2_22>().ok();
        let add_filter = |pat: &str| {
            let hs = HSTRING::from(pat);
            if let Some(c22) = &core22 {
                let _ = c22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                    &hs,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                );
            } else {
                let _ = core.AddWebResourceRequestedFilter(&hs, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
            }
        };
        add_filter("https://rustchrome.localhost/*");
        add_filter("*://*/*");

        let mut token: i64 = 0;
        let status = HSTRING::from("Blocked");
        let headers = HSTRING::from("Content-Type: text/plain");
        let gpc_name = HSTRING::from("Sec-GPC");
        let gpc_val = HSTRING::from("1");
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
                if is_internal_webview_url(&uri)
                    || uri.to_ascii_lowercase().starts_with("chrome-extension://")
                {
                    return Ok(());
                }
                if gpc_flag.load(Ordering::Relaxed)
                    && let Some(_host) = fast_http_host(&uri)
                    && let Ok(hdrs) = req.Headers()
                {
                    let _ = hdrs.SetHeader(&gpc_name, &gpc_val);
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
                if let Some(matched) = filter_engine
                    .read()
                    .ok()
                    .and_then(|fe| fe.match_subresource(&uri))
                {
                    if let Ok(resp) = env.CreateWebResourceResponse(None, 403, &status, &headers) {
                        let _ = args.SetResponse(&resp);
                    }
                    if let Ok(mut bd) = blocked_domains.lock()
                        && (bd.contains_key(&matched) || bd.len() < 200)
                    {
                        *bd.entry(matched).or_insert(0) += 1;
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

    let profile_for_reinstall = profile7.clone();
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
            let mut matched_ids = HashSet::new();
            let mut matched_paths = HashSet::new();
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
                    updated.id = id.clone();
                    if !updated.path.is_empty()
                        && let Ok(info) = inspect_extension_dir(Path::new(&updated.path))
                    {
                        updated.name = info.name;
                        updated.version = info.version;
                        updated.description = info.description;
                        updated.manifest_version = info.manifest_version;
                        updated.popup_path = info.popup_path;
                        updated.options_path = info.options_path;
                        updated.ram_impact = info.ram_impact;
                    } else if !name.is_empty() && updated.name.starts_with("__MSG_") {
                        updated.name = name;
                    }
                    if updated.ram_impact.is_empty() {
                        updated.ram_impact = "background".into();
                    }
                    updated.enabled = enabled;
                    matched_ids.insert(updated.id.clone());
                    if !updated.path.is_empty() {
                        matched_paths.insert(updated.path.clone());
                    }
                    out.push(updated);
                } else {
                    matched_ids.insert(id.clone());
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
                        source: None,
                        chrome_id: None,
                        ram_impact: "background".into(),
                    });
                }
            }
            let _ = proxy.send_event(Cmd::ExtensionsSynced(out));
            for r in &saved {
                if !r.path.is_empty()
                    && !matched_ids.contains(&r.id)
                    && !matched_paths.contains(&r.path)
                    && let Ok(info) = inspect_extension_dir(Path::new(&r.path))
                {
                    let meta = r
                        .chrome_id
                        .clone()
                        .map(|cid| (cid, r.source.clone().unwrap_or_default()));
                    install_webview_extension_on_profile(
                        &profile_for_reinstall,
                        Path::new(&r.path),
                        info,
                        meta,
                        Some(r.enabled),
                        None,
                        proxy.clone(),
                    );
                }
            }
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
    sync_profile_extensions_list(profile7.clone(), saved.to_vec(), proxy.clone());

    let ext_root = extensions_dir_for(profile_name);
    if let Ok(entries) = std::fs::read_dir(&ext_root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if let Some(root) = resolve_extension_root(&dir)
                && let Ok(info) = inspect_extension_dir(&root)
            {
                let canon = clean_local_path(&root.canonicalize().unwrap_or(root));
                let _ = ensure_staged_action_hook(&canon);
                let canon_str = canon.to_string_lossy().to_string();
                let known = saved.iter().any(|r| r.path == canon_str);
                if !known {
                    install_webview_extension_on_profile(
                        &profile7,
                        &canon,
                        info,
                        None,
                        None,
                        None,
                        proxy.clone(),
                    );
                }
            }
        }
    }
}

struct ChromeSyncProgress {
    remaining: AtomicUsize,
    loaded: AtomicUsize,
    failed: AtomicUsize,
    already_ok: usize,
}

impl ChromeSyncProgress {
    fn finish_one(&self, ok: bool, proxy: &EventLoopProxy<Cmd>) {
        if ok {
            self.loaded.fetch_add(1, Ordering::Relaxed);
        } else {
            self.failed.fetch_add(1, Ordering::Relaxed);
        }
        if self.remaining.fetch_sub(1, Ordering::AcqRel) == 1 {
            let loaded = self.loaded.load(Ordering::Relaxed);
            let failed = self.failed.load(Ordering::Relaxed);
            let mut msg = format!("Synced {loaded} Chrome extension(s)");
            if self.already_ok > 0 {
                msg.push_str(&format!(", {} already up to date", self.already_ok));
            }
            if failed > 0 {
                msg.push_str(&format!(" ({failed} unsupported/failed)"));
            }
            let _ = proxy.send_event(Cmd::ExtensionStatus(msg));
        }
    }
}

#[cfg(target_os = "windows")]
fn install_webview_extension(
    wv: &WebView,
    dir: &Path,
    info: crate::extensions::ManifestInfo,
    chrome_meta: Option<(String, String)>,
    batch: Option<Arc<ChromeSyncProgress>>,
    proxy: EventLoopProxy<Cmd>,
) {
    let Some(profile7) = profile7_of(wv) else {
        if let Some(b) = &batch {
            b.finish_one(false, &proxy);
        } else {
            let _ = proxy.send_event(Cmd::ExtensionStatus(
                "WebView2 Runtime 120+ is required for Chrome extensions.".into(),
            ));
        }
        return;
    };
    install_webview_extension_on_profile(
        &profile7,
        dir,
        info,
        chrome_meta,
        None,
        batch,
        proxy,
    );
}

#[cfg(target_os = "windows")]
fn install_webview_extension_on_profile(
    profile7: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Profile7,
    dir: &Path,
    info: crate::extensions::ManifestInfo,
    chrome_meta: Option<(String, String)>,
    initial_enabled: Option<bool>,
    batch: Option<Arc<ChromeSyncProgress>>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::{
        BrowserExtensionEnableCompletedHandler, ProfileAddBrowserExtensionCompletedHandler,
        take_pwstr,
    };
    use windows_core::{BOOL, HSTRING, PWSTR};

    let clean_dir = clean_local_path(dir);
    let path_str = clean_dir.to_string_lossy().to_string();
    let hs = HSTRING::from(clean_dir.as_path());
    let px_err = proxy.clone();
    let batch_err = batch.clone();
    let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |err, ext_opt| {
        if let Err(e) = err {
            if let Some(b) = &batch {
                b.finish_one(false, &proxy);
            } else {
                let _ = proxy.send_event(Cmd::ExtensionStatus(format!(
                    "Failed to load extension: {e}"
                )));
            }
            return Ok(());
        }
        let Some(ext) = ext_opt else {
            if let Some(b) = &batch {
                b.finish_one(false, &proxy);
            } else {
                let _ = proxy.send_event(Cmd::ExtensionStatus(
                    "WebView2 did not return an extension instance.".into(),
                ));
            }
            return Ok(());
        };
        unsafe {
            let mut id_p = PWSTR::null();
            let _ = ext.Id(&mut id_p);
            let id = take_pwstr(id_p);
            let mut en = BOOL::default();
            let _ = ext.IsEnabled(&mut en);
            let (chrome_id, source) = match &chrome_meta {
                Some((cid, src)) => (Some(cid.clone()), Some(src.clone())),
                None => (None, None),
            };
            let current_enabled = en.as_bool();
            let target_enabled = initial_enabled.unwrap_or(current_enabled);
            let mut record = ExtensionRecord {
                id,
                name: info.name.clone(),
                version: info.version.clone(),
                description: info.description.clone(),
                manifest_version: info.manifest_version,
                path: path_str.clone(),
                popup_path: info.popup_path.clone(),
                options_path: info.options_path.clone(),
                enabled: current_enabled,
                source,
                chrome_id,
                ram_impact: info.ram_impact.clone(),
            };
            if target_enabled != current_enabled {
                record.enabled = target_enabled;
                let px_done = proxy.clone();
                let b_done = batch.clone();
                let rec_done = record.clone();
                let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                    let _ = px_done.send_event(Cmd::ExtensionInstalled(rec_done.clone()));
                    if let Some(b) = &b_done {
                        b.finish_one(true, &px_done);
                    }
                    Ok(())
                }));
                let _ = ext.Enable(target_enabled, &done);
            } else {
                let _ = proxy.send_event(Cmd::ExtensionInstalled(record));
                if let Some(b) = &batch {
                    b.finish_one(true, &proxy);
                } else {
                    let _ = proxy.send_event(Cmd::ExtensionStatus(format!(
                        "Loaded '{}' (v{})",
                        info.name, info.version
                    )));
                }
            }
        }
        Ok(())
    }));
    unsafe {
        if let Err(e) = profile7.AddBrowserExtension(&hs, &handler) {
            if let Some(b) = &batch_err {
                b.finish_one(false, &px_err);
            } else {
                let _ = px_err.send_event(Cmd::ExtensionStatus(format!(
                    "Failed to register extension: {e}"
                )));
            }
        }
    }
}

fn extract_zip_into_dir(zip_src: &Path, dest: &Path) -> Result<std::path::PathBuf, String> {
    if std::fs::create_dir_all(dest).is_err() {
        return Err("Failed to create extension directory.".into());
    }
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-STA",
        "-Command",
        "Expand-Archive -LiteralPath $env:RC_ZIP_SRC -DestinationPath $env:RC_ZIP_DST -Force",
    ])
    .env("RC_ZIP_SRC", zip_src)
    .env("RC_ZIP_DST", dest);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    match cmd.output() {
        Ok(o) if o.status.success() => {
            if let Some(root) = resolve_extension_root(dest) {
                let clean = clean_local_path(&root);
                let _ = ensure_staged_action_hook(&clean);
                Ok(clean)
            } else {
                let _ = std::fs::remove_dir_all(dest);
                Err("Archive does not contain manifest.json.".into())
            }
        }
        _ => {
            let _ = std::fs::remove_dir_all(dest);
            Err("Failed to extract extension archive.".into())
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
    let mut targets = HashSet::new();
    targets.insert(ext_id);
    toggle_webview_extensions_batch(wv, targets, enabled, saved, None, proxy);
}

#[cfg(target_os = "windows")]
fn toggle_webview_extensions_batch(
    wv: &WebView,
    targets: HashSet<String>,
    enabled: bool,
    saved: Vec<ExtensionRecord>,
    done_status: Option<String>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::{
        BrowserExtensionEnableCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
        take_pwstr,
    };
    use windows_core::PWSTR;

    if targets.is_empty() {
        return;
    }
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
            let mut matched = Vec::new();
            for i in 0..count {
                let Ok(ext) = list.GetValueAtIndex(i) else {
                    continue;
                };
                let mut id_p = PWSTR::null();
                let _ = ext.Id(&mut id_p);
                let id = take_pwstr(id_p);
                if targets.contains(&id) {
                    matched.push(ext);
                }
            }
            if matched.is_empty() {
                return Ok(());
            }
            let remaining = Arc::new(AtomicUsize::new(matched.len()));
            for ext in matched {
                let p_sync = profile_for_sync.clone();
                let s_clone = saved.clone();
                let px = proxy.clone();
                let rem = remaining.clone();
                let msg = done_status.clone();
                let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                    if rem.fetch_sub(1, Ordering::AcqRel) == 1 {
                        if let Some(m) = msg.clone() {
                            let _ = px.send_event(Cmd::ExtensionStatus(m));
                        }
                        sync_profile_extensions_list(p_sync.clone(), s_clone.clone(), px.clone());
                    }
                    Ok(())
                }));
                let _ = ext.Enable(enabled, &done);
            }
        }
        Ok(())
    }));
    unsafe {
        let _ = profile7.GetBrowserExtensions(&handler);
    }
}

fn pick_windows_path(
    script: &'static str,
    proxy: EventLoopProxy<Cmd>,
    make_cmd: fn(Option<String>) -> Cmd,
) {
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
        let _ = proxy.send_event(make_cmd(picked));
    });
}

fn pick_save_file_sync(default_path: &Path) -> Option<std::path::PathBuf> {
    let dir = default_path
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let file = default_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("download")
        .to_string();
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-STA",
        "-Command",
        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.SaveFileDialog; if ($env:RC_SAVE_DIR) { $d.InitialDirectory = $env:RC_SAVE_DIR }; if ($env:RC_SAVE_NAME) { $d.FileName = $env:RC_SAVE_NAME }; $d.Title = 'Save As'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.FileName }",
    ]);
    cmd.env("RC_SAVE_DIR", dir);
    cmd.env("RC_SAVE_NAME", file);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if picked.is_empty() {
        None
    } else {
        Some(std::path::PathBuf::from(picked))
    }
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

#[cfg(target_os = "windows")]
fn permission_kind_from_str(
    kind: &str,
) -> Option<webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PERMISSION_KIND> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND_CAMERA, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
    };
    match kind {
        "location" => Some(COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION),
        "camera" => Some(COREWEBVIEW2_PERMISSION_KIND_CAMERA),
        "microphone" => Some(COREWEBVIEW2_PERMISSION_KIND_MICROPHONE),
        "notifications" => Some(COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS),
        "clipboard" => Some(COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ),
        "sensors" => Some(COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn attach_permission_handler(
    wv: &WebView,
    site_permissions: Arc<Mutex<HashMap<String, SitePermissions>>>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE, COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        COREWEBVIEW2_PERMISSION_STATE_DEFAULT, COREWEBVIEW2_PERMISSION_STATE_DENY,
        ICoreWebView2PermissionRequestedEventArgs3,
    };
    use webview2_com::{PermissionRequestedEventHandler, take_pwstr};
    use windows_core::{Interface, PWSTR};

    let core = wv.webview();
    unsafe {
        let mut token: i64 = 0;
        let _ = core.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                if args.PermissionKind(&mut kind).is_err() {
                    return Ok(());
                }
                let kind_key = match kind {
                    k if k == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "location",
                    k if k == COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
                    k if k == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
                    k if k == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
                    k if k == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
                    k if k == COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "sensors",
                    _ => return Ok(()),
                };
                let uri = {
                    let mut p = PWSTR::null();
                    if args.Uri(&mut p).is_err() {
                        return Ok(());
                    }
                    take_pwstr(p)
                };
                let Some(host) = normalize_permission_host(&uri) else {
                    return Ok(());
                };
                let perm = site_permissions
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&host).copied())
                    .unwrap_or_default()
                    .get(kind_key);
                if let Ok(a3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                    let _ = a3.SetSavesInProfile(false);
                }
                let wv_state = match perm {
                    PermissionState::Allow => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                    PermissionState::Block => COREWEBVIEW2_PERMISSION_STATE_DENY,
                    PermissionState::Ask => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
                };
                let _ = args.SetState(wv_state);
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
fn apply_webview_permission(wv: &WebView, host: &str, kind: &str, state: PermissionState) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
        COREWEBVIEW2_PERMISSION_STATE_DENY, ICoreWebView2Profile4, ICoreWebView2_13,
    };
    use webview2_com::SetPermissionStateCompletedHandler;
    use windows_core::{HSTRING, Interface};

    let Some(wv_kind) = permission_kind_from_str(kind) else {
        return;
    };
    let wv_state = match state {
        PermissionState::Allow => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        PermissionState::Block => COREWEBVIEW2_PERMISSION_STATE_DENY,
        PermissionState::Ask => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
    };
    let core = wv.webview();
    unsafe {
        if let Ok(core13) = core.cast::<ICoreWebView2_13>()
            && let Ok(prof) = core13.Profile()
            && let Ok(p4) = prof.cast::<ICoreWebView2Profile4>()
        {
            for scheme in ["https", "http"] {
                let origin = HSTRING::from(format!("{scheme}://{host}"));
                let _ = p4.SetPermissionState(
                    wv_kind,
                    &origin,
                    wv_state,
                    &SetPermissionStateCompletedHandler::create(Box::new(|_| Ok(()))),
                );
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn clear_webview_browsing_data(
    wv: &WebView,
    range: &str,
    history: bool,
    cookies: bool,
    cache: bool,
) {
    use webview2_com::ClearBrowsingDataCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_BROWSING_DATA_KINDS, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
        COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
        COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE, COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
        COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, ICoreWebView2Profile2, ICoreWebView2_13,
    };
    use windows_core::Interface;

    let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
    if history {
        kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY;
    }
    if cookies {
        kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES
            | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE
            | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE;
    }
    if cache {
        kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE
            | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE;
    }
    if kinds.0 == 0 {
        return;
    }
    let core = wv.webview();
    unsafe {
        if let Ok(core13) = core.cast::<ICoreWebView2_13>()
            && let Ok(prof) = core13.Profile()
            && let Ok(p2) = prof.cast::<ICoreWebView2Profile2>()
        {
            let now = unix_now_secs();
            let handler = ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(())));
            if let Some(cutoff) = clear_range_cutoff_secs(range, now) {
                let _ = p2.ClearBrowsingDataInTimeRange(
                    kinds,
                    cutoff as f64,
                    (now + 60) as f64,
                    &handler,
                );
            } else {
                let _ = p2.ClearBrowsingData(kinds, &handler);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn clear_cookies_for_host(wv: &WebView, host: &str) {
    use webview2_com::GetCookiesCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows_core::{HSTRING, Interface};

    let core = wv.webview();
    let Ok(c2) = core.cast::<ICoreWebView2_2>() else {
        return;
    };
    let Ok(cm) = (unsafe { c2.CookieManager() }) else {
        return;
    };
    for scheme in ["https", "http"] {
        let uri = HSTRING::from(format!("{scheme}://{host}"));
        let cm_clone = cm.clone();
        unsafe {
            let _ = cm.GetCookies(
                &uri,
                &GetCookiesCompletedHandler::create(Box::new(move |res, list_opt| {
                    if res.is_ok()
                        && let Some(list) = list_opt
                    {
                        let mut count = 0u32;
                        if list.Count(&mut count).is_ok() {
                            for idx in 0..count {
                                if let Ok(cookie) = list.GetValueAtIndex(idx) {
                                    let _ = cm_clone.DeleteCookie(&cookie);
                                }
                            }
                        }
                    }
                    Ok(())
                })),
            );
        }
    }
}

#[cfg(target_os = "windows")]
fn attach_ui_clipboard_permission(ui: &WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
        COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DENY,
    };
    use webview2_com::PermissionRequestedEventHandler;

    let core = ui.webview();
    let mut token: i64 = 0;
    unsafe {
        let _ = core.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                if args.PermissionKind(&mut kind).is_ok() {
                    let state = if kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ {
                        COREWEBVIEW2_PERMISSION_STATE_ALLOW
                    } else {
                        COREWEBVIEW2_PERMISSION_STATE_DENY
                    };
                    let _ = args.SetState(state);
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

#[cfg(target_os = "windows")]
fn read_clipboard_text_win32() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT_U32: u32 = 13;
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT_U32).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let ptr = GlobalLock(hglobal) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 8192 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

fn sync_webview_doh_local_state(user_data_dir: &Path, enabled: bool, provider: &str) {
    let eb_dir = user_data_dir.join("EBWebView");
    if std::fs::create_dir_all(&eb_dir).is_err() {
        return;
    }
    let state_path = eb_dir.join("Local State");
    let mut root: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&state_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let (mode, tmpl) = doh_mode_and_template(enabled, provider);
    let doh_obj = if tmpl.is_empty() {
        serde_json::json!({ "mode": mode })
    } else {
        serde_json::json!({ "mode": mode, "templates": tmpl })
    };
    root.insert("dns_over_https".into(), doh_obj);
    if let Ok(serialized) = serde_json::to_string(&serde_json::Value::Object(root)) {
        let tmp = eb_dir.join("Local State.tmp");
        if std::fs::write(&tmp, serialized.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &state_path).or_else(|_| {
                let _ = std::fs::copy(&tmp, &state_path);
                std::fs::remove_file(&tmp)
            });
        }
    }
}

fn load_window_icon() -> Option<Icon> {
    const ICON_RGBA: &[u8] = include_bytes!("../assets/rust-chrome-64.rgba");
    Icon::from_rgba(ICON_RGBA.to_vec(), 64, 64).ok()
}

pub fn create_desktop_shortcut_for_exe(exe_path: &Path) -> Result<std::path::PathBuf, String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = exe_path;
        Err("Desktop shortcuts are only supported on Windows".into())
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let target = exe_path.to_string_lossy().to_string();
        let work_dir = exe_path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let script = concat!(
            "$d=[Environment]::GetFolderPath('Desktop');",
            "$lnk=Join-Path $d 'rust-chrome.lnk';",
            "$ws=New-Object -ComObject WScript.Shell;",
            "$s=$ws.CreateShortcut($lnk);",
            "$s.TargetPath=$env:RC_SC_TARGET;",
            "$s.WorkingDirectory=$env:RC_SC_DIR;",
            "$s.IconLocation=($env:RC_SC_TARGET + ',0');",
            "$s.Description='rust-chrome Desktop Browser';",
            "$s.Save();",
            "Write-Output $lnk"
        );
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
            .env("RC_SC_TARGET", &target)
            .env("RC_SC_DIR", &work_dir)
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|e| format!("Failed to invoke PowerShell: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "PowerShell shortcut script failed".into()
            } else {
                err
            });
        }
        let lnk = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if lnk.is_empty() {
            return Err("Desktop shortcut path missing".into());
        }
        Ok(std::path::PathBuf::from(lnk))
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
