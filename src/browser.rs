use std::cell::{Cell, RefCell};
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
#[cfg(target_os = "windows")]
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{CursorIcon, Fullscreen, Icon, ResizeDirection, Theme as WinitTheme, Window, WindowId};
use wry::dpi::{LogicalPosition, LogicalSize as WrySize};
use wry::http::Request as HttpRequest;
#[cfg(target_os = "windows")]
use wry::{WebViewBuilderExtWindows, WebViewExtWindows};
use wry::{PageLoadEvent, Rect, Theme as WryTheme, WebContext, WebView, WebViewBuilder};

use crate::adblock::{
    COOKIE_BANNER_COSMETIC_JS, COSMETIC_JS, FilterEngine, GPC_JS, fast_http_host,
    host_is_whitelisted,
};
use crate::chrome_sync::discover_chrome_data;
use crate::cmd::{
    Cmd, PreparedChromeExt, dispatch_content, dispatch_ext_popup, dispatch_ui_for_window,
    trusted_extension_id,
};
use crate::extensions::{
    ChromeProfileInfo, ExtensionRecord, chrome_web_store_crx_url, clean_local_path,
    discover_chrome_extensions, ensure_staged_action_hook, extension_page_url,
    inspect_extension_dir, list_chrome_profiles, load_ext_storage,
    parse_chrome_store_extension_id, read_extension_manifest_json, resolve_extension_root,
    save_ext_storage, stage_chrome_extension_copy, write_crx_as_zip,
};
use crate::pages::{
    ErrorEntry, HTTP_WARN_JS, InternalState, ReaderArticle, TaskTabEntry, WarningEntry,
    find_bar_js, from_webview_url, handle_protocol_request, initial_builder_url,
    is_internal_webview_url, resolve_ntp_tiles, to_webview_url,
};
#[cfg(not(target_os = "windows"))]
use crate::pages::HOTKEY_JS;
use crate::passwords::{
    ADDR_DETECT_JS, PW_CAPTURE_JS, PendingPasswordSave, SavedCredential, ScannedCsvInfo,
    build_address_autofill_script, build_origin_autofill_script, canonical_credential_origin,
    display_site_name, export_chrome_passwords_csv, import_chrome_csv_into, is_autofillable_origin,
    load_vault, save_vault, scan_downloads_for_chrome_csv, upsert_credential,
};
use crate::qr::qr_svg;
use crate::security::{
    Sec, TRANSLATE_LANGUAGES, assess, build_text_fragment_url, encode_query, host_of, is_nav_url,
    lens_url, normalize_with, omnibox_rank, safe_title, sanitize_bookmark_url, sanitize_home_url,
    sanitize_search_url, search_engine_name, search_url_with, strip_tracking_params, threat,
    translate_label, translate_url_to, trunc_label, unwrap_translate_original_url,
};
use crate::storage::{
    Bookmark, CUSTOMIZABLE_SHORTCUTS, ClosedGroup, DownloadEntry, DownloadStatus, FilterListEntry,
    HistoryEntry, MAX_ADDRESSES, MAX_CLOSED_TABS, MAX_DOWNLOADS, MAX_PROFILES, MAX_SAVED_GROUPS,
    MAX_SESSION_TABS, MAX_WORKSPACES, NtpShortcut, PermissionState, Profile, ProfilePickerPrefs,
    ReadingListItem, ReorderableTab, SavedAddress, SavedTabGroup, SessionState, SessionTab,
    Settings, SitePermissions, StartupMode, TAB_GROUP_COLORS, TabGroup, WorkspaceEntry,
    add_site_search_entry, base_dir, clamp_zoom, clear_range_cutoff_secs, data_dir_for,
    doh_mode_and_template, ensure_default_workspace, export_netscape_bookmarks_html,
    extensions_dir_for, filters_dir_for, history_day_bucket_with_offset, is_dangerous_download,
    is_restorable_closed_url, legacy_history_file, load_json,
    load_profile_json, normalize_loaded_downloads, normalize_permission_host,
    normalize_top_site_host, normalize_zoom_host, parse_netscape_bookmarks_html,
    prune_history_for_range, reorder_tab, reset_settings_preserving_personal,
    resolve_site_search_query, sanitize_bookmark_folder, sanitize_cookie_mode,
    sanitize_doh_provider, sanitize_filter_filename, sanitize_font_family, sanitize_font_size,
    sanitize_language, sanitize_min_font_size, sanitize_name, sanitize_shortcut_combo,
    sanitize_side_panel_tab, sanitize_site_keyword, sanitize_sleep_timeout,
    sanitize_workspace_name, save_json, save_profile_json, tab_eligible_for_auto_sleep,
    unique_download_path, unix_now_secs, upgrade_http_if_https_first, upsert_reading_list,
};
use crate::win_integration::{
    LaunchOptions, TaskbarProgress, compute_download_taskbar_state, query_default_browser_status,
    register_default_browser_protocol, update_jump_list,
};
use crate::theme::{
    THEME_PRESETS, ThemePalette, compute_palette, sanitize_part_color, sanitize_theme_color,
    sanitize_theme_name,
};
use crate::ui::{side_panel_html, sidebar_html, ui_html};

const CHROME_H: f64 = 84.0;
const NAV_H: f64 = 46.0;
const APP_BAR_H: f64 = 38.0;
const BM_BAR_H: f64 = 32.0;
const SIDEBAR_W_EXPANDED: f64 = 244.0;
const SIDEBAR_W_COLLAPSED: f64 = 56.0;
const SIDE_PANEL_W: f64 = 328.0;
const MAX_BOOKMARKS: usize = 500;

#[derive(Default, Clone)]
struct TabMediaInfo {
    has_media: bool,
    playing: bool,
    has_video: bool,
    in_pip: bool,
    title: String,
    artist: String,
    duration: f64,
    current_time: f64,
}

struct Tab {
    id: u64,
    title: String,
    url: String,
    favicon: String,
    pinned: bool,
    loading: bool,
    audible: bool,
    muted: bool,
    media: TabMediaInfo,
    mem_kb: Option<u64>,
    ad_blocked: Arc<AtomicUsize>,
    ad_paused: Arc<AtomicBool>,
    images_blocked: Arc<AtomicBool>,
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
    applied_zoom: f64,
    preview_data_url: Option<String>,
    preview_captured_at: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
struct WindowScreenBounds {
    token: u64,
    incognito: bool,
    guest: bool,
    app_mode: bool,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn find_target_window_at(
    windows: &[WindowScreenBounds],
    src_token: u64,
    src_inco: bool,
    src_guest: bool,
    sx: f64,
    sy: f64,
) -> Option<u64> {
    let pad = 16.0;
    windows
        .iter()
        .rev()
        .find(|w| {
            w.token != src_token
                && !w.app_mode
                && w.incognito == src_inco
                && w.guest == src_guest
                && sx >= w.x - pad
                && sx <= w.x + w.w + pad
                && sy >= w.y - pad
                && sy <= w.y + w.h + pad
        })
        .map(|w| w.token)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum CalcTok {
    Num(f64),
    Ident(&'static str),
    Plus,
    Minus,
    Mul,
    Div,
    Mod,
    Pow,
    LParen,
    RParen,
}

struct CalcParser<'a> {
    toks: &'a [CalcTok],
    pos: usize,
    has_op: bool,
    depth: usize,
}

impl<'a> CalcParser<'a> {
    fn peek(&self) -> Option<CalcTok> {
        self.toks.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        if self.depth > 32 {
            return None;
        }
        self.depth += 1;
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                CalcTok::Plus => {
                    self.pos += 1;
                    self.has_op = true;
                    lhs += self.parse_term()?;
                }
                CalcTok::Minus => {
                    self.pos += 1;
                    self.has_op = true;
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
        }
        self.depth -= 1;
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                CalcTok::Mul => {
                    self.pos += 1;
                    self.has_op = true;
                    lhs *= self.parse_power()?;
                }
                CalcTok::Div => {
                    self.pos += 1;
                    self.has_op = true;
                    let rhs = self.parse_power()?;
                    if rhs.abs() < 1e-15 {
                        return None;
                    }
                    lhs /= rhs;
                }
                CalcTok::Mod => {
                    self.pos += 1;
                    self.has_op = true;
                    let rhs = self.parse_power()?;
                    if rhs.abs() < 1e-15 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(CalcTok::Pow)) {
            self.pos += 1;
            self.has_op = true;
            let exp = self.parse_power()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(CalcTok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(CalcTok::Minus) => {
                self.pos += 1;
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()? {
            CalcTok::Num(n) => {
                self.pos += 1;
                Some(n)
            }
            CalcTok::LParen => {
                self.pos += 1;
                let v = self.parse_expr()?;
                if !matches!(self.peek(), Some(CalcTok::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(v)
            }
            CalcTok::Ident(name) => {
                self.pos += 1;
                match name {
                    "pi" => Some(std::f64::consts::PI),
                    "e" => Some(std::f64::consts::E),
                    func => {
                        if !matches!(self.peek(), Some(CalcTok::LParen)) {
                            return None;
                        }
                        self.pos += 1;
                        let arg = self.parse_expr()?;
                        if !matches!(self.peek(), Some(CalcTok::RParen)) {
                            return None;
                        }
                        self.pos += 1;
                        self.has_op = true;
                        match func {
                            "sqrt" => (arg >= 0.0).then(|| arg.sqrt()),
                            "abs" => Some(arg.abs()),
                            "round" => Some(arg.round()),
                            "floor" => Some(arg.floor()),
                            "ceil" => Some(arg.ceil()),
                            "sin" => Some(arg.sin()),
                            "cos" => Some(arg.cos()),
                            "tan" => Some(arg.tan()),
                            "log" => (arg > 0.0).then(|| arg.log10()),
                            "ln" => (arg > 0.0).then(|| arg.ln()),
                            _ => None,
                        }
                    }
                }
            }
            _ => None,
        }
    }
}

fn format_calc_result(val: f64) -> Option<String> {
    if !val.is_finite() || val.abs() > 1e15 {
        return None;
    }
    let clean = if val.abs() < 1e-12 { 0.0 } else { val };
    if (clean - clean.round()).abs() < 1e-11 {
        return Some(format!("{:.0}", clean.round()));
    }
    let s = format!("{clean:.10}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    Some(if trimmed == "-0" || trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    })
}

fn eval_omnibox_calc(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix('=') {
        s = rest.trim();
    }
    if s.is_empty() || s.len() > 120 {
        return None;
    }
    let bytes = s.chars().collect::<Vec<char>>();
    let mut toks = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i];
        if ch.is_whitespace() || ch == ',' {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            let mut dots = 0usize;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == '.') {
                if bytes[i] == '.' {
                    dots += 1;
                    if dots > 1 {
                        return None;
                    }
                }
                i += 1;
            }
            let num_str: String = bytes[start..i].iter().collect();
            if num_str == "." {
                return None;
            }
            let n = num_str.parse::<f64>().ok()?;
            toks.push(CalcTok::Num(n));
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            let word: String = bytes[start..i].iter().collect::<String>().to_ascii_lowercase();
            let kw: &'static str = match word.as_str() {
                "pi" => "pi",
                "e" => "e",
                "sqrt" => "sqrt",
                "abs" => "abs",
                "round" => "round",
                "floor" => "floor",
                "ceil" => "ceil",
                "sin" => "sin",
                "cos" => "cos",
                "tan" => "tan",
                "log" => "log",
                "ln" => "ln",
                _ => return None,
            };
            toks.push(CalcTok::Ident(kw));
            continue;
        }
        let op = match ch {
            '+' => CalcTok::Plus,
            '-' | '−' => CalcTok::Minus,
            '*' | '×' => CalcTok::Mul,
            '/' | '÷' => CalcTok::Div,
            '%' => CalcTok::Mod,
            '^' => CalcTok::Pow,
            '(' => CalcTok::LParen,
            ')' => CalcTok::RParen,
            _ => return None,
        };
        toks.push(op);
        i += 1;
    }
    let mut parser = CalcParser {
        toks: &toks,
        pos: 0,
        has_op: false,
        depth: 0,
    };
    let val = parser.parse_expr()?;
    if parser.pos != toks.len() || !parser.has_op {
        return None;
    }
    format_calc_result(val)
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

#[derive(Clone, Copy)]
struct WindowMode {
    incognito: bool,
    guest: bool,
    app_mode: bool,
}

#[derive(Clone)]
struct TabSeed {
    url: String,
    title: String,
    pinned: bool,
    group: Option<TabGroup>,
}

fn clamp_ext_popup_bounds(
    win_w: f64,
    win_h: f64,
    top: f64,
    desired_w: f64,
    desired_h: f64,
) -> (f64, f64, f64, f64) {
    let raw_w = if desired_w.is_finite() && desired_w > 0.0 {
        desired_w
    } else {
        360.0
    };
    let raw_h = if desired_h.is_finite() && desired_h > 0.0 {
        desired_h
    } else {
        480.0
    };
    let max_win_w = (win_w - 16.0).max(240.0);
    let max_win_h = (win_h - top - 12.0).max(160.0);
    let pw = raw_w.clamp(280.0, 800.0).min(max_win_w);
    let ph = raw_h.clamp(160.0, 600.0).min(max_win_h);
    let px = (win_w - pw - 16.0).max(8.0);
    (px, top, pw, ph)
}

struct BrowserWindow {
    token: u64,
    winit_id: WindowId,
    window: Arc<Window>,
    ui: Option<WebView>,
    sidebar: Option<WebView>,
    sidebar_anim_gen: u64,
    sidebar_anim_wide: bool,
    side_panel: Option<WebView>,
    side_panel_open: bool,
    ui_overlay: bool,
    fullscreen: bool,
    ext_popup: Option<WebView>,
    ext_popup_key: Option<(String, String)>,
    ext_popup_size: (f64, f64),
    ext_action_runner: Option<WebView>,
    incognito: bool,
    guest: bool,
    app_mode: bool,
    profile_picker: bool,
    tabs: Vec<Tab>,
    active: u64,
    split_tab: Option<u64>,
    split_ratio: f64,
    splitting_drag: bool,
    cursor_pos: (f64, f64),
    last_split_click: Option<Instant>,
    was_maximized: bool,
    dpr: f64,
    last_ui_static_rev: Cell<u64>,
    /// The window is created hidden so the user never sees the unpainted (black) frame;
    /// it is shown when its first tab has loaded, or by a timer if that never happens.
    reveal_pending: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowHitZone {
    None,
    SplitDivider,
    Resize(ResizeDirection),
}

struct HitZoneLayout {
    w: f64,
    h: f64,
    top_h: f64,
    split_band: Option<(f64, f64)>,
    can_resize: bool,
}

fn hit_test_window_zone(x: f64, y: f64, lay: &HitZoneLayout) -> WindowHitZone {
    if let Some((sx, sw)) = lay.split_band
        && y >= lay.top_h
        && x >= sx - 2.0
        && x <= sx + sw + 2.0
    {
        return WindowHitZone::SplitDivider;
    }
    if !lay.can_resize || lay.w <= 16.0 || lay.h <= 16.0 {
        return WindowHitZone::None;
    }
    let edge = 6.0;
    let corner = 12.0;
    let left = x <= edge;
    let right = x >= lay.w - edge;
    let bottom = y >= lay.h - edge;
    let top = y <= edge;
    if bottom && x <= corner {
        WindowHitZone::Resize(ResizeDirection::SouthWest)
    } else if bottom && x >= lay.w - corner {
        WindowHitZone::Resize(ResizeDirection::SouthEast)
    } else if top && x <= corner {
        WindowHitZone::Resize(ResizeDirection::NorthWest)
    } else if top && x >= lay.w - corner {
        WindowHitZone::Resize(ResizeDirection::NorthEast)
    } else if left && y >= lay.h - corner {
        WindowHitZone::Resize(ResizeDirection::SouthWest)
    } else if right && y >= lay.h - corner {
        WindowHitZone::Resize(ResizeDirection::SouthEast)
    } else if bottom {
        WindowHitZone::Resize(ResizeDirection::South)
    } else if left {
        WindowHitZone::Resize(ResizeDirection::West)
    } else if right {
        WindowHitZone::Resize(ResizeDirection::East)
    } else if top {
        WindowHitZone::Resize(ResizeDirection::North)
    } else {
        WindowHitZone::None
    }
}

impl BrowserWindow {
    fn size(&self) -> (f64, f64) {
        let s = self.window.inner_size().to_logical::<f64>(self.dpr);
        (s.width, s.height)
    }

    fn edge_pad(&self) -> f64 {
        if self.fullscreen || self.window.is_maximized() {
            0.0
        } else {
            4.0
        }
    }

    fn top_chrome_h(&self, settings: &Settings) -> f64 {
        if self.fullscreen || self.profile_picker {
            0.0
        } else if self.app_mode {
            APP_BAR_H
        } else {
            let base = if settings.vertical_tabs {
                NAV_H
            } else {
                CHROME_H
            };
            if settings.show_bookmarks_bar && !self.guest {
                base + BM_BAR_H
            } else {
                base
            }
        }
    }

    fn content_left_w(&self, settings: &Settings) -> f64 {
        if self.app_mode || self.fullscreen || !settings.vertical_tabs {
            0.0
        } else if settings.sidebar_collapsed || self.sidebar_anim_wide {
            SIDEBAR_W_COLLAPSED
        } else {
            SIDEBAR_W_EXPANDED
        }
    }

    fn side_panel_w(&self, settings: &Settings) -> f64 {
        if self.app_mode || self.fullscreen || !self.side_panel_open {
            0.0
        } else {
            let (w, _) = self.size();
            let edge = self.edge_pad();
            let left = self.content_left_w(settings);
            SIDE_PANEL_W
                .min((w - edge * 2.0 - left - 180.0).max(200.0))
                .max(0.0)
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

    fn split_geometry(&self, settings: &Settings) -> Option<(f64, f64, f64)> {
        self.active_split_id()?;
        let (w, _) = self.size();
        let edge = self.edge_pad();
        let left = self.content_left_w(settings);
        let sp_w = self.side_panel_w(settings);
        let avail_w = (w - edge * 2.0 - left - sp_w).max(1.0);
        let gap = 6.0;
        let left_w = ((avail_w - gap) * self.split_ratio.clamp(0.25, 0.75))
            .round()
            .max(120.0);
        Some((edge + left, left_w, gap))
    }

    fn split_divider_band(&self, settings: &Settings) -> Option<(f64, f64)> {
        let (start_x, left_w, gap) = self.split_geometry(settings)?;
        Some((start_x + left_w, gap))
    }

    fn content_rect_for_tab(&self, settings: &Settings, tab_id: Option<u64>) -> (f64, f64, f64, f64) {
        let (w, h) = self.size();
        let edge = self.edge_pad();
        let top = self.top_chrome_h(settings);
        let left = self.content_left_w(settings);
        let sp_w = self.side_panel_w(settings);
        let avail_w = (w - edge * 2.0 - left - sp_w).max(1.0);
        let avail_h = (h - top - edge).max(1.0);
        if let Some((sid, (start_x, left_w, gap))) =
            self.active_split_id().zip(self.split_geometry(settings))
        {
            if tab_id == Some(sid) {
                let rx = start_x + left_w + gap;
                let rw = (w - edge - sp_w - rx).max(120.0);
                return (rx, top, rw, avail_h);
            }
            return (start_x, top, left_w, avail_h);
        }
        (edge + left, top, avail_w, avail_h)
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
            if self.side_panel_open
                && let Some(sp) = &self.side_panel
            {
                unsafe {
                    let _ = SetWindowPos(sp.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, flags);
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

    fn ensure_sidebar(
        &mut self,
        ui_ctx: &mut WebContext,
        settings: &Settings,
        proxy: EventLoopProxy<Cmd>,
        custom_shortcuts: Arc<Mutex<HashMap<String, String>>>,
    ) {
        if self.sidebar.is_some() {
            return;
        }
        let (w, h) = self.size();
        let edge = self.edge_pad();
        let top_h = self.top_chrome_h(settings);
        let sb_w = self
            .sidebar_hwnd_w(settings)
            .min((w - edge * 2.0 - 120.0).max(SIDEBAR_W_COLLAPSED));
        let pal = mode_palette(settings, self.incognito, self.guest);
        let tok = self.token;
        let p = proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(ui_ctx)
            .with_bounds(rect(edge, top_h, sb_w, (h - top_h - edge).max(1.0)))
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
            attach_accelerators(&sb, proxy, tok, custom_shortcuts);
            #[cfg(not(target_os = "windows"))]
            let _ = custom_shortcuts;
            self.sidebar = Some(sb);
        }
    }

    fn ensure_side_panel(
        &mut self,
        ui_ctx: &mut WebContext,
        settings: &Settings,
        proxy: EventLoopProxy<Cmd>,
        custom_shortcuts: Arc<Mutex<HashMap<String, String>>>,
    ) {
        if self.side_panel.is_some() {
            return;
        }
        let (w, h) = self.size();
        let edge = self.edge_pad();
        let top_h = self.top_chrome_h(settings);
        let sp_w = SIDE_PANEL_W.min((w - edge * 2.0 - 200.0).max(200.0));
        let pal = mode_palette(settings, self.incognito, self.guest);
        let tok = self.token;
        let p = proxy.clone();
        let builder = WebViewBuilder::new_with_web_context(ui_ctx)
            .with_bounds(rect((w - edge - sp_w).max(edge), top_h, sp_w, (h - top_h - edge).max(1.0)))
            .with_accept_first_mouse(true)
            .with_hotkeys_zoom(false)
            .with_devtools(false)
            .with_focused(false)
            .with_background_color(pal.bg_rgba())
            .with_navigation_handler(|u| u == "about:blank" || u.starts_with("data:text/html"))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_ipc_handler(move |req: HttpRequest<String>| {
                dispatch_ui_for_window(&p, tok, req.body());
            })
            .with_html(side_panel_html());
        #[cfg(target_os = "windows")]
        let builder = builder
            .with_default_context_menus(false)
            .with_theme(if pal.dark {
                WryTheme::Dark
            } else {
                WryTheme::Light
            });
        if let Ok(sp) = builder.build_as_child(&*self.window) {
            #[cfg(target_os = "windows")]
            attach_accelerators(&sp, proxy, tok, custom_shortcuts);
            #[cfg(not(target_os = "windows"))]
            let _ = custom_shortcuts;
            self.side_panel = Some(sp);
        }
    }

    fn close_ext_popup(&mut self) {
        self.ext_popup = None;
        self.ext_popup_key = None;
        self.ext_popup_size = (360.0, 480.0);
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
            if let Some(sp) = &self.side_panel {
                let _ = sp.set_visible(false);
            }
            for t in &self.tabs {
                if let Some(wv) = t.webview.as_ref() {
                    let (bx, by, bw, bh) = self.content_rect_for_tab(settings, Some(t.id));
                    let _ = wv.set_bounds(rect(bx, by, bw, bh));
                }
            }
        } else {
            let edge = self.edge_pad();
            let top_h = self.top_chrome_h(settings);
            let ui_h = if self.ui_overlay { h } else { top_h };
            if let Some(u) = &self.ui {
                let _ = u.set_visible(true);
                let _ = u.set_bounds(rect(0.0, 0.0, w, ui_h));
            }
            if let Some(sb) = &self.sidebar {
                if settings.vertical_tabs && !self.app_mode {
                    let sb_w = self.sidebar_hwnd_w(settings);
                    let _ = sb.set_visible(true);
                    let _ = sb.set_bounds(rect(edge, top_h, sb_w, (h - top_h - edge).max(1.0)));
                } else {
                    let _ = sb.set_visible(false);
                }
            }
            if let Some(sp) = &self.side_panel {
                if self.side_panel_open && !self.app_mode {
                    let sp_w = self.side_panel_w(settings);
                    let _ = sp.set_visible(true);
                    let _ = sp.set_bounds(rect((w - edge - sp_w).max(edge), top_h, sp_w, (h - top_h - edge).max(1.0)));
                } else {
                    let _ = sp.set_visible(false);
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
        self.window.request_redraw();
        if let Some(pop) = &self.ext_popup {
            let top = if self.fullscreen {
                8.0
            } else {
                self.top_chrome_h(settings) + 4.0
            };
            let (px, py, pw, ph) =
                clamp_ext_popup_bounds(w, h, top, self.ext_popup_size.0, self.ext_popup_size.1);
            let _ = pop.set_bounds(rect(px, py, pw, ph));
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
        let prefix = if self.guest {
            "Guest — "
        } else if self.incognito {
            "Incognito — "
        } else {
            ""
        };
        if self.app_mode {
            if t.is_empty() {
                self.window.set_title(&if host.is_empty() {
                    "rust-chrome".to_string()
                } else {
                    host
                });
            } else {
                self.window.set_title(&t);
            }
            return;
        }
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

    fn hwnd_raw(&self) -> isize {
        #[cfg(target_os = "windows")]
        {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(handle) = self.window.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                return h.hwnd.get();
            }
        }
        0
    }

    fn apply_titlebar_blend(&self, settings: &Settings) {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::Graphics::Dwm::{
                DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR,
                DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
                DWMWCP_DONOTROUND, DWMWCP_ROUND, DwmSetWindowAttribute,
            };
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

            let pal = mode_palette(settings, self.incognito, self.guest);
            if let Ok(handle) = self.window.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                let hwnd = HWND(h.hwnd.get() as *mut core::ffi::c_void);
                let dark_val: i32 = if pal.dark { 1 } else { 0 };
                let cap = pal.strip_colorref();
                let txt = pal.fg_colorref();
                let bord = pal.border_colorref();
                let corner = if self.fullscreen || self.window.is_maximized() {
                    DWMWCP_DONOTROUND
                } else {
                    DWMWCP_ROUND
                };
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
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_BORDER_COLOR,
                        (&raw const bord).cast(),
                        std::mem::size_of::<u32>() as u32,
                    );
                    let _ = DwmSetWindowAttribute(
                        hwnd,
                        DWMWA_WINDOW_CORNER_PREFERENCE,
                        (&raw const corner).cast(),
                        std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
                    );
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = settings;
    }

    fn apply_theme(&self, settings: &Settings) {
        self.apply_titlebar_blend(settings);
        let pal = mode_palette(settings, self.incognito, self.guest);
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
        #[cfg(target_os = "windows")]
        if let Some(sp) = &self.side_panel {
            let _ = sp.set_theme(wry_theme);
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

fn mode_palette(settings: &Settings, incognito: bool, guest: bool) -> ThemePalette {
    if guest {
        compute_palette("light", "default", false)
    } else {
        let pal = compute_palette(&settings.theme, &settings.theme_color, incognito);
        if incognito {
            pal
        } else {
            pal.with_part_overrides(&settings.theme_part_colors)
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Default)]
struct WorkspaceStore {
    #[serde(default)]
    active_id: String,
    #[serde(default)]
    list: Vec<WorkspaceEntry>,
}

pub struct App {
    windows: Vec<BrowserWindow>,
    current_win: u64,
    next_win_token: u64,
    normal_ctx: Option<WebContext>,
    incognito_ctx: Option<WebContext>,
    guest_ctx: Option<WebContext>,
    ui_ctx: Option<WebContext>,
    next_id: Arc<AtomicU64>,
    next_token: u64,
    profiles: Vec<Profile>,
    active_profile: String,
    workspaces: Vec<WorkspaceEntry>,
    active_workspace_id: String,
    settings: Settings,
    bookmarks: Vec<Bookmark>,
    reading_list: Vec<ReadingListItem>,
    saved_groups: Vec<SavedTabGroup>,
    history: Vec<HistoryEntry>,
    downloads: Vec<DownloadEntry>,
    extensions: Vec<ExtensionRecord>,
    extensions_status: String,
    closed_tabs: Vec<SessionTab>,
    closed_groups: Vec<ClosedGroup>,
    closed_order: Vec<bool>,
    passwords: Vec<SavedCredential>,
    passwords_scan: Option<ScannedCsvInfo>,
    passwords_status: String,
    pending_pw_save: Option<PendingPasswordSave>,
    pending_addr_tab: Option<u64>,
    next_dl_id: Arc<AtomicU64>,
    pending_dls: Arc<Mutex<HashMap<String, VecDeque<u64>>>>,
    pending_dls_by_path: Arc<Mutex<HashMap<String, u64>>>,
    proxy: Option<EventLoopProxy<Cmd>>,
    launch_opts: LaunchOptions,
    profile_picker_prefs: ProfilePickerPrefs,
    start_pending: bool,
    pending: HashMap<u64, PendingWarning>,
    allowed: Arc<Mutex<HashSet<String>>>,
    adblock_flag: Arc<AtomicBool>,
    gpc_flag: Arc<AtomicBool>,
    dnt_flag: Arc<AtomicBool>,
    third_party_flag: Arc<AtomicBool>,
    cookie_banner_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    filter_engine: Arc<RwLock<FilterEngine>>,
    site_permissions: Arc<Mutex<HashMap<String, SitePermissions>>>,
    downloads_location: Arc<Mutex<String>>,
    ask_dl_location: Arc<AtomicBool>,
    language_shared: Arc<Mutex<String>>,
    search_url_shared: Arc<Mutex<String>>,
    custom_shortcuts: Arc<Mutex<HashMap<String, String>>>,
    env_hw_accel: bool,
    env_language: String,
    chrome_ua: Option<String>,
    chrome_profiles: Vec<ChromeProfileInfo>,
    chrome_sync_status: String,
    process_mem: Vec<(String, u32, u64)>,
    last_mem_probe: Option<Instant>,
    reading_pending_tab: Option<u64>,
    dirty_session: bool,
    dirty_history: bool,
    ui_static_rev: Cell<u64>,
    internal: Arc<Mutex<InternalState>>,
}

thread_local! {
    static PENDING_POPUPS: RefCell<HashMap<u64, Tab>> = RefCell::new(HashMap::new());
    #[cfg(target_os = "windows")]
    static LIVE_DOWNLOADS: RefCell<HashMap<u64, webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
    #[cfg(target_os = "windows")]
    static TASKBAR_PROGRESS: RefCell<TaskbarProgress> = RefCell::new(TaskbarProgress::default());
}

#[derive(Clone)]
struct TabEnv {
    window: Arc<Window>,
    win_token: u64,
    proxy: EventLoopProxy<Cmd>,
    next_id: Arc<AtomicU64>,
    incognito: bool,
    guest: bool,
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
    dnt_flag: Arc<AtomicBool>,
    third_party_flag: Arc<AtomicBool>,
    cookie_banner_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    filter_engine: Arc<RwLock<FilterEngine>>,
    allowed: Arc<Mutex<HashSet<String>>>,
    site_permissions: Arc<Mutex<HashMap<String, SitePermissions>>>,
    downloads_location: Arc<Mutex<String>>,
    ask_dl_location: Arc<AtomicBool>,
    language_shared: Arc<Mutex<String>>,
    search_url_shared: Arc<Mutex<String>>,
    custom_shortcuts: Arc<Mutex<HashMap<String, String>>>,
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
        let mut ws_store: WorkspaceStore = load_profile_json(&active_profile, "workspaces.json", None);
        let ws_fallback = ensure_default_workspace(&mut ws_store.list);
        let active_workspace_id = if ws_store.list.iter().any(|w| w.id == ws_store.active_id) {
            ws_store.active_id
        } else {
            ws_fallback
        };
        let workspaces = ws_store.list;
        let bookmarks: Vec<Bookmark> =
            load_profile_json(&active_profile, "bookmarks.json", Some("bookmarks.json"));
        let reading_list: Vec<ReadingListItem> =
            load_profile_json(&active_profile, "reading_list.json", None);
        let saved_groups: Vec<SavedTabGroup> =
            load_profile_json(&active_profile, "saved_groups.json", None);
        let legacy_hist = legacy_history_file(&active_profile);
        let history: Vec<HistoryEntry> =
            load_profile_json(&active_profile, "history.json", Some(&legacy_hist));
        let mut downloads: Vec<DownloadEntry> =
            load_profile_json(&active_profile, "downloads.json", None);
        normalize_loaded_downloads(&mut downloads);
        let extensions: Vec<ExtensionRecord> =
            load_profile_json(&active_profile, "extensions.json", None);
        let passwords = Vec::new();
        let next_dl = downloads.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let allowed: HashSet<String> = settings.allowed_sites.iter().cloned().collect();
        let adblock_exceptions: HashSet<String> =
            settings.adblock_exceptions.iter().cloned().collect();
        let site_permissions = settings.permissions.clone();
        let downloads_location = Arc::new(Mutex::new(settings.downloads_location.clone()));
        let ask_dl_location = Arc::new(AtomicBool::new(settings.ask_download_location));
        let language_shared = Arc::new(Mutex::new(settings.language.clone()));
        let search_url_shared = Arc::new(Mutex::new(settings.search_url.clone()));
        let custom_shortcuts = Arc::new(Mutex::new(settings.custom_shortcuts.clone()));
        let adblock_flag = Arc::new(AtomicBool::new(settings.adblock));
        let gpc_flag = Arc::new(AtomicBool::new(settings.send_gpc));
        let dnt_flag = Arc::new(AtomicBool::new(settings.send_dnt));
        let third_party_flag = Arc::new(AtomicBool::new(settings.block_third_party_trackers));
        let cookie_banner_flag = Arc::new(AtomicBool::new(settings.block_cookie_banners));
        let filter_engine = Arc::new(RwLock::new(FilterEngine::new()));
        let env_hw_accel = settings.hardware_acceleration;
        let env_language = settings.language.clone();
        let chrome_profiles = Vec::new();
        let internal = Arc::new(Mutex::new(InternalState {
            incognito: false,
            guest: false,
            history: history.clone(),
            downloads: downloads.clone(),
            bookmarks: bookmarks.clone(),
            settings: settings.clone(),
            env_hw_accel,
            extensions: extensions.clone(),
            extensions_status: String::new(),
            chrome_profiles: chrome_profiles.clone(),
            chrome_sync_status: String::new(),
            closed_tabs: Vec::new(),
            closed_groups: Vec::new(),
            passwords: passwords.clone(),
            passwords_scan: None,
            passwords_status: String::new(),
            engine_version: String::new(),
            profiles: profiles.clone(),
            active_profile: active_profile.clone(),
            profile_picker_on_startup: true,
            tasks: Vec::new(),
            process_mem: Vec::new(),
            reader_article: None,
            warnings: HashMap::new(),
            errors: HashMap::new(),
        }));
        let profile_picker_prefs: ProfilePickerPrefs = load_json("profile_picker.json");
        Self {
            windows: Vec::new(),
            current_win: 0,
            next_win_token: 1,
            normal_ctx: None,
            incognito_ctx: None,
            guest_ctx: None,
            ui_ctx: None,
            next_id: Arc::new(AtomicU64::new(1)),
            next_token: 1,
            profiles,
            active_profile,
            workspaces,
            active_workspace_id,
            settings,
            bookmarks,
            reading_list,
            saved_groups,
            history,
            downloads,
            extensions,
            extensions_status: String::new(),
            closed_tabs: Vec::new(),
            closed_groups: Vec::new(),
            closed_order: Vec::new(),
            passwords,
            passwords_scan: None,
            passwords_status: String::new(),
            pending_pw_save: None,
            pending_addr_tab: None,
            next_dl_id: Arc::new(AtomicU64::new(next_dl)),
            pending_dls: Arc::new(Mutex::new(HashMap::new())),
            pending_dls_by_path: Arc::new(Mutex::new(HashMap::new())),
            proxy: None,
            launch_opts: LaunchOptions::default(),
            profile_picker_prefs,
            start_pending: true,
            pending: HashMap::new(),
            allowed: Arc::new(Mutex::new(allowed)),
            adblock_flag,
            gpc_flag,
            dnt_flag,
            third_party_flag,
            cookie_banner_flag,
            adblock_exceptions: Arc::new(Mutex::new(adblock_exceptions)),
            filter_engine,
            site_permissions: Arc::new(Mutex::new(site_permissions)),
            downloads_location,
            ask_dl_location,
            language_shared,
            search_url_shared,
            custom_shortcuts,
            env_hw_accel,
            env_language,
            chrome_ua: None,
            chrome_profiles,
            chrome_sync_status: String::new(),
            process_mem: Vec::new(),
            last_mem_probe: None,
            reading_pending_tab: None,
            dirty_session: false,
            dirty_history: false,
            ui_static_rev: Cell::new(1),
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
        self.ensure_ctx_kind(incognito, false)
    }

    fn ensure_ctx_kind(&mut self, incognito: bool, guest: bool) -> &mut WebContext {
        if guest {
            if self.guest_ctx.is_none() {
                let dir = std::env::temp_dir().join("rust-chrome-guest");
                sync_webview_doh_local_state(
                    &dir,
                    self.settings.secure_dns,
                    &self.settings.secure_dns_provider,
                );
                sync_webview_cookie_prefs(&dir, &self.settings.third_party_cookies_mode);
                self.guest_ctx = Some(WebContext::new(Some(dir)));
            }
            self.guest_ctx.as_mut().unwrap()
        } else if incognito {
            if self.incognito_ctx.is_none() {
                let dir = std::env::temp_dir().join("rust-chrome-incognito");
                sync_webview_doh_local_state(
                    &dir,
                    self.settings.secure_dns,
                    &self.settings.secure_dns_provider,
                );
                sync_webview_cookie_prefs(&dir, &self.settings.third_party_cookies_mode);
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
                sync_webview_cookie_prefs(&dir, &self.settings.third_party_cookies_mode);
                self.normal_ctx = Some(WebContext::new(Some(dir)));
            }
            self.normal_ctx.as_mut().unwrap()
        }
    }

    fn ensure_ui_ctx(&mut self) -> &mut WebContext {
        if self.ui_ctx.is_none() {
            let dir = base_dir().join("ui-webview");
            self.ui_ctx = Some(WebContext::new(Some(dir)));
        }
        self.ui_ctx.as_mut().unwrap()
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

    fn is_guest(&self) -> bool {
        self.win().is_some_and(|w| w.guest)
    }

    fn active_palette(&self) -> ThemePalette {
        mode_palette(&self.settings, self.is_incognito(), self.is_guest())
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

    fn eval_external_tabs(&self, script: &str) {
        for w in &self.windows {
            for t in &w.tabs {
                let low = t.url.to_ascii_lowercase();
                if (low.starts_with("http://") || low.starts_with("https://"))
                    && !is_internal_webview_url(&t.url)
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.evaluate_script(script);
                }
            }
        }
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
            self.sync_active_workspace_snapshot();
            self.save_session();
            self.dirty_session = false;
        }
    }

    fn sync_internal_state(&self) {
        if let Ok(mut s) = self.internal.lock() {
            let inco = self.is_incognito();
            let guest = self.is_guest();
            s.incognito = inco;
            s.guest = guest;
            s.history = if guest { Vec::new() } else { self.history.clone() };
            s.downloads = self.downloads.clone();
            s.bookmarks = if guest { Vec::new() } else { self.bookmarks.clone() };
            s.settings = self.settings.clone();
            s.env_hw_accel = self.env_hw_accel;
            s.extensions = if guest { Vec::new() } else { self.extensions.clone() };
            s.extensions_status = self.extensions_status.clone();
            s.chrome_profiles = self.chrome_profiles.clone();
            s.chrome_sync_status = self.chrome_sync_status.clone();
            s.closed_tabs = if guest { Vec::new() } else { self.closed_tabs.clone() };
            s.closed_groups = if guest { Vec::new() } else { self.closed_groups.clone() };
            s.passwords = if s.incognito {
                Vec::new()
            } else {
                self.passwords.clone()
            };
            s.passwords_scan = if s.incognito {
                None
            } else {
                self.passwords_scan.clone()
            };
            s.passwords_status = self.passwords_status.clone();
            s.engine_version = self
                .chrome_ua
                .as_deref()
                .and_then(|ua| ua.split_whitespace().find(|tok| tok.starts_with("Chrome/")))
                .unwrap_or("Microsoft Edge WebView2 (Chromium)")
                .to_string();
            s.tasks = self
                .windows
                .iter()
                .flat_map(|w| {
                    let split_id = w.split_tab;
                    w.tabs.iter().map(move |t| TaskTabEntry {
                        id: t.id,
                        title: t.title.clone(),
                        url: t.url.clone(),
                        active: t.id == w.active,
                        pinned: t.pinned,
                        audible: t.audible,
                        loading: t.loading,
                        sleeping: t.sleeping,
                        mem_kb: t.mem_kb,
                        is_split: split_id == Some(t.id),
                        group_name: t
                            .group
                            .as_ref()
                            .map(|g| {
                                if g.name.trim().is_empty() {
                                    "Group".to_string()
                                } else {
                                    g.name.clone()
                                }
                            })
                            .unwrap_or_default(),
                    })
                })
                .collect();
            s.process_mem = self.process_mem.clone();
            s.profiles = self.profiles.clone();
            s.active_profile = self.active_profile.clone();
            s.profile_picker_on_startup = self.profile_picker_prefs.show_on_startup;
        }
    }

    fn sync_internal_downloads(&self) {
        if let Ok(mut s) = self.internal.lock() {
            s.downloads = self.downloads.clone();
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
        let guest = win.guest;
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
                    "siteMuted": self.is_site_muted(&t.url),
                    "hasMedia": t.audible || t.media.has_media || t.media.in_pip,
                    "inPip": t.media.in_pip,
                    "memKb": t.mem_kb.unwrap_or(0),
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
        let closed_groups: Vec<serde_json::Value> = if incognito {
            Vec::new()
        } else {
            self.closed_groups
                .iter()
                .rev()
                .take(6)
                .map(|cg| {
                    let (_, hex) =
                        TAB_GROUP_COLORS[cg.group.color as usize % TAB_GROUP_COLORS.len()];
                    serde_json::json!({
                        "name": cg.group.name,
                        "hex": hex,
                        "count": cg.tabs.len(),
                        "isWindow": cg.is_window,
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
        let cur_rev = self.ui_static_rev.get();
        let send_static = incognito || win.last_ui_static_rev.get() != cur_rev;
        let accounts: Vec<serde_json::Value> = if !send_static {
            Vec::new()
        } else {
            self.profiles
                .iter()
                .filter(|p| !p.incognito)
                .map(|p| {
                    serde_json::json!({
                        "name": p.name,
                        "incognito": false,
                        "active": !incognito && p.name == self.active_profile,
                    })
                })
                .collect()
        };
        let bookmarks: Vec<serde_json::Value> = if incognito || !send_static {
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
        let extensions: Vec<serde_json::Value> = if incognito || !send_static {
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
                        "pinned": e.pinned,
                    })
                })
                .collect()
        };
        let palette = mode_palette(&self.settings, incognito, guest);
        let presets: Vec<serde_json::Value> = if !send_static {
            Vec::new()
        } else {
            THEME_PRESETS
                .iter()
                .map(|(id, label, hex)| serde_json::json!({"id": id, "label": label, "hex": hex}))
                .collect()
        };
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
            "block_cookie_banners": self.settings.block_cookie_banners,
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
            "language": self.settings.language,
        });
        let split_tab_id = win.active_split_id().unwrap_or(0);
        let active_zoom = win
            .active_tab()
            .map(|t| {
                if normalize_zoom_host(&t.url).is_some() {
                    self.effective_zoom_for_url(&t.url)
                } else {
                    clamp_zoom(t.applied_zoom)
                }
            })
            .unwrap_or_else(|| self.effective_zoom_for_url(&url));
        let other_windows: Vec<serde_json::Value> = self
            .windows
            .iter()
            .filter(|ow| {
                ow.token != win.token
                    && !ow.app_mode
                    && ow.incognito == win.incognito
                    && ow.guest == win.guest
            })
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
        let mut st_map = serde_json::Map::new();
        st_map.insert("tabs".into(), serde_json::json!(list));
        st_map.insert("activeId".into(), serde_json::json!(win.active));
        st_map.insert("splitTabId".into(), serde_json::json!(split_tab_id));
        st_map.insert("maximized".into(), serde_json::json!(win.window.is_maximized()));
        st_map.insert("incognito".into(), serde_json::json!(incognito));
        st_map.insert("guest".into(), serde_json::json!(guest));
        st_map.insert("appMode".into(), serde_json::json!(win.app_mode));
        st_map.insert("activeZoom".into(), serde_json::json!(active_zoom));
        st_map.insert("otherWindows".into(), serde_json::json!(other_windows));
        st_map.insert("url".into(), serde_json::json!(url));
        st_map.insert("urlScheme".into(), serde_json::json!(url_scheme));
        st_map.insert("host".into(), serde_json::json!(active_host));
        st_map.insert(
            "translateOriginal".into(),
            serde_json::json!(unwrap_translate_original_url(&url)),
        );
        if send_static {
            let langs: Vec<serde_json::Value> = TRANSLATE_LANGUAGES
                .iter()
                .map(|(code, label)| serde_json::json!({ "code": code, "label": label }))
                .collect();
            st_map.insert("translateLanguages".into(), serde_json::json!(langs));
        }
        st_map.insert("backHistory".into(), serde_json::json!(back_history));
        st_map.insert("forwardHistory".into(), serde_json::json!(forward_history));
        st_map.insert("permissions".into(), serde_json::json!(active_perms));
        st_map.insert("canBack".into(), serde_json::json!(can_back));
        st_map.insert("canFwd".into(), serde_json::json!(can_fwd));
        st_map.insert("bookmarked".into(), serde_json::json!(bookmarked));
        st_map.insert(
            "canReopen".into(),
            serde_json::json!(!incognito && (!self.closed_tabs.is_empty() || !self.closed_groups.is_empty())),
        );
        st_map.insert("closedTabs".into(), serde_json::json!(closed_tabs));
        st_map.insert("closedGroups".into(), serde_json::json!(closed_groups));
        st_map.insert("adBlocked".into(), serde_json::json!(ad_blocked_win));
        st_map.insert("adPaused".into(), serde_json::json!(ad_paused_win));
        st_map.insert("blockedDomains".into(), serde_json::json!(blocked_doms_win));
        st_map.insert(
            "filterCount".into(),
            serde_json::json!(self.filter_engine.read().map(|e| e.total_domains()).unwrap_or(0)),
        );
        st_map.insert("downloadsActive".into(), serde_json::json!(self.active_download_count()));
        st_map.insert("dlProgress".into(), serde_json::json!(self.active_download_progress()));
        st_map.insert(
            "downloads".into(),
            serde_json::json!(self.downloads.iter().rev().take(30).collect::<Vec<_>>()),
        );
        let media_tabs: Vec<serde_json::Value> = self
            .windows
            .iter()
            .filter(|w| w.incognito == incognito && w.guest == guest)
            .flat_map(|w| w.tabs.iter())
            .filter(|t| t.audible || t.media.has_media || t.media.in_pip)
            .map(|t| {
                let h = host_of(&t.url);
                let fallback_title = if t.title.is_empty() { "Playing media" } else { t.title.as_str() };
                let media_title = if t.media.title.is_empty() {
                    fallback_title
                } else {
                    t.media.title.as_str()
                };
                serde_json::json!({
                    "id": t.id,
                    "title": fallback_title,
                    "mediaTitle": media_title,
                    "mediaArtist": if t.media.artist.is_empty() { h.as_str() } else { t.media.artist.as_str() },
                    "url": t.url,
                    "host": h,
                    "favicon": t.favicon,
                    "audible": t.audible,
                    "muted": t.muted,
                    "playing": t.media.playing || t.audible,
                    "hasVideo": t.media.has_video,
                    "inPip": t.media.in_pip,
                    "duration": t.media.duration,
                    "currentTime": t.media.current_time,
                })
            })
            .collect();
        st_map.insert("mediaTabs".into(), serde_json::json!(media_tabs));
        st_map.insert("sidePanelOpen".into(), serde_json::json!(win.side_panel_open));
        st_map.insert(
            "sidePanelTab".into(),
            serde_json::json!(sanitize_side_panel_tab(&self.settings.side_panel_tab)),
        );
        st_map.insert("sec".into(), serde_json::json!(sec_text));
        st_map.insert(
            "pendingPwSave".into(),
            serde_json::json!(
                self.pending_pw_save
                    .as_ref()
                    .filter(|p| !incognito && win.active == p.tab_id)
                    .map(|p| {
                        serde_json::json!({
                            "origin": p.origin,
                            "name": p.name,
                            "username": p.username,
                            "isUpdate": p.is_update,
                        })
                    })
            ),
        );
        let show_addr_fill = !incognito
            && self.pending_addr_tab == Some(win.active)
            && self.settings.autofill_addresses
            && !self.settings.saved_addresses.is_empty()
            && is_autofillable_origin(&url);
        st_map.insert(
            "pendingAddrFill".into(),
            if show_addr_fill {
                serde_json::json!({ "addresses": &self.settings.saved_addresses })
            } else {
                serde_json::Value::Null
            },
        );
        let ws_json: Vec<serde_json::Value> = if !incognito && !guest && !win.app_mode {
            self.workspaces
                .iter()
                .map(|w| {
                    let cnt = if w.id == self.active_workspace_id {
                        win.tabs.len()
                    } else {
                        w.tabs.len()
                    };
                    serde_json::json!({
                        "id": w.id,
                        "name": w.name,
                        "color": w.color,
                        "tabCount": cnt,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        st_map.insert("workspaces".into(), serde_json::json!(ws_json));
        st_map.insert(
            "activeWorkspaceId".into(),
            serde_json::json!(if !incognito && !guest && !win.app_mode {
                self.active_workspace_id.as_str()
            } else {
                ""
            }),
        );
        if send_static {
            st_map.insert("accounts".into(), serde_json::json!(accounts));
            st_map.insert("bookmarks".into(), serde_json::json!(bookmarks));
            st_map.insert(
                "bookmarkFolders".into(),
                serde_json::json!(self.settings.bookmark_folders),
            );
            st_map.insert(
                "readingList".into(),
                serde_json::json!(if incognito { Vec::<ReadingListItem>::new() } else { self.reading_list.clone() }),
            );
            st_map.insert(
                "savedGroups".into(),
                serde_json::json!(if incognito { Vec::<SavedTabGroup>::new() } else { self.saved_groups.clone() }),
            );
            st_map.insert(
                "savedAddresses".into(),
                serde_json::json!(if incognito { Vec::<SavedAddress>::new() } else { self.settings.saved_addresses.clone() }),
            );
            st_map.insert("extensions".into(), serde_json::json!(extensions));
            st_map.insert("palette".into(), serde_json::json!(palette));
            st_map.insert("themePresets".into(), serde_json::json!(presets));
            st_map.insert("chromeProfiles".into(), serde_json::json!(self.chrome_profiles));
            st_map.insert("settings".into(), settings_json);
            if !incognito {
                win.last_ui_static_rev.set(cur_rev);
            }
        }
        let st = serde_json::Value::Object(st_map);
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
                "canReopen": !incognito && (!self.closed_tabs.is_empty() || !self.closed_groups.is_empty()),
            });
            let sb_js = format!(
                "window.renderSidebar && window.renderSidebar({});",
                serde_json::to_string(&sb_st).unwrap_or_else(|_| "{}".into())
            );
            let _ = sb.evaluate_script(&sb_js);
        }
        if win.side_panel_open
            && let Some(sp) = &win.side_panel
        {
            let recent_hist: Vec<serde_json::Value> = if incognito {
                Vec::new()
            } else {
                self.history
                    .iter()
                    .rev()
                    .take(60)
                    .map(|h| {
                        serde_json::json!({
                            "title": if h.title.is_empty() { h.url.as_str() } else { h.title.as_str() },
                            "url": h.url,
                        })
                    })
                    .collect()
            };
            let active_title = win
                .active_tab()
                .map(|t| if t.title.is_empty() { t.url.clone() } else { t.title.clone() })
                .unwrap_or_default();
            let sp_st = serde_json::json!({
                "tab": sanitize_side_panel_tab(&self.settings.side_panel_tab),
                "incognito": incognito,
                "url": url,
                "activeTitle": active_title,
                "readingList": if incognito { Vec::<ReadingListItem>::new() } else { self.reading_list.clone() },
                "bookmarks": if incognito { Vec::<Bookmark>::new() } else { self.bookmarks.clone() },
                "savedGroups": if incognito { Vec::<SavedTabGroup>::new() } else { self.saved_groups.clone() },
                "history": recent_hist,
                "palette": palette,
                "theme": self.settings.theme,
            });
            let sp_js = format!(
                "window.renderSidePanel && window.renderSidePanel({});",
                serde_json::to_string(&sp_st).unwrap_or_else(|_| "{}".into())
            );
            let _ = sp.evaluate_script(&sp_js);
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
            if self.settings.block_cookie_banners {
                js.push_str(COOKIE_BANNER_COSMETIC_JS);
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
        js.push_str(PW_CAPTURE_JS);
        js.push('\n');
        js.push_str(ADDR_DETECT_JS);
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
            guest: w.guest,
            content_bounds,
            zoom: self.settings.zoom,
            palette: mode_palette(&self.settings, w.incognito, w.guest),
            env_hw_accel: self.env_hw_accel,
            language: self.env_language.clone(),
            password_autosave: !self.is_incognito() && self.settings.password_autosave,
            chrome_ua: self.chrome_ua.clone(),
            init_js: self.init_js(),
            adblock_flag: self.adblock_flag.clone(),
            gpc_flag: self.gpc_flag.clone(),
            dnt_flag: self.dnt_flag.clone(),
            third_party_flag: self.third_party_flag.clone(),
            cookie_banner_flag: self.cookie_banner_flag.clone(),
            adblock_exceptions: self.adblock_exceptions.clone(),
            filter_engine: self.filter_engine.clone(),
            allowed: self.allowed.clone(),
            site_permissions: self.site_permissions.clone(),
            downloads_location: self.downloads_location.clone(),
            ask_dl_location: self.ask_dl_location.clone(),
            language_shared: self.language_shared.clone(),
            search_url_shared: self.search_url_shared.clone(),
            custom_shortcuts: self.custom_shortcuts.clone(),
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
        let mut env = self.tab_env()?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let incognito = env.incognito;
        let use_start = target_url.is_none();
        let init_exts_now = !incognito && self.normal_ctx.is_none();

        let raw_req = target_url
            .filter(|u| !u.trim().is_empty())
            .map(|u| normalize_omnibox_target(&self.settings, u))
            .unwrap_or_else(|| "rustchrome://newtab".into());
        let requested = if is_nav_url(&raw_req) {
            raw_req
        } else {
            "rustchrome://newtab".into()
        };
        env.zoom = if use_start {
            1.0
        } else {
            self.effective_zoom_for_url(&requested)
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
            let ctx = self.ensure_ctx_kind(incognito, env.guest);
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
                if init_exts_now && let Some(wv) = tab.webview.as_ref() {
                    self.maybe_init_profile_on_first_webview(wv);
                }
                if let Some(w) = self.win_mut() {
                    w.tabs.push(tab);
                    w.active = id;
                }
                self.sync_tab_policy_flags(id);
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

    fn maybe_init_profile_on_first_webview(&mut self, wv: &WebView) {
        #[cfg(target_os = "windows")]
        if let Some(proxy) = self.proxy.clone() {
            init_profile_extensions(wv, &self.active_profile, &self.extensions, proxy);
            if let Some(linked_dir) = self.settings.linked_chrome_profile.clone()
                && self.settings.auto_sync_chrome
            {
                self.start_chrome_sync(Some(linked_dir.clone()));
                self.start_chrome_data_sync(Some(linked_dir), false);
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = wv;
    }

    fn push_dormant_tab(
        &mut self,
        raw_url: &str,
        pinned: bool,
        initial_title: Option<&str>,
        group: Option<TabGroup>,
    ) -> Option<u64> {
        let trimmed = raw_url.trim();
        let requested = if trimmed.is_empty() {
            "rustchrome://newtab".to_string()
        } else {
            let norm = normalize_omnibox_target(&self.settings, trimmed);
            if is_nav_url(&norm) {
                norm
            } else {
                "rustchrome://newtab".into()
            }
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let title = initial_title
            .filter(|t| !t.trim().is_empty())
            .map(safe_title)
            .unwrap_or_else(|| {
                if requested == "rustchrome://newtab" {
                    "New Tab".into()
                } else {
                    let h = host_of(&requested);
                    if h.is_empty() { requested.clone() } else { h }
                }
            });
        let history_trail = if !requested.is_empty() && requested != "about:blank" {
            vec![(requested.clone(), title.clone())]
        } else {
            Vec::new()
        };
        let tab = Tab {
            id,
            title,
            url: requested.clone(),
            favicon: String::new(),
            pinned,
            loading: false,
            audible: false,
            muted: false,
            media: TabMediaInfo::default(),
            mem_kb: None,
            ad_blocked: Arc::new(AtomicUsize::new(0)),
            ad_paused: Arc::new(AtomicBool::new(false)),
            images_blocked: Arc::new(AtomicBool::new(false)),
            blocked_domains: Arc::new(Mutex::new(HashMap::new())),
            current_host: Arc::new(Mutex::new(host_of(&requested))),
            allow_internal_nav: Arc::new(AtomicBool::new(false)),
            webview: None,
            sleeping: true,
            last_active_at: Instant::now(),
            group,
            history_trail,
            history_idx: 0,
            pending_step: 0,
            applied_zoom: 1.0,
            preview_data_url: None,
            preview_captured_at: None,
        };
        self.win_mut()?.tabs.push(tab);
        Some(id)
    }

    fn sync_tab_policy_flags(&self, tab_id: u64) {
        let Some(t) = self.tab(tab_id) else {
            return;
        };
        let h = host_of(&t.url);
        let paused = !h.is_empty()
            && self
                .adblock_exceptions
                .lock()
                .map(|ex| host_is_whitelisted(&h, &ex))
                .unwrap_or(false);
        let img_blk = !h.is_empty()
            && self
                .site_permissions
                .lock()
                .ok()
                .and_then(|m| m.get(&h).copied())
                .is_some_and(|p| p.images == PermissionState::Block);
        t.ad_paused.store(paused, Ordering::Relaxed);
        t.images_blocked.store(img_blk, Ordering::Relaxed);
    }

    fn sync_all_tab_policy_flags(&self) {
        for w in &self.windows {
            for t in &w.tabs {
                let h = host_of(&t.url);
                let paused = !h.is_empty()
                    && self
                        .adblock_exceptions
                        .lock()
                        .map(|ex| host_is_whitelisted(&h, &ex))
                        .unwrap_or(false);
                let img_blk = !h.is_empty()
                    && self
                        .site_permissions
                        .lock()
                        .ok()
                        .and_then(|m| m.get(&h).copied())
                        .is_some_and(|p| p.images == PermissionState::Block);
                t.ad_paused.store(paused, Ordering::Relaxed);
                t.images_blocked.store(img_blk, Ordering::Relaxed);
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
        self.closed_order.push(false);
        while self.closed_order.len() > MAX_CLOSED_TABS * 2 {
            self.closed_order.remove(0);
        }
    }

    fn sync_history_group(&mut self, url: &str, group: Option<TabGroup>) {
        if self.is_incognito() || !is_restorable_closed_url(url) {
            return;
        }
        if let Some(entry) = self.history.iter_mut().rev().find(|h| h.url == url)
            && entry.group != group
        {
            entry.group = group;
            self.dirty_history = true;
        }
    }

    fn record_window_session_groups(&mut self, w: &BrowserWindow) {
        if w.incognito || w.guest {
            return;
        }
        let session_tabs: Vec<SessionTab> = w
            .tabs
            .iter()
            .filter(|t| is_restorable_closed_url(&t.url))
            .map(|t| SessionTab {
                url: t.url.clone(),
                title: t.title.clone(),
                pinned: t.pinned,
                group: t.group.clone(),
            })
            .collect();
        if session_tabs.is_empty() {
            return;
        }
        let (grouped, ungrouped) = partition_session_groups(&session_tabs);
        for (grp, grp_tabs) in grouped {
            let already_last = self.closed_groups.last().is_some_and(|cg| {
                !cg.is_window
                    && cg.group == grp
                    && cg.tabs.iter().map(|x| &x.url).eq(grp_tabs.iter().map(|x| &x.url))
            });
            if !already_last {
                self.record_closed_group(grp, grp_tabs, false);
            }
        }
        if ungrouped.len() >= 2 {
            let win_name = ungrouped
                .iter()
                .find(|t| !t.title.trim().is_empty())
                .map(|t| t.title.clone())
                .unwrap_or_else(|| "Previous session".into());
            let already_last = self.closed_groups.last().is_some_and(|cg| {
                cg.is_window
                    && cg.tabs.iter().map(|x| &x.url).eq(ungrouped.iter().map(|x| &x.url))
            });
            if !already_last {
                self.record_closed_group(TabGroup { name: win_name, color: 0 }, ungrouped, true);
            }
        } else if let Some(single) = ungrouped.into_iter().next() {
            let already_last = self
                .closed_tabs
                .last()
                .is_some_and(|ct| ct.url == single.url);
            if !already_last {
                self.closed_tabs.push(single);
                while self.closed_tabs.len() > MAX_CLOSED_TABS {
                    self.closed_tabs.remove(0);
                }
                self.closed_order.push(false);
                while self.closed_order.len() > MAX_CLOSED_TABS * 2 {
                    self.closed_order.remove(0);
                }
            }
        }
    }

    fn record_closed_group(&mut self, group: TabGroup, tabs: Vec<SessionTab>, is_window: bool) {
        if self.is_incognito() {
            return;
        }
        let filtered: Vec<SessionTab> = tabs
            .into_iter()
            .filter(|t| is_restorable_closed_url(&t.url))
            .collect();
        if filtered.is_empty() {
            return;
        }
        self.closed_groups.push(ClosedGroup {
            group,
            tabs: filtered,
            closed_at: unix_now_secs(),
            is_window,
        });
        while self.closed_groups.len() > MAX_CLOSED_TABS {
            self.closed_groups.remove(0);
        }
        self.closed_order.push(true);
        while self.closed_order.len() > MAX_CLOSED_TABS * 2 {
            self.closed_order.remove(0);
        }
    }

    fn save_session_for(&self, w: &BrowserWindow) {
        if w.incognito {
            return;
        }
        let (tabs, active_index) = window_session_tabs(w);
        let session = SessionState {
            tabs,
            active_index,
            closed: self.closed_tabs.clone(),
            closed_groups: self.closed_groups.clone(),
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
        self.closed_groups = session
            .closed_groups
            .into_iter()
            .rev()
            .take(MAX_CLOSED_TABS)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        self.closed_order.clear();
        for _ in 0..self.closed_tabs.len() {
            self.closed_order.push(false);
        }
        for _ in 0..self.closed_groups.len() {
            self.closed_order.push(true);
        }

        match self.settings.effective_startup_mode() {
            StartupMode::Continue if !session.tabs.is_empty() => {
                self.start_pending = false;
                for entry in session.tabs.iter().take(MAX_SESSION_TABS) {
                    let target = if entry.url == "rustchrome://newtab" {
                        "rustchrome://newtab"
                    } else {
                        entry.url.as_str()
                    };
                    self.push_dormant_tab(
                        target,
                        entry.pinned,
                        Some(&entry.title),
                        entry.group.clone(),
                    );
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
                    self.push_dormant_tab(&u, false, None, None);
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
        while let Some(is_grp) = self.closed_order.pop() {
            if is_grp && !self.closed_groups.is_empty() {
                self.reopen_closed_group(event_loop, 0);
                return;
            }
            if !is_grp && !self.closed_tabs.is_empty() {
                self.reopen_closed_at(event_loop, 0);
                return;
            }
        }
        if !self.closed_tabs.is_empty() {
            self.reopen_closed_at(event_loop, 0);
        } else if !self.closed_groups.is_empty() {
            self.reopen_closed_group(event_loop, 0);
        }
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
            self.sync_internal_state();
            self.refresh_route_pages("rustchrome://history");
            self.sync_ui();
        }
    }

    fn reopen_closed_group(&mut self, event_loop: &ActiveEventLoop, ui_idx: usize) {
        let _ = event_loop;
        if self.is_incognito() {
            return;
        }
        let Some(vec_idx) = self.closed_groups.len().checked_sub(1 + ui_idx) else {
            return;
        };
        let cg = self.closed_groups.remove(vec_idx);
        let mut first_id = None;
        for entry in cg.tabs.iter().take(MAX_SESSION_TABS) {
            let grp = if cg.is_window {
                entry.group.clone()
            } else {
                Some(cg.group.clone())
            };
            if let Some(id) =
                self.push_dormant_tab(&entry.url, entry.pinned, Some(&entry.title), grp)
                && first_id.is_none()
            {
                first_id = Some(id);
            }
        }
        if let Some(fid) = first_id {
            self.start_pending = false;
            self.activate(fid);
        }
        self.save_session();
        self.sync_internal_state();
        self.refresh_route_pages("rustchrome://history");
        self.sync_ui();
    }

    fn open_history_group(&mut self, event_loop: &ActiveEventLoop, group: TabGroup) {
        let _ = event_loop;
        let mut seen = HashSet::new();
        let mut items: Vec<(String, String)> = Vec::new();
        for h in self.history.iter().rev() {
            if let Some(hg) = &h.group
                && hg.name == group.name
                && hg.color == group.color
                && seen.insert(h.url.clone())
            {
                items.push((h.url.clone(), h.title.clone()));
                if items.len() >= 12 {
                    break;
                }
            }
        }
        let mut first_id = None;
        for (url, title) in items.into_iter().rev() {
            if let Some(id) =
                self.push_dormant_tab(&url, false, Some(&title), Some(group.clone()))
                && first_id.is_none()
            {
                first_id = Some(id);
            }
        }
        if let Some(fid) = first_id {
            self.start_pending = false;
            self.activate(fid);
            self.save_session();
            self.sync_ui();
        }
    }

    fn close_tab(&mut self, id: u64, event_loop: &ActiveEventLoop) {
        self.close_tab_core(id, true, event_loop);
    }

    fn close_tab_core(&mut self, id: u64, record_closed: bool, event_loop: &ActiveEventLoop) {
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
        if record_closed {
            self.record_closed_tab(&pos);
        }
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
            w.tabs[pos].audible = false;
            w.tabs[pos].media = TabMediaInfo::default();
            w.tabs[pos].mem_kb = None;
            w.tabs[pos].preview_data_url = None;
            w.tabs[pos].preview_captured_at = None;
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
        let init_exts_now = !env.incognito && self.normal_ctx.is_none();
        if let Some(w) = self.win() {
            env.content_bounds = w.content_rect_for_tab(&self.settings, Some(id));
        }
        env.zoom = self.effective_zoom_for_url(&url);
        let (target_wv_url, disp_url, startup_warning) =
            if let Some(wv_url) = to_webview_url(&url) {
                (wv_url, url, None)
            } else {
                let host = host_of(&url);
                let is_allowed = self.allowed.lock().map(|a| a.contains(&host)).unwrap_or(false);
                if !is_allowed && let Some(t) = threat(&url) {
                    let token = self.next_warning_token(id);
                    if let Ok(mut s) = self.internal.lock() {
                        s.warnings.insert(
                            token.clone(),
                            WarningEntry {
                                url: url.clone(),
                                threat: t,
                            },
                        );
                    }
                    let warn_disp = format!("rustchrome://warning?token={token}");
                    let warn_wv = to_webview_url(&warn_disp)
                        .unwrap_or_else(|| initial_builder_url("newtab"));
                    (warn_wv, warn_disp, Some((token, url)))
                } else {
                    (url.clone(), url, None)
                }
            };
        let allow_internal_initial =
            is_internal_webview_url(&target_wv_url) || startup_warning.is_some();
        let built = {
            let ctx = self.ensure_ctx_kind(env.incognito, env.guest);
            let builder = WebViewBuilder::new_with_web_context(ctx);
            build_tab_from_env(
                env,
                id,
                builder,
                TabInit {
                    initial_url: Some(&target_wv_url),
                    display_url: disp_url.clone(),
                    allow_internal_initial,
                    pinned,
                    initial_title: Some(&title),
                },
            )
        };
        if let Some(fresh) = built {
            if let Some((token, orig_url)) = startup_warning {
                self.pending.insert(
                    id,
                    PendingWarning {
                        token,
                        url: orig_url,
                    },
                );
            }
            if init_exts_now && let Some(wv) = fresh.webview.as_ref() {
                self.maybe_init_profile_on_first_webview(wv);
            }
            if let Some(tab) = self.tab_mut(id) {
                tab.url = disp_url;
                tab.webview = fresh.webview;
                tab.favicon.clear();
                tab.current_host = fresh.current_host;
                tab.allow_internal_nav = fresh.allow_internal_nav;
                tab.ad_blocked = fresh.ad_blocked;
                tab.ad_paused = fresh.ad_paused;
                tab.images_blocked = fresh.images_blocked;
                tab.blocked_domains = fresh.blocked_domains;
                tab.sleeping = false;
                tab.loading = true;
                tab.applied_zoom = fresh.applied_zoom;
                tab.last_active_at = Instant::now();
            }
            self.sync_tab_policy_flags(id);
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
        if self.pending_addr_tab.is_some_and(|p| p != id) {
            self.pending_addr_tab = None;
        }
        let mut switched_away_id = None;
        if let Some(w) = self.win_mut() {
            let old_id = w.active;
            let split_id = w.split_tab;
            if old_id != id {
                if let Some(old_t) = w.tab_mut(old_id) {
                    old_t.last_active_at = Instant::now();
                    #[cfg(target_os = "windows")]
                    if split_id != Some(old_id)
                        && let Some(old_wv) = old_t.webview.as_ref()
                    {
                        set_webview_memory_low(old_wv, true);
                    }
                    if !old_t.sleeping
                        && old_t.url != "about:blank"
                        && old_t
                            .preview_captured_at
                            .is_none_or(|ts| ts.elapsed().as_secs() >= 4)
                    {
                        switched_away_id = Some(old_id);
                    }
                }
                if w.split_tab == Some(id) {
                    w.split_tab = Some(old_id);
                }
            }
            w.active = id;
            if let Some(new_t) = w.tab_mut(id) {
                new_t.last_active_at = Instant::now();
                #[cfg(target_os = "windows")]
                if !new_t.sleeping
                    && let Some(new_wv) = new_t.webview.as_ref()
                {
                    set_webview_memory_low(new_wv, false);
                }
            }
            w.window.focus_window();
        }
        #[cfg(target_os = "windows")]
        if let Some(old_tid) = switched_away_id
            && let Some(proxy) = self.proxy.clone()
            && let Some(old_wv) = self.tab(old_tid).and_then(|t| t.webview.as_ref())
        {
            capture_tab_preview(old_wv, old_tid, proxy);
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

    fn effective_zoom_for_url(&self, url: &str) -> f64 {
        if let Some(host) = normalize_zoom_host(url) {
            clamp_zoom(
                self.settings
                    .site_zoom
                    .get(&host)
                    .copied()
                    .unwrap_or(self.settings.zoom),
            )
        } else {
            1.0
        }
    }

    fn apply_zoom_if_needed(&mut self, id: u64) {
        let Some(url) = self.tab(id).map(|t| t.url.clone()) else {
            return;
        };
        let target = self.effective_zoom_for_url(&url);
        if let Some(t) = self.tab_mut(id)
            && (t.applied_zoom - target).abs() > 0.001
        {
            if let Some(wv) = t.webview.as_ref() {
                let _ = wv.zoom(target);
            }
            t.applied_zoom = target;
        }
    }

    fn apply_host_zoom(&mut self, host: &str, target: f64) {
        for w in &mut self.windows {
            for t in &mut w.tabs {
                if normalize_zoom_host(&t.url).as_deref() == Some(host) {
                    if let Some(wv) = t.webview.as_ref()
                        && (t.applied_zoom - target).abs() > 0.001
                    {
                        let _ = wv.zoom(target);
                    }
                    t.applied_zoom = target;
                }
            }
        }
    }

    fn set_default_zoom(&mut self, z: f64) {
        let clamped = clamp_zoom(z);
        self.settings.zoom = clamped;
        let site_zoom = self.settings.site_zoom.clone();
        self.persist_settings();
        for w in &mut self.windows {
            for t in &mut w.tabs {
                if let Some(host) = normalize_zoom_host(&t.url)
                    && !site_zoom.contains_key(&host)
                {
                    if let Some(wv) = t.webview.as_ref() {
                        let _ = wv.zoom(clamped);
                    }
                    t.applied_zoom = clamped;
                }
            }
        }
        self.sync_internal_state();
        self.sync_all_ui();
        self.refresh_route_pages("rustchrome://settings");
    }

    fn step_active_zoom(&mut self, delta: f64) {
        let Some((id, url, cur_applied)) = self
            .active_tab()
            .map(|t| (t.id, t.url.clone(), t.applied_zoom))
        else {
            return;
        };
        if let Some(host) = normalize_zoom_host(&url) {
            let cur = self.effective_zoom_for_url(&url);
            let next = clamp_zoom(cur + delta);
            if (next - clamp_zoom(self.settings.zoom)).abs() < 0.005 {
                self.settings.site_zoom.remove(&host);
            } else {
                self.settings.site_zoom.insert(host.clone(), next);
            }
            self.persist_settings();
            self.apply_host_zoom(&host, next);
            self.sync_internal_state();
            self.sync_all_ui();
            self.refresh_route_pages("rustchrome://settings");
        } else {
            let next = clamp_zoom(cur_applied + delta);
            if let Some(t) = self.tab_mut(id) {
                if let Some(wv) = t.webview.as_ref() {
                    let _ = wv.zoom(next);
                }
                t.applied_zoom = next;
            }
            self.sync_all_ui();
        }
    }

    fn reset_active_zoom(&mut self) {
        let Some((id, url)) = self.active_tab().map(|t| (t.id, t.url.clone())) else {
            return;
        };
        if let Some(host) = normalize_zoom_host(&url) {
            self.settings.site_zoom.remove(&host);
            let def_z = clamp_zoom(self.settings.zoom);
            self.persist_settings();
            self.apply_host_zoom(&host, def_z);
            self.sync_internal_state();
            self.sync_all_ui();
            self.refresh_route_pages("rustchrome://settings");
        } else {
            if let Some(t) = self.tab_mut(id) {
                if let Some(wv) = t.webview.as_ref() {
                    let _ = wv.zoom(1.0);
                }
                t.applied_zoom = 1.0;
            }
            self.sync_all_ui();
        }
    }

    fn set_zoom(&mut self, z: f64) {
        self.set_default_zoom(z);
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
            "zoom_in" => self.step_active_zoom(0.1),
            "zoom_out" => self.step_active_zoom(-0.1),
            "zoom_reset" => self.reset_active_zoom(),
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
        let reading_list: Vec<ReadingListItem> = load_profile_json(name, "reading_list.json", None);
        let saved_groups: Vec<SavedTabGroup> = load_profile_json(name, "saved_groups.json", None);
        let legacy_hist = legacy_history_file(name);
        let history: Vec<HistoryEntry> =
            load_profile_json(name, "history.json", Some(&legacy_hist));
        let mut downloads: Vec<DownloadEntry> = load_profile_json(name, "downloads.json", None);
        normalize_loaded_downloads(&mut downloads);
        let extensions: Vec<ExtensionRecord> = load_profile_json(name, "extensions.json", None);
        let mut ws_store: WorkspaceStore = load_profile_json(name, "workspaces.json", None);
        let ws_fallback = ensure_default_workspace(&mut ws_store.list);
        self.active_workspace_id = if ws_store.list.iter().any(|w| w.id == ws_store.active_id) {
            ws_store.active_id
        } else {
            ws_fallback
        };
        self.workspaces = ws_store.list;
        let max_dl_id = downloads.iter().map(|d| d.id).max().unwrap_or(0);
        if self.next_dl_id.load(Ordering::Relaxed) <= max_dl_id {
            self.next_dl_id.store(max_dl_id + 1, Ordering::Relaxed);
        }
        self.settings = settings;
        self.env_hw_accel = self.settings.hardware_acceleration;
        self.env_language = self.settings.language.clone();
        self.bookmarks = bookmarks;
        self.reading_list = reading_list;
        self.saved_groups = saved_groups;
        self.history = history;
        self.downloads = downloads;
        self.extensions = extensions;
        self.passwords = load_vault(name);
        self.passwords_scan = None;
        self.passwords_status.clear();
        self.pending_pw_save = None;
        self.extensions_status.clear();
        self.chrome_sync_status.clear();
        self.adblock_flag.store(self.settings.adblock, Ordering::Relaxed);
        self.gpc_flag.store(self.settings.send_gpc, Ordering::Relaxed);
        self.dnt_flag.store(self.settings.send_dnt, Ordering::Relaxed);
        self.third_party_flag
            .store(self.settings.block_third_party_trackers, Ordering::Relaxed);
        self.cookie_banner_flag
            .store(self.settings.block_cookie_banners, Ordering::Relaxed);
        if let Ok(mut fe) = self.filter_engine.write() {
            *fe = FilterEngine::new();
        }
        if (self.settings.adblock || !self.settings.filter_lists.is_empty())
            && let Some(proxy) = self.proxy.clone()
        {
            spawn_filter_reload(
                &self.active_profile,
                None,
                None,
                String::new(),
                self.feed_refresh(),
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
        self.bump_ui_static();
        if let Ok(mut lang) = self.language_shared.lock() {
            *lang = self.settings.language.clone();
        }
        if let Ok(mut su) = self.search_url_shared.lock() {
            *su = self.settings.search_url.clone();
        }
        self.sync_custom_shortcuts();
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
        self.closed_groups.clear();
        self.closed_order.clear();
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
        self.refresh_jump_list();
        self.switch_profile(event_loop, &name);
    }

    fn refresh_jump_list(&self) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = update_jump_list(&exe, &self.profiles);
        }
    }

    fn open_incognito(&mut self, event_loop: &ActiveEventLoop) {
        self.spawn_window_with_mode(event_loop, true, false, Vec::new(), 0);
    }

    fn open_guest(&mut self, event_loop: &ActiveEventLoop) {
        self.spawn_window_with_mode(event_loop, true, true, Vec::new(), 0);
    }

    fn cleanup_incognito_storage(&mut self) {
        if !self.windows.iter().any(|w| w.incognito && !w.guest) {
            self.incognito_ctx = None;
            let dir = std::env::temp_dir().join("rust-chrome-incognito");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn cleanup_guest_storage(&mut self) {
        if !self.windows.iter().any(|w| w.guest) {
            self.guest_ctx = None;
            let dir = std::env::temp_dir().join("rust-chrome-guest");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn leave_incognito(&mut self) {
        self.profiles.retain(|p| !p.incognito);
        let saved: Vec<Profile> = self.profiles.clone();
        save_json("accounts.json", &saved);
    }

    fn sync_custom_shortcuts(&self) {
        if let Ok(mut guard) = self.custom_shortcuts.lock() {
            *guard = self.settings.custom_shortcuts.clone();
        }
    }

    fn persist_workspaces(&self) {
        self.bump_ui_static();
        if !self.is_incognito() {
            let store = WorkspaceStore {
                active_id: self.active_workspace_id.clone(),
                list: self.workspaces.clone(),
            };
            save_profile_json(&self.active_profile, "workspaces.json", &store);
        }
    }

    fn sync_active_workspace_snapshot(&mut self) {
        if self.is_incognito() {
            return;
        }
        let Some((tabs, active_idx)) = self
            .win()
            .filter(|w| !w.incognito && !w.guest && !w.app_mode)
            .or_else(|| {
                self.windows
                    .iter()
                    .find(|w| !w.incognito && !w.guest && !w.app_mode)
            })
            .map(window_session_tabs)
        else {
            return;
        };
        if let Some(ws) = self
            .workspaces
            .iter_mut()
            .find(|w| w.id == self.active_workspace_id)
        {
            ws.tabs = tabs;
            ws.active_idx = active_idx;
        }
        self.persist_workspaces();
    }

    fn switch_workspace(&mut self, event_loop: &ActiveEventLoop, target_id: &str) {
        if self
            .win()
            .is_none_or(|w| w.incognito || w.guest || w.app_mode)
        {
            return;
        }
        if target_id == self.active_workspace_id
            || !self.workspaces.iter().any(|w| w.id == target_id)
        {
            return;
        }
        self.flush_dirty_state();
        let (cur_tabs, cur_active_idx, old_ids) = {
            let Some(w) = self.win_mut() else { return };
            let (tabs, active_idx) = window_session_tabs(w);
            let old_ids: Vec<u64> = w.tabs.iter().map(|t| t.id).collect();
            w.close_ext_popup();
            w.split_tab = None;
            w.tabs.clear();
            w.active = 0;
            (tabs, active_idx, old_ids)
        };
        for tid in &old_ids {
            if let Some(p) = self.pending.remove(tid)
                && let Ok(mut s) = self.internal.lock()
            {
                s.warnings.remove(&p.token);
            }
        }
        if self
            .reading_pending_tab
            .is_some_and(|tid| old_ids.contains(&tid))
        {
            self.reading_pending_tab = None;
        }
        if self
            .pending_pw_save
            .as_ref()
            .is_some_and(|p| old_ids.contains(&p.tab_id))
        {
            self.pending_pw_save = None;
        }
        if self
            .pending_addr_tab
            .is_some_and(|tid| old_ids.contains(&tid))
        {
            self.pending_addr_tab = None;
        }

        let Some((target_tabs, target_active_idx)) = switch_workspace_store(
            &mut self.workspaces,
            &mut self.active_workspace_id,
            target_id,
            cur_tabs,
            cur_active_idx,
        ) else {
            return;
        };

        if target_tabs.is_empty() {
            self.open_tab(event_loop, None, false, None);
        } else {
            let mut ids = Vec::with_capacity(target_tabs.len());
            for entry in target_tabs.iter().take(MAX_SESSION_TABS) {
                if let Some(tid) = self.push_dormant_tab(
                    &entry.url,
                    entry.pinned,
                    Some(&entry.title),
                    entry.group.clone(),
                ) {
                    ids.push(tid);
                }
            }
            if let Some(&act_id) = ids.get(target_active_idx.min(ids.len().saturating_sub(1))) {
                self.activate(act_id);
            } else {
                self.open_tab(event_loop, None, false, None);
            }
        }
        self.save_session();
        self.persist_workspaces();
        self.layout_all();
        self.sync_all_ui();
    }

    fn create_workspace(&mut self, event_loop: &ActiveEventLoop, raw_name: &str, color: u8) {
        if self
            .win()
            .is_none_or(|w| w.incognito || w.guest || w.app_mode)
            || self.workspaces.len() >= MAX_WORKSPACES
        {
            return;
        }
        let clean_name = sanitize_workspace_name(raw_name);
        let slug: String = clean_name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .chars()
            .take(20)
            .collect();
        let base = if slug.is_empty() {
            "ws".to_string()
        } else {
            slug
        };
        let mut id = base.clone();
        let mut n = 2usize;
        while self.workspaces.iter().any(|w| w.id == id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        let c = color % (TAB_GROUP_COLORS.len().max(1) as u8);
        self.workspaces.push(WorkspaceEntry {
            id: id.clone(),
            name: clean_name,
            color: c,
            tabs: Vec::new(),
            active_idx: 0,
        });
        self.switch_workspace(event_loop, &id);
    }

    fn rename_workspace(&mut self, id: &str, raw_name: &str, color: u8) {
        if self.is_incognito() {
            return;
        }
        let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == id) else {
            return;
        };
        ws.name = sanitize_workspace_name(raw_name);
        ws.color = color % (TAB_GROUP_COLORS.len().max(1) as u8);
        self.persist_workspaces();
        self.sync_all_ui();
    }

    fn delete_workspace(&mut self, event_loop: &ActiveEventLoop, id: &str) {
        if self.is_incognito()
            || self.workspaces.len() <= 1
            || !self.workspaces.iter().any(|w| w.id == id)
        {
            return;
        }
        if id == self.active_workspace_id {
            let Some(other_id) = self
                .workspaces
                .iter()
                .find(|w| w.id != id)
                .map(|w| w.id.clone())
            else {
                return;
            };
            self.switch_workspace(event_loop, &other_id);
        }
        self.workspaces.retain(|w| w.id != id);
        self.persist_workspaces();
        self.sync_all_ui();
    }

    fn find_window_at_screen(&self, sx: f64, sy: f64) -> Option<u64> {
        let cur = self.win()?;
        if cur.app_mode {
            return None;
        }
        let bounds: Vec<WindowScreenBounds> = self
            .windows
            .iter()
            .filter(|w| !w.profile_picker)
            .filter_map(|w| {
                let pos = w.window.outer_position().ok()?.to_logical::<f64>(w.dpr);
                let sz = w.window.inner_size().to_logical::<f64>(w.dpr);
                Some(WindowScreenBounds {
                    token: w.token,
                    incognito: w.incognito,
                    guest: w.guest,
                    app_mode: w.app_mode,
                    x: pos.x,
                    y: pos.y,
                    w: sz.width,
                    h: sz.height,
                })
            })
            .collect();
        find_target_window_at(&bounds, cur.token, cur.incognito, cur.guest, sx, sy)
    }

    fn move_tab_to_new_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: u64,
        spawn_pos: Option<(f64, f64)>,
    ) {
        let extracted = self.win_mut().and_then(|w| {
            if w.app_mode || w.tabs.len() <= 1 {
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
            Some((w.incognito, w.guest, seed))
        });
        if let Some((inco, guest, seed)) = extracted {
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
            if let Some(new_tok) = self.spawn_window_with_mode(event_loop, inco, guest, vec![seed], 0)
                && let Some((px, py)) = spawn_pos
                && let Some(nw) = self.windows.iter().find(|w| w.token == new_tok)
            {
                nw.window
                    .set_outer_position(winit::dpi::LogicalPosition::new(px.max(0.0), py.max(0.0)));
                nw.window.focus_window();
            }
            self.save_session();
            self.sync_internal_state();
            self.sync_all_ui();
            self.refresh_route_pages("rustchrome://tasks");
        }
    }

    fn move_tab_to_existing_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: u64,
        target_win: u64,
    ) {
        let target_ok = self.win().is_some_and(|src| {
            !src.app_mode
                && src.token != target_win
                && self.windows.iter().any(|tw| {
                    tw.token == target_win
                        && !tw.app_mode
                        && tw.incognito == src.incognito
                        && tw.guest == src.guest
                })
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
    }

    fn confirm_exit_ok(&self) -> bool {
        let active_dls = self.active_download_count();
        let multi_tab_warn = self.settings.confirm_close_multi_tab
            && self.windows.len() == 1
            && self.win().is_some_and(|w| w.tabs.len() > 1);
        if active_dls == 0 && !multi_tab_warn {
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
            } else if active_dls > 1 {
                format!("{active_dls} downloads are still in progress. Exit rust-chrome anyway?")
            } else {
                let cnt = self.win().map(|w| w.tabs.len()).unwrap_or(0);
                format!("Close {cnt} open tabs and exit rust-chrome?")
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
            self.closed_groups.clear();
            self.closed_order.clear();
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
        self.refresh_jump_list();
        self.bump_ui_static();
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
        self.bump_ui_static();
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
        self.persist_bookmarks();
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
        let target_url = normalize_omnibox_target(&self.settings, url);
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

    fn bump_ui_static(&self) {
        self.ui_static_rev
            .set(self.ui_static_rev.get().wrapping_add(1));
    }

    fn persist_settings(&self) {
        self.bump_ui_static();
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "settings.json", &self.settings);
        }
    }

    fn persist_downloads(&self) {
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "downloads.json", &self.downloads);
        }
    }

    fn is_site_muted(&self, url: &str) -> bool {
        let Some(norm_host) = normalize_permission_host(url) else {
            return false;
        };
        self.site_permissions
            .lock()
            .ok()
            .and_then(|m| m.get(&norm_host).map(|sp| sp.sound == PermissionState::Block))
            .unwrap_or(false)
    }

    fn apply_site_permission_change(
        &mut self,
        norm_host: &str,
        kind: &str,
        parsed: PermissionState,
    ) -> bool {
        let mut valid = false;
        let mut updated_entry = SitePermissions::default();
        if let Ok(mut sp) = self.site_permissions.lock() {
            let mut entry = sp.get(norm_host).copied().unwrap_or_default();
            if entry.set(kind, parsed) {
                valid = true;
                if entry.is_all_default() {
                    sp.remove(norm_host);
                } else {
                    sp.insert(norm_host.to_string(), entry);
                }
                updated_entry = entry;
                self.settings.permissions = sp.clone();
            }
        }
        if !valid {
            return false;
        }
        #[cfg(target_os = "windows")]
        if let Some(wv) = self.any_webview() {
            apply_webview_permission(wv, norm_host, kind, parsed);
        }
        for w in &mut self.windows {
            for t in &mut w.tabs {
                if normalize_permission_host(&t.url).as_deref() == Some(norm_host) {
                    if kind == "sound" {
                        t.muted = parsed == PermissionState::Block;
                    }
                    #[cfg(target_os = "windows")]
                    if let Some(wv) = t.webview.as_ref() {
                        apply_site_runtime_flags(wv, &updated_entry);
                    }
                }
            }
        }
        self.sync_all_tab_policy_flags();
        self.persist_settings();
        self.refresh_route_pages("rustchrome://settings");
        self.sync_all_ui();
        true
    }

    fn maybe_refresh_tab_memory(&mut self, force: bool) {
        let now = Instant::now();
        if !force
            && self
                .last_mem_probe
                .is_some_and(|prev| now.duration_since(prev).as_secs() < 4)
        {
            return;
        }
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        self.last_mem_probe = Some(now);
        #[cfg(target_os = "windows")]
        if let Some(wv) = self.any_webview() {
            probe_renderer_memory(wv, proxy);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = proxy;
    }

    fn persist_extensions(&self) {
        self.bump_ui_static();
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "extensions.json", &self.extensions);
        }
    }

    fn persist_bookmarks(&self) {
        self.bump_ui_static();
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "bookmarks.json", &self.bookmarks);
        }
    }

    fn persist_reading_list(&self) {
        self.bump_ui_static();
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "reading_list.json", &self.reading_list);
        }
    }

    fn persist_saved_groups(&self) {
        self.bump_ui_static();
        if !self.is_incognito() {
            save_profile_json(&self.active_profile, "saved_groups.json", &self.saved_groups);
        }
    }

    fn sync_side_panel_layout(&mut self) {
        let settings = self.settings.clone();
        let proxy = self.proxy.clone();
        let shortcuts = self.custom_shortcuts.clone();
        let cur_tok = self.current_win;
        let ui_ctx = self.ui_ctx.get_or_insert_with(|| WebContext::new(Some(base_dir().join("ui-webview"))));
        if let Some(w) = self.windows.iter_mut().find(|w| w.token == cur_tok)
            && w.side_panel_open
            && let Some(p) = proxy
        {
            w.ensure_side_panel(ui_ctx, &settings, p, shortcuts);
        }
        self.layout_all();
        self.sync_ui();
    }

    fn refresh_route_pages(&self, route_url: &str) {
        self.bump_ui_static();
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
        if auto_open_bubble {
            self.sync_internal_state();
        } else {
            self.sync_internal_downloads();
        }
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
        #[cfg(target_os = "windows")]
        {
            let tb_state = compute_download_taskbar_state(&self.downloads);
            TASKBAR_PROGRESS.with(|cell| {
                let mut tb = cell.borrow_mut();
                for w in &self.windows {
                    if !w.profile_picker {
                        tb.set_window_progress(w.hwnd_raw(), tb_state);
                    }
                }
            });
        }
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
            let nav_target = normalize_omnibox_target(&self.settings, trimmed);
            seen.insert(nav_target.clone());
            let is_site_shortcut = resolve_site_search_query(&self.settings.site_searches, trimmed).is_some();
            let is_direct_url = !is_site_shortcut
                && !trimmed.contains(' ')
                && (trimmed.contains('.') || low_q == "localhost" || low_q.starts_with("localhost:"));
            items.push(serde_json::json!({
                "kind": if is_direct_url { "visit" } else { "search" },
                "title": if is_direct_url {
                    format!("Open {trimmed}")
                } else {
                    format!(
                        "Search {} for \"{trimmed}\"",
                        search_engine_name(&nav_target)
                    )
                },
                "url": nav_target,
            }));
        }

        // 1b) Omnibox Calculator (zero-network local evaluator).
        if !is_schemed
            && let Some(calc_val) = eval_omnibox_calc(trimmed)
        {
            items.push(serde_json::json!({
                "kind": "calc",
                "title": calc_val,
                "calcValue": calc_val,
                "url": "",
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
        self.spawn_window_mode(
            event_loop,
            WindowMode {
                incognito,
                guest: false,
                app_mode: false,
            },
            seeds,
            active_idx,
        )
    }

    fn spawn_window_with_mode(
        &mut self,
        event_loop: &ActiveEventLoop,
        incognito: bool,
        guest: bool,
        seeds: Vec<TabSeed>,
        active_idx: usize,
    ) -> Option<u64> {
        self.spawn_window_mode(
            event_loop,
            WindowMode {
                incognito,
                guest,
                app_mode: false,
            },
            seeds,
            active_idx,
        )
    }

    fn spawn_window_mode(
        &mut self,
        event_loop: &ActiveEventLoop,
        mode: WindowMode,
        seeds: Vec<TabSeed>,
        active_idx: usize,
    ) -> Option<u64> {
        let guest = mode.guest;
        let app_mode = mode.app_mode && !seeds.is_empty();
        let effective_inco = mode.incognito || guest;
        let pal = mode_palette(&self.settings, effective_inco, guest);
        let title = if guest {
            "Guest — rust-chrome"
        } else if effective_inco {
            "Incognito — rust-chrome"
        } else if app_mode {
            seeds
                .first()
                .map(|s| {
                    if s.title.trim().is_empty() {
                        s.url.as_str()
                    } else {
                        s.title.as_str()
                    }
                })
                .unwrap_or("rust-chrome")
        } else {
            "rust-chrome"
        };
        let attrs = Window::default_attributes()
            .with_title(title)
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(true)
            .with_window_icon(load_small_window_icon())
            .with_inner_size(if app_mode {
                LogicalSize::new(1080.0, 740.0)
            } else {
                LogicalSize::new(1280.0, 820.0)
            })
            .with_min_inner_size(LogicalSize::new(760.0, 480.0))
            .with_theme(Some(if pal.dark {
                WinitTheme::Dark
            } else {
                WinitTheme::Light
            }));
        #[cfg(target_os = "windows")]
        let attrs = attrs.with_taskbar_icon(load_window_icon());
        let window = event_loop.create_window(attrs).ok()?;
        let dpr = window.scale_factor();
        let w = window.inner_size().to_logical::<f64>(dpr).width;
        let proxy = self.proxy.clone()?;
        let reveal_proxy = proxy.clone();
        let tok = self.next_win_token;
        self.next_win_token += 1;
        let p = proxy.clone();
        let top_h = if app_mode {
            APP_BAR_H
        } else {
            let base_h = if self.settings.vertical_tabs {
                NAV_H
            } else {
                CHROME_H
            };
            if self.settings.show_bookmarks_bar && !guest {
                base_h + BM_BAR_H
            } else {
                base_h
            }
        };
        let ui_builder = WebViewBuilder::new_with_web_context(self.ensure_ui_ctx())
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
            attach_accelerators(&u, proxy.clone(), tok, self.custom_shortcuts.clone());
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
            side_panel: None,
            side_panel_open: false,
            ui_overlay: false,
            fullscreen: false,
            ext_popup: None,
            ext_popup_key: None,
            ext_popup_size: (360.0, 480.0),
            ext_action_runner: None,
            incognito: effective_inco,
            guest,
            app_mode,
            profile_picker: false,
            tabs: Vec::new(),
            active: 0,
            split_tab: None,
            split_ratio: 0.5,
            splitting_drag: false,
            cursor_pos: (0.0, 0.0),
            last_split_click: None,
            was_maximized: false,
            dpr,
            last_ui_static_rev: Cell::new(0),
            reveal_pending: true,
        };
        if self.settings.vertical_tabs && !app_mode {
            let shortcuts = self.custom_shortcuts.clone();
            let settings_ref = &self.settings;
            let ui_ctx = self
                .ui_ctx
                .get_or_insert_with(|| WebContext::new(Some(base_dir().join("ui-webview"))));
            bw.ensure_sidebar(ui_ctx, settings_ref, proxy, shortcuts);
        }
        bw.apply_titlebar_blend(&self.settings);
        let is_first_window = self.windows.is_empty();
        self.windows.push(bw);
        self.current_win = tok;
        self.sync_internal_state();

        if !seeds.is_empty() {
            self.start_pending = false;
            let mut opened_ids = Vec::with_capacity(seeds.len());
            for seed in &seeds {
                if let Some(tid) = self.push_dormant_tab(
                    &seed.url,
                    seed.pinned,
                    Some(&seed.title),
                    seed.group.clone(),
                ) {
                    opened_ids.push(tid);
                }
            }
            if let Some(&act_id) = opened_ids
                .get(active_idx.min(opened_ids.len().saturating_sub(1)))
            {
                self.activate(act_id);
            }
        } else if is_first_window && !effective_inco {
            self.restore_or_start(event_loop);
        } else if effective_inco {
            let _ = self.open_tab(event_loop, Some("rustchrome://newtab"), false, None);
        } else {
            self.new_tab(event_loop);
        }
        self.sync_internal_state();
        self.sync_ui();
        self.layout();
        self.set_title();
        // Both webviews exist now; give them a moment to paint their first frame before the
        // window is shown. The timer also covers a page that never reports `loading == false`.
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let _ = reveal_proxy.send_event(Cmd::RevealWindow(tok));
        });
        Some(tok)
    }

    fn feed_refresh(&self) -> FeedRefresh {
        if self.settings.auto_update_filter_lists {
            FeedRefresh::WhenStale
        } else {
            FeedRefresh::Never
        }
    }

    fn reveal_window(&mut self, token: u64) {
        if let Some(w) = self
            .windows
            .iter_mut()
            .find(|w| w.token == token && w.reveal_pending)
        {
            w.reveal_pending = false;
            w.window.set_visible(true);
            w.window.focus_window();
        }
    }

    fn spawn_profile_picker_window(&mut self, event_loop: &ActiveEventLoop) -> Option<u64> {
        if let Some(existing) = self.windows.iter().find(|w| w.profile_picker) {
            existing.window.focus_window();
            self.current_win = existing.token;
            return Some(existing.token);
        }
        let pal = mode_palette(&self.settings, false, false);
        let attrs = Window::default_attributes()
            .with_title("Choose a profile — rust-chrome")
            .with_decorations(false)
            .with_resizable(true)
            .with_window_icon(load_small_window_icon())
            .with_inner_size(LogicalSize::new(760.0, 540.0))
            .with_min_inner_size(LogicalSize::new(620.0, 440.0))
            .with_theme(Some(if pal.dark {
                WinitTheme::Dark
            } else {
                WinitTheme::Light
            }));
        #[cfg(target_os = "windows")]
        let attrs = attrs.with_taskbar_icon(load_window_icon());
        let window = event_loop.create_window(attrs).ok()?;
        let dpr = window.scale_factor();
        let tok = self.next_win_token;
        self.next_win_token += 1;
        let winit_id = window.id();
        let bw = BrowserWindow {
            token: tok,
            winit_id,
            window: Arc::new(window),
            ui: None,
            sidebar: None,
            sidebar_anim_gen: 0,
            sidebar_anim_wide: false,
            side_panel: None,
            side_panel_open: false,
            ui_overlay: false,
            fullscreen: false,
            ext_popup: None,
            ext_popup_key: None,
            ext_popup_size: (360.0, 480.0),
            ext_action_runner: None,
            incognito: false,
            guest: false,
            app_mode: false,
            profile_picker: true,
            tabs: Vec::new(),
            active: 0,
            split_tab: None,
            split_ratio: 0.5,
            splitting_drag: false,
            cursor_pos: (0.0, 0.0),
            last_split_click: None,
            was_maximized: false,
            dpr,
            last_ui_static_rev: Cell::new(0),
            reveal_pending: false,
        };
        bw.apply_titlebar_blend(&self.settings);
        self.windows.push(bw);
        self.current_win = tok;
        self.sync_internal_state();
        let _ = self.open_tab(event_loop, Some("rustchrome://profile-picker"), false, None);
        Some(tok)
    }

    fn close_profile_picker_windows(&mut self, event_loop: &ActiveEventLoop) {
        let picker_ids: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|w| w.profile_picker)
            .map(|w| w.winit_id)
            .collect();
        for wid in picker_ids {
            self.close_window(event_loop, wid, false);
        }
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
        if !removed.incognito && !removed.app_mode && !removed.profile_picker {
            if !self.windows.iter().any(|w| !w.incognito && !w.app_mode && !w.profile_picker) {
                if self.settings.effective_startup_mode() != StartupMode::Continue {
                    self.record_window_session_groups(&removed);
                }
                self.save_session_for(&removed);
            } else {
                let win_tabs: Vec<SessionTab> = removed
                    .tabs
                    .iter()
                    .map(|t| SessionTab {
                        url: t.url.clone(),
                        title: t.title.clone(),
                        pinned: t.pinned,
                        group: t.group.clone(),
                    })
                    .collect();
                let win_name = removed
                    .active_tab()
                    .filter(|t| !t.title.trim().is_empty())
                    .map(|t| t.title.clone())
                    .unwrap_or_else(|| "Closed window".into());
                self.record_closed_group(
                    TabGroup {
                        name: win_name,
                        color: 0,
                    },
                    win_tabs,
                    true,
                );
                self.save_session();
            }
        }
        for t in &removed.tabs {
            if let Some(p) = self.pending.remove(&t.id)
                && let Ok(mut s) = self.internal.lock()
            {
                s.warnings.remove(&p.token);
            }
        }
        self.cleanup_incognito_storage();
        self.cleanup_guest_storage();
        self.current_win = self.windows.first().map(|w| w.token).unwrap_or(0);
        if self.windows.is_empty() {
            if !removed.incognito && !removed.guest && !removed.app_mode {
                let (tabs, active_idx) = window_session_tabs(&removed);
                if let Some(ws) = self
                    .workspaces
                    .iter_mut()
                    .find(|w| w.id == self.active_workspace_id)
                {
                    ws.tabs = tabs;
                    ws.active_idx = active_idx;
                }
                self.persist_workspaces();
            }
            if self.settings.clear_cookies_on_exit && !removed.incognito {
                #[cfg(target_os = "windows")]
                if let Some(wv) = removed.any_webview() {
                    clear_webview_browsing_data(wv, "all", false, true, false);
                }
            }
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
        | Cmd::ToggleMuteSite(id)
        | Cmd::MediaControl { id, .. }
        | Cmd::TogglePip(id)
        | Cmd::TabMediaSnapshot { id, .. }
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
        | Cmd::TearOffTab { id, .. }
        | Cmd::TabHoverPreview(id)
        | Cmd::TabPreviewReady { id, .. }
        | Cmd::SplitWithTab(id)
        | Cmd::PasswordCapture { tab_id: id, .. }
        | Cmd::AddressAutofillPrompt(id) => Some(*id),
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
        if let Some(prof_req) = self.launch_opts.profile.take()
            && let Some(matched) = self
                .profiles
                .iter()
                .find(|p| !p.incognito && p.name.eq_ignore_ascii_case(prof_req.trim()))
                .map(|p| p.name.clone())
            && matched != self.active_profile
        {
            self.active_profile = matched.clone();
            self.load_profile_state(&matched);
            self.apply_browser_theme();
        }
        let open_urls = std::mem::take(&mut self.launch_opts.open_urls);
        let open_seeds: Vec<TabSeed> = open_urls
            .iter()
            .filter_map(|u| {
                let target = normalize_omnibox_target(&self.settings, u);
                if is_nav_url(&target) {
                    Some(TabSeed {
                        title: host_of(&target),
                        url: target,
                        pinned: false,
                        group: None,
                    })
                } else {
                    None
                }
            })
            .collect();
        if let Some(app_u) = self.launch_opts.app_url.take() {
            let target = normalize_omnibox_target(&self.settings, &app_u);
            let low = target.to_ascii_lowercase();
            let spawned = if (low.starts_with("http://") || low.starts_with("https://"))
                && !is_internal_webview_url(&target)
            {
                let seed = TabSeed {
                    title: host_of(&target),
                    url: target,
                    pinned: false,
                    group: None,
                };
                self.spawn_window_mode(
                    event_loop,
                    WindowMode {
                        incognito: false,
                        guest: false,
                        app_mode: true,
                    },
                    vec![seed],
                    0,
                )
                .is_some()
            } else {
                false
            };
            if !spawned && self.spawn_window(event_loop, false, Vec::new(), 0).is_none() {
                event_loop.exit();
                return;
            }
        } else if self.launch_opts.incognito {
            if self
                .spawn_window(event_loop, true, open_seeds, 0)
                .is_none()
            {
                event_loop.exit();
                return;
            }
        } else if self.launch_opts.profile_picker
            || (open_seeds.is_empty()
                && !self.launch_opts.new_window
                && self.profiles.iter().filter(|p| !p.incognito).count() > 1
                && self.profile_picker_prefs.show_on_startup)
        {
            if self.spawn_profile_picker_window(event_loop).is_none()
                && self.spawn_window(event_loop, false, Vec::new(), 0).is_none()
            {
                event_loop.exit();
                return;
            }
        } else if self
            .spawn_window(event_loop, false, open_seeds, 0)
            .is_none()
        {
            event_loop.exit();
            return;
        }
        self.refresh_jump_list();
        if self.passwords.is_empty() {
            self.passwords = load_vault(&self.active_profile);
        }
        if self.chrome_profiles.is_empty() {
            self.chrome_profiles = list_chrome_profiles();
        }
        self.sync_internal_state();
        if self.settings.adblock || !self.settings.filter_lists.is_empty() {
            spawn_filter_reload(
                &self.active_profile,
                None,
                None,
                String::new(),
                self.feed_refresh(),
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
            WindowEvent::Focused(focused) => {
                if let Some(w) = self.windows.iter_mut().find(|w| w.winit_id == id) {
                    if focused {
                        self.current_win = w.token;
                    } else if w.splitting_drag {
                        w.splitting_drag = false;
                        #[cfg(target_os = "windows")]
                        set_split_drag_capture(&w.window, false);
                    }
                }
            }
            WindowEvent::Resized(_) => {
                let mut max_changed = None;
                if let Some(w) = self.windows.iter_mut().find(|w| w.winit_id == id) {
                    let is_max = w.window.is_maximized();
                    if is_max != w.was_maximized {
                        w.was_maximized = is_max;
                        w.apply_titlebar_blend(&self.settings);
                        max_changed = Some(w.token);
                    }
                    w.layout(&self.settings);
                }
                if let Some(tok) = max_changed {
                    self.current_win = tok;
                    self.sync_ui();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let mut layout_needed = false;
                if let Some(w) = self.windows.iter_mut().find(|w| w.winit_id == id) {
                    let pos = position.to_logical::<f64>(w.dpr);
                    w.cursor_pos = (pos.x, pos.y);
                    if w.splitting_drag {
                        if let Some((start_x, _, gap)) = w.split_geometry(&self.settings) {
                            let (win_w, _) = w.size();
                            let edge = w.edge_pad();
                            let sp_w = w.side_panel_w(&self.settings);
                            let avail_w = (win_w - edge - sp_w - start_x).max(1.0);
                            if avail_w > gap + 40.0 {
                                let next_ratio = ((pos.x - start_x) / avail_w).clamp(0.25, 0.75);
                                if (w.split_ratio - next_ratio).abs() > 0.002 {
                                    w.split_ratio = next_ratio;
                                    layout_needed = true;
                                }
                            }
                        }
                        w.window.set_cursor(CursorIcon::ColResize);
                    } else {
                        let (ww, wh) = w.size();
                        let lay = HitZoneLayout {
                            w: ww,
                            h: wh,
                            top_h: w.top_chrome_h(&self.settings),
                            split_band: w.split_divider_band(&self.settings),
                            can_resize: !w.fullscreen && !w.window.is_maximized(),
                        };
                        let cur = match hit_test_window_zone(pos.x, pos.y, &lay) {
                            WindowHitZone::SplitDivider => CursorIcon::ColResize,
                            WindowHitZone::Resize(dir) => resize_cursor_for(dir),
                            WindowHitZone::None => CursorIcon::Default,
                        };
                        w.window.set_cursor(cur);
                    }
                    if layout_needed {
                        w.layout(&self.settings);
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                let mut reset_split = false;
                if let Some(w) = self.windows.iter_mut().find(|w| w.winit_id == id) {
                    let (cx, cy) = w.cursor_pos;
                    let (ww, wh) = w.size();
                    let lay = HitZoneLayout {
                        w: ww,
                        h: wh,
                        top_h: w.top_chrome_h(&self.settings),
                        split_band: w.split_divider_band(&self.settings),
                        can_resize: !w.fullscreen && !w.window.is_maximized(),
                    };
                    match hit_test_window_zone(cx, cy, &lay) {
                        WindowHitZone::SplitDivider => {
                            let now = Instant::now();
                            let dbl = w
                                .last_split_click
                                .is_some_and(|p| now.duration_since(p).as_millis() < 360);
                            w.last_split_click = Some(now);
                            if dbl {
                                w.split_ratio = 0.5;
                                w.splitting_drag = false;
                                reset_split = true;
                                w.layout(&self.settings);
                            } else {
                                w.splitting_drag = true;
                                w.window.set_cursor(CursorIcon::ColResize);
                                #[cfg(target_os = "windows")]
                                set_split_drag_capture(&w.window, true);
                            }
                        }
                        WindowHitZone::Resize(dir) => {
                            let _ = w.window.drag_resize_window(dir);
                        }
                        WindowHitZone::None => {}
                    }
                }
                if reset_split {
                    self.sync_ui();
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                let mut finished_split = false;
                if let Some(w) = self.windows.iter_mut().find(|w| w.winit_id == id)
                    && w.splitting_drag
                {
                    w.splitting_drag = false;
                    #[cfg(target_os = "windows")]
                    set_split_drag_capture(&w.window, false);
                    w.window.set_cursor(CursorIcon::Default);
                    finished_split = true;
                }
                if finished_split {
                    self.sync_ui();
                }
            }
            WindowEvent::RedrawRequested => {
                #[cfg(target_os = "windows")]
                if let Some(w) = self.windows.iter().find(|w| w.winit_id == id) {
                    paint_frameless_frame(w, &self.settings);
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
                let target = normalize_omnibox_target(&self.settings, &url);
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
                let target = normalize_omnibox_target(&self.settings, &url);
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
                if self.win().is_some_and(|w| w.app_mode) {
                    if let Some(norm_tok) = self
                        .windows
                        .iter()
                        .find(|w| !w.app_mode && !w.incognito && !w.guest)
                        .map(|w| w.token)
                    {
                        self.current_win = norm_tok;
                        self.new_tab(event_loop);
                    } else {
                        self.spawn_window(event_loop, false, Vec::new(), 0);
                    }
                } else {
                    self.new_tab(event_loop);
                }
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
            Cmd::ReopenClosedGroup(idx) => {
                self.reopen_closed_group(event_loop, idx);
                return;
            }
            Cmd::OpenHistoryGroup(group) => {
                self.open_history_group(event_loop, group);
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
            Cmd::ToggleMuteSite(id) => {
                if let Some(url) = self.tab(id).map(|t| t.url.clone())
                    && let Some(norm_host) = normalize_permission_host(&url)
                {
                    let currently_muted = self.is_site_muted(&url);
                    let target = if currently_muted {
                        PermissionState::Allow
                    } else {
                        PermissionState::Block
                    };
                    self.apply_site_permission_change(&norm_host, "sound", target);
                }
                return;
            }
            Cmd::MediaRefresh => {
                let active_id = self.win().map(|w| w.active).unwrap_or(0);
                let cur_inco = self.is_incognito();
                let mut targets: Vec<u64> = Vec::new();
                for w in &self.windows {
                    if w.incognito != cur_inco {
                        continue;
                    }
                    for t in &w.tabs {
                        if !t.sleeping
                            && t.webview.is_some()
                            && (t.audible || t.media.has_media || t.media.in_pip || t.id == active_id)
                        {
                            let low = t.url.to_ascii_lowercase();
                            if t.audible
                                || t.media.has_media
                                || t.media.in_pip
                                || ((low.starts_with("http://") || low.starts_with("https://"))
                                    && !is_internal_webview_url(&t.url))
                            {
                                targets.push(t.id);
                            }
                        }
                    }
                }
                if let Some(proxy) = self.proxy.clone() {
                    #[cfg(target_os = "windows")]
                    for tid in targets {
                        if let Some(t) = self.tab(tid)
                            && let Some(wv) = t.webview.as_ref()
                        {
                            run_tab_media_action(wv, tid, "inspect", proxy.clone());
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    let _ = (proxy, targets);
                }
                return;
            }
            Cmd::MediaControl { id, action } => {
                if let Some(proxy) = self.proxy.clone() {
                    #[cfg(target_os = "windows")]
                    if let Some(t) = self.tab(id)
                        && let Some(wv) = t.webview.as_ref()
                    {
                        run_tab_media_action(wv, id, &action, proxy);
                    }
                    #[cfg(not(target_os = "windows"))]
                    let _ = (id, action, proxy);
                }
                return;
            }
            Cmd::TogglePip(id) => {
                if let Some(proxy) = self.proxy.clone() {
                    #[cfg(target_os = "windows")]
                    if let Some(t) = self.tab(id)
                        && let Some(wv) = t.webview.as_ref()
                    {
                        run_tab_media_action(wv, id, "pip", proxy);
                    }
                    #[cfg(not(target_os = "windows"))]
                    let _ = (id, proxy);
                }
                return;
            }
            Cmd::TabMediaSnapshot {
                id,
                has_media,
                playing,
                has_video,
                in_pip,
                title,
                artist,
                duration,
                current_time,
                pip_status,
            } => {
                if let Some(t) = self.tab_mut(id) {
                    t.media.has_media = has_media || t.audible || in_pip;
                    t.media.playing = playing;
                    t.media.has_video = has_video;
                    t.media.in_pip = in_pip;
                    t.media.title = title;
                    t.media.artist = artist;
                    t.media.duration = duration;
                    t.media.current_time = current_time;
                }
                if pip_status == "none"
                    && let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let _ = ui.evaluate_script(
                        "window.showStatus && window.showStatus('No video available for Picture-in-Picture');",
                    );
                }
                self.sync_all_ui();
                return;
            }
            Cmd::TabHoverMemProbe => {
                self.maybe_refresh_tab_memory(false);
                return;
            }
            Cmd::TabHoverPreview(tid) => {
                let mut cached_url: Option<String> = None;
                let mut should_capture = false;
                if let Some(w) = self.win()
                    && let Some(t) = w.tab(tid)
                {
                    cached_url = t.preview_data_url.clone();
                    let is_visible = w.active == tid || w.active_split_id() == Some(tid);
                    should_capture = is_visible
                        && !t.sleeping
                        && t.webview.is_some()
                        && t.preview_captured_at.is_none_or(|ts| ts.elapsed().as_secs() >= 4);
                }
                if let Some(data_url) = cached_url
                    && let Some(w) = self.win()
                {
                    push_tab_hover_preview_to_ui(w, tid, &data_url);
                }
                #[cfg(target_os = "windows")]
                if should_capture
                    && let Some(proxy) = self.proxy.clone()
                    && let Some(t) = self.tab(tid)
                    && let Some(wv) = t.webview.as_ref()
                {
                    capture_tab_preview(wv, tid, proxy);
                }
                #[cfg(not(target_os = "windows"))]
                let _ = should_capture;
                return;
            }
            Cmd::TabPreviewReady { id, data_url } => {
                let mut updated = false;
                if let Some(t) = self.tab_mut(id) {
                    t.preview_data_url = Some(data_url.clone());
                    t.preview_captured_at = Some(Instant::now());
                    updated = true;
                }
                if updated && let Some(w) = self.win() {
                    push_tab_hover_preview_to_ui(w, id, &data_url);
                }
                return;
            }
            Cmd::ToggleSidePanel => {
                if let Some(w) = self.win_mut() {
                    w.side_panel_open = !w.side_panel_open;
                    w.ui_overlay = false;
                }
                self.sync_side_panel_layout();
                return;
            }
            Cmd::OpenSidePanelTab(tab_name) => {
                let clean = sanitize_side_panel_tab(&tab_name);
                if self.settings.side_panel_tab != clean {
                    self.settings.side_panel_tab = clean;
                    self.persist_settings();
                }
                if let Some(w) = self.win_mut() {
                    w.side_panel_open = true;
                    w.ui_overlay = false;
                }
                self.sync_side_panel_layout();
                return;
            }
            Cmd::ReadingListAddCurrent => {
                if !self.is_incognito()
                    && let Some((url, title)) = self
                        .active_tab()
                        .map(|t| (t.url.clone(), t.title.clone()))
                    && upsert_reading_list(&mut self.reading_list, &url, &title, unix_now_secs())
                {
                    self.persist_reading_list();
                    self.sync_all_ui();
                }
                return;
            }
            Cmd::ReadingListSetRead { url, read } => {
                if !self.is_incognito()
                    && let Some(it) = self.reading_list.iter_mut().find(|x| x.url == url)
                {
                    it.read = read;
                    self.persist_reading_list();
                    self.sync_all_ui();
                }
                return;
            }
            Cmd::ReadingListRemove(url) => {
                if !self.is_incognito() {
                    let old_len = self.reading_list.len();
                    self.reading_list.retain(|x| x.url != url);
                    if self.reading_list.len() != old_len {
                        self.persist_reading_list();
                        self.sync_all_ui();
                    }
                }
                return;
            }
            Cmd::SaveTabGroup { group, pin_to_bar } => {
                if !self.is_incognito() {
                    let tabs: Vec<SessionTab> = self
                        .win()
                        .map(|w| {
                            w.tabs
                                .iter()
                                .filter(|t| t.group.as_ref() == Some(&group))
                                .filter(|t| is_restorable_closed_url(&t.url))
                                .map(|t| SessionTab {
                                    url: t.url.clone(),
                                    title: t.title.clone(),
                                    pinned: false,
                                    group: Some(group.clone()),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    if !tabs.is_empty() {
                        if let Some(ex) = self
                            .saved_groups
                            .iter_mut()
                            .find(|sg| sg.name == group.name && sg.color == group.color)
                        {
                            ex.tabs = tabs;
                            ex.pinned_to_bar = pin_to_bar;
                        } else if self.saved_groups.len() < MAX_SAVED_GROUPS {
                            let next_id = self.next_id.fetch_add(1, Ordering::Relaxed);
                            self.saved_groups.push(SavedTabGroup {
                                id: next_id,
                                name: group.name,
                                color: group.color,
                                tabs,
                                pinned_to_bar: pin_to_bar,
                            });
                        }
                        self.persist_saved_groups();
                        self.sync_all_ui();
                    }
                }
                return;
            }
            Cmd::OpenSavedGroup { id, new_window } => {
                let Some(sg) = self.saved_groups.iter().find(|x| x.id == id).cloned() else {
                    return;
                };
                let target_group = TabGroup {
                    name: sg.name.clone(),
                    color: sg.color,
                };
                if new_window {
                    let seeds: Vec<TabSeed> = sg
                        .tabs
                        .into_iter()
                        .take(MAX_SESSION_TABS)
                        .map(|t| TabSeed {
                            url: t.url,
                            title: t.title,
                            pinned: false,
                            group: Some(target_group.clone()),
                        })
                        .collect();
                    if !seeds.is_empty() {
                        self.spawn_window(event_loop, false, seeds, 0);
                        self.save_session();
                    }
                    return;
                }
                if let Some(existing_id) = self.win().and_then(|w| {
                    w.tabs
                        .iter()
                        .find(|t| t.group.as_ref() == Some(&target_group))
                        .map(|t| t.id)
                }) {
                    self.activate(existing_id);
                    return;
                }
                let mut first_id = None;
                for entry in sg.tabs.iter().take(MAX_SESSION_TABS) {
                    if let Some(tid) = self.push_dormant_tab(
                        &entry.url,
                        false,
                        Some(&entry.title),
                        Some(target_group.clone()),
                    ) && first_id.is_none()
                    {
                        first_id = Some(tid);
                    }
                }
                if let Some(fid) = first_id {
                    self.start_pending = false;
                    self.activate(fid);
                    self.save_session();
                    self.sync_ui();
                }
                return;
            }
            Cmd::ToggleSavedGroupPin(id) => {
                if !self.is_incognito()
                    && let Some(sg) = self.saved_groups.iter_mut().find(|x| x.id == id)
                {
                    sg.pinned_to_bar = !sg.pinned_to_bar;
                    self.persist_saved_groups();
                    self.sync_all_ui();
                }
                return;
            }
            Cmd::DeleteSavedGroup(id) => {
                if !self.is_incognito() {
                    let old_len = self.saved_groups.len();
                    self.saved_groups.retain(|x| x.id != id);
                    if self.saved_groups.len() != old_len {
                        self.persist_saved_groups();
                        self.sync_all_ui();
                    }
                }
                return;
            }
            Cmd::TranslatePage {
                target_lang,
                new_tab,
            } => {
                let Some(cur_url) = self.active_tab().map(|t| t.url.clone()) else {
                    return;
                };
                let trimmed = target_lang.trim();
                let next_url = if trimmed.eq_ignore_ascii_case("original") {
                    unwrap_translate_original_url(&cur_url)
                } else {
                    let clean_page = sanitize_bookmark_url(&cur_url);
                    if clean_page.is_empty() {
                        None
                    } else {
                        let base_page =
                            unwrap_translate_original_url(&clean_page).unwrap_or(clean_page);
                        let lang = if trimmed.is_empty() {
                            self.settings.language.as_str()
                        } else {
                            trimmed
                        };
                        Some(translate_url_to(&base_page, lang))
                    }
                };
                if let Some(u) = next_url {
                    if new_tab {
                        self.open_tab(event_loop, Some(&u), false, None);
                    } else {
                        self.navigate_to(&u);
                    }
                }
                return;
            }
            Cmd::SafetyCheckRun => {
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SafetyCheckEnableProtections => {
                if !self.is_incognito() {
                    self.settings.adblock = true;
                    self.settings.secure_dns = true;
                    self.settings.https_first = true;
                    self.settings.block_third_party_trackers = true;
                    self.adblock_flag.store(true, Ordering::Relaxed);
                    self.third_party_flag.store(true, Ordering::Relaxed);
                    self.sync_all_tab_policy_flags();
                    self.persist_settings();
                    #[cfg(target_os = "windows")]
                    sync_webview_doh_local_state(
                        &data_dir_for(&self.active_profile),
                        true,
                        &self.settings.secure_dns_provider,
                    );
                }
                self.sync_internal_state();
                self.sync_all_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::TabMemSnapshot(rows) => {
                let mut changed = false;
                for w in &mut self.windows {
                    let tab_urls: Vec<(u64, String, String)> = w
                        .tabs
                        .iter()
                        .filter(|t| !t.sleeping && t.webview.is_some())
                        .map(|t| {
                            let wv_u = to_webview_url(&t.url).unwrap_or_else(|| t.url.clone());
                            (t.id, t.url.clone(), wv_u)
                        })
                        .collect();
                    for t in &mut w.tabs {
                        if t.sleeping || t.webview.is_none() {
                            if t.mem_kb.is_some() {
                                t.mem_kb = None;
                                changed = true;
                            }
                            continue;
                        }
                        let wv_url = to_webview_url(&t.url).unwrap_or_else(|| t.url.clone());
                        let t_host = host_of(&t.url);
                        let mut matched_kb: Option<u64> = None;
                        for (_pid, kb, frames) in &rows {
                            let url_match = frames.iter().any(|f| f == &t.url || f == &wv_url);
                            let host_match = !url_match
                                && !t_host.is_empty()
                                && frames.iter().any(|f| host_of(f) == t_host);
                            if url_match || host_match {
                                let shared = tab_urls
                                    .iter()
                                    .filter(|(_, u1, u2)| {
                                        frames.iter().any(|f| {
                                            f == u1
                                                || f == u2
                                                || (!t_host.is_empty() && host_of(f) == host_of(u1))
                                        })
                                    })
                                    .count()
                                    .max(1) as u64;
                                matched_kb = Some((*kb / shared).max(1024));
                                break;
                            }
                        }
                        if matched_kb.is_some() && t.mem_kb != matched_kb {
                            t.mem_kb = matched_kb;
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://tasks");
                    self.sync_all_ui();
                }
                return;
            }
            Cmd::TabAudioChanged(id, audible, muted) => {
                let mut should_probe = false;
                if let Some(t) = self.tab_mut(id) {
                    t.audible = audible;
                    t.muted = muted;
                    if audible {
                        t.media.has_media = true;
                        t.media.playing = true;
                        should_probe = true;
                    } else {
                        t.media.playing = false;
                        should_probe = t.media.has_media;
                    }
                }
                if should_probe
                    && let Some(proxy) = self.proxy.clone()
                {
                    #[cfg(target_os = "windows")]
                    if let Some(t) = self.tab(id)
                        && let Some(wv) = t.webview.as_ref()
                    {
                        run_tab_media_action(wv, id, "inspect", proxy);
                    }
                    #[cfg(not(target_os = "windows"))]
                    let _ = proxy;
                }
                self.sync_all_ui();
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
                let grp = TabGroup { name: String::new(), color: 0 };
                let tab_url = if let Some(t) = self.tab_mut(id) {
                    t.group = Some(grp.clone());
                    Some(t.url.clone())
                } else {
                    None
                };
                if let Some(u) = tab_url {
                    self.sync_history_group(&u, Some(grp));
                }
                self.save_session();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://history");
                self.sync_ui();
                return;
            }
            Cmd::GroupAssign { id, group } => {
                let tab_url = if let Some(t) = self.tab_mut(id) {
                    t.group = Some(group.clone());
                    Some(t.url.clone())
                } else {
                    None
                };
                if let Some(u) = tab_url {
                    self.sync_history_group(&u, Some(group));
                }
                self.save_session();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://history");
                self.sync_ui();
                return;
            }
            Cmd::GroupRemoveTab(id) => {
                let tab_url = if let Some(t) = self.tab_mut(id) {
                    t.group = None;
                    Some(t.url.clone())
                } else {
                    None
                };
                if let Some(u) = tab_url {
                    self.sync_history_group(&u, None);
                }
                self.save_session();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://history");
                self.sync_ui();
                return;
            }
            Cmd::GroupUpdate { group, name, color } => {
                let updated = TabGroup { name: name.clone(), color };
                if let Some(w) = self.win_mut() {
                    for t in w.tabs.iter_mut() {
                        if t.group.as_ref() == Some(&group) {
                            t.group = Some(updated.clone());
                        }
                    }
                }
                for h in &mut self.history {
                    if h.group.as_ref() == Some(&group) {
                        h.group = Some(updated.clone());
                        self.dirty_history = true;
                    }
                }
                self.save_session();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://history");
                self.sync_ui();
                return;
            }
            Cmd::GroupClose(group) => {
                let mut grp_tabs: Vec<SessionTab> = Vec::new();
                let to_close: Vec<u64> = self
                    .win()
                    .map(|w| {
                        w.tabs
                            .iter()
                            .filter(|t| t.group.as_ref() == Some(&group) && !t.pinned)
                            .map(|t| {
                                grp_tabs.push(SessionTab {
                                    url: t.url.clone(),
                                    title: t.title.clone(),
                                    pinned: t.pinned,
                                    group: t.group.clone(),
                                });
                                t.id
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                if !grp_tabs.is_empty() {
                    self.record_closed_group(group, grp_tabs, false);
                }
                for cid in to_close {
                    self.close_tab_core(cid, false, event_loop);
                }
                self.save_session();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://history");
                self.sync_ui();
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
                    self.persist_bookmarks();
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
                    self.persist_bookmarks();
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
                        self.persist_bookmarks();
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
                            self.persist_bookmarks();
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
                            self.persist_bookmarks();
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
                    self.persist_bookmarks();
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
                        self.persist_bookmarks();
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
            Cmd::OpenGuest => {
                if let Some(w) = self.win_mut() {
                    w.ui_overlay = false;
                }
                self.layout();
                self.open_guest(event_loop);
                return;
            }
            Cmd::ExitGuest => {
                if let Some(wid) = self.win().filter(|w| w.guest).map(|w| w.winit_id) {
                    self.close_window(event_loop, wid, false);
                }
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
            Cmd::SetThemePartColor { part, hex } => {
                if matches!(part.as_str(), "strip" | "toolbar" | "omnibox") {
                    let hex = sanitize_part_color(&hex);
                    if hex.is_empty() {
                        self.settings.theme_part_colors.remove(&part);
                    } else {
                        self.settings.theme_part_colors.insert(part, hex);
                    }
                    self.persist_settings();
                    self.apply_browser_theme();
                    self.refresh_all_internal_pages();
                    self.sync_all_ui();
                }
                return;
            }
            Cmd::PickNtpWallpaper => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Images (*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif)|*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif'; $f.Title = 'Select New Tab wallpaper'; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $f.FileName }",
                        proxy,
                        Cmd::NtpWallpaperPicked,
                    );
                }
                return;
            }
            Cmd::NtpWallpaperPicked(Some(path)) => {
                if !path.trim().is_empty() {
                    self.settings.ntp_wallpaper_image = path;
                    self.settings.ntp_wallpaper_color = String::new();
                    self.persist_settings();
                    self.refresh_all_internal_pages();
                    self.sync_all_ui();
                }
                return;
            }
            Cmd::NtpWallpaperPicked(None) => return,
            Cmd::SetNtpWallpaperColor(hex) => {
                let hex = sanitize_part_color(&hex);
                if !hex.is_empty() {
                    self.settings.ntp_wallpaper_color = hex;
                    self.settings.ntp_wallpaper_image = String::new();
                    self.persist_settings();
                    self.refresh_all_internal_pages();
                    self.sync_all_ui();
                }
                return;
            }
            Cmd::ClearNtpWallpaper => {
                self.settings.ntp_wallpaper_color = String::new();
                self.settings.ntp_wallpaper_image = String::new();
                self.persist_settings();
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
            Cmd::ToggleAutofillAddresses => {
                self.settings.autofill_addresses = !self.settings.autofill_addresses;
                if !self.settings.autofill_addresses {
                    self.pending_addr_tab = None;
                }
                self.persist_settings();
                self.sync_internal_state();
                self.sync_all_ui();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleAutofillPayments => {
                self.settings.autofill_payments = !self.settings.autofill_payments;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::AddSavedAddress {
                name,
                phone,
                email,
                street,
                city,
                postal,
            } => {
                if !self.is_incognito()
                    && !name.trim().is_empty()
                    && self.settings.saved_addresses.len() < MAX_ADDRESSES
                {
                    let next_id = self
                        .settings
                        .saved_addresses
                        .iter()
                        .map(|a| a.id)
                        .max()
                        .unwrap_or(0)
                        + 1;
                    self.settings.saved_addresses.push(SavedAddress {
                        id: next_id,
                        name: name.trim().to_string(),
                        phone: phone.trim().to_string(),
                        email: email.trim().to_string(),
                        street: street.trim().to_string(),
                        city: city.trim().to_string(),
                        postal: postal.trim().to_string(),
                    });
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::RemoveSavedAddress(id) => {
                let before = self.settings.saved_addresses.len();
                self.settings.saved_addresses.retain(|a| a.id != id);
                if self.settings.saved_addresses.len() != before {
                    if self.settings.saved_addresses.is_empty() {
                        self.pending_addr_tab = None;
                    }
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::SetFontSettings {
                size,
                min_size,
                standard,
                serif,
                sans,
                mono,
            } => {
                self.settings.font_size = sanitize_font_size(size);
                self.settings.min_font_size = sanitize_min_font_size(min_size);
                self.settings.font_standard = sanitize_font_family(&standard, "Segoe UI");
                self.settings.font_serif = sanitize_font_family(&serif, "Times New Roman");
                self.settings.font_sans = sanitize_font_family(&sans, "Arial");
                self.settings.font_mono = sanitize_font_family(&mono, "Consolas");
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                if let Some(script) = build_font_css_script(&self.settings) {
                    self.eval_external_tabs(&script);
                }
                return;
            }
            Cmd::AddSiteSearch { keyword, name, url } => {
                if add_site_search_entry(&mut self.settings.site_searches, &keyword, &name, &url) {
                    self.persist_settings();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::RemoveSiteSearch(kw) => {
                let norm = sanitize_site_keyword(&kw);
                let before = self.settings.site_searches.len();
                self.settings.site_searches.retain(|s| s.keyword != norm);
                if self.settings.site_searches.len() != before {
                    self.persist_settings();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::ToggleHttpsFirst => {
                self.settings.https_first = !self.settings.https_first;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleSendDnt => {
                self.settings.send_dnt = !self.settings.send_dnt;
                self.dnt_flag.store(self.settings.send_dnt, Ordering::Relaxed);
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::SetThirdPartyCookiesMode(mode) => {
                self.settings.third_party_cookies_mode = sanitize_cookie_mode(&mode);
                if !self.is_incognito() {
                    sync_webview_cookie_prefs(
                        &data_dir_for(&self.active_profile),
                        &self.settings.third_party_cookies_mode,
                    );
                }
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ToggleClearCookiesOnExit => {
                self.settings.clear_cookies_on_exit = !self.settings.clear_cookies_on_exit;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::OpenWindowsDefaultApps => {
                #[cfg(target_os = "windows")]
                {
                    let _ = Command::new("explorer.exe")
                        .arg("ms-settings:defaultapps")
                        .spawn();
                }
                return;
            }
            Cmd::RegisterDefaultBrowser => {
                if let Ok(exe) = std::env::current_exe() {
                    let _ = register_default_browser_protocol(&exe);
                }
                #[cfg(target_os = "windows")]
                if !query_default_browser_status().is_default() {
                    let _ = Command::new("explorer.exe")
                        .arg("ms-settings:defaultapps")
                        .spawn();
                }
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::OpenProfilePicker => {
                self.spawn_profile_picker_window(event_loop);
                return;
            }
            Cmd::PickStartupProfile(name) => {
                let target = sanitize_name(&name);
                if self.profiles.iter().any(|p| !p.incognito && p.name == target) {
                    self.close_profile_picker_windows(event_loop);
                    if target != self.active_profile {
                        self.switch_profile(event_loop, &target);
                    } else if !self.windows.iter().any(|w| !w.profile_picker && !w.incognito) {
                        self.spawn_window(event_loop, false, Vec::new(), 0);
                    }
                }
                return;
            }
            Cmd::PickStartupGuest => {
                self.open_guest(event_loop);
                self.close_profile_picker_windows(event_loop);
                return;
            }
            Cmd::SetProfilePickerOnStartup(on) => {
                self.profile_picker_prefs.show_on_startup = on;
                save_json("profile_picker.json", &self.profile_picker_prefs);
                self.sync_internal_state();
                return;
            }
            Cmd::OpenWindowsProxySettings => {
                #[cfg(target_os = "windows")]
                {
                    let _ = Command::new("explorer.exe")
                        .arg("ms-settings:network-proxy")
                        .spawn();
                }
                return;
            }
            Cmd::ToggleCaretBrowsing => {
                self.settings.caret_browsing = !self.settings.caret_browsing;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                if let Some(js) = build_a11y_css_script(&self.settings) {
                    self.eval_external_tabs(&js);
                }
                return;
            }
            Cmd::ToggleFocusOutline => {
                self.settings.show_focus_outline = !self.settings.show_focus_outline;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                if let Some(js) = build_a11y_css_script(&self.settings) {
                    self.eval_external_tabs(&js);
                }
                return;
            }
            Cmd::ToggleConfirmCloseMultiTab => {
                self.settings.confirm_close_multi_tab = !self.settings.confirm_close_multi_tab;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::ResetAllSettings => {
                self.settings = reset_settings_preserving_personal(&self.settings);
                self.adblock_flag.store(self.settings.adblock, Ordering::Relaxed);
                self.gpc_flag.store(self.settings.send_gpc, Ordering::Relaxed);
                self.dnt_flag.store(self.settings.send_dnt, Ordering::Relaxed);
                self.third_party_flag
                    .store(self.settings.block_third_party_trackers, Ordering::Relaxed);
                self.cookie_banner_flag
                    .store(self.settings.block_cookie_banners, Ordering::Relaxed);
                if let Ok(mut su) = self.search_url_shared.lock() {
                    *su = self.settings.search_url.clone();
                }
                if let Ok(mut dl) = self.downloads_location.lock() {
                    *dl = self.settings.downloads_location.clone();
                }
                self.ask_dl_location
                    .store(self.settings.ask_download_location, Ordering::Relaxed);
                if let Ok(mut lang) = self.language_shared.lock() {
                    *lang = self.settings.language.clone();
                }
                self.sync_custom_shortcuts();
                self.persist_settings();
                self.apply_browser_theme();
                self.sync_internal_state();
                self.sync_all_ui();
                self.layout_all();
                self.refresh_all_internal_pages();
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
                        self.feed_refresh(),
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
                        self.feed_refresh(),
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
                self.sync_all_tab_policy_flags();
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
                    self.sync_all_tab_policy_flags();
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
                self.settings.custom_startup_override = true;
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
                    self.settings.custom_startup_override = true;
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
                    self.settings.custom_startup_override = true;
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
                        self.closed_groups.clear();
                        self.closed_order.clear();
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
                    self.apply_site_permission_change(&norm_host, &kind, parsed);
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
                    #[cfg(target_os = "windows")]
                    for w in &self.windows {
                        for t in &w.tabs {
                            if host_of(&t.url) == norm_host
                                && let Some(wv) = t.webview.as_ref()
                            {
                                apply_site_runtime_flags(wv, &SitePermissions::default());
                            }
                        }
                    }
                    self.sync_all_tab_policy_flags();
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
                self.bump_ui_static();
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "settings#permissions");
                }
                return;
            }
            Cmd::ZoomStep(d) => {
                self.step_active_zoom(d);
                return;
            }
            Cmd::ClearSiteZoom(host) => {
                let clean = host.trim().to_ascii_lowercase();
                if self.settings.site_zoom.remove(&clean).is_some() {
                    let def_z = clamp_zoom(self.settings.zoom);
                    self.persist_settings();
                    self.apply_host_zoom(&clean, def_z);
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_route_pages("rustchrome://settings");
                }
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
            Cmd::Passwords => {
                if !self.is_incognito() {
                    self.passwords_scan = scan_downloads_for_chrome_csv(
                        Some(&self.settings.downloads_location),
                        &self.passwords,
                    );
                    self.sync_internal_state();
                }
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "passwords");
                }
                return;
            }
            Cmd::PasswordUpsert {
                id,
                origin,
                name,
                username,
                password,
                note,
            } => {
                if self.is_incognito() {
                    return;
                }
                if id > 0
                    && let Some(pos) = self.passwords.iter().position(|c| c.id == id)
                    && let Some(canon) = canonical_credential_origin(&origin)
                    && !username.trim().is_empty()
                    && !password.is_empty()
                {
                    let updated_name = display_site_name(&name, &canon);
                    {
                        let c = &mut self.passwords[pos];
                        c.origin = canon.clone();
                        c.name = updated_name.clone();
                        c.username = username.trim().chars().take(160).collect();
                        c.password = password;
                        c.note = note.trim().chars().take(512).collect();
                        c.updated_at = unix_now_secs();
                    }
                    save_vault(&self.active_profile, &self.passwords);
                    self.passwords_status = format!("Updated password for {updated_name}.");
                } else if upsert_credential(
                    &mut self.passwords,
                    &origin,
                    &name,
                    &username,
                    &password,
                    &note,
                )
                .is_some()
                {
                    save_vault(&self.active_profile, &self.passwords);
                    self.passwords_status = "Saved password to DPAPI vault.".into();
                } else {
                    self.passwords_status = "Enter a valid https:// origin, username, and password.".into();
                }
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://passwords");
                return;
            }
            Cmd::PasswordDelete(id) => {
                if self.is_incognito() {
                    return;
                }
                let before = self.passwords.len();
                self.passwords.retain(|c| c.id != id);
                if self.passwords.len() != before {
                    save_vault(&self.active_profile, &self.passwords);
                    self.passwords_status = "Removed saved password.".into();
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://passwords");
                }
                return;
            }
            Cmd::PasswordScanDownloads => {
                if self.is_incognito() {
                    return;
                }
                self.passwords_scan = scan_downloads_for_chrome_csv(
                    Some(&self.settings.downloads_location),
                    &self.passwords,
                );
                self.passwords_status = if let Some(sc) = &self.passwords_scan {
                    format!(
                        "Found {} ({} entries, {} new) in Downloads.",
                        sc.filename, sc.total_rows, sc.new_rows
                    )
                } else {
                    "No Chrome Passwords (.csv) file found in Downloads yet. Export from Chrome first or choose a file manually.".into()
                };
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://passwords");
                return;
            }
            Cmd::PasswordImportScanned { remove_file } => {
                if self.is_incognito() {
                    return;
                }
                if let Some(sc) = self.passwords_scan.take()
                    && let Ok(meta) = std::fs::metadata(&sc.path)
                    && meta.len() <= 8 * 1024 * 1024
                    && let Ok(raw) = std::fs::read_to_string(&sc.path)
                {
                    let (total, changed) = import_chrome_csv_into(&mut self.passwords, &raw);
                    save_vault(&self.active_profile, &self.passwords);
                    let removed_note = if remove_file && std::fs::remove_file(&sc.path).is_ok() {
                        " and deleted temporary CSV from Downloads"
                    } else {
                        ""
                    };
                    self.passwords_status = format!(
                        "Imported {total} accounts ({changed} added/updated){removed_note}."
                    );
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://passwords");
                }
                return;
            }
            Cmd::PasswordImportCsvPick => {
                if !self.is_incognito()
                    && let Some(proxy) = self.proxy.clone()
                {
                    pick_windows_path(
                        "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Chrome Passwords CSV (*.csv)|*.csv|All Files (*.*)|*.*'; $f.Title = 'Import Passwords CSV'; if ($f.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $f.FileName }",
                        proxy,
                        Cmd::PasswordCsvPicked,
                    );
                }
                return;
            }
            Cmd::PasswordCsvPicked(Some(path)) => {
                if !self.is_incognito()
                    && let Ok(meta) = std::fs::metadata(&path)
                    && meta.len() <= 8 * 1024 * 1024
                    && let Ok(raw) = std::fs::read_to_string(&path)
                {
                    let (total, changed) = import_chrome_csv_into(&mut self.passwords, &raw);
                    if total > 0 {
                        save_vault(&self.active_profile, &self.passwords);
                        self.passwords_status =
                            format!("Imported {total} accounts ({changed} added/updated) from CSV.");
                    } else {
                        self.passwords_status =
                            "Could not find Chrome password columns (url, username, password) in that CSV.".into();
                    }
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://passwords");
                }
                return;
            }
            Cmd::PasswordCsvPicked(None) => {
                return;
            }
            Cmd::PasswordExportCsv => {
                if self.is_incognito() {
                    return;
                }
                let csv = export_chrome_passwords_csv(&self.passwords);
                let base_dir = std::env::var_os("USERPROFILE")
                    .map(|p| std::path::PathBuf::from(p).join("Documents"))
                    .filter(|p| p.is_dir())
                    .unwrap_or_else(std::env::temp_dir);
                let default_path = base_dir.join("rust-chrome-passwords.csv");
                std::thread::spawn(move || {
                    if let Some(chosen) = pick_save_file_sync(&default_path) {
                        let _ = std::fs::write(&chosen, csv);
                    }
                });
                return;
            }
            Cmd::PasswordOpenChromeExport => {
                #[cfg(target_os = "windows")]
                {
                    let chrome_paths = [
                        std::env::var_os("ProgramFiles")
                            .map(|p| std::path::PathBuf::from(p).join("Google/Chrome/Application/chrome.exe")),
                        std::env::var_os("ProgramFiles(x86)")
                            .map(|p| std::path::PathBuf::from(p).join("Google/Chrome/Application/chrome.exe")),
                        std::env::var_os("LOCALAPPDATA")
                            .map(|p| std::path::PathBuf::from(p).join("Google/Chrome/Application/chrome.exe")),
                    ];
                    let launched = chrome_paths
                        .into_iter()
                        .flatten()
                        .find(|p| p.is_file())
                        .is_some_and(|exe| {
                            Command::new(exe)
                                .arg("chrome://password-manager/settings")
                                .spawn()
                                .is_ok()
                        });
                    self.passwords_status = if launched {
                        "Opened Google Chrome Password Manager — click 'Export passwords', save to Downloads, then click 'Scan Downloads' here.".into()
                    } else {
                        "In Google Chrome, open chrome://password-manager/settings -> Export passwords, save .csv to Downloads, then click 'Scan Downloads'.".into()
                    };
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://passwords");
                }
                return;
            }
            Cmd::PasswordCapture {
                tab_id,
                username,
                password,
            } => {
                if self.is_incognito() || !self.settings.password_autosave {
                    return;
                }
                let Some(tab_url) = self.tab(tab_id).map(|t| t.url.clone()) else {
                    return;
                };
                let Some(origin) = canonical_credential_origin(&tab_url) else {
                    return;
                };
                if !is_autofillable_origin(&origin) {
                    return;
                }
                if self.passwords.iter().any(|c| {
                    c.origin == origin && c.username == username && c.password == password
                }) {
                    return;
                }
                let is_update = self
                    .passwords
                    .iter()
                    .any(|c| c.origin == origin && c.username == username);
                let name = display_site_name(
                    self.tab(tab_id).map(|t| t.title.as_str()).unwrap_or(""),
                    &origin,
                );
                self.pending_pw_save = Some(PendingPasswordSave {
                    tab_id,
                    origin,
                    name,
                    username,
                    password,
                    is_update,
                });
                self.sync_ui();
                return;
            }
            Cmd::PasswordSaveConfirm => {
                if !self.is_incognito()
                    && let Some(pending) = self.pending_pw_save.take()
                    && upsert_credential(
                        &mut self.passwords,
                        &pending.origin,
                        &pending.name,
                        &pending.username,
                        &pending.password,
                        "",
                    )
                    .is_some()
                {
                    save_vault(&self.active_profile, &self.passwords);
                    self.passwords_status = format!("Saved password for {}.", pending.name);
                    self.sync_internal_state();
                    self.refresh_route_pages("rustchrome://passwords");
                }
                self.sync_ui();
                return;
            }
            Cmd::PasswordSaveDismiss => {
                self.pending_pw_save = None;
                self.sync_ui();
                return;
            }
            Cmd::Settings => {
                self.chrome_profiles = list_chrome_profiles();
                self.bump_ui_static();
                if let Some(id) = self.win().map(|w| w.active) {
                    self.navigate_internal(id, "settings");
                }
                return;
            }
            Cmd::Extensions => {
                self.chrome_profiles = list_chrome_profiles();
                self.bump_ui_static();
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
                    self.bump_ui_static();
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
                    self.persist_bookmarks();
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
                    let allow_startup_sync = data.force_apply_prefs;
                    if allow_startup_sync
                        && let Some(mode) = data.startup_mode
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
                    if allow_startup_sync
                        && let Some(r) = data.restore_session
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
                let existing_tid = self
                    .win()
                    .and_then(|w| w.tabs.iter().find(|t| t.url == "rustchrome://tasks").map(|t| t.id));
                if let Some(tid) = existing_tid {
                    self.activate(tid);
                    self.refresh_route_pages("rustchrome://tasks");
                } else if let Some(act) = self.win().and_then(|w| w.active_tab())
                    && act.url == "rustchrome://newtab"
                {
                    self.navigate_internal(act.id, "tasks");
                } else {
                    self.sync_internal_state();
                    let _ = self.open_tab(event_loop, Some("rustchrome://tasks"), false, None);
                }
                self.maybe_refresh_tab_memory(true);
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
                let ui_ctx = self.ui_ctx.get_or_insert_with(|| WebContext::new(Some(base_dir().join("ui-webview"))));
                for w in &mut self.windows {
                    w.sidebar_anim_wide = false;
                    w.sidebar_anim_gen = w.sidebar_anim_gen.wrapping_add(1);
                    if self.settings.vertical_tabs
                        && let Some(px) = proxy.clone()
                    {
                        w.ensure_sidebar(ui_ctx, &self.settings, px, self.custom_shortcuts.clone());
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
                let guest = self.is_guest();
                self.spawn_window_with_mode(event_loop, inco, guest, Vec::new(), 0);
                return;
            }
            Cmd::MoveTabToNewWindow(id) => {
                self.move_tab_to_new_window(event_loop, id, None);
                return;
            }
            Cmd::TearOffTab { id, screen_x, screen_y } => {
                if self.win().is_some_and(|w| w.app_mode) {
                    return;
                }
                if let Some(target_win) = self.find_window_at_screen(screen_x, screen_y) {
                    self.move_tab_to_existing_window(event_loop, id, target_win);
                } else {
                    let pos = (
                        (screen_x - 160.0).max(0.0),
                        (screen_y - 20.0).max(0.0),
                    );
                    self.move_tab_to_new_window(event_loop, id, Some(pos));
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
                    Some((w.incognito, w.guest, w.winit_id, empty, removed_ids, seeds, active_idx))
                });
                if let Some((inco, guest, src_wid, empty, removed_ids, seeds, active_idx)) = extracted {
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
                    self.spawn_window_with_mode(event_loop, inco, guest, seeds, active_idx);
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
            Cmd::WinDrag => {
                if let Some(w) = self.win()
                    && !w.fullscreen
                {
                    let _ = w.window.drag_window();
                }
                return;
            }
            Cmd::WinMinimize => {
                if let Some(w) = self.win() {
                    w.window.set_minimized(true);
                }
                return;
            }
            Cmd::WinMaximizeToggle => {
                let mut toggled = false;
                if let Some(w) = self.win_mut() {
                    if w.fullscreen {
                        w.fullscreen = false;
                        w.window.set_fullscreen(None);
                    } else {
                        let next = !w.window.is_maximized();
                        w.window.set_maximized(next);
                        w.was_maximized = next;
                    }
                    toggled = true;
                }
                if toggled {
                    if let Some(w) = self.win() {
                        w.apply_titlebar_blend(&self.settings);
                    }
                    self.layout();
                    self.sync_ui();
                }
                return;
            }
            Cmd::WinClose => {
                if let Some(winit_id) = self.win().map(|w| w.winit_id) {
                    self.close_window(event_loop, winit_id, true);
                }
                return;
            }
            Cmd::WinResize(dir) => {
                if let Some(w) = self.win()
                    && !w.fullscreen
                    && !w.window.is_maximized()
                    && let Some(rd) = parse_resize_direction(&dir)
                {
                    let _ = w.window.drag_resize_window(rd);
                }
                return;
            }
            Cmd::InstallApp => {
                if let Some(w) = self.win()
                    && !w.app_mode
                    && !w.guest
                    && let Some(t) = w.active_tab()
                {
                    let url = t.url.clone();
                    let low = url.to_ascii_lowercase();
                    if (low.starts_with("http://") || low.starts_with("https://"))
                        && !is_internal_webview_url(&url)
                    {
                        let seed = TabSeed {
                            url,
                            title: t.title.clone(),
                            pinned: false,
                            group: None,
                        };
                        let inco = w.incognito;
                        self.spawn_window_mode(
                            event_loop,
                            WindowMode {
                                incognito: inco,
                                guest: false,
                                app_mode: true,
                            },
                            vec![seed],
                            0,
                        );
                    }
                }
                return;
            }
            Cmd::OpenInBrowserWindow => {
                let extracted = self.win().and_then(|w| {
                    if !w.app_mode {
                        return None;
                    }
                    let t = w.active_tab()?;
                    Some((
                        w.winit_id,
                        w.incognito,
                        w.guest,
                        TabSeed {
                            url: t.url.clone(),
                            title: t.title.clone(),
                            pinned: false,
                            group: None,
                        },
                    ))
                });
                if let Some((app_winit_id, inco, guest, seed)) = extracted {
                    if let Some(norm_tok) = self
                        .windows
                        .iter()
                        .find(|w| {
                            w.winit_id != app_winit_id
                                && !w.app_mode
                                && w.incognito == inco
                                && w.guest == guest
                        })
                        .map(|w| w.token)
                    {
                        self.current_win = norm_tok;
                        let _ = self.open_tab(
                            event_loop,
                            Some(&seed.url),
                            false,
                            Some(&seed.title),
                        );
                        if let Some(nw) = self.windows.iter().find(|w| w.token == norm_tok) {
                            nw.window.focus_window();
                        }
                    } else {
                        self.spawn_window_mode(
                            event_loop,
                            WindowMode {
                                incognito: inco,
                                guest,
                                app_mode: false,
                            },
                            vec![seed],
                            0,
                        );
                    }
                    self.close_window(event_loop, app_winit_id, false);
                    self.save_session();
                }
                return;
            }
            Cmd::ViewSource => {
                if let Some(t) = self.active_tab() {
                    let url = t.url.clone();
                    let low = url.to_ascii_lowercase();
                    if (low.starts_with("http://") || low.starts_with("https://"))
                        && !is_internal_webview_url(&url)
                    {
                        let vs = format!("view-source:{url}");
                        let _ = self.open_tab(
                            event_loop,
                            Some(&vs),
                            false,
                            Some(&format!("Source of {}", host_of(&url))),
                        );
                    }
                }
                return;
            }
            Cmd::CopyLinkToHighlight { page_url, text } => {
                if let Some(frag_url) = build_text_fragment_url(&page_url, &text) {
                    #[cfg(target_os = "windows")]
                    let copied = write_clipboard_text_win32(&frag_url);
                    #[cfg(not(target_os = "windows"))]
                    let copied = {
                        let _ = &frag_url;
                        false
                    };
                    if copied
                        && let Some(w) = self.win()
                        && let Some(ui) = &w.ui
                    {
                        let _ = ui.evaluate_script(
                            "window.showStatus && window.showStatus('Copied link to highlight');",
                        );
                    }
                }
                return;
            }
            Cmd::CopySelectionHighlight => {
                #[cfg(target_os = "windows")]
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                    && let Some(proxy) = self.proxy.clone()
                {
                    let page_url = t.url.clone();
                    let low = page_url.to_ascii_lowercase();
                    if (low.starts_with("http://") || low.starts_with("https://"))
                        && !is_internal_webview_url(&page_url)
                    {
                        use webview2_com::ExecuteScriptCompletedHandler;
                        use windows_core::HSTRING;

                        let core = wv.webview();
                        let win_tok = self.current_win;
                        unsafe {
                            let _ = core.ExecuteScript(
                                &HSTRING::from(
                                    "(window.getSelection && window.getSelection().toString()) || ''",
                                ),
                                &ExecuteScriptCompletedHandler::create(Box::new(move |err, res| {
                                    if err.is_ok() {
                                        let text =
                                            serde_json::from_str::<String>(&res).unwrap_or(res);
                                        if !text.trim().is_empty() {
                                            let _ = proxy.send_event(Cmd::ForWindow(
                                                win_tok,
                                                Box::new(Cmd::CopyLinkToHighlight {
                                                    page_url,
                                                    text,
                                                }),
                                            ));
                                        }
                                    }
                                    Ok(())
                                })),
                            );
                        }
                    }
                }
                return;
            }
            Cmd::AddressAutofillPrompt(tab_id) => {
                if !self.is_incognito()
                    && self.settings.autofill_addresses
                    && !self.settings.saved_addresses.is_empty()
                    && self.win().is_some_and(|w| w.active == tab_id)
                    && self
                        .tab(tab_id)
                        .is_some_and(|t| is_autofillable_origin(&t.url))
                {
                    self.pending_addr_tab = Some(tab_id);
                    self.sync_ui();
                }
                return;
            }
            Cmd::AddressAutofillExec(addr_id) => {
                self.pending_addr_tab = None;
                if !self.is_incognito()
                    && self.settings.autofill_addresses
                    && let Some(addr) = self
                        .settings
                        .saved_addresses
                        .iter()
                        .find(|a| a.id == addr_id)
                        .cloned()
                    && let Some(t) = self.active_tab()
                    && let Some(origin) = canonical_credential_origin(&t.url)
                    && let Some(js) = build_address_autofill_script(&origin, &addr)
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.evaluate_script(&js);
                }
                self.sync_ui();
                return;
            }
            Cmd::AddressAutofillDismiss => {
                self.pending_addr_tab = None;
                self.sync_ui();
                return;
            }
            Cmd::ExtStorageChanged {
                ext_id,
                area,
                changes,
            } => {
                let area_js = serde_json::to_string(&area).unwrap_or_else(|_| "\"local\"".into());
                let ch_js = serde_json::to_string(&changes).unwrap_or_else(|_| "{}".into());
                let js = format!(
                    "window.__rcExtStorageChanged && window.__rcExtStorageChanged({area_js}, {ch_js});"
                );
                self.eval_js_on_extension(&ext_id, &js);
                return;
            }
            Cmd::ExtRuntimeMessage {
                ext_id,
                sender_tab_id,
                req_id,
                win_tok,
                message,
            } => {
                let msg_js = serde_json::to_string(&message).unwrap_or_else(|_| "null".into());
                let js = format!(
                    "window.__rcExtMessage && window.__rcExtMessage({msg_js}, {sender_tab_id});"
                );
                self.eval_js_on_extension(&ext_id, &js);
                if req_id != 0
                    && let Some(px) = &self.proxy
                {
                    let _ = px.send_event(Cmd::ForWindow(
                        win_tok,
                        Box::new(Cmd::ExtBridgeReply {
                            target_tab_id: sender_tab_id,
                            req_id,
                            ok: true,
                            payload: serde_json::Value::Null,
                        }),
                    ));
                }
                return;
            }
            Cmd::ToggleFilterAutoUpdate => {
                self.settings.auto_update_filter_lists = !self.settings.auto_update_filter_lists;
                self.persist_settings();
                self.sync_internal_state();
                self.refresh_route_pages("rustchrome://settings");
                return;
            }
            Cmd::UpdateFilterListsNow => {
                if let Some(proxy) = self.proxy.clone() {
                    spawn_filter_reload(
                        &self.active_profile,
                        None,
                        None,
                        "Filter lists".into(),
                        FeedRefresh::Now,
                        proxy,
                    );
                }
                return;
            }
            Cmd::ToggleCookieBanners => {
                self.settings.block_cookie_banners = !self.settings.block_cookie_banners;
                self.cookie_banner_flag
                    .store(self.settings.block_cookie_banners, Ordering::Relaxed);
                self.persist_settings();
                self.sync_internal_state();
                self.sync_all_ui();
                self.refresh_route_pages("rustchrome://settings");
                if self.settings.block_cookie_banners
                    && !self.is_active_site_adblock_paused()
                    && let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.evaluate_script(COOKIE_BANNER_COSMETIC_JS);
                }
                return;
            }
            Cmd::CopyCleanLink => {
                if let Some(t) = self.active_tab() {
                    let orig = t.url.clone();
                    let cleaned = strip_tracking_params(&orig);
                    #[cfg(target_os = "windows")]
                    let ok = write_clipboard_text_win32(&cleaned);
                    #[cfg(not(target_os = "windows"))]
                    let ok = {
                        let _ = &cleaned;
                        false
                    };
                    if ok
                        && let Some(w) = self.win()
                        && let Some(ui) = &w.ui
                    {
                        let msg = if cleaned != orig {
                            "Copied clean link (tracking parameters removed)"
                        } else {
                            "Copied link"
                        };
                        let j = serde_json::to_string(msg).unwrap_or_else(|_| "\"Copied\"".into());
                        let _ = ui.evaluate_script(&format!(
                            "window.showStatus && window.showStatus({j});"
                        ));
                    }
                }
                return;
            }
            Cmd::CaptureScreenshot {
                full_page,
                copy_to_clipboard,
            } => {
                #[cfg(target_os = "windows")]
                if let Some(t) = self.active_tab()
                    && let Some(wv) = t.webview.as_ref()
                    && let Some(proxy) = self.proxy.clone()
                {
                    let win_tok = self.current_win;
                    let title = t.title.clone();
                    let url = t.url.clone();
                    if full_page {
                        capture_full_page_screenshot(
                            wv,
                            Box::new(move |res| {
                                if let Ok(b64_png) = res {
                                    let _ = proxy.send_event(Cmd::ForWindow(
                                        win_tok,
                                        Box::new(Cmd::ScreenshotReady {
                                            title,
                                            url,
                                            b64_png,
                                            full_page: true,
                                            copy_to_clipboard,
                                        }),
                                    ));
                                }
                            }),
                        );
                    } else {
                        capture_webview_preview(
                            wv,
                            false,
                            Box::new(move |res| {
                                if let Ok(data_url) = res {
                                    let b64_png = data_url
                                        .strip_prefix("data:image/png;base64,")
                                        .unwrap_or(&data_url)
                                        .to_string();
                                    let _ = proxy.send_event(Cmd::ForWindow(
                                        win_tok,
                                        Box::new(Cmd::ScreenshotReady {
                                            title,
                                            url,
                                            b64_png,
                                            full_page: false,
                                            copy_to_clipboard,
                                        }),
                                    ));
                                }
                            }),
                        );
                    }
                }
                return;
            }
            Cmd::ScreenshotReady {
                title,
                url,
                b64_png,
                full_page,
                copy_to_clipboard,
            } => {
                let Some(png_bytes) = decode_base64(&b64_png) else {
                    return;
                };
                if png_bytes.is_empty() {
                    return;
                }
                let host = host_of(&url);
                let stem_raw = if host.is_empty() {
                    if title.trim().is_empty() { "page" } else { title.trim() }
                } else {
                    host.as_str()
                };
                let safe_stem: String = stem_raw
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
                    .take(40)
                    .collect();
                let prefix = if full_page { "screenshot-full" } else { "screenshot" };
                let candidate_name = format!("{prefix}-{safe_stem}-{}.png", unix_now_secs());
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
                let dest_path = unique_download_path(&base_dir.join(&candidate_name));
                let saved_name = dest_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&candidate_name)
                    .to_string();
                let saved_ok = std::fs::write(&dest_path, &png_bytes).is_ok();
                #[cfg(target_os = "windows")]
                let copied_ok = if copy_to_clipboard {
                    write_clipboard_png_win32(&png_bytes)
                } else {
                    false
                };
                #[cfg(not(target_os = "windows"))]
                let copied_ok = false;

                if saved_ok && !self.is_incognito() {
                    let dl_id = self.next_dl_id.fetch_add(1, Ordering::Relaxed);
                    let len = png_bytes.len() as u64;
                    self.downloads.push(DownloadEntry {
                        id: dl_id,
                        url,
                        filename: saved_name.clone(),
                        path: dest_path.to_string_lossy().to_string(),
                        status: DownloadStatus::Completed,
                        dangerous: false,
                        danger_kept: false,
                        bytes_received: len,
                        total_bytes: len,
                        paused: false,
                        speed_bps: 0,
                    });
                    while self.downloads.len() > MAX_DOWNLOADS {
                        self.downloads.remove(0);
                    }
                    self.persist_downloads();
                    self.sync_downloads_ui(false);
                }
                if let Some(w) = self.win()
                    && let Some(ui) = &w.ui
                {
                    let msg = match (saved_ok, copied_ok) {
                        (true, true) => format!("Screenshot saved ({saved_name}) & copied to clipboard"),
                        (true, false) => format!("Screenshot saved: {saved_name}"),
                        (false, true) => "Screenshot copied to clipboard".to_string(),
                        (false, false) => "Failed to capture screenshot".to_string(),
                    };
                    let j = serde_json::to_string(&msg).unwrap_or_else(|_| "\"Screenshot done\"".into());
                    let _ = ui.evaluate_script(&format!(
                        "window.showStatus && window.showStatus({j});"
                    ));
                }
                return;
            }
            Cmd::CloseDuplicateTabs => {
                let dup_ids = self
                    .win()
                    .map(|w| {
                        find_duplicate_ids(
                            w.tabs.iter().map(|t| (t.id, t.url.as_str(), t.pinned)),
                            w.active,
                        )
                    })
                    .unwrap_or_default();
                let count = dup_ids.len();
                for tid in dup_ids {
                    self.close_tab(tid, event_loop);
                }
                if count > 0 {
                    if let Some(w) = self.win()
                        && let Some(ui) = &w.ui
                    {
                        let j = serde_json::to_string(&format!("Closed {count} duplicate tab(s)"))
                            .unwrap_or_else(|_| "\"Closed duplicates\"".into());
                        let _ = ui.evaluate_script(&format!(
                            "window.showStatus && window.showStatus({j});"
                        ));
                    }
                    self.save_session();
                    self.sync_ui();
                    self.refresh_route_pages("rustchrome://tasks");
                }
                return;
            }
            Cmd::SwitchWorkspace(id) => {
                self.switch_workspace(event_loop, &id);
                return;
            }
            Cmd::CreateWorkspace { name, color } => {
                self.create_workspace(event_loop, &name, color);
                return;
            }
            Cmd::RenameWorkspace { id, name, color } => {
                self.rename_workspace(&id, &name, color);
                return;
            }
            Cmd::DeleteWorkspace(id) => {
                self.delete_workspace(event_loop, &id);
                return;
            }
            Cmd::SetCustomShortcut { action, combo } => {
                if !self.is_incognito()
                    && apply_custom_shortcut_update(&mut self.settings.custom_shortcuts, &action, &combo)
                {
                    self.sync_custom_shortcuts();
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_route_pages("rustchrome://shortcuts");
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::ResetCustomShortcuts => {
                if !self.is_incognito() && !self.settings.custom_shortcuts.is_empty() {
                    self.settings.custom_shortcuts.clear();
                    self.sync_custom_shortcuts();
                    self.persist_settings();
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_route_pages("rustchrome://shortcuts");
                    self.refresh_route_pages("rustchrome://settings");
                }
                return;
            }
            Cmd::RunShortcutAction(action) => {
                if action == "sleep_tab" {
                    if let Some(id) = self.win().map(|w| w.active).filter(|id| *id > 0) {
                        self.put_tab_to_sleep(id, true);
                    }
                } else if let Some(cmd) = shortcut_action_to_cmd(&action)
                    && let Some(proxy) = &self.proxy
                {
                    let tok = self.win().map(|w| w.token).unwrap_or(self.current_win);
                    let _ = proxy.send_event(Cmd::ForWindow(tok, Box::new(cmd)));
                }
                return;
            }
            Cmd::MoveTabToWindow { id, target_win } => {
                self.move_tab_to_existing_window(event_loop, id, target_win);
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
                        self.persist_bookmarks();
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
                    let tab_group = self.tab(id).and_then(|t| t.group.clone());
                    let dup = self
                        .history
                        .last()
                        .is_some_and(|e| e.url == url && e.group == tab_group);
                    if !dup && url != "about:blank" && !self.is_incognito() {
                        self.history.push(HistoryEntry {
                            title: String::new(),
                            url: url.clone(),
                            visited_at: unix_now_secs(),
                            group: tab_group,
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
                    let base_changed = url != "about:blank"
                        && t.url != "about:blank"
                        && t.url.split('#').next().unwrap_or("") != url.split('#').next().unwrap_or("");
                    if low.starts_with("rustchrome://") || (!new_host.is_empty() && new_host != old_host) {
                        t.favicon.clear();
                        t.mem_kb = None;
                    }
                    if base_changed {
                        t.media = TabMediaInfo::default();
                    }
                    t.url = url;
                }
                if self.pending_addr_tab == Some(id)
                    && self.tab(id).is_some_and(|t| !is_autofillable_origin(&t.url))
                {
                    self.pending_addr_tab = None;
                }
                self.apply_zoom_if_needed(id);
                self.sync_tab_policy_flags(id);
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
            Cmd::RevealWindow(tok) => {
                self.reveal_window(tok);
                return;
            }
            Cmd::LoadStateChanged(id, loading, url) => {
                if !loading
                    && let Some(tok) = self
                        .windows
                        .iter()
                        .find(|w| w.reveal_pending && w.tabs.iter().any(|t| t.id == id))
                        .map(|w| w.token)
                {
                    self.reveal_window(tok);
                }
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
                    self.maybe_refresh_tab_memory(false);
                    if let Some(t) = self.tab(id) {
                        let low = t.url.to_ascii_lowercase();
                        let is_web = (low.starts_with("http://") || low.starts_with("https://"))
                            && !is_internal_webview_url(&t.url);
                        if let Some(wv) = t.webview.as_ref() {
                            #[cfg(target_os = "windows")]
                            {
                                let sp = if is_web {
                                    let h = host_of(&t.url);
                                    self.site_permissions
                                        .lock()
                                        .ok()
                                        .and_then(|m| m.get(&h).copied())
                                        .unwrap_or_default()
                                } else {
                                    SitePermissions::default()
                                };
                                apply_site_runtime_flags(wv, &sp);
                            }
                            if is_web && let Some(font_js) = build_font_css_script(&self.settings) {
                                let _ = wv.evaluate_script(&font_js);
                            }
                            if is_web && (self.settings.caret_browsing || self.settings.show_focus_outline)
                                && let Some(a11y_js) = build_a11y_css_script(&self.settings)
                            {
                                let _ = wv.evaluate_script(&a11y_js);
                            }
                        }
                    }
                    if !self.is_incognito()
                        && self.settings.password_autosave
                        && let Some(t) = self.tab(id)
                        && let Some(origin) = canonical_credential_origin(&t.url)
                        && is_autofillable_origin(&origin)
                    {
                        let matches: Vec<&SavedCredential> = self
                            .passwords
                            .iter()
                            .filter(|c| c.origin == origin)
                            .collect();
                        if let Some(script) = build_origin_autofill_script(&origin, &matches)
                            && let Some(wv) = t.webview.as_ref()
                        {
                            let _ = wv.evaluate_script(&script);
                        }
                    }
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
            Cmd::TogglePinExtension(id) => {
                if self.is_incognito() {
                    return;
                }
                if let Some(ext) = self.extensions.iter_mut().find(|e| e.id == id) {
                    ext.pinned = !ext.pinned;
                    self.persist_extensions();
                    self.sync_internal_state();
                    self.sync_all_ui();
                    self.refresh_extensions_pages();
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
            Cmd::ResizeExtPopup { width, height } => {
                if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
                    let mut changed = false;
                    if let Some(bw) = self.win_mut()
                        && bw.ext_popup.is_some()
                    {
                        let (cur_w, cur_h) = bw.ext_popup_size;
                        if (cur_w - width).abs() >= 1.0 || (cur_h - height).abs() >= 1.0 {
                            bw.ext_popup_size = (width, height);
                            changed = true;
                        }
                    }
                    if changed {
                        self.layout();
                    }
                }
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
                let (pw, ph, px, top) = {
                    let (px, py, pw, ph) = clamp_ext_popup_bounds(w, h, top, 360.0, 480.0);
                    (pw, ph, px, py)
                };
                if let Some(bw) = self.win_mut() {
                    bw.ext_popup_size = (360.0, 480.0);
                }
                let pal = compute_palette(&self.settings.theme, &self.settings.theme_color, inco);
                let p_nav = self.proxy.clone();
                let p_nav2 = self.proxy.clone();
                let p_ipc = self.proxy.clone();
                let ipc_url = url.clone();
                let env_hw_accel = self.env_hw_accel;
                let env_language = self.env_language.clone();
                let popup_init_js = format!("{EXT_BRIDGE_JS}\n{EXT_POPUP_SIZE_JS}");
                let build_res = {
                    let ctx = self.ensure_ctx(inco);
                    let mut b = WebViewBuilder::new_with_web_context(ctx)
                        .with_url(&url)
                        .with_bounds(rect(px, top, pw, ph))
                        .with_accept_first_mouse(true)
                        .with_devtools(true)
                        .with_incognito(inco)
                        .with_initialization_script(&popup_init_js)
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
                self.handle_ext_bridge_op(event_loop, source_tab_id, req_id, &ext_id, &op, &args);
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
    fn resolve_enabled_ext(&self, ext_id: &str) -> Option<&ExtensionRecord> {
        self.extensions.iter().find(|e| {
            e.enabled
                && (e.id.eq_ignore_ascii_case(ext_id)
                    || e.chrome_id
                        .as_deref()
                        .is_some_and(|c| c.eq_ignore_ascii_case(ext_id)))
        })
    }

    fn eval_js_on_extension(&self, ext_id: &str, js: &str) {
        let rec_ids = self.resolve_enabled_ext(ext_id).map(|r| {
            (
                r.id.to_ascii_lowercase(),
                r.chrome_id.as_ref().map(|c| c.to_ascii_lowercase()),
            )
        });
        let matches_id = |cand: &str| -> bool {
            let low = cand.to_ascii_lowercase();
            low == ext_id.to_ascii_lowercase()
                || rec_ids
                    .as_ref()
                    .is_some_and(|(rid, cid)| low == *rid || cid.as_deref() == Some(low.as_str()))
        };
        for w in &self.windows {
            if let Some((pid, _)) = &w.ext_popup_key
                && matches_id(pid)
                && let Some(pop) = &w.ext_popup
            {
                let _ = pop.evaluate_script(js);
            }
            if let Some(runner) = &w.ext_action_runner {
                let _ = runner.evaluate_script(js);
            }
            for t in &w.tabs {
                if let Some(tid_ext) = trusted_extension_id(&t.url)
                    && matches_id(&tid_ext)
                    && let Some(wv) = t.webview.as_ref()
                {
                    let _ = wv.evaluate_script(js);
                }
            }
        }
    }

    fn handle_ext_bridge_op(
        &mut self,
        event_loop: &ActiveEventLoop,
        source_tab_id: u64,
        req_id: u64,
        ext_id: &str,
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
            "runtime.getManifest" => {
                let manifest = self
                    .resolve_enabled_ext(ext_id)
                    .and_then(|rec| read_extension_manifest_json(Path::new(&rec.path)))
                    .unwrap_or_else(|| serde_json::json!({}));
                send_reply(&self.proxy, true, manifest);
            }
            "runtime.sendMessage" => {
                let Some(rec) = self.resolve_enabled_ext(ext_id) else {
                    send_reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "Extension unavailable" }),
                    );
                    return;
                };
                let target_ext = rec.id.clone();
                let msg = args
                    .get("message")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                if let Some(px) = &self.proxy {
                    let _ = px.send_event(Cmd::ForWindow(
                        win_tok,
                        Box::new(Cmd::ExtRuntimeMessage {
                            ext_id: target_ext,
                            sender_tab_id: source_tab_id,
                            req_id,
                            win_tok,
                            message: msg,
                        }),
                    ));
                    return;
                }
                send_reply(&self.proxy, true, serde_json::Value::Null);
            }
            "storage.get" => {
                let storage_key = self
                    .resolve_enabled_ext(ext_id)
                    .map(|r| r.id.clone())
                    .unwrap_or_else(|| ext_id.to_string());
                let map = load_ext_storage(&self.active_profile, &storage_key);
                let out = ext_storage_get_subset(&map, args.get("keys"));
                send_reply(&self.proxy, true, serde_json::Value::Object(out));
            }
            "storage.set" => {
                let storage_key = self
                    .resolve_enabled_ext(ext_id)
                    .map(|r| r.id.clone())
                    .unwrap_or_else(|| ext_id.to_string());
                let area = args
                    .get("area")
                    .and_then(|x| x.as_str())
                    .filter(|a| *a == "sync")
                    .unwrap_or("local")
                    .to_string();
                let Some(items) = args.get("items").and_then(|x| x.as_object()) else {
                    send_reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "Invalid storage items object" }),
                    );
                    return;
                };
                let mut map = load_ext_storage(&self.active_profile, &storage_key);
                let mut changes = serde_json::Map::new();
                for (k, new_val) in items {
                    let old_val = map.insert(k.clone(), new_val.clone());
                    let mut entry = serde_json::Map::new();
                    if let Some(ov) = old_val {
                        entry.insert("oldValue".into(), ov);
                    }
                    entry.insert("newValue".into(), new_val.clone());
                    changes.insert(k.clone(), serde_json::Value::Object(entry));
                }
                if !save_ext_storage(&self.active_profile, &storage_key, &map) {
                    send_reply(
                        &self.proxy,
                        false,
                        serde_json::json!({ "error": "Storage quota exceeded" }),
                    );
                    return;
                }
                if !changes.is_empty()
                    && let Some(px) = &self.proxy
                {
                    let _ = px.send_event(Cmd::ForWindow(
                        win_tok,
                        Box::new(Cmd::ExtStorageChanged {
                            ext_id: storage_key,
                            area,
                            changes: serde_json::Value::Object(changes),
                        }),
                    ));
                }
                send_reply(&self.proxy, true, serde_json::Value::Null);
            }
            "storage.remove" => {
                let storage_key = self
                    .resolve_enabled_ext(ext_id)
                    .map(|r| r.id.clone())
                    .unwrap_or_else(|| ext_id.to_string());
                let area = args
                    .get("area")
                    .and_then(|x| x.as_str())
                    .filter(|a| *a == "sync")
                    .unwrap_or("local")
                    .to_string();
                let keys: Vec<String> = match args.get("keys") {
                    Some(serde_json::Value::String(s)) => vec![s.clone()],
                    Some(serde_json::Value::Array(arr)) => arr
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect(),
                    _ => Vec::new(),
                };
                let mut map = load_ext_storage(&self.active_profile, &storage_key);
                let mut changes = serde_json::Map::new();
                for k in keys {
                    if let Some(ov) = map.remove(&k) {
                        changes.insert(k, serde_json::json!({ "oldValue": ov }));
                    }
                }
                if !changes.is_empty() {
                    let _ = save_ext_storage(&self.active_profile, &storage_key, &map);
                    if let Some(px) = &self.proxy {
                        let _ = px.send_event(Cmd::ForWindow(
                            win_tok,
                            Box::new(Cmd::ExtStorageChanged {
                                ext_id: storage_key,
                                area,
                                changes: serde_json::Value::Object(changes),
                            }),
                        ));
                    }
                }
                send_reply(&self.proxy, true, serde_json::Value::Null);
            }
            "storage.clear" => {
                let storage_key = self
                    .resolve_enabled_ext(ext_id)
                    .map(|r| r.id.clone())
                    .unwrap_or_else(|| ext_id.to_string());
                let area = args
                    .get("area")
                    .and_then(|x| x.as_str())
                    .filter(|a| *a == "sync")
                    .unwrap_or("local")
                    .to_string();
                let map = load_ext_storage(&self.active_profile, &storage_key);
                let mut changes = serde_json::Map::new();
                for (k, ov) in map {
                    changes.insert(k, serde_json::json!({ "oldValue": ov }));
                }
                let _ = save_ext_storage(&self.active_profile, &storage_key, &serde_json::Map::new());
                if !changes.is_empty()
                    && let Some(px) = &self.proxy
                {
                    let _ = px.send_event(Cmd::ForWindow(
                        win_tok,
                        Box::new(Cmd::ExtStorageChanged {
                            ext_id: storage_key,
                            area,
                            changes: serde_json::Value::Object(changes),
                        }),
                    ));
                }
                send_reply(&self.proxy, true, serde_json::Value::Null);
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

const EXT_POPUP_SIZE_JS: &str = r#"(() => {
  if (window.__rcPopupSizerInstalled) return;
  window.__rcPopupSizerInstalled = true;
  let lastW = 0, lastH = 0, count = 0, timer = 0;
  const measureAndSend = () => {
    timer = 0;
    if (count >= 24) return;
    const doc = document.documentElement;
    const body = document.body;
    if (!doc && !body) return;
    const w = Math.ceil(Math.max(doc ? doc.scrollWidth : 0, body ? body.scrollWidth : 0, body ? body.offsetWidth : 0) + 2);
    const h = Math.ceil(Math.max(doc ? doc.scrollHeight : 0, body ? body.scrollHeight : 0, body ? body.offsetHeight : 0) + 2);
    if (w <= 0 || h <= 0) return;
    if (Math.abs(w - lastW) < 2 && Math.abs(h - lastH) < 2) return;
    lastW = w;
    lastH = h;
    count++;
    try {
      window.ipc && window.ipc.postMessage(JSON.stringify({ c: 'ext_popup_resize', w, h }));
    } catch (_) {}
  };
  const schedule = () => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(measureAndSend, 32);
  };
  const attach = () => {
    schedule();
    if (typeof ResizeObserver === 'function') {
      const ro = new ResizeObserver(schedule);
      if (document.documentElement) ro.observe(document.documentElement);
      if (document.body) ro.observe(document.body);
    }
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', attach, { once: true });
  } else {
    attach();
  }
  window.addEventListener('load', schedule);
})();"#;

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
  let manifestCache = { manifest_version: 3, name: '', version: '1.0' };
  invoke('runtime.getManifest', {}).then(m => {
    if (m && typeof m === 'object' && m.name) manifestCache = m;
  }).catch(() => {});
  const rt = ensureNs('runtime');
  try { rt.id = location.hostname; } catch (_) {}
  patchFn('runtime', 'getURL', (p) => 'chrome-extension://' + location.hostname + '/' + String(p || '').replace(/^\/+/, ''));
  patchFn('runtime', 'getManifest', () => manifestCache);
  const rtListeners = [];
  patchFn('runtime', 'sendMessage', (a, b, c) => {
    let msg = a, cb = typeof b === 'function' ? b : (typeof c === 'function' ? c : undefined);
    if (typeof a === 'string' && b !== undefined && typeof b !== 'function') msg = b;
    return invoke('runtime.sendMessage', { message: msg }, cb);
  });
  if (!rt.onMessage) {
    rt.onMessage = {
      addListener: (fn) => { if (typeof fn === 'function' && rtListeners.indexOf(fn) < 0) rtListeners.push(fn); },
      removeListener: (fn) => { const idx = rtListeners.indexOf(fn); if (idx >= 0) rtListeners.splice(idx, 1); },
      hasListener: (fn) => rtListeners.indexOf(fn) >= 0,
    };
  }
  window.__rcExtMessage = (msg, senderTabId) => {
    const sender = { id: location.hostname, tab: senderTabId ? { id: senderTabId } : undefined };
    rtListeners.slice().forEach(fn => {
      try { fn(msg, sender, () => {}); } catch (_) {}
    });
  };
  const stListeners = [];
  const makeStorageArea = (area) => ({
    get: (keys, cb) => {
      if (typeof keys === 'function') return invoke('storage.get', { area, keys: null }, keys);
      return invoke('storage.get', { area, keys: keys === undefined ? null : keys }, cb);
    },
    set: (items, cb) => invoke('storage.set', { area, items: items || {} }, cb),
    remove: (keys, cb) => invoke('storage.remove', { area, keys }, cb),
    clear: (cb) => invoke('storage.clear', { area }, cb),
  });
  const stNs = ensureNs('storage');
  try { stNs.local = makeStorageArea('local'); } catch (_) {}
  try { stNs.sync = makeStorageArea('sync'); } catch (_) {}
  if (!stNs.onChanged) {
    stNs.onChanged = {
      addListener: (fn) => { if (typeof fn === 'function' && stListeners.indexOf(fn) < 0) stListeners.push(fn); },
      removeListener: (fn) => { const idx = stListeners.indexOf(fn); if (idx >= 0) stListeners.splice(idx, 1); },
      hasListener: (fn) => stListeners.indexOf(fn) >= 0,
    };
  }
  window.__rcExtStorageChanged = (area, changes) => {
    stListeners.slice().forEach(fn => {
      try { fn(changes || {}, area || 'local'); } catch (_) {}
    });
  };
})();
"#;

fn ext_storage_get_subset(
    map: &serde_json::Map<String, serde_json::Value>,
    keys: Option<&serde_json::Value>,
) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    match keys {
        None | Some(serde_json::Value::Null) => {
            return map.clone();
        }
        Some(serde_json::Value::String(k)) => {
            if let Some(v) = map.get(k) {
                out.insert(k.clone(), v.clone());
            }
        }
        Some(serde_json::Value::Array(arr)) => {
            for item in arr {
                if let Some(k) = item.as_str()
                    && let Some(v) = map.get(k)
                {
                    out.insert(k.to_string(), v.clone());
                }
            }
        }
        Some(serde_json::Value::Object(defaults)) => {
            for (k, def_v) in defaults {
                let v = map.get(k).cloned().unwrap_or_else(|| def_v.clone());
                out.insert(k.clone(), v);
            }
        }
        _ => {}
    }
    out
}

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

pub fn encode_base64(input: &[u8]) -> String {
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

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        } else if chunk[3] != b'=' {
            return None;
        }
    }
    Some(out)
}

fn find_duplicate_ids<'a, I>(items: I, active_id: u64) -> Vec<u64>
where
    I: IntoIterator<Item = (u64, &'a str, bool)>,
{
    let mut best_by_url: HashMap<String, ((u8, usize), u64)> = HashMap::new();
    let mut ordered = Vec::new();
    for (idx, (id, raw_url, pinned)) in items.into_iter().enumerate() {
        let canon = raw_url.trim().split('#').next().unwrap_or("");
        if canon.is_empty() || canon == "about:blank" || canon == "rustchrome://newtab" {
            continue;
        }
        ordered.push((canon.to_string(), id));
        let rank = (
            if id == active_id {
                2u8
            } else if pinned {
                1u8
            } else {
                0u8
            },
            usize::MAX - idx,
        );
        best_by_url
            .entry(canon.to_string())
            .and_modify(|cur| {
                if rank > cur.0 {
                    *cur = (rank, id);
                }
            })
            .or_insert((rank, id));
    }
    ordered
        .into_iter()
        .filter_map(|(canon, id)| {
            let keep = best_by_url.get(&canon).map(|(_, kid)| *kid);
            (keep != Some(id)).then_some(id)
        })
        .collect()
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
fn capture_full_page_screenshot(
    wv: &WebView,
    on_done: Box<dyn FnOnce(Result<String, String>)>,
) {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_core::HSTRING;

    let core = wv.webview();
    let method_w = HSTRING::from("Page.captureScreenshot");
    let params_w =
        HSTRING::from(r#"{"format":"png","captureBeyondViewport":true,"fromSurface":true}"#);
    let cb_slot = std::cell::RefCell::new(Some(on_done));
    let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, raw| {
        let Some(f) = cb_slot.borrow_mut().take() else {
            return Ok(());
        };
        if let Err(e) = err {
            f(Err(format!("CDP capture error: {e}")));
            return Ok(());
        }
        let b64 = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()
            .and_then(|root| root.get("data").and_then(|x| x.as_str()).map(str::to_string));
        match b64 {
            Some(s) if !s.is_empty() => f(Ok(s)),
            _ => f(Err("Empty CDP screenshot payload".into())),
        }
        Ok(())
    }));
    unsafe {
        let _ = core.CallDevToolsProtocolMethod(&method_w, &params_w, &handler);
    }
}

#[cfg(target_os = "windows")]
fn capture_webview_preview(
    wv: &WebView,
    use_jpeg: bool,
    on_done: Box<dyn FnOnce(Result<String, String>)>,
) {
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
    };
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::{
        CreateStreamOnHGlobal, GetHGlobalFromStream,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    let fmt = if use_jpeg {
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG
    } else {
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG
    };
    let mime = if use_jpeg { "image/jpeg" } else { "image/png" };
    let cb = std::cell::RefCell::new(Some(on_done));

    unsafe {
        let Ok(stream) = CreateStreamOnHGlobal(HGLOBAL::default(), true) else {
            if let Some(f) = cb.borrow_mut().take() {
                f(Err("Failed to allocate capture stream".into()));
            }
            return;
        };
        let st_read = stream.clone();
        let cb_err = std::cell::RefCell::new(None::<Box<dyn FnOnce(Result<String, String>)>>);
        if let Some(f) = cb.borrow_mut().take() {
            *cb_err.borrow_mut() = Some(f);
        }
        let cb_done = std::rc::Rc::new(cb_err);
        let cb_fail = cb_done.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |err| {
            let Some(f) = cb_done.borrow_mut().take() else {
                return Ok(());
            };
            if let Err(e) = err {
                f(Err(format!("Capture failed: {e}")));
                return Ok(());
            }
            let Ok(hglob) = GetHGlobalFromStream(&st_read) else {
                f(Err("Could not read capture stream".into()));
                return Ok(());
            };
            let sz = GlobalSize(hglob);
            let ptr = GlobalLock(hglob) as *const u8;
            if ptr.is_null() || sz == 0 {
                if !ptr.is_null() {
                    let _ = GlobalUnlock(hglob);
                }
                f(Err("Empty screenshot capture".into()));
                return Ok(());
            }
            let bytes = std::slice::from_raw_parts(ptr, sz);
            let data_url = format!("data:{mime};base64,{}", encode_base64(bytes));
            let _ = GlobalUnlock(hglob);
            f(Ok(data_url));
            Ok(())
        }));
        if let Err(e) = wv.webview().CapturePreview(fmt, &stream, &handler)
            && let Some(f) = cb_fail.borrow_mut().take()
        {
            f(Err(format!("CapturePreview error: {e}")));
        }
    }
}

#[cfg(target_os = "windows")]
fn capture_tab_preview(wv: &WebView, id: u64, proxy: EventLoopProxy<Cmd>) {
    capture_webview_preview(
        wv,
        true,
        Box::new(move |res| {
            if let Ok(data_url) = res {
                let _ = proxy.send_event(Cmd::TabPreviewReady { id, data_url });
            }
        }),
    );
}

#[cfg(target_os = "windows")]
fn ext_capture_visible_tab(wv: &WebView, ctx: ExtReplyCtx) {
    capture_webview_preview(
        wv,
        false,
        Box::new(move |res| match res {
            Ok(data_url) => ctx.send(true, serde_json::Value::String(data_url)),
            Err(msg) => ctx.send(false, serde_json::json!({ "error": msg })),
        }),
    );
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
    let ad_paused = Arc::new(AtomicBool::new(false));
    let images_blocked = Arc::new(AtomicBool::new(false));
    let ad_nav = ad_blocked.clone();
    let blocked_domains = Arc::new(Mutex::new(HashMap::new()));
    let blocked_nav = blocked_domains.clone();
    let blocked_sub = blocked_domains.clone();
    let tab_host = Arc::new(Mutex::new(host_of(&display_url)));
    let tab_host_nav = tab_host.clone();
    let tab_host_sub = tab_host.clone();
    let tab_host_popup = tab_host.clone();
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
    let dnt_arc = env.dnt_flag.clone();
    let adblock_ex_nav = env.adblock_exceptions.clone();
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
                && let Some(matched) = filter_nav.read().ok().and_then(|fe| fe.check_request(&url, &url, "document"))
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
            let opener_host = tab_host_popup.lock().map(|h| h.clone()).unwrap_or_default();
            if !opener_host.is_empty()
                && env_for_popup
                    .site_permissions
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&opener_host).copied())
                    .is_some_and(|p| p.popups == PermissionState::Block)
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
        attach_accelerators(&wv, env.proxy.clone(), env.win_token, env.custom_shortcuts);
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
        attach_permission_handler(&wv, env.site_permissions.clone());
        attach_download_tracker(&wv, dl_track_path, dl_track_url, p_dl_prog);
        attach_scriptlet_injection(
            &wv,
            env.adblock_flag.clone(),
            env.adblock_exceptions.clone(),
            filter_sub.clone(),
        );
        attach_subresource_adblock(
            &wv,
            id,
            env.adblock_flag,
            env.cookie_banner_flag,
            gpc_arc,
            dnt_arc,
            ad_paused.clone(),
            images_blocked.clone(),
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
        media: TabMediaInfo::default(),
        mem_kb: None,
        ad_blocked,
        ad_paused,
        images_blocked,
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
        applied_zoom: clamp_zoom(env.zoom),
        preview_data_url: None,
        preview_captured_at: None,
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

#[cfg(target_os = "windows")]
fn collect_win32_browser_processes() -> Vec<(String, u32, u64)> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    let my_pid = std::process::id();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut entries: Vec<(u32, u32, String)> = Vec::new();
    let mut pe = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut ok = unsafe { Process32FirstW(snap, &mut pe).is_ok() };
    while ok {
        let len = pe
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(pe.szExeFile.len());
        let exe = String::from_utf16_lossy(&pe.szExeFile[..len]);
        entries.push((pe.th32ProcessID, pe.th32ParentProcessID, exe));
        ok = unsafe { Process32NextW(snap, &mut pe).is_ok() };
    }
    unsafe {
        let _ = CloseHandle(snap);
    }
    let mut descendants = HashSet::new();
    descendants.insert(my_pid);
    loop {
        let mut added = false;
        for (pid, ppid, _) in &entries {
            if descendants.contains(ppid) && descendants.insert(*pid) {
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    let has_child_wv = entries.iter().any(|(pid, _, exe)| {
        *pid != my_pid
            && descendants.contains(pid)
            && exe.eq_ignore_ascii_case("msedgewebview2.exe")
    });
    let mut rows = Vec::new();
    for (pid, _, exe) in entries {
        let low = exe.to_ascii_lowercase();
        let is_self = pid == my_pid;
        let is_child_wv = descendants.contains(&pid) && low == "msedgewebview2.exe";
        let is_fallback_wv = !has_child_wv && low == "msedgewebview2.exe";
        if !is_self && !is_child_wv && !is_fallback_wv {
            continue;
        }
        let kb = if let Ok(h) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        {
            let mut pmc = PROCESS_MEMORY_COUNTERS {
                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                ..Default::default()
            };
            let ok = unsafe { K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb).as_bool() };
            unsafe {
                let _ = CloseHandle(h);
            }
            if ok {
                (pmc.WorkingSetSize / 1024) as u64
            } else {
                0
            }
        } else {
            0
        };
        if kb == 0 {
            continue;
        }
        let label = if is_self {
            "rust-chrome.exe (Browser Shell)".to_string()
        } else if is_child_wv {
            "msedgewebview2.exe (WebView2 Subprocess)".to_string()
        } else {
            "msedgewebview2.exe (WebView2 Engine)".to_string()
        };
        rows.push((label, pid, kb));
    }
    rows.sort_by_key(|a| std::cmp::Reverse(a.2));
    rows
}

fn spawn_process_mem_snapshot(proxy: EventLoopProxy<Cmd>) {
    std::thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            let rows = collect_win32_browser_processes();
            if !rows.is_empty() {
                let _ = proxy.send_event(Cmd::TasksMemSnapshot(rows));
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = proxy;
    });
}

/// EasyList and EasyPrivacy, cached on disk and re-downloaded after four days.
/// Blocks on the network, so call it only from a worker thread.
/// A remote file kept fresh in the profile's `filters-default` folder.
struct DefaultFeed {
    /// Shown in Settings.
    label: &'static str,
    name: &'static str,
    url: &'static str,
    max_age: std::time::Duration,
    /// Rejects error pages so a bad download never replaces a good copy.
    valid: fn(&str) -> bool,
}

const FOUR_DAYS: std::time::Duration = std::time::Duration::from_secs(4 * 24 * 60 * 60);

fn is_filter_list(text: &str) -> bool {
    text.starts_with("[Adblock") || text.starts_with("! Title:")
}

fn is_scriptlet_resources(text: &str) -> bool {
    text.starts_with('[') && text.contains("\"content\"")
}

const DEFAULT_LISTS: [DefaultFeed; 4] = [
    DefaultFeed {
        label: "EasyList",
        name: "easylist.txt",
        url: "https://easylist.to/easylist/easylist.txt",
        max_age: FOUR_DAYS,
        valid: is_filter_list,
    },
    DefaultFeed {
        label: "EasyPrivacy",
        name: "easyprivacy.txt",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        max_age: FOUR_DAYS,
        valid: is_filter_list,
    },
    // uBlock Origin's lists carry the `##+js(...)` scriptlet rules (e.g. YouTube ads).
    DefaultFeed {
        label: "uBlock filters",
        name: "ubo-filters.txt",
        url: "https://ublockorigin.github.io/uAssets/filters/filters.min.txt",
        max_age: FOUR_DAYS,
        valid: is_filter_list,
    },
    // Fixes for sites that changed overnight; the list itself expires after 12 hours.
    DefaultFeed {
        label: "uBlock quick fixes",
        name: "ubo-quick-fixes.txt",
        url: "https://ublockorigin.github.io/uAssets/filters/quick-fixes.min.txt",
        max_age: std::time::Duration::from_secs(12 * 60 * 60),
        valid: is_filter_list,
    },
];

/// The scriptlets (`json-prune`, `set-constant`, ...) those rules call, already assembled
/// by Brave's adblock-rust project. uBlock Origin's own source is not in a format the
/// engine can read.
const SCRIPTLET_FEED: DefaultFeed = DefaultFeed {
    label: "Scriptlets (Brave)",
    name: "brave-resources.json",
    url: "https://raw.githubusercontent.com/brave/adblock-rust/master/data/brave/brave-resources.json",
    max_age: FOUR_DAYS,
    valid: is_scriptlet_resources,
};

/// How a filter reload treats the downloaded default lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FeedRefresh {
    /// Download the lists that are missing or stale (the default).
    WhenStale,
    /// Only use what is on disk (auto-update turned off).
    Never,
    /// Download every list now ("Update now").
    Now,
}

/// The feed's text from disk, downloading it first when `refresh` asks for it.
fn fetch_default_feed(dir: &Path, feed: &DefaultFeed, refresh: FeedRefresh) -> Option<String> {
    let dest = dir.join(feed.name);
    let fresh = std::fs::metadata(&dest)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < feed.max_age);
    let download = match refresh {
        FeedRefresh::WhenStale => !fresh,
        FeedRefresh::Never => false,
        FeedRefresh::Now => true,
    };
    if download {
        // Several reloads can overlap, so each download gets its own temp file.
        static NEXT_TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT_TMP.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!("{}.{}-{n}.tmp", feed.name, std::process::id()));
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-Command",
            "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -Uri $env:RC_LIST_URL -OutFile $env:RC_LIST_DST -TimeoutSec 45 -UseBasicParsing",
        ])
        .env("RC_LIST_URL", feed.url)
        .env("RC_LIST_DST", &tmp);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        // Keep the old copy unless the download really is what we asked for.
        if cmd.output().is_ok_and(|o| o.status.success())
            && std::fs::read_to_string(&tmp).is_ok_and(|t| (feed.valid)(&t))
        {
            let _ = std::fs::rename(&tmp, &dest);
        }
        let _ = std::fs::remove_file(&tmp);
    }
    std::fs::read_to_string(&dest).ok()
}

fn load_default_filter_lists(dir: &Path, refresh: FeedRefresh) -> Vec<String> {
    let _ = std::fs::create_dir_all(dir);
    DEFAULT_LISTS
        .iter()
        .filter_map(|feed| fetch_default_feed(dir, feed, refresh))
        .collect()
}

fn load_scriptlet_resources(dir: &Path, refresh: FeedRefresh) -> Option<String> {
    let _ = std::fs::create_dir_all(dir);
    fetch_default_feed(dir, &SCRIPTLET_FEED, refresh)
}

fn all_default_feeds() -> impl Iterator<Item = &'static DefaultFeed> {
    DEFAULT_LISTS.iter().chain(std::iter::once(&SCRIPTLET_FEED))
}

/// One downloaded list as Settings shows it.
pub(crate) struct FeedStatus {
    pub label: &'static str,
    pub host: String,
    /// When the saved copy was last written; `None` if it was never downloaded.
    pub updated: Option<std::time::SystemTime>,
}

pub(crate) fn default_feed_status(profile: &str) -> Vec<FeedStatus> {
    let dir = filters_dir_for(profile).with_file_name("filters-default");
    all_default_feeds()
        .map(|feed| FeedStatus {
            label: feed.label,
            host: host_of(feed.url),
            updated: std::fs::metadata(dir.join(feed.name)).and_then(|m| m.modified()).ok(),
        })
        .collect()
}

/// The message for "Update now": how many lists really came down since `started`.
fn feed_update_status(dir: &Path, started: std::time::SystemTime) -> String {
    let total = all_default_feeds().count();
    let fresh = all_default_feeds()
        .filter(|feed| {
            std::fs::metadata(dir.join(feed.name))
                .and_then(|m| m.modified())
                .is_ok_and(|t| t >= started)
        })
        .count();
    if fresh == total {
        format!("Filter lists updated ({fresh} of {total} downloaded)")
    } else if fresh == 0 {
        "Could not download the filter lists (offline?); the saved copies are still in use".into()
    } else {
        format!("Filter lists partly updated ({fresh} of {total} downloaded); the rest keep their saved copies")
    }
}

fn spawn_filter_reload(
    profile: &str,
    import_path: Option<std::path::PathBuf>,
    remove_name: Option<String>,
    status_prefix: String,
    refresh: FeedRefresh,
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
        let defaults_dir = dir.with_file_name("filters-default");
        let started = std::time::SystemTime::now();
        texts.extend(load_default_filter_lists(&defaults_dir, refresh));
        let scriptlets = load_scriptlet_resources(&defaults_dir, refresh);
        let engine = FilterEngine::from_sources(&texts, scriptlets.as_deref());
        let status = if status_prefix.is_empty() {
            String::new()
        } else if refresh == FeedRefresh::Now {
            feed_update_status(&defaults_dir, started)
        } else {
            format!(
                "{status_prefix} ({} custom domains, {} rules, {} scriptlets active)",
                engine.custom_domains(),
                engine.custom_rules(),
                engine.scriptlet_resources()
            )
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

fn window_session_tabs(w: &BrowserWindow) -> (Vec<SessionTab>, usize) {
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
    (tabs, active_index)
}

fn switch_workspace_store(
    list: &mut [WorkspaceEntry],
    active_id: &mut String,
    target_id: &str,
    current_tabs: Vec<SessionTab>,
    current_active_idx: usize,
) -> Option<(Vec<SessionTab>, usize)> {
    if target_id == active_id || !list.iter().any(|w| w.id == target_id) {
        return None;
    }
    if let Some(cur) = list.iter_mut().find(|w| w.id == *active_id) {
        cur.tabs = current_tabs;
        cur.active_idx = current_active_idx;
    }
    *active_id = target_id.to_string();
    list.iter()
        .find(|w| w.id == target_id)
        .map(|w| (w.tabs.clone(), w.active_idx))
}

fn combo_from_vk(vk: u32, ctrl_down: bool, shift_down: bool, alt_down: bool) -> Option<String> {
    let key = match vk {
        0x09 => "Tab".to_string(),
        0x1B => "Esc".to_string(),
        0x20 => "Space".to_string(),
        0x25 => "Left".to_string(),
        0x27 => "Right".to_string(),
        0x2E => "Del".to_string(),
        0x30..=0x39 | 0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        _ => return None,
    };
    let mut parts = Vec::with_capacity(4);
    if ctrl_down {
        parts.push("Ctrl");
    }
    if alt_down {
        parts.push("Alt");
    }
    if shift_down {
        parts.push("Shift");
    }
    parts.push(&key);
    sanitize_shortcut_combo(&parts.join("+"))
}

fn shortcut_action_to_cmd(action: &str) -> Option<Cmd> {
    match action {
        "new_tab" => Some(Cmd::NewTab),
        "close_tab" => Some(Cmd::Key("w".into())),
        "reopen_tab" => Some(Cmd::Key("reopen".into())),
        "find" => Some(Cmd::Find),
        "bookmarks_bar" => Some(Cmd::ToggleBookmarksBar),
        "vertical_tabs" => Some(Cmd::ToggleVerticalTabs),
        "command_palette" => Some(Cmd::CommandPalette),
        "tab_search" => Some(Cmd::TabSearch),
        "sleep_tab" => Some(Cmd::RunShortcutAction("sleep_tab".into())),
        "copy_clean_link" => Some(Cmd::CopyCleanLink),
        "screenshot_visible" => Some(Cmd::CaptureScreenshot {
            full_page: false,
            copy_to_clipboard: true,
        }),
        "view_source" => Some(Cmd::ViewSource),
        "tasks" => Some(Cmd::Tasks),
        _ => None,
    }
}

fn apply_custom_shortcut_update(
    custom: &mut HashMap<String, String>,
    action: &str,
    combo: &str,
) -> bool {
    let Some(&(_, _, def_combo)) = CUSTOMIZABLE_SHORTCUTS.iter().find(|(id, _, _)| *id == action)
    else {
        return false;
    };
    if combo.trim().is_empty() {
        custom.remove(action);
        return true;
    }
    let Some(clean) = sanitize_shortcut_combo(combo) else {
        return false;
    };
    let prev = custom
        .get(action)
        .filter(|s| !s.trim().is_empty())
        .map(String::as_str)
        .unwrap_or(def_combo)
        .to_string();
    for &(other, _, other_def) in CUSTOMIZABLE_SHORTCUTS {
        if other == action {
            continue;
        }
        let other_active = custom
            .get(other)
            .filter(|s| !s.trim().is_empty())
            .map(String::as_str)
            .unwrap_or(other_def);
        if other_active.eq_ignore_ascii_case(&clean) {
            if prev.eq_ignore_ascii_case(other_def) {
                custom.remove(other);
            } else {
                custom.insert(other.to_string(), prev);
            }
            break;
        }
    }
    if clean.eq_ignore_ascii_case(def_combo) {
        custom.remove(action);
    } else {
        custom.insert(action.to_string(), clean);
    }
    true
}

fn resolve_accelerator_cmd(
    vk: u32,
    ctrl_down: bool,
    shift_down: bool,
    alt_down: bool,
    custom: &HashMap<String, String>,
) -> Option<Cmd> {
    if let Some(combo) = combo_from_vk(vk, ctrl_down, shift_down, alt_down) {
        for &(action, _, def_combo) in CUSTOMIZABLE_SHORTCUTS {
            let effective = custom
                .get(action)
                .filter(|s| !s.trim().is_empty())
                .map(String::as_str)
                .unwrap_or(def_combo);
            if effective.eq_ignore_ascii_case(&combo) {
                return shortcut_action_to_cmd(action);
            }
        }
        if CUSTOMIZABLE_SHORTCUTS
            .iter()
            .any(|(act, _, def_combo)| def_combo.eq_ignore_ascii_case(&combo) && custom.contains_key(*act))
        {
            return None;
        }
    }
    let mod_only = ctrl_down && !shift_down && !alt_down;
    match vk {
        0x4C if mod_only => Some(Cmd::Key("l".into())), // Ctrl+L
        0x52 if mod_only => Some(Cmd::Key("r".into())), // Ctrl+R
        0x52 if ctrl_down && shift_down && !alt_down => Some(Cmd::ReloadMode(1)), // Ctrl+Shift+R
        0x74 if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Key("r".into())), // F5
        0x53 if mod_only => Some(Cmd::SavePage),        // Ctrl+S
        0x50 if mod_only => Some(Cmd::Print),           // Ctrl+P
        0x44 if mod_only => Some(Cmd::BookmarkAdd),     // Ctrl+D
        0x44 if ctrl_down && shift_down && !alt_down => Some(Cmd::BookmarkAllTabs), // Ctrl+Shift+D
        0x48 if mod_only => Some(Cmd::History),         // Ctrl+H
        0x4A if mod_only => Some(Cmd::Downloads),       // Ctrl+J
        0x4F if ctrl_down && shift_down && !alt_down => Some(Cmd::Bookmarks), // Ctrl+Shift+O
        0x4E if mod_only => Some(Cmd::NewWindow),       // Ctrl+N
        0x4E if ctrl_down && shift_down && !alt_down => Some(Cmd::Incognito), // Ctrl+Shift+N
        0x09 if ctrl_down && !alt_down => Some(Cmd::Key(
            if shift_down { "prev_tab" } else { "next_tab" }.into(),
        )), // Ctrl(+Shift)+Tab
        0x25 if alt_down && !ctrl_down => Some(Cmd::Key("back".into())), // Alt+Left
        0x27 if alt_down && !ctrl_down => Some(Cmd::Key("forward".into())), // Alt+Right
        0xA6 if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Key("back".into())), // BrowserBack
        0xA7 if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Key("forward".into())), // BrowserForward
        0xBB | 0x6B if mod_only => Some(Cmd::Key("zoom_in".into())), // Ctrl++
        0xBD | 0x6D if mod_only => Some(Cmd::Key("zoom_out".into())), // Ctrl+-
        0x30 | 0x60 if mod_only => Some(Cmd::Key("zoom_reset".into())), // Ctrl+0
        0x7A if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Fullscreen), // F11
        0x49 if ctrl_down && shift_down && !alt_down => Some(Cmd::Key("devtools".into())), // Ctrl+Shift+I
        0x7B if !ctrl_down && !shift_down && !alt_down => Some(Cmd::Key("devtools".into())), // F12
        0x2E if ctrl_down && shift_down && !alt_down => Some(Cmd::ClearData), // Ctrl+Shift+Del
        0x31..=0x39 if mod_only => {
            let digit = (vk - 0x30) as u8;
            Some(Cmd::Key(format!("tab_{digit}")))
        }
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn attach_accelerators(
    wv: &WebView,
    proxy: EventLoopProxy<Cmd>,
    win_token: u64,
    custom_shortcuts: Arc<Mutex<HashMap<String, String>>>,
) {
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

                let custom = custom_shortcuts
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let cmd = resolve_accelerator_cmd(vk, ctrl_down, shift_down, alt_down, &custom);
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
                if page_web && !sel.trim().is_empty() {
                    pending.push((
                        "Copy link to highlight".into(),
                        Cmd::CopyLinkToHighlight {
                            page_url: page.clone(),
                            text: sel.clone(),
                        },
                    ));
                }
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

/// Runs the lists' scriptlets (`##+js(...)`, e.g. YouTube ad removal) before a page's own
/// scripts. WebView2 only takes document-start scripts for the whole tab, so every
/// navigation registers the script computed for its URL: top-level navigations replace
/// everything, and each new embedded frame host adds its own. Every script checks
/// `location.hostname`, so it only runs in the frames it was written for.
#[cfg(target_os = "windows")]
fn attach_scriptlet_injection(
    wv: &WebView,
    adblock_flag: Arc<AtomicBool>,
    adblock_exceptions: Arc<Mutex<HashSet<String>>>,
    filter_engine: Arc<RwLock<FilterEngine>>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
    use webview2_com::{
        AddScriptToExecuteOnDocumentCreatedCompletedHandler, NavigationStartingEventHandler, take_pwstr,
    };
    use windows_core::{HSTRING, PWSTR};

    struct Slot {
        /// Bumped per top-level navigation so a slow registration can tell it is out of date.
        generation: u64,
        /// The site is paused or adblock is off: its embedded frames get nothing either.
        suppressed: bool,
        /// Host -> registration id. `None` while pending, or for a host that needs no script.
        hosts: HashMap<String, Option<HSTRING>>,
    }

    /// Registers the script for `host` unless this page already has an entry for it.
    fn register_scriptlet(
        core: &ICoreWebView2,
        slot: &Arc<Mutex<Slot>>,
        engine: &Arc<RwLock<FilterEngine>>,
        uri: &str,
        host: &str,
    ) {
        let generation = {
            let Ok(mut s) = slot.lock() else { return };
            if s.suppressed || s.hosts.contains_key(host) {
                return;
            }
            s.hosts.insert(host.to_string(), None);
            s.generation
        };
        let script = engine
            .read()
            .map(|fe| fe.injected_script(uri))
            .unwrap_or_default();
        if script.is_empty() {
            return;
        }
        let host_js = serde_json::to_string(host).unwrap_or_else(|_| "\"\"".into());
        let js = format!("(function(){{if(location.hostname!=={host_js})return;\n{script}\n}})();");
        let slot_done = slot.clone();
        let core_done = core.clone();
        let host_done = host.to_string();
        unsafe {
            let _ = core.AddScriptToExecuteOnDocumentCreated(
                &HSTRING::from(js),
                &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
                    move |res, id| {
                        if res.is_ok() {
                            let id = HSTRING::from(id);
                            let current = slot_done
                                .lock()
                                .map(|mut s| {
                                    let current = s.generation == generation;
                                    if current {
                                        s.hosts.insert(host_done.clone(), Some(id.clone()));
                                    }
                                    current
                                })
                                .unwrap_or(false);
                            if !current {
                                let _ = core_done.RemoveScriptToExecuteOnDocumentCreated(&id);
                            }
                        }
                        Ok(())
                    },
                )),
            );
        }
    }

    let slot = Arc::new(Mutex::new(Slot {
        generation: 0,
        suppressed: false,
        hosts: HashMap::new(),
    }));
    let core = wv.webview();
    let (core_nav, slot_nav, engine_nav) = (core.clone(), slot.clone(), filter_engine.clone());
    let (core_frame, slot_frame, engine_frame) = (core.clone(), slot.clone(), filter_engine);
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
                let host = host_of(&uri);
                let site_paused = adblock_exceptions
                    .lock()
                    .map(|ex| host_is_whitelisted(&host, &ex))
                    .unwrap_or(false);
                let suppressed = !adblock_flag.load(Ordering::Relaxed) || site_paused;
                let stale: Vec<HSTRING> = match slot_nav.lock() {
                    Ok(mut s) => {
                        s.generation += 1;
                        s.suppressed = suppressed;
                        s.hosts.drain().filter_map(|(_, id)| id).collect()
                    }
                    Err(_) => return Ok(()),
                };
                for id in stale {
                    let _ = core_nav.RemoveScriptToExecuteOnDocumentCreated(&id);
                }
                register_scriptlet(&core_nav, &slot_nav, &engine_nav, &uri, &host);
                Ok(())
            })),
            &mut tok,
        );
        let mut frame_tok: i64 = 0;
        let _ = core.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args_opt| {
                let Some(args) = args_opt else {
                    return Ok(());
                };
                let mut uri_p = PWSTR::null();
                if args.Uri(&mut uri_p).is_err() {
                    return Ok(());
                }
                let uri = take_pwstr(uri_p);
                let host = host_of(&uri);
                if !host.is_empty() {
                    register_scriptlet(&core_frame, &slot_frame, &engine_frame, &uri, &host);
                }
                Ok(())
            })),
            &mut frame_tok,
        );
    }
}

/// A 200 response carrying a `$redirect=` replacement, for pages that need the script or
/// image to exist. Cross-origin headers are set so it works from `fetch` and under COEP
/// whatever the blocked server would have said.
#[cfg(target_os = "windows")]
fn replacement_response(
    env: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment,
    replacement: &crate::adblock::Replacement,
) -> Option<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2WebResourceResponse> {
    use windows::Win32::UI::Shell::SHCreateMemStream;
    use windows_core::HSTRING;
    unsafe {
        let stream = SHCreateMemStream(Some(&replacement.body))?;
        let headers = HSTRING::from(format!(
            "Content-Type: {}\r\nAccess-Control-Allow-Origin: *\r\nCross-Origin-Resource-Policy: cross-origin\r\nCache-Control: no-store",
            replacement.mime
        ));
        env.CreateWebResourceResponse(&stream, 200, &HSTRING::from("OK"), &headers)
            .ok()
    }
}

#[cfg(target_os = "windows")]
#[allow(clippy::too_many_arguments)]
fn attach_subresource_adblock(
    wv: &WebView,
    tab_id: u64,
    adblock_flag: Arc<AtomicBool>,
    cookie_banner_flag: Arc<AtomicBool>,
    gpc_flag: Arc<AtomicBool>,
    dnt_flag: Arc<AtomicBool>,
    ad_paused: Arc<AtomicBool>,
    images_blocked: Arc<AtomicBool>,
    filter_engine: Arc<RwLock<FilterEngine>>,
    tab_host: Arc<Mutex<String>>,
    blocked_count: Arc<AtomicUsize>,
    blocked_domains: Arc<Mutex<HashMap<String, usize>>>,
    proxy: EventLoopProxy<Cmd>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, ICoreWebView2_2, ICoreWebView2_22,
    };
    use webview2_com::{DOMContentLoadedEventHandler, WebResourceRequestedEventHandler, take_pwstr};
    use windows_core::{HSTRING, Interface, PWSTR};

    let core = wv.webview();
    let env = wv.environment();
    unsafe {
        if let Ok(core2) = core.cast::<ICoreWebView2_2>() {
            let ad_flag_dom = adblock_flag.clone();
            let cb_flag_dom = cookie_banner_flag.clone();
            let gpc_dom = gpc_flag.clone();
            let paused_dom = ad_paused.clone();
            let engine_dom = filter_engine.clone();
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
                    if ad_flag_dom.load(Ordering::Relaxed) && !paused_dom.load(Ordering::Relaxed) {
                        let script = HSTRING::from(COSMETIC_JS);
                        let _ = c.ExecuteScript(&script, None);
                        let mut p = PWSTR::null();
                        if c.Source(&mut p).is_ok() {
                            let page = take_pwstr(p);
                            let css = engine_dom
                                .read()
                                .map(|fe| fe.cosmetic_css(&page))
                                .unwrap_or_default();
                            if !css.is_empty()
                                && let Ok(css_js) = serde_json::to_string(&css)
                            {
                                let js = format!(
                                    "(function(){{var s=document.createElement('style');s.textContent={css_js};(document.head||document.documentElement).appendChild(s);}})();"
                                );
                                let _ = c.ExecuteScript(&HSTRING::from(js), None);
                            }
                            let procedural = engine_dom
                                .read()
                                .map(|fe| fe.procedural_filters(&page))
                                .unwrap_or_default();
                            if !procedural.is_empty() {
                                let js = format!(
                                    "({})([{}]);",
                                    crate::adblock::PROCEDURAL_RUNTIME_JS,
                                    procedural.join(",")
                                );
                                let _ = c.ExecuteScript(&HSTRING::from(js), None);
                            }
                        }
                    }
                    if cb_flag_dom.load(Ordering::Relaxed) && !paused_dom.load(Ordering::Relaxed) {
                        let script = HSTRING::from(COOKIE_BANNER_COSMETIC_JS);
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
        let dnt_name = HSTRING::from("DNT");
        let dnt_val = HSTRING::from("1");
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
                let is_internal_uri = is_internal_webview_url(&uri);
                let mut res_ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                let _ = args.ResourceContext(&mut res_ctx);
                if is_internal_uri {
                    if res_ctx != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT
                        && !tab_host.lock().map(|h| h.is_empty()).unwrap_or(true)
                        && let Ok(resp) = env.CreateWebResourceResponse(None, 403, &status, &headers)
                    {
                        let _ = args.SetResponse(&resp);
                    }
                    return Ok(());
                }
                if uri.to_ascii_lowercase().starts_with("chrome-extension://") {
                    return Ok(());
                }
                if res_ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE
                    && images_blocked.load(Ordering::Relaxed)
                {
                    if let Ok(resp) = env.CreateWebResourceResponse(None, 403, &status, &headers) {
                        let _ = args.SetResponse(&resp);
                    }
                    return Ok(());
                }
                if let Some(_host) = fast_http_host(&uri)
                    && let Ok(hdrs) = req.Headers()
                {
                    if gpc_flag.load(Ordering::Relaxed) {
                        let _ = hdrs.SetHeader(&gpc_name, &gpc_val);
                    }
                    if dnt_flag.load(Ordering::Relaxed) {
                        let _ = hdrs.SetHeader(&dnt_name, &dnt_val);
                    }
                }
                if !adblock_flag.load(Ordering::Relaxed) || ad_paused.load(Ordering::Relaxed) {
                    return Ok(());
                }
                let page_host = tab_host.lock().map(|h| h.clone()).unwrap_or_default();
                let source = if page_host.is_empty() {
                    uri.clone()
                } else {
                    format!("https://{page_host}/")
                };
                let request_type = match res_ctx {
                    // Same host as the tab: the page itself, not an embedded frame.
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT if host_of(&uri) == page_host => "document",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "sub_frame",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
                    _ => "other",
                };
                if let Some(blocked) = filter_engine
                    .read()
                    .ok()
                    .and_then(|fe| fe.check_resource(&uri, &source, request_type))
                {
                    let matched = blocked.host;
                    let replaced = blocked
                        .replacement
                        .as_ref()
                        .and_then(|r| replacement_response(&env, r));
                    let response = replaced
                        .or_else(|| env.CreateWebResourceResponse(None, 403, &status, &headers).ok());
                    if let Some(resp) = response {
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
                        pinned: false,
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
                pinned: false,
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

#[cfg(target_os = "windows")]
fn write_clipboard_bytes_win32(format_id: u32, raw_bytes: &[u8]) -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

    if format_id == 0 || raw_bytes.is_empty() {
        return false;
    }
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let ok = (|| {
            let _ = EmptyClipboard();
            let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, raw_bytes.len()) else {
                return false;
            };
            let ptr = GlobalLock(hmem) as *mut u8;
            if ptr.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(raw_bytes.as_ptr(), ptr, raw_bytes.len());
            let _ = GlobalUnlock(hmem);
            SetClipboardData(format_id, Some(HANDLE(hmem.0))).is_ok()
        })();
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(target_os = "windows")]
fn write_clipboard_text_win32(text: &str) -> bool {
    const CF_UNICODETEXT_U32: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = unsafe {
        std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * std::mem::size_of::<u16>())
    };
    write_clipboard_bytes_win32(CF_UNICODETEXT_U32, bytes)
}

#[cfg(target_os = "windows")]
fn write_clipboard_png_win32(png_bytes: &[u8]) -> bool {
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows_core::HSTRING;

    let fmt = unsafe { RegisterClipboardFormatW(&HSTRING::from("PNG")) };
    write_clipboard_bytes_win32(fmt, png_bytes)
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

fn normalize_omnibox_target(settings: &Settings, raw: &str) -> String {
    let resolved = resolve_site_search_query(&settings.site_searches, raw)
        .unwrap_or_else(|| normalize_with(&settings.search_url, raw));
    upgrade_http_if_https_first(&resolved, settings.https_first)
}

fn build_font_css_script(settings: &Settings) -> Option<String> {
    let custom = settings.font_size != 16
        || settings.min_font_size > 0
        || !settings.font_standard.eq_ignore_ascii_case("Segoe UI")
        || !settings.font_mono.eq_ignore_ascii_case("Consolas");
    if !custom {
        return None;
    }
    let sz = settings.font_size.max(settings.min_font_size).clamp(9, 36);
    let std_js = serde_json::to_string(&settings.font_standard).ok()?;
    let mono_js = serde_json::to_string(&settings.font_mono).ok()?;
    Some(format!(
        "(function(){{var st=document.getElementById('__rc_font_style')||document.createElement('style');st.id='__rc_font_style';st.textContent='html{{font-size:{sz}px;}}body{{font-family:'+JSON.parse({std_js_s})+','+'system-ui,sans-serif;}}code,pre,kbd,samp{{font-family:'+JSON.parse({mono_js_s})+','+'monospace;}}';(document.head||document.documentElement).appendChild(st);}})();",
        std_js_s = serde_json::to_string(&std_js).ok()?,
        mono_js_s = serde_json::to_string(&mono_js).ok()?,
    ))
}

fn build_a11y_css_script(settings: &Settings) -> Option<String> {
    let mut css = String::new();
    if settings.show_focus_outline {
        css.push_str("*:focus-visible,*:focus{outline:3px solid #1a73e8 !important;outline-offset:2px !important;}");
    }
    if settings.caret_browsing {
        css.push_str("body,p,div,span,article,section{caret-color:auto !important;user-select:text !important;}");
    }
    let css_js = serde_json::to_string(&css).ok()?;
    Some(format!(
        "(function(){{var st=document.getElementById('__rc_a11y_style')||document.createElement('style');st.id='__rc_a11y_style';st.textContent={css_js};(document.head||document.documentElement).appendChild(st);}})();"
    ))
}

#[cfg(target_os = "windows")]
fn set_webview_memory_low(wv: &WebView, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
    };
    use windows_core::Interface;

    let core = wv.webview();
    unsafe {
        if let Ok(c19) = core.cast::<ICoreWebView2_19>() {
            let _ = c19.SetMemoryUsageTargetLevel(if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_site_runtime_flags(wv: &WebView, sp: &SitePermissions) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::Interface;

    let core = wv.webview();
    unsafe {
        if let Ok(settings) = core.Settings() {
            let _ = settings.SetIsScriptEnabled(sp.javascript != PermissionState::Block);
        }
        if let Ok(c8) = core.cast::<ICoreWebView2_8>() {
            let _ = c8.SetIsMuted(sp.sound == PermissionState::Block);
        }
    }
}

fn sync_webview_cookie_prefs(user_data_dir: &Path, mode: &str) {
    let def_dir = user_data_dir.join("EBWebView").join("Default");
    if std::fs::create_dir_all(&def_dir).is_err() {
        return;
    }
    let pref_path = def_dir.join("Preferences");
    let mut root: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(&pref_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let val = match sanitize_cookie_mode(mode).as_str() {
        "allow" => 0,
        "block_all" => 1,
        _ => 2,
    };
    let mut prof = root
        .get("profile")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    prof.insert("cookie_controls_mode".into(), serde_json::json!(val));
    root.insert("profile".into(), serde_json::Value::Object(prof));
    if let Ok(serialized) = serde_json::to_string(&serde_json::Value::Object(root)) {
        let tmp = def_dir.join("Preferences.tmp");
        if std::fs::write(&tmp, serialized.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, &pref_path).or_else(|_| {
                let _ = std::fs::copy(&tmp, &pref_path);
                std::fs::remove_file(&tmp)
            });
        }
    }
}

fn load_window_icon() -> Option<Icon> {
    const ICON_RGBA: &[u8] = include_bytes!("../assets/rust-chrome-64.rgba");
    Icon::from_rgba(ICON_RGBA.to_vec(), 64, 64).ok()
}

fn load_small_window_icon() -> Option<Icon> {
    const ICON_RGBA: &[u8] = include_bytes!("../assets/rust-chrome-32.rgba");
    Icon::from_rgba(ICON_RGBA.to_vec(), 32, 32).ok()
}

fn parse_media_snapshot_cmd(tab_id: u64, val: &serde_json::Value) -> Option<Cmd> {
    let obj = val.as_object()?;
    let sanitize_txt = |key: &str, max_len: usize| -> String {
        obj.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(max_len)
            .collect()
    };
    let finite_pos = |key: &str| -> f64 {
        let v = obj.get(key).and_then(|x| x.as_f64()).unwrap_or(0.0);
        if v.is_finite() && v > 0.0 { v } else { 0.0 }
    };
    Some(Cmd::TabMediaSnapshot {
        id: tab_id,
        has_media: obj.get("hasMedia").and_then(|v| v.as_bool()).unwrap_or(false),
        playing: obj.get("playing").and_then(|v| v.as_bool()).unwrap_or(false),
        has_video: obj.get("hasVideo").and_then(|v| v.as_bool()).unwrap_or(false),
        in_pip: obj.get("inPip").and_then(|v| v.as_bool()).unwrap_or(false),
        title: sanitize_txt("title", 180),
        artist: sanitize_txt("artist", 120),
        duration: finite_pos("duration"),
        current_time: finite_pos("currentTime"),
        pip_status: sanitize_txt("pipStatus", 24),
    })
}

#[cfg(target_os = "windows")]
fn run_tab_media_action(wv: &WebView, tab_id: u64, action: &str, proxy: EventLoopProxy<Cmd>) {
    use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, ExecuteScriptCompletedHandler};
    use windows_core::HSTRING;

    let act_json = serde_json::to_string(action).unwrap_or_else(|_| "\"inspect\"".into());
    let expr = format!(
        r#"(async () => {{
  const act = {act_json};
  const els = Array.from(document.querySelectorAll('video, audio'));
  const videos = els.filter(e => e.tagName === 'VIDEO' && (e.readyState > 0 || e.currentSrc || e.src || e.querySelector('source')));
  const pick = () => els.find(e => e === document.pictureInPictureElement)
    || els.find(e => !e.paused && !e.ended && e.readyState > 0)
    || videos.find(v => v.videoWidth > 0 && v.videoHeight > 0)
    || videos[0]
    || els.find(e => e.readyState > 0 || e.currentSrc || e.src)
    || null;
  let el = pick();
  let pipStatus = '';
  if (el) {{
    try {{
      if (act === 'toggle') {{
        if (el.paused || el.ended) await el.play();
        else el.pause();
      }} else if (act === 'back10') {{
        el.currentTime = Math.max(0, (Number(el.currentTime) || 0) - 10);
      }} else if (act === 'fwd10') {{
        const cur = Number(el.currentTime) || 0;
        const dur = Number(el.duration);
        el.currentTime = Number.isFinite(dur) ? Math.min(dur, cur + 10) : cur + 10;
      }} else if (act === 'stop') {{
        el.pause();
        el.currentTime = 0;
      }} else if (act === 'pip') {{
        if (document.pictureInPictureElement) {{
          await document.exitPictureInPicture();
          pipStatus = 'exited';
        }} else {{
          const v = videos.find(x => !x.paused) || videos[0];
          if (v && document.pictureInPictureEnabled !== false) {{
            try {{ v.disablePictureInPicture = false; v.removeAttribute('disablepictureinpicture'); }} catch (_) {{}}
            await v.requestPictureInPicture();
            el = v;
            pipStatus = 'entered';
          }} else {{
            pipStatus = 'none';
          }}
        }}
      }}
    }} catch (_) {{
      if (act === 'pip') pipStatus = 'none';
    }}
  }} else if (act === 'pip') {{
    if (document.pictureInPictureElement) {{
      try {{ await document.exitPictureInPicture(); pipStatus = 'exited'; }} catch (_) {{ pipStatus = 'none'; }}
    }} else {{
      pipStatus = 'none';
    }}
  }}
  el = pick() || el;
  const ms = (navigator.mediaSession && navigator.mediaSession.metadata) || null;
  const hasMedia = !!(el || document.pictureInPictureElement);
  const playing = !!(el && !el.paused && !el.ended);
  const hasVideo = !!(videos.length > 0 || document.pictureInPictureElement);
  const inPip = !!document.pictureInPictureElement;
  const dur = el && Number.isFinite(el.duration) ? el.duration : 0;
  const cur = el && Number.isFinite(el.currentTime) ? el.currentTime : 0;
  return {{
    hasMedia,
    playing,
    hasVideo,
    inPip,
    title: (ms && ms.title) || '',
    artist: (ms && (ms.artist || ms.album)) || '',
    duration: dur,
    currentTime: cur,
    pipStatus
  }};
}})()"#
    );

    let core = wv.webview();
    if action == "inspect" {
        let sync_expr = expr.replace("async () =>", "() =>").replace("await ", "");
        let script_w = HSTRING::from(sync_expr);
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |err, raw| {
            if err.is_ok()
                && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
                && let Some(cmd) = parse_media_snapshot_cmd(tab_id, &val)
            {
                let _ = proxy.send_event(cmd);
            }
            Ok(())
        }));
        unsafe {
            let _ = core.ExecuteScript(&script_w, &handler);
        }
        return;
    }

    let params = serde_json::json!({
        "expression": expr,
        "userGesture": true,
        "awaitPromise": true,
        "returnByValue": true,
    })
    .to_string();
    let method_w = HSTRING::from("Runtime.evaluate");
    let params_w = HSTRING::from(params);
    let handler =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, raw| {
            if err.is_ok()
                && let Ok(root) = serde_json::from_str::<serde_json::Value>(&raw)
                && let Some(val) = root.get("result").and_then(|r| r.get("value"))
                && let Some(cmd) = parse_media_snapshot_cmd(tab_id, val)
            {
                let _ = proxy.send_event(cmd);
            }
            Ok(())
        }));
    unsafe {
        let _ = core.CallDevToolsProtocolMethod(&method_w, &params_w, &handler);
    }
}

#[cfg(target_os = "windows")]
fn probe_renderer_memory(wv: &WebView, proxy: EventLoopProxy<Cmd>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_KIND_RENDERER, ICoreWebView2_2, ICoreWebView2Environment13,
    };
    use webview2_com::{GetProcessExtendedInfosCompletedHandler, take_pwstr};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_core::{Interface, PWSTR};

    unsafe {
        let Ok(c2) = wv.webview().cast::<ICoreWebView2_2>() else {
            return;
        };
        let Ok(env) = c2.Environment() else {
            return;
        };
        let Ok(env13) = env.cast::<ICoreWebView2Environment13>() else {
            return;
        };
        let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |err, coll_opt| {
            if err.is_err() {
                return Ok(());
            }
            let Some(coll) = coll_opt else {
                return Ok(());
            };
            let mut count: u32 = 0;
            if coll.Count(&mut count).is_err() {
                return Ok(());
            }
            let mut rows = Vec::new();
            for i in 0..count {
                let Ok(ext) = coll.GetValueAtIndex(i) else {
                    continue;
                };
                let Ok(pinfo) = ext.ProcessInfo() else {
                    continue;
                };
                let mut kind = Default::default();
                if pinfo.Kind(&mut kind).is_err() || kind != COREWEBVIEW2_PROCESS_KIND_RENDERER {
                    continue;
                }
                let mut pid: i32 = 0;
                if pinfo.ProcessId(&mut pid).is_err() || pid <= 0 {
                    continue;
                }
                let kb = if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid as u32) {
                    let mut pmc = PROCESS_MEMORY_COUNTERS {
                        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                        ..Default::default()
                    };
                    let ok = K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb).as_bool();
                    let _ = CloseHandle(h);
                    if ok { (pmc.WorkingSetSize / 1024) as u64 } else { 0 }
                } else {
                    0
                };
                if kb == 0 {
                    continue;
                }
                let mut urls = Vec::new();
                if let Ok(frames) = ext.AssociatedFrameInfos()
                    && let Ok(iter) = frames.GetIterator()
                {
                    let mut has_cur = windows_core::BOOL::default();
                    while iter.HasCurrent(&mut has_cur).is_ok() && has_cur.as_bool() {
                        if let Ok(fr) = iter.GetCurrent() {
                            let mut src_p = PWSTR::null();
                            if fr.Source(&mut src_p).is_ok() {
                                let s = take_pwstr(src_p);
                                if !s.is_empty() && !urls.iter().any(|x| x == &s) {
                                    urls.push(s);
                                }
                            }
                        }
                        let mut moved = windows_core::BOOL::default();
                        if iter.MoveNext(&mut moved).is_err() || !moved.as_bool() {
                            break;
                        }
                    }
                }
                if !urls.is_empty() {
                    rows.push((pid as u32, kb, urls));
                }
            }
            if !rows.is_empty() {
                let _ = proxy.send_event(Cmd::TabMemSnapshot(rows));
            }
            Ok(())
        }));
        let _ = env13.GetProcessExtendedInfos(&handler);
    }
}

pub fn partition_session_groups(
    tabs: &[SessionTab],
) -> (Vec<(TabGroup, Vec<SessionTab>)>, Vec<SessionTab>) {
    let mut groups: Vec<(TabGroup, Vec<SessionTab>)> = Vec::new();
    let mut ungrouped: Vec<SessionTab> = Vec::new();
    for tab in tabs {
        if let Some(ref grp) = tab.group {
            if let Some((_, bucket)) = groups.iter_mut().find(|(g, _)| g == grp) {
                bucket.push(tab.clone());
            } else {
                groups.push((grp.clone(), vec![tab.clone()]));
            }
        } else {
            ungrouped.push(tab.clone());
        }
    }
    (groups, ungrouped)
}

#[cfg(target_os = "windows")]
fn set_process_app_user_model_id() {
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows_core::w;
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("rust-chrome.DesktopBrowser"));
    }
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
            "$ws=New-Object -ComObject WScript.Shell;",
            "$d=[Environment]::GetFolderPath('Desktop');",
            "$sm=[Environment]::GetFolderPath('Programs');",
            "$paths=@((Join-Path $d 'rust-chrome.lnk'),(Join-Path $sm 'rust-chrome.lnk'));",
            "foreach($lnk in $paths){",
            "$dir=Split-Path $lnk -Parent;if(!(Test-Path $dir)){New-Item -ItemType Directory -Path $dir -Force|Out-Null};",
            "$s=$ws.CreateShortcut($lnk);",
            "$s.TargetPath=$env:RC_SC_TARGET;",
            "$s.WorkingDirectory=$env:RC_SC_DIR;",
            "$s.IconLocation=($env:RC_SC_TARGET + ',0');",
            "$s.Description='rust-chrome Desktop Browser';",
            "$s.Save();",
            "}",
            "Write-Output $paths[0]"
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

fn push_tab_hover_preview_to_ui(win: &BrowserWindow, tab_id: u64, data_url: &str) {
    if let Some(ui) = &win.ui {
        let js = format!(
            "window.setTabHoverPreview && window.setTabHoverPreview({}, {});",
            tab_id,
            serde_json::to_string(data_url).unwrap_or_else(|_| "\"\"".into())
        );
        let _ = ui.evaluate_script(&js);
    }
}

fn parse_resize_direction(dir: &str) -> Option<ResizeDirection> {
    match dir {
        "n" => Some(ResizeDirection::North),
        "s" => Some(ResizeDirection::South),
        "w" => Some(ResizeDirection::West),
        "e" => Some(ResizeDirection::East),
        "nw" => Some(ResizeDirection::NorthWest),
        "ne" => Some(ResizeDirection::NorthEast),
        "sw" => Some(ResizeDirection::SouthWest),
        "se" => Some(ResizeDirection::SouthEast),
        _ => None,
    }
}

fn resize_cursor_for(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::NsResize,
        ResizeDirection::West | ResizeDirection::East => CursorIcon::EwResize,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::NwseResize,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::NeswResize,
    }
}

#[cfg(target_os = "windows")]
fn set_split_drag_capture(window: &Window, capture: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if capture {
        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(h) = handle.as_raw()
        {
            let hwnd = HWND(h.hwnd.get() as *mut core::ffi::c_void);
            unsafe {
                let _ = SetCapture(hwnd);
            }
        }
    } else {
        unsafe {
            let _ = ReleaseCapture();
        }
    }
}

#[cfg(target_os = "windows")]
fn paint_frameless_frame(bw: &BrowserWindow, settings: &Settings) {
    use windows::Win32::Foundation::{COLORREF, HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, PAINTSTRUCT,
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = bw.window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(h) = handle.as_raw() else {
        return;
    };
    let hwnd = HWND(h.hwnd.get() as *mut core::ffi::c_void);
    let pal = mode_palette(settings, bw.incognito, bw.guest);
    let mut ps = PAINTSTRUCT::default();
    unsafe {
        let hdc = BeginPaint(hwnd, &mut ps);
        if !hdc.is_invalid() {
            let strip_br = CreateSolidBrush(COLORREF(pal.strip_colorref()));
            let _ = FillRect(hdc, &ps.rcPaint, strip_br);
            let _ = DeleteObject(strip_br.into());
            if let Some((sx, sw)) = bw.split_divider_band(settings) {
                let top_px = (bw.top_chrome_h(settings) * bw.dpr).round() as i32;
                let bot_px = ((bw.size().1 - bw.edge_pad()) * bw.dpr).round() as i32;
                let lx = (sx * bw.dpr).round() as i32;
                let rx = ((sx + sw) * bw.dpr).round() as i32;
                if bot_px > top_px && rx > lx {
                    let div_rc = RECT {
                        left: lx,
                        top: top_px,
                        right: rx,
                        bottom: bot_px,
                    };
                    let bord_br = CreateSolidBrush(COLORREF(pal.border_colorref()));
                    let _ = FillRect(hdc, &div_rc, bord_br);
                    let _ = DeleteObject(bord_br.into());
                    let mid_y = (top_px + bot_px) / 2;
                    let grip_h = ((18.0 * bw.dpr).round() as i32).min((bot_px - top_px) / 4);
                    let mid_x = (lx + rx) / 2;
                    let grip_rc = RECT {
                        left: mid_x - 1,
                        top: mid_y - grip_h,
                        right: mid_x + 1,
                        bottom: mid_y + grip_h,
                    };
                    let fg_br = CreateSolidBrush(COLORREF(pal.fg_colorref()));
                    let _ = FillRect(hdc, &grip_rc, fg_br);
                    let _ = DeleteObject(fg_br.into());
                }
            }
            let _ = EndPaint(hwnd, &ps);
        }
    }
}

pub fn run_with_launch(launch_opts: LaunchOptions) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "windows")]
    set_process_app_user_model_id();
    let event_loop = EventLoop::<Cmd>::with_user_event().build()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let mut app = App {
        proxy: Some(proxy),
        launch_opts,
        ..App::default()
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_media_snapshot_safely_and_clamps_nonfinite() {
        let v = serde_json::json!({
            "hasMedia": true,
            "playing": true,
            "hasVideo": true,
            "inPip": false,
            "title": "Demo\n\tTitle",
            "artist": "Creator",
            "duration": -5.0,
            "currentTime": 12.5,
            "pipStatus": "entered"
        });
        let cmd = parse_media_snapshot_cmd(42, &v).unwrap();
        assert!(matches!(
            cmd,
            Cmd::TabMediaSnapshot {
                id: 42,
                has_media: true,
                playing: true,
                has_video: true,
                in_pip: false,
                ref title,
                ref artist,
                duration,
                current_time,
                ref pip_status
            } if title == "DemoTitle"
                && artist == "Creator"
                && duration == 0.0
                && (current_time - 12.5).abs() < 1e-6
                && pip_status == "entered"
        ));
    }

    #[test]
    fn partitions_session_groups_and_ungrouped_tabs_cleanly() {
        let g_work = TabGroup {
            name: "Work".into(),
            color: 1,
        };
        let tabs = vec![
            SessionTab {
                url: "https://github.com".into(),
                title: "GitHub".into(),
                pinned: false,
                group: Some(g_work.clone()),
            },
            SessionTab {
                url: "https://example.com".into(),
                title: "Example".into(),
                pinned: false,
                group: None,
            },
            SessionTab {
                url: "https://docs.rs".into(),
                title: "Docs.rs".into(),
                pinned: false,
                group: Some(g_work.clone()),
            },
        ];
        let (groups, ungrouped) = partition_session_groups(&tabs);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, g_work);
        assert_eq!(groups[0].1.len(), 2);
        assert_eq!(ungrouped.len(), 1);
        assert_eq!(ungrouped[0].url, "https://example.com");
    }

    #[test]
    fn hit_tests_split_divider_and_frameless_resize_borders() {
        let lay = HitZoneLayout {
            w: 1200.0,
            h: 800.0,
            top_h: 84.0,
            split_band: Some((597.0, 6.0)),
            can_resize: true,
        };
        assert_eq!(hit_test_window_zone(600.0, 200.0, &lay), WindowHitZone::SplitDivider);
        assert_eq!(hit_test_window_zone(600.0, 40.0, &lay), WindowHitZone::None);
        assert_eq!(hit_test_window_zone(3.0, 400.0, &lay), WindowHitZone::Resize(ResizeDirection::West));
        assert_eq!(hit_test_window_zone(1198.0, 400.0, &lay), WindowHitZone::Resize(ResizeDirection::East));
        assert_eq!(hit_test_window_zone(500.0, 798.0, &lay), WindowHitZone::Resize(ResizeDirection::South));
        assert_eq!(hit_test_window_zone(1197.0, 797.0, &lay), WindowHitZone::Resize(ResizeDirection::SouthEast));
        let max_lay = HitZoneLayout { can_resize: false, ..lay };
        assert_eq!(hit_test_window_zone(3.0, 400.0, &max_lay), WindowHitZone::None);
        assert_eq!(hit_test_window_zone(600.0, 300.0, &max_lay), WindowHitZone::SplitDivider);
    }

    #[test]
    fn finds_compatible_drop_target_window_for_tab_tear_off() {
        let wins = vec![
            WindowScreenBounds {
                token: 1,
                incognito: false,
                guest: false,
                app_mode: false,
                x: 0.0,
                y: 0.0,
                w: 800.0,
                h: 600.0,
            },
            WindowScreenBounds {
                token: 2,
                incognito: false,
                guest: false,
                app_mode: false,
                x: 850.0,
                y: 40.0,
                w: 900.0,
                h: 700.0,
            },
            WindowScreenBounds {
                token: 3,
                incognito: true,
                guest: false,
                app_mode: false,
                x: 900.0,
                y: 80.0,
                w: 800.0,
                h: 600.0,
            },
            WindowScreenBounds {
                token: 4,
                incognito: false,
                guest: false,
                app_mode: true,
                x: 860.0,
                y: 50.0,
                w: 800.0,
                h: 600.0,
            },
        ];
        assert_eq!(find_target_window_at(&wins, 1, false, false, 1000.0, 100.0), Some(2));
        assert_eq!(find_target_window_at(&wins, 1, false, false, 2000.0, 100.0), None);
        assert_eq!(find_target_window_at(&wins, 1, true, false, 1000.0, 100.0), Some(3));
        assert_eq!(find_target_window_at(&wins, 2, false, false, 1000.0, 100.0), None);
    }

    #[test]
    fn evaluates_omnibox_calculator_expressions_and_ignores_plain_numbers() {
        assert_eq!(eval_omnibox_calc("2 + 2").as_deref(), Some("4"));
        assert_eq!(eval_omnibox_calc("(12 + 8) * 3.5").as_deref(), Some("70"));
        assert_eq!(eval_omnibox_calc("2^10").as_deref(), Some("1024"));
        assert_eq!(eval_omnibox_calc("= sqrt(144) + 8").as_deref(), Some("20"));
        assert_eq!(eval_omnibox_calc("10 % 3").as_deref(), Some("1"));
        assert_eq!(eval_omnibox_calc("10 / 4").as_deref(), Some("2.5"));
        assert_eq!(eval_omnibox_calc("404"), None);
        assert_eq!(eval_omnibox_calc("192.168.1.1"), None);
        assert_eq!(eval_omnibox_calc("https://example.com/2+2"), None);
        assert_eq!(eval_omnibox_calc("1 / 0"), None);
    }

    #[test]
    fn ext_storage_subset_handles_null_key_array_and_defaults() {
        let mut store = serde_json::Map::new();
        store.insert("theme".into(), serde_json::json!("dark"));
        store.insert("count".into(), serde_json::json!(5));

        assert_eq!(ext_storage_get_subset(&store, None).len(), 2);
        let one = ext_storage_get_subset(&store, Some(&serde_json::json!("theme")));
        assert_eq!(one.get("theme"), Some(&serde_json::json!("dark")));
        let arr = ext_storage_get_subset(&store, Some(&serde_json::json!(["count", "missing"])));
        assert_eq!(arr.len(), 1);
        assert_eq!(arr.get("count"), Some(&serde_json::json!(5)));
        let defs = ext_storage_get_subset(
            &store,
            Some(&serde_json::json!({ "theme": "light", "missing": 42 })),
        );
        assert_eq!(defs.get("theme"), Some(&serde_json::json!("dark")));
        assert_eq!(defs.get("missing"), Some(&serde_json::json!(42)));
    }

    #[test]
    fn base64_decode_and_duplicate_tab_detection_work() {
        let sample = b"hello PNG bytes \x00\xff";
        let enc = encode_base64(sample);
        assert_eq!(decode_base64(&enc).as_deref(), Some(&sample[..]));
        assert!(decode_base64("not-valid!").is_none());

        let tabs = [
            (10u64, "https://example.com#top", false),
            (11, "https://example.com#bottom", true),
            (12, "https://example.com", false),
            (13, "https://docs.rs", false),
            (14, "https://docs.rs", false),
            (15, "rustchrome://newtab", false),
            (16, "rustchrome://newtab", false),
        ];
        // Active tab is 14 -> keep 14 for docs.rs (close 13); pinned 11 kept for example.com (close 10, 12); never close newtab.
        let dups = find_duplicate_ids(tabs.iter().copied(), 14);
        assert_eq!(dups, vec![10, 12, 13]);
    }

    #[test]
    fn resolves_default_and_custom_keyboard_shortcuts() {
        let mut custom = HashMap::new();
        assert!(matches!(
            resolve_accelerator_cmd(0x54, true, false, false, &custom),
            Some(Cmd::NewTab)
        ));
        assert!(matches!(
            resolve_accelerator_cmd(0x53, false, false, true, &custom),
            Some(Cmd::RunShortcutAction(ref a)) if a == "sleep_tab"
        ));
        // Rebind sleep_tab to Ctrl+Shift+Y -> old Alt+S should now unbind, new combo should fire sleep_tab.
        assert!(apply_custom_shortcut_update(&mut custom, "sleep_tab", "Ctrl+Shift+Y"));
        assert!(resolve_accelerator_cmd(0x53, false, false, true, &custom).is_none());
        assert!(matches!(
            resolve_accelerator_cmd(0x59, true, true, false, &custom),
            Some(Cmd::RunShortcutAction(ref a)) if a == "sleep_tab"
        ));
        // Rebinding find onto Ctrl+Shift+Y swaps cleanly without duplicate collision.
        assert!(apply_custom_shortcut_update(&mut custom, "find", "Ctrl+Shift+Y"));
        assert!(matches!(
            resolve_accelerator_cmd(0x59, true, true, false, &custom),
            Some(Cmd::Find)
        ));
        assert!(matches!(
            resolve_accelerator_cmd(0x46, true, false, false, &custom),
            Some(Cmd::RunShortcutAction(ref a)) if a == "sleep_tab"
        ));
        // Empty combo resets single shortcut back to default.
        assert!(apply_custom_shortcut_update(&mut custom, "sleep_tab", ""));
        assert!(!custom.contains_key("sleep_tab"));
    }

    #[test]
    fn workspace_switch_helper_preserves_tabs() {
        let mut list = vec![
            WorkspaceEntry {
                id: "general".into(),
                name: "General".into(),
                color: 1,
                tabs: vec![],
                active_idx: 0,
            },
            WorkspaceEntry {
                id: "work".into(),
                name: "Work".into(),
                color: 3,
                tabs: vec![SessionTab {
                    url: "https://docs.rs".into(),
                    title: "Docs".into(),
                    pinned: true,
                    group: None,
                }],
                active_idx: 0,
            },
        ];
        let mut active = "general".to_string();
        let gen_tabs = vec![SessionTab {
            url: "https://example.com".into(),
            title: "Ex".into(),
            pinned: false,
            group: None,
        }];
        let res = switch_workspace_store(&mut list, &mut active, "work", gen_tabs, 0).unwrap();
        assert_eq!(active, "work");
        assert_eq!(res.0.len(), 1);
        assert_eq!(res.0[0].url, "https://docs.rs");
        assert_eq!(list[0].tabs.len(), 1);
        assert_eq!(list[0].tabs[0].url, "https://example.com");
        assert!(switch_workspace_store(&mut list, &mut active, "missing", vec![], 0).is_none());
    }

    #[test]
    fn clamps_extension_popup_bounds_within_chrome_and_window_limits() {
        // Standard Chrome range: 280..=800 x 160..=600
        let (x, y, w, h) = clamp_ext_popup_bounds(1280.0, 820.0, 90.0, 480.0, 420.0);
        assert!((w - 480.0).abs() < 1e-6);
        assert!((h - 420.0).abs() < 1e-6);
        assert!((y - 90.0).abs() < 1e-6);
        assert!((x - (1280.0 - 480.0 - 16.0)).abs() < 1e-6);

        // Oversized popup clamped to Chrome max 800x600
        let (_, _, w_big, h_big) = clamp_ext_popup_bounds(1600.0, 1000.0, 90.0, 1400.0, 950.0);
        assert!((w_big - 800.0).abs() < 1e-6);
        assert!((h_big - 600.0).abs() < 1e-6);

        // Undersized popup clamped to Chrome min 280x160
        let (_, _, w_sm, h_sm) = clamp_ext_popup_bounds(1280.0, 820.0, 90.0, 120.0, 60.0);
        assert!((w_sm - 280.0).abs() < 1e-6);
        assert!((h_sm - 160.0).abs() < 1e-6);

        // Narrow window clamps safely without negative x
        let (x_nar, _, w_nar, h_nar) = clamp_ext_popup_bounds(320.0, 300.0, 90.0, 600.0, 500.0);
        assert!(x_nar >= 8.0);
        assert!((w_nar - 304.0).abs() < 1e-6);
        assert!((h_nar - 198.0).abs() < 1e-6);

        // Non-finite inputs fall back to default 360x480
        let (_, _, w_nan, h_nan) = clamp_ext_popup_bounds(1280.0, 820.0, 90.0, f64::NAN, f64::INFINITY);
        assert!((w_nan - 360.0).abs() < 1e-6);
        assert!((h_nan - 480.0).abs() < 1e-6);
    }

    #[test]
    fn feeds_are_not_downloaded_when_auto_update_is_off() {
        let dir = std::env::temp_dir().join(format!("rc-feed-never-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Nothing saved and downloads off: nothing is fetched and nothing is written.
        for feed in all_default_feeds() {
            assert!(fetch_default_feed(&dir, feed, FeedRefresh::Never).is_none(), "{}", feed.name);
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        // A saved copy keeps being used.
        std::fs::write(dir.join(DEFAULT_LISTS[0].name), "[Adblock Plus]\n||ads.example^\n").unwrap();
        assert!(fetch_default_feed(&dir, &DEFAULT_LISTS[0], FeedRefresh::Never).is_some_and(|t| t.contains("ads.example")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_default_feed_has_a_label_and_a_host() {
        for feed in all_default_feeds() {
            assert!(!feed.label.is_empty(), "{}", feed.name);
            assert!(!host_of(feed.url).is_empty(), "{}", feed.url);
        }
        assert_eq!(all_default_feeds().count(), 5);
    }
}
