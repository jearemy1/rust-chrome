use winit::event_loop::EventLoopProxy;

use crate::adblock::FilterEngine;
use crate::chrome_sync::ChromeSyncData;
use crate::extensions::{ExtensionRecord, ManifestInfo};
use crate::pages::is_internal_webview_url;
use crate::storage::{FilterListEntry, TabGroup, clamp_group_color, sanitize_group_name};

#[derive(Debug, Clone)]
pub struct PreparedChromeExt {
    pub path: String,
    pub info: ManifestInfo,
    pub chrome_id: String,
    pub source: String,
}

#[derive(Debug, Clone)]
pub enum Cmd {
    Back,
    Forward,
    Reload,
    Home,
    NewTab,
    CloseTab(u64),
    ReopenClosedTab,
    Activate(u64),
    Nav(String),
    OpenUrlNewTab(String),
    OpenUrlIncognito(String),
    AdoptPopup(u64),
    Key(String),
    BookmarkAdd,
    BookmarkRemove(usize),
    BookmarkRename {
        idx: usize,
        title: String,
        url: String,
        folder: String,
    },
    BookmarkAddFolder(String),
    BookmarkRenameFolder {
        old: String,
        new: String,
    },
    BookmarkDeleteFolder(String),
    BookmarkSortByName(String),
    HistoryDeleteItem {
        idx: usize,
        ts: u64,
        url: String,
    },
    HistoryStackChanged(u64),
    HistoryDeleteDay {
        bucket: String,
        tz_offset: i64,
    },
    AccountSwitch(String),
    AccountNew(String),
    Incognito,
    Theme,
    SetThemeMode(String),
    SetThemeColor(String),
    SetThemePartColor {
        part: String,
        hex: String,
    },
    PickNtpWallpaper,
    NtpWallpaperPicked(Option<String>),
    SetNtpWallpaperColor(String),
    ClearNtpWallpaper,
    Adblock,
    ToggleAdblockSite,
    RemoveAdblockException(String),
    ToggleGpc,
    ToggleThirdPartyBlock,
    PickFilterList,
    FilterListPicked(Option<String>),
    FilterEngineReady {
        engine: FilterEngine,
        lists: Vec<FilterListEntry>,
        status: String,
    },
    RemoveFilterList(String),
    ToggleRestoreSession,
    ToggleHardwareAcceleration,
    TogglePasswordAutosave,
    ToggleShowHomeButton,
    SetStartupMode(String),
    AddStartupUrl(String),
    RemoveStartupUrl(usize),
    PickDownloadsDir,
    DownloadsDirPicked(Option<String>),
    ResetDownloadsDir,
    ToggleAskDownloadLocation,
    ToggleShowDownloadsWhenDone,
    SetLanguage(String),
    SetZoomLevel(f64),
    SetHome(String),
    SetSearch(String),
    SetUiOverlay(bool),
    OmniboxQuery(String),
    Proceed(u64, String),
    Cancel(u64, String),
    LinkBlocked(u64, String),
    ResetWarnings,
    ReopenClosedAt(usize),
    ReopenClosedGroup(usize),
    OpenHistoryGroup(TabGroup),
    StopTab,
    CloseLeft(u64),
    CloseExtPopup,
    ResizeExtPopup {
        width: f64,
        height: f64,
    },
    SavePage,
    SavePageReady {
        title: String,
        url: String,
        html: String,
    },
    BookmarkAllTabs,
    ReloadMode(u8),
    HistoryGoSteps(i32),
    AccountRename {
        old: String,
        new: String,
    },
    AccountDelete(String),
    Print,
    Find,
    Fullscreen,
    ClearData,
    SetSitePermission {
        host: String,
        kind: String,
        state: String,
    },
    ResetSitePermissions(String),
    ClearSiteData(String),
    SiteSettings,
    ZoomStep(f64),
    History,
    Downloads,
    Bookmarks,
    Passwords,
    Settings,
    Extensions,
    PasswordUpsert {
        id: u64,
        origin: String,
        name: String,
        username: String,
        password: String,
        note: String,
    },
    PasswordDelete(u64),
    PasswordImportCsvPick,
    PasswordCsvPicked(Option<String>),
    PasswordScanDownloads,
    PasswordImportScanned {
        remove_file: bool,
    },
    PasswordExportCsv,
    PasswordOpenChromeExport,
    PasswordCapture {
        tab_id: u64,
        username: String,
        password: String,
    },
    PasswordSaveConfirm,
    PasswordSaveDismiss,
    Help,
    Shortcuts,
    CreateDesktopShortcut,
    ToggleSecureDns,
    SetSecureDnsProvider(String),
    ToggleAutofillAddresses,
    ToggleAutofillPayments,
    AddSavedAddress {
        name: String,
        phone: String,
        email: String,
        street: String,
        city: String,
        postal: String,
    },
    RemoveSavedAddress(u64),
    SetFontSettings {
        size: u8,
        min_size: u8,
        standard: String,
        serif: String,
        sans: String,
        mono: String,
    },
    AddSiteSearch {
        keyword: String,
        name: String,
        url: String,
    },
    RemoveSiteSearch(String),
    ToggleHttpsFirst,
    ToggleSendDnt,
    SetThirdPartyCookiesMode(String),
    ToggleClearCookiesOnExit,
    OpenWindowsDefaultApps,
    RegisterDefaultBrowser,
    OpenProfilePicker,
    PickStartupProfile(String),
    PickStartupGuest,
    SetProfilePickerOnStartup(bool),
    OpenWindowsProxySettings,
    ToggleCaretBrowsing,
    ToggleFocusOutline,
    ToggleConfirmCloseMultiTab,
    ResetAllSettings,
    Exit,
    ReloadTab(u64),
    Duplicate(u64),
    TogglePin(u64),
    ToggleMute(u64),
    ToggleMuteSite(u64),
    MediaRefresh,
    MediaControl {
        id: u64,
        action: String,
    },
    TogglePip(u64),
    TabMediaSnapshot {
        id: u64,
        has_media: bool,
        playing: bool,
        has_video: bool,
        in_pip: bool,
        title: String,
        artist: String,
        duration: f64,
        current_time: f64,
        pip_status: String,
    },
    TabHoverMemProbe,
    TabMemSnapshot(Vec<(u32, u64, Vec<String>)>),
    ToggleSidePanel,
    OpenSidePanelTab(String),
    ReadingListAddCurrent,
    ReadingListSetRead {
        url: String,
        read: bool,
    },
    ReadingListRemove(String),
    SaveTabGroup {
        group: TabGroup,
        pin_to_bar: bool,
    },
    OpenSavedGroup {
        id: u64,
        new_window: bool,
    },
    TogglePinExtension(String),
    ToggleSavedGroupPin(u64),
    DeleteSavedGroup(u64),
    OpenGuest,
    ExitGuest,
    TranslatePage {
        target_lang: String,
        new_tab: bool,
    },
    SafetyCheckRun,
    SafetyCheckEnableProtections,
    GroupNewTab(u64),
    GroupAssign {
        id: u64,
        group: TabGroup,
    },
    GroupRemoveTab(u64),
    GroupUpdate {
        group: TabGroup,
        name: String,
        color: u8,
    },
    GroupClose(TabGroup),
    NewTabInGroup(TabGroup),
    GroupUngroup(TabGroup),
    TabSearch,
    TabAudioChanged(u64, bool, bool),
    StatusTextChanged { id: u64, text: String },
    NavigationFailed {
        id: u64,
        url: String,
        status: String,
    },
    CloseOthers(u64),
    CloseRight(u64),
    UrlChanged(u64, String),
    TitleChanged(u64, String),
    FaviconChanged(u64, String),
    LoadStateChanged(u64, bool, String),
    /// Shows a window that was created hidden (see `BrowserWindow::reveal_pending`).
    RevealWindow(u64),
    AdBlocked(u64),
    DownloadStarted {
        id: u64,
        url: String,
        filename: String,
        path: String,
    },
    DownloadProgress {
        id: u64,
        received: u64,
        total: u64,
        paused: bool,
        speed_bps: u64,
    },
    DownloadCompleted {
        id: u64,
        url: String,
        path: Option<String>,
        success: bool,
    },
    OpenDownload(u64),
    RevealDownload(u64),
    PauseDownload(u64),
    ResumeDownload(u64),
    CancelDownload(u64),
    RemoveDownload(u64),
    RetryDownload(u64),
    ClearDownloads,
    SetSleepTimeout(u64),
    AddSleepException(String),
    RemoveSleepException(String),
    SleepTab(u64),
    WakeTab(u64),
    SleepSweep,
    Tasks,
    TasksMemSnapshot(Vec<(String, u32, u64)>),
    ToggleVerticalTabs,
    ToggleSidebarCollapsed,
    SidebarAnimDone(u64),
    OpenTabMenu {
        id: u64,
        x: f64,
        y: f64,
    },
    OpenGroupMenu {
        group: TabGroup,
        x: f64,
        y: f64,
    },
    MoveTab {
        id: u64,
        to_index: usize,
        update_group: bool,
        group: Option<TabGroup>,
    },
    ToggleBookmarksBar,
    ExportBookmarksHtml,
    ImportBookmarksHtml,
    BookmarksHtmlImported(Option<String>),
    DismissTopSite(String),
    CommandPalette,
    ReadingMode,
    ReadingModeData {
        id: u64,
        title: String,
        url: String,
        blocks: Vec<String>,
    },
    ShowQrCode(Option<String>),
    PasteClipboard {
        and_go: bool,
    },
    KeepDangerousDownload(u64),
    DiscardDangerousDownload(u64),
    InstallExtension(String),
    ExtensionStoreReady {
        dir: String,
        store_id: String,
    },
    PickExtensionDir,
    PickExtensionZip,
    ExtensionPicked(Option<String>),
    ExtensionInstalled(ExtensionRecord),
    ToggleExtension(String, bool),
    PauseHeavyExtensions,
    RunExtensionAction(String),
    ExtBridgeRequest {
        source_tab_id: u64,
        ext_id: String,
        req_id: u64,
        op: String,
        args: serde_json::Value,
    },
    ExtBridgeReply {
        target_tab_id: u64,
        req_id: u64,
        ok: bool,
        payload: serde_json::Value,
    },
    CloseActionRunner,
    RemoveExtension(String),
    OpenExtensionPage {
        id: String,
        path: String,
        popup: bool,
    },
    SyncChromeExtensions(Option<String>),
    SyncChromeData(Option<String>),
    LinkChromeProfile {
        chrome_dir: String,
        create_new: bool,
    },
    UnlinkChromeProfile,
    ToggleAutoSyncChrome,
    SkipChromeOnboarding,
    SyncLinkedChromeNow,
    ChromeDataReady(ChromeSyncData),
    ChromeExtensionsPrepared {
        prepared: Vec<PreparedChromeExt>,
        already_ok: usize,
        discovered: usize,
    },
    ExtensionsSynced(Vec<ExtensionRecord>),
    ExtensionStatus(String),
    ForWindow(u64, Box<Cmd>),
    NewWindow,
    MoveTabToNewWindow(u64),
    MoveGroupToNewWindow(TabGroup),
    SplitWithTab(u64),
    SplitNewTab,
    SplitSwap,
    SplitClose,
    SetSplitRatio(f64),
    MoveTabToWindow {
        id: u64,
        target_win: u64,
    },
    ClearDataOptions {
        range: String,
        history: bool,
        cookies: bool,
        cache: bool,
    },
    OpenUrlsNewWindow(Vec<String>),
    BookmarkAddEntry {
        title: String,
        url: String,
        folder: String,
    },
    NtpSaveShortcut {
        orig_url: String,
        title: String,
        url: String,
    },
    NtpRemoveShortcut(String),
    NtpRestoreShortcuts,
    WinDrag,
    WinMinimize,
    WinMaximizeToggle,
    WinClose,
    WinResize(String),
    TearOffTab {
        id: u64,
        screen_x: f64,
        screen_y: f64,
    },
    TabHoverPreview(u64),
    TabPreviewReady {
        id: u64,
        data_url: String,
    },
    ClearSiteZoom(String),
    InstallApp,
    OpenInBrowserWindow,
    ViewSource,
    CopyLinkToHighlight {
        page_url: String,
        text: String,
    },
    CopySelectionHighlight,
    AddressAutofillPrompt(u64),
    AddressAutofillExec(u64),
    AddressAutofillDismiss,
    ExtStorageChanged {
        ext_id: String,
        area: String,
        changes: serde_json::Value,
    },
    ExtRuntimeMessage {
        ext_id: String,
        sender_tab_id: u64,
        req_id: u64,
        win_tok: u64,
        message: serde_json::Value,
    },
    ToggleCookieBanners,
    ToggleFilterAutoUpdate,
    UpdateFilterListsNow,
    CopyCleanLink,
    CaptureScreenshot {
        full_page: bool,
        copy_to_clipboard: bool,
    },
    ScreenshotReady {
        title: String,
        url: String,
        b64_png: String,
        full_page: bool,
        copy_to_clipboard: bool,
    },
    CloseDuplicateTabs,
    SwitchWorkspace(String),
    CreateWorkspace {
        name: String,
        color: u8,
    },
    RenameWorkspace {
        id: String,
        name: String,
        color: u8,
    },
    DeleteWorkspace(String),
    SetCustomShortcut {
        action: String,
        combo: String,
    },
    ResetCustomShortcuts,
    RunShortcutAction(String),
}

pub fn dispatch_ui_for_window(proxy: &EventLoopProxy<Cmd>, win_token: u64, body: &str) {
    if let Some(cmd) = parse_ui_cmd(body) {
        let _ = proxy.send_event(Cmd::ForWindow(win_token, Box::new(cmd)));
    }
}

pub fn dispatch_content(proxy: &EventLoopProxy<Cmd>, tab: u64, source_uri: &str, body: &str) {
    if let Some(cmd) = parse_content_cmd(tab, source_uri, body) {
        let _ = proxy.send_event(cmd);
    }
}

pub fn dispatch_ext_popup(
    proxy: &EventLoopProxy<Cmd>,
    win_token: u64,
    source_uri: &str,
    body: &str,
) {
    if let Some(cmd @ (Cmd::ExtBridgeRequest { .. } | Cmd::ResizeExtPopup { .. })) =
        parse_content_cmd(0, source_uri, body)
    {
        let _ = proxy.send_event(Cmd::ForWindow(win_token, Box::new(cmd)));
    }
}

pub fn trusted_extension_id(uri: &str) -> Option<String> {
    let parsed = url::Url::parse(uri.trim()).ok()?;
    if parsed.scheme() != "chrome-extension" {
        return None;
    }
    let host = parsed.host_str()?.trim();
    if host.is_empty()
        || host.len() > 64
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

pub fn parse_ui_cmd(body: &str) -> Option<Cmd> {
    if body.len() > 8192 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let c = v.get("c").and_then(|x| x.as_str()).unwrap_or("");
    let u = v.get("u").and_then(|x| x.as_str()).unwrap_or("");
    let k = v.get("k").and_then(|x| x.as_str()).unwrap_or("");
    let i = v.get("i").and_then(|x| x.as_u64()).unwrap_or(u64::MAX);
    let s = v.get("s").and_then(|x| x.as_str()).unwrap_or("");
    let b = v.get("b").and_then(|x| x.as_bool()).unwrap_or(false);
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
    let g_name = v.get("g_name").and_then(|x| x.as_str()).unwrap_or("");
    let color = v.get("color").and_then(|x| x.as_u64()).unwrap_or(0) as u8;
    let g_color = v.get("g_color").and_then(|x| x.as_u64()).unwrap_or(0) as u8;
    let cmd = match c {
        "back" => Cmd::Back,
        "forward" => Cmd::Forward,
        "reload" => Cmd::Reload,
        "home" => Cmd::Home,
        "newtab" => Cmd::NewTab,
        "close" => Cmd::CloseTab(i),
        "reopen_closed" => Cmd::ReopenClosedTab,
        "activate" => Cmd::Activate(i),
        "nav" => Cmd::Nav(u.chars().take(2048).collect()),
        "nav_new_tab" => Cmd::OpenUrlNewTab(u.chars().take(2048).collect()),
        "key" => Cmd::Key(k.to_string()),
        "bookmark" => Cmd::BookmarkAdd,
        "bookmark_remove" => Cmd::BookmarkRemove(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "account" => Cmd::AccountSwitch(s.chars().take(24).collect()),
        "account_new" => Cmd::AccountNew(s.chars().take(24).collect()),
        "account_rename" => Cmd::AccountRename {
            old: g_name.chars().take(24).collect(),
            new: s.chars().take(24).collect(),
        },
        "account_delete" => Cmd::AccountDelete(s.chars().take(24).collect()),
        "save_page" => Cmd::SavePage,
        "bookmark_all" => Cmd::BookmarkAllTabs,
        "reload_mode" => Cmd::ReloadMode(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x.min(2) as u8)
                .unwrap_or(0),
        ),
        "history_go" => {
            let steps = v
                .get("s")
                .and_then(|x| x.as_str())
                .and_then(|raw| raw.parse::<i32>().ok())
                .or_else(|| v.get("i").and_then(|x| x.as_i64()).map(|n| n as i32))
                .unwrap_or(0)
                .clamp(-50, 50);
            if steps == 0 {
                return None;
            }
            Cmd::HistoryGoSteps(steps)
        }
        "incognito" => Cmd::Incognito,
        "theme" => Cmd::Theme,
        "set_theme" => Cmd::SetThemeMode(s.chars().take(16).collect()),
        "set_theme_color" => Cmd::SetThemeColor(s.chars().take(32).collect()),
        "adblock" => Cmd::Adblock,
        "adblock_site" => Cmd::ToggleAdblockSite,
        "adblock_unpause" => Cmd::RemoveAdblockException(s.chars().take(256).collect()),
        "toggle_gpc" => Cmd::ToggleGpc,
        "toggle_tp_block" => Cmd::ToggleThirdPartyBlock,
        "restore_session" => Cmd::ToggleRestoreSession,
        "hw_accel" => Cmd::ToggleHardwareAcceleration,
        "pw_autosave" => Cmd::TogglePasswordAutosave,
        "show_home_btn" => Cmd::ToggleShowHomeButton,
        "set_startup_mode" => Cmd::SetStartupMode(s.chars().take(16).collect()),
        "add_startup_url" => Cmd::AddStartupUrl(u.chars().take(2048).collect()),
        "remove_startup_url" => Cmd::RemoveStartupUrl(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "pick_dl_dir" => Cmd::PickDownloadsDir,
        "reset_dl_dir" => Cmd::ResetDownloadsDir,
        "ask_dl_location" => Cmd::ToggleAskDownloadLocation,
        "show_dl_done" => Cmd::ToggleShowDownloadsWhenDone,
        "set_lang" => Cmd::SetLanguage(s.chars().take(16).collect()),
        "set_zoom" => Cmd::SetZoomLevel(
            v.get("s")
                .and_then(|x| x.as_str())
                .unwrap_or("1.0")
                .parse()
                .unwrap_or(1.0),
        ),
        "set_home" => Cmd::SetHome(u.chars().take(2048).collect()),
        "set_search" => Cmd::SetSearch(u.chars().take(256).collect()),
        "ui_overlay" => Cmd::SetUiOverlay(b),
        "omni_query" => Cmd::OmniboxQuery(s.chars().take(256).collect()),
        "reset_warnings" => Cmd::ResetWarnings,
        "print" => Cmd::Print,
        "find" => Cmd::Find,
        "fullscreen" => Cmd::Fullscreen,
        "cleardata" => Cmd::ClearData,
        "set_perm" => Cmd::SetSitePermission {
            host: u.chars().take(256).collect(),
            kind: k.chars().take(32).collect(),
            state: s.chars().take(16).collect(),
        },
        "reset_perms" => Cmd::ResetSitePermissions(u.chars().take(256).collect()),
        "clear_site_data" => Cmd::ClearSiteData(u.chars().take(256).collect()),
        "site_settings" => Cmd::SiteSettings,
        "zoom_step" => Cmd::ZoomStep(
            v.get("s")
                .and_then(|x| x.as_str())
                .unwrap_or("0")
                .parse()
                .unwrap_or(0.0),
        ),
        "history" => Cmd::History,
        "downloads" => Cmd::Downloads,
        "bookmarks" => Cmd::Bookmarks,
        "passwords" => Cmd::Passwords,
        "settings" => Cmd::Settings,
        "extensions" => Cmd::Extensions,
        "help" => Cmd::Help,
        "shortcuts" => Cmd::Shortcuts,
        "tasks" => Cmd::Tasks,
        "sleep_tab" => Cmd::SleepTab(i),
        "wake_tab" => Cmd::WakeTab(i),
        "set_sleep_timeout" => Cmd::SetSleepTimeout(
            v.get("i")
                .and_then(|x| x.as_u64())
                .unwrap_or(900),
        ),
        "exit" => Cmd::Exit,
        "guest" => Cmd::OpenGuest,
        "exit_guest" => Cmd::ExitGuest,
        "open_profile_picker" => Cmd::OpenProfilePicker,
        "ext_pin" => Cmd::TogglePinExtension(s.chars().take(128).collect()),
        "reload_tab" => Cmd::ReloadTab(i),
        "duplicate" => Cmd::Duplicate(i),
        "pin" => Cmd::TogglePin(i),
        "mute" => Cmd::ToggleMute(i),
        "mute_site" => Cmd::ToggleMuteSite(i),
        "media_refresh" => Cmd::MediaRefresh,
        "media_ctl" => {
            let act = match s.trim() {
                "toggle" => "toggle",
                "back10" => "back10",
                "fwd10" => "fwd10",
                "stop" => "stop",
                _ => return None,
            };
            Cmd::MediaControl {
                id: i,
                action: act.to_string(),
            }
        }
        "pip" => Cmd::TogglePip(i),
        "tab_hover_mem" => Cmd::TabHoverMemProbe,
        "tab_hover_preview" => Cmd::TabHoverPreview(i),
        "tear_off_tab" => {
            let sx = v.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let sy = v.get("y").and_then(|x| x.as_f64()).unwrap_or(0.0);
            if sx.is_finite() && sy.is_finite() {
                Cmd::TearOffTab {
                    id: i,
                    screen_x: sx,
                    screen_y: sy,
                }
            } else {
                return None;
            }
        }
        "side_panel_toggle" => Cmd::ToggleSidePanel,
        "side_panel_open" => Cmd::OpenSidePanelTab(s.chars().take(24).collect()),
        "rl_add_current" => Cmd::ReadingListAddCurrent,
        "rl_set_read" => Cmd::ReadingListSetRead {
            url: u.chars().take(2048).collect(),
            read: b,
        },
        "rl_remove" => Cmd::ReadingListRemove(u.chars().take(2048).collect()),
        "saved_group_save" => Cmd::SaveTabGroup {
            group: TabGroup {
                name: sanitize_group_name(name),
                color: clamp_group_color(color),
            },
            pin_to_bar: v.get("b").and_then(|x| x.as_bool()).unwrap_or(true),
        },
        "saved_group_open" => Cmd::OpenSavedGroup { id: i, new_window: b },
        "saved_group_pin" => Cmd::ToggleSavedGroupPin(i),
        "saved_group_del" => Cmd::DeleteSavedGroup(i),
        "translate_page" => Cmd::TranslatePage {
            target_lang: s.chars().take(16).collect(),
            new_tab: b,
        },
        "group_new" => Cmd::GroupNewTab(i),
        "group_add" => Cmd::GroupAssign {
            id: i,
            group: TabGroup {
                name: sanitize_group_name(name),
                color: clamp_group_color(color),
            },
        },
        "group_remove" => Cmd::GroupRemoveTab(i),
        "group_update" => Cmd::GroupUpdate {
            group: TabGroup {
                name: sanitize_group_name(g_name),
                color: clamp_group_color(g_color),
            },
            name: sanitize_group_name(name),
            color: clamp_group_color(color),
        },
        "group_close" => Cmd::GroupClose(TabGroup {
            name: sanitize_group_name(name),
            color: clamp_group_color(color),
        }),
        "group_new_tab" => Cmd::NewTabInGroup(TabGroup {
            name: sanitize_group_name(name),
            color: clamp_group_color(color),
        }),
        "group_ungroup" => Cmd::GroupUngroup(TabGroup {
            name: sanitize_group_name(name),
            color: clamp_group_color(color),
        }),
        "tab_search" => Cmd::TabSearch,
        "vertical_tabs" => Cmd::ToggleVerticalTabs,
        "sidebar_collapsed" => Cmd::ToggleSidebarCollapsed,
        "bookmarks_bar" => Cmd::ToggleBookmarksBar,
        "export_bookmarks_html" => Cmd::ExportBookmarksHtml,
        "import_bookmarks_html" => Cmd::ImportBookmarksHtml,
        "pw_save_confirm" => Cmd::PasswordSaveConfirm,
        "pw_save_dismiss" => Cmd::PasswordSaveDismiss,
        "command_palette" => Cmd::CommandPalette,
        "reading_mode" => Cmd::ReadingMode,
        "qr_code" => {
            let clean = u.trim();
            Cmd::ShowQrCode((!clean.is_empty()).then(|| clean.chars().take(1024).collect()))
        }
        "paste_clipboard" => Cmd::PasteClipboard { and_go: b },
        "keep_download" => Cmd::KeepDangerousDownload(i),
        "discard_download" => Cmd::DiscardDangerousDownload(i),
        "new_window" => Cmd::NewWindow,
        "move_tab_new_window" => Cmd::MoveTabToNewWindow(i),
        "move_group_new_window" => Cmd::MoveGroupToNewWindow(TabGroup {
            name: sanitize_group_name(name),
            color: clamp_group_color(color),
        }),
        "split_with" => Cmd::SplitWithTab(i),
        "split_new_tab" => Cmd::SplitNewTab,
        "split_swap" => Cmd::SplitSwap,
        "split_close" => Cmd::SplitClose,
        "set_split_ratio" => Cmd::SetSplitRatio(
            v.get("x")
                .and_then(|x| x.as_f64())
                .unwrap_or(0.5)
                .clamp(0.25, 0.75),
        ),
        "win_drag" => Cmd::WinDrag,
        "win_min" => Cmd::WinMinimize,
        "win_max" => Cmd::WinMaximizeToggle,
        "win_close" => Cmd::WinClose,
        "install_app" => Cmd::InstallApp,
        "open_in_browser" => Cmd::OpenInBrowserWindow,
        "view_source" => Cmd::ViewSource,
        "copy_highlight" => Cmd::CopySelectionHighlight,
        "addr_fill_exec" => Cmd::AddressAutofillExec(i),
        "addr_fill_dismiss" => Cmd::AddressAutofillDismiss,
        "toggle_cookie_banners" => Cmd::ToggleCookieBanners,
        "copy_clean_link" => Cmd::CopyCleanLink,
        "screenshot" => Cmd::CaptureScreenshot {
            full_page: b,
            copy_to_clipboard: k == "copy" || v.get("copy").and_then(|x| x.as_bool()).unwrap_or(false),
        },
        "close_duplicates" => Cmd::CloseDuplicateTabs,
        "ws_switch" => Cmd::SwitchWorkspace(s.trim().chars().take(64).collect()),
        "ws_create" => Cmd::CreateWorkspace {
            name: crate::storage::sanitize_workspace_name(name),
            color: clamp_group_color(color),
        },
        "ws_rename" => Cmd::RenameWorkspace {
            id: s.trim().chars().take(64).collect(),
            name: crate::storage::sanitize_workspace_name(name),
            color: clamp_group_color(color),
        },
        "ws_delete" => Cmd::DeleteWorkspace(s.trim().chars().take(64).collect()),
        "set_shortcut" => {
            if !crate::storage::is_valid_shortcut_action(k) {
                return None;
            }
            let cleaned = if s.trim().is_empty() {
                String::new()
            } else {
                crate::storage::sanitize_shortcut_combo(s)?
            };
            Cmd::SetCustomShortcut {
                action: k.to_string(),
                combo: cleaned,
            }
        }
        "reset_shortcuts" => Cmd::ResetCustomShortcuts,
        "shortcut_action" => {
            if !crate::storage::is_valid_shortcut_action(s) {
                return None;
            }
            Cmd::RunShortcutAction(s.to_string())
        }
        "clear_site_zoom" => Cmd::ClearSiteZoom(s.trim().chars().take(256).collect()),
        "win_resize" => {
            let dir = match s.trim().to_ascii_lowercase().as_str() {
                "n" | "s" | "w" | "e" | "nw" | "ne" | "sw" | "se" => {
                    s.trim().to_ascii_lowercase()
                }
                _ => return None,
            };
            Cmd::WinResize(dir)
        }
        "open_tab_menu" => Cmd::OpenTabMenu {
            id: i,
            x: v.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0),
            y: v.get("y").and_then(|x| x.as_f64()).unwrap_or(0.0),
        },
        "open_group_menu" => Cmd::OpenGroupMenu {
            group: TabGroup {
                name: sanitize_group_name(name),
                color: clamp_group_color(color),
            },
            x: v.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0),
            y: v.get("y").and_then(|x| x.as_f64()).unwrap_or(0.0),
        },
        "move_tab" => Cmd::MoveTab {
            id: i,
            to_index: v
                .get("to")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(0),
            update_group: v.get("ug").and_then(|x| x.as_bool()).unwrap_or(false),
            group: if v.get("has_g").and_then(|x| x.as_bool()).unwrap_or(false) {
                Some(TabGroup {
                    name: sanitize_group_name(name),
                    color: clamp_group_color(color),
                })
            } else {
                None
            },
        },
        "stop" => Cmd::StopTab,
        "reopen_closed_at" => Cmd::ReopenClosedAt(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "reopen_closed_group" => Cmd::ReopenClosedGroup(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "close_left" => Cmd::CloseLeft(i),
        "close_others" => Cmd::CloseOthers(i),
        "close_right" => Cmd::CloseRight(i),
        "ext_open" => Cmd::OpenExtensionPage {
            id: s.chars().take(128).collect(),
            path: u.chars().take(512).collect(),
            popup: b,
        },
        "ext_action" => Cmd::RunExtensionAction(s.chars().take(128).collect()),
        "ext_sync_chrome" => {
            let clean = s.trim();
            Cmd::SyncChromeExtensions((!clean.is_empty()).then(|| clean.chars().take(64).collect()))
        }
        "sync_chrome_data" => {
            let clean = s.trim();
            Cmd::SyncChromeData((!clean.is_empty()).then(|| clean.chars().take(64).collect()))
        }
        "link_chrome_profile" => {
            let clean = s.trim();
            if clean.is_empty() {
                return None;
            }
            Cmd::LinkChromeProfile {
                chrome_dir: clean.chars().take(64).collect(),
                create_new: b,
            }
        }
        "unlink_chrome_profile" => Cmd::UnlinkChromeProfile,
        "auto_sync_chrome" => Cmd::ToggleAutoSyncChrome,
        "skip_chrome_onboarding" => Cmd::SkipChromeOnboarding,
        "sync_linked_chrome" => Cmd::SyncLinkedChromeNow,
        "open_download" => Cmd::OpenDownload(i),
        "reveal_download" => Cmd::RevealDownload(i),
        "pause_download" => Cmd::PauseDownload(i),
        "resume_download" => Cmd::ResumeDownload(i),
        "cancel_download" => Cmd::CancelDownload(i),
        "remove_download" => Cmd::RemoveDownload(i),
        "retry_download" => Cmd::RetryDownload(i),
        "clear_downloads" => Cmd::ClearDownloads,
        "clear_data_exec" => Cmd::ClearDataOptions {
            range: s.chars().take(16).collect(),
            history: v.get("history").and_then(|x| x.as_bool()).unwrap_or(true),
            cookies: v.get("cookies").and_then(|x| x.as_bool()).unwrap_or(true),
            cache: v.get("cache").and_then(|x| x.as_bool()).unwrap_or(true),
        },
        "move_tab_to_window" => Cmd::MoveTabToWindow {
            id: i,
            target_win: v.get("to").and_then(|x| x.as_u64()).unwrap_or(0),
        },
        "open_incognito_url" => Cmd::OpenUrlIncognito(u.chars().take(2048).collect()),
        "open_urls_new_window" => {
            let urls: Vec<String> = v
                .get("urls")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .take(25)
                        .map(|s| s.chars().take(2048).collect())
                        .collect()
                })
                .unwrap_or_default();
            Cmd::OpenUrlsNewWindow(urls)
        }
        "bookmark_add_entry" => Cmd::BookmarkAddEntry {
            title: name.chars().take(200).collect(),
            url: u.chars().take(2048).collect(),
            folder: s.chars().take(64).collect(),
        },
        _ => return None,
    };
    Some(cmd)
}

/// Content WebView IPC parser. Privileged browser commands are accepted ONLY from
/// trusted `rustchrome://` origins (`https://rustchrome.localhost`).
/// `chrome-extension://` origins may ONLY invoke the extension host bridge (`ext_bridge`).
pub fn parse_content_cmd(tab: u64, source_uri: &str, body: &str) -> Option<Cmd> {
    let trusted_internal = is_internal_webview_url(source_uri);
    let trusted_ext = if trusted_internal {
        None
    } else {
        trusted_extension_id(source_uri)
    };
    let max_len = if trusted_ext.is_some() { 65_536 } else { 4096 };
    if body.len() > max_len {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let c = v.get("c").and_then(|x| x.as_str()).unwrap_or("");
    if cfg!(target_os = "windows")
        && !trusted_internal
        && trusted_ext.is_none()
        && !matches!(c, "pw_capture" | "addr_prompt")
    {
        return None;
    }
    if let Some(ext_id) = trusted_ext {
        if c == "ext_popup_resize" {
            let w = v.get("w").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let h = v.get("h").and_then(|x| x.as_f64()).unwrap_or(0.0);
            if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
                return Some(Cmd::ResizeExtPopup {
                    width: w,
                    height: h,
                });
            }
            return None;
        }
        if c != "ext_bridge" {
            return None;
        }
        let op = v.get("op").and_then(|x| x.as_str()).unwrap_or("").trim();
        if op.is_empty() || op.len() > 64 {
            return None;
        }
        let req_id = v.get("req_id").and_then(|x| x.as_u64()).unwrap_or(0);
        let args = v
            .get("args")
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Object(Default::default()));
        return Some(Cmd::ExtBridgeRequest {
            source_tab_id: tab,
            ext_id,
            req_id,
            op: op.to_string(),
            args,
        });
    }
    let u = v.get("u").and_then(|x| x.as_str()).unwrap_or("");
    let k = v.get("k").and_then(|x| x.as_str()).unwrap_or("");
    let s = v.get("s").and_then(|x| x.as_str()).unwrap_or("");
    let i = v.get("i").and_then(|x| x.as_u64()).unwrap_or(u64::MAX);
    let b = v.get("b").and_then(|x| x.as_bool()).unwrap_or(false);
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
    let g_name = v.get("g_name").and_then(|x| x.as_str()).unwrap_or("");
    let tz_offset = v.get("tz").and_then(|x| x.as_i64()).unwrap_or(0);

    let cmd = match c {
        "nav" if trusted_internal => Cmd::Nav(u.chars().take(2048).collect()),
        "proceed" if trusted_internal => Cmd::Proceed(tab, s.chars().take(64).collect()),
        "cancel" if trusted_internal => Cmd::Cancel(tab, s.chars().take(64).collect()),
        "open_download" if trusted_internal => Cmd::OpenDownload(i),
        "reveal_download" if trusted_internal => Cmd::RevealDownload(i),
        "pause_download" if trusted_internal => Cmd::PauseDownload(i),
        "resume_download" if trusted_internal => Cmd::ResumeDownload(i),
        "cancel_download" if trusted_internal => Cmd::CancelDownload(i),
        "remove_download" if trusted_internal => Cmd::RemoveDownload(i),
        "retry_download" if trusted_internal => Cmd::RetryDownload(i),
        "clear_downloads" if trusted_internal => Cmd::ClearDownloads,
        "bookmark" if trusted_internal => Cmd::BookmarkAdd,
        "bookmark_remove" if trusted_internal => Cmd::BookmarkRemove(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "bookmark_rename" if trusted_internal => Cmd::BookmarkRename {
            idx: v
                .get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
            title: name.chars().take(160).collect(),
            url: u.chars().take(2048).collect(),
            folder: s.chars().take(64).collect(),
        },
        "bookmark_add_folder" if trusted_internal => {
            Cmd::BookmarkAddFolder(name.chars().take(64).collect())
        }
        "bookmark_rename_folder" if trusted_internal => Cmd::BookmarkRenameFolder {
            old: g_name.chars().take(64).collect(),
            new: name.chars().take(64).collect(),
        },
        "bookmark_delete_folder" if trusted_internal => {
            Cmd::BookmarkDeleteFolder(name.chars().take(64).collect())
        }
        "bookmark_sort" if trusted_internal => {
            Cmd::BookmarkSortByName(s.chars().take(64).collect())
        }
        "history_delete" if trusted_internal => Cmd::HistoryDeleteItem {
            idx: v
                .get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
            ts: v.get("ts").and_then(|x| x.as_u64()).unwrap_or(0),
            url: u.chars().take(2048).collect(),
        },
        "history_delete_day" if trusted_internal => Cmd::HistoryDeleteDay {
            bucket: s.chars().take(40).collect(),
            tz_offset,
        },
        "reopen_closed_at" if trusted_internal => Cmd::ReopenClosedAt(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "reopen_closed_group" if trusted_internal => Cmd::ReopenClosedGroup(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "open_history_group" if trusted_internal => Cmd::OpenHistoryGroup(TabGroup {
            name: sanitize_group_name(name),
            color: clamp_group_color(
                v.get("color").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
            ),
        }),
        "theme" if trusted_internal => Cmd::Theme,
        "set_theme" if trusted_internal => Cmd::SetThemeMode(s.chars().take(16).collect()),
        "set_theme_color" if trusted_internal => Cmd::SetThemeColor(s.chars().take(32).collect()),
        "set_theme_part" if trusted_internal => {
            let hex = v
                .get("h")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            Cmd::SetThemePartColor {
                part: s.chars().take(16).collect(),
                hex: hex.chars().take(9).collect(),
            }
        }
        "ntp_wallpaper_pick" if trusted_internal => Cmd::PickNtpWallpaper,
        "ntp_wallpaper_color" if trusted_internal => {
            Cmd::SetNtpWallpaperColor(s.chars().take(9).collect())
        }
        "ntp_wallpaper_clear" if trusted_internal => Cmd::ClearNtpWallpaper,
        "adblock" if trusted_internal => Cmd::Adblock,
        "adblock_unpause" if trusted_internal => {
            Cmd::RemoveAdblockException(s.chars().take(256).collect())
        }
        "toggle_gpc" if trusted_internal => Cmd::ToggleGpc,
        "toggle_tp_block" if trusted_internal => Cmd::ToggleThirdPartyBlock,
        "toggle_doh" if trusted_internal => Cmd::ToggleSecureDns,
        "set_doh_provider" if trusted_internal => {
            Cmd::SetSecureDnsProvider(s.chars().take(32).collect())
        }
        "pick_filter_list" if trusted_internal => Cmd::PickFilterList,
        "remove_filter_list" if trusted_internal => {
            Cmd::RemoveFilterList(s.chars().take(80).collect())
        }
        "set_sleep_timeout" if trusted_internal => Cmd::SetSleepTimeout(
            v.get("i")
                .and_then(|x| x.as_u64())
                .unwrap_or(900),
        ),
        "add_sleep_ex" if trusted_internal => {
            Cmd::AddSleepException(u.chars().take(256).collect())
        }
        "remove_sleep_ex" if trusted_internal => {
            Cmd::RemoveSleepException(s.chars().take(256).collect())
        }
        "sleep_tab" if trusted_internal => Cmd::SleepTab(i),
        "wake_tab" if trusted_internal => Cmd::WakeTab(i),
        "activate" if trusted_internal => Cmd::Activate(i),
        "close" if trusted_internal => Cmd::CloseTab(i),
        "tasks" if trusted_internal => Cmd::Tasks,
        "restore_session" if trusted_internal => Cmd::ToggleRestoreSession,
        "hw_accel" if trusted_internal => Cmd::ToggleHardwareAcceleration,
        "pw_autosave" if trusted_internal => Cmd::TogglePasswordAutosave,
        "show_home_btn" if trusted_internal => Cmd::ToggleShowHomeButton,
        "vertical_tabs" if trusted_internal => Cmd::ToggleVerticalTabs,
        "sidebar_collapsed" if trusted_internal => Cmd::ToggleSidebarCollapsed,
        "bookmarks_bar" if trusted_internal => Cmd::ToggleBookmarksBar,
        "export_bookmarks_html" if trusted_internal => Cmd::ExportBookmarksHtml,
        "import_bookmarks_html" if trusted_internal => Cmd::ImportBookmarksHtml,
        "dismiss_top_site" if trusted_internal => {
            Cmd::DismissTopSite(u.chars().take(256).collect())
        }
        "keep_download" if trusted_internal => Cmd::KeepDangerousDownload(i),
        "discard_download" if trusted_internal => Cmd::DiscardDangerousDownload(i),
        "set_startup_mode" if trusted_internal => Cmd::SetStartupMode(s.chars().take(16).collect()),
        "add_startup_url" if trusted_internal => Cmd::AddStartupUrl(u.chars().take(2048).collect()),
        "remove_startup_url" if trusted_internal => Cmd::RemoveStartupUrl(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "pick_dl_dir" if trusted_internal => Cmd::PickDownloadsDir,
        "reset_dl_dir" if trusted_internal => Cmd::ResetDownloadsDir,
        "ask_dl_location" if trusted_internal => Cmd::ToggleAskDownloadLocation,
        "show_dl_done" if trusted_internal => Cmd::ToggleShowDownloadsWhenDone,
        "set_lang" if trusted_internal => Cmd::SetLanguage(s.chars().take(16).collect()),
        "set_zoom" if trusted_internal => Cmd::SetZoomLevel(
            v.get("s")
                .and_then(|x| x.as_str())
                .unwrap_or("1.0")
                .parse()
                .unwrap_or(1.0),
        ),
        "clear_site_zoom" if trusted_internal => {
            Cmd::ClearSiteZoom(s.trim().chars().take(256).collect())
        }
        "set_home" if trusted_internal => Cmd::SetHome(u.chars().take(2048).collect()),
        "set_search" if trusted_internal => Cmd::SetSearch(u.chars().take(256).collect()),
        "reset_warnings" if trusted_internal => Cmd::ResetWarnings,
        "cleardata" if trusted_internal => Cmd::ClearData,
        "clear_data_exec" if trusted_internal => Cmd::ClearDataOptions {
            range: s.chars().take(16).collect(),
            history: v.get("history").and_then(|x| x.as_bool()).unwrap_or(true),
            cookies: v.get("cookies").and_then(|x| x.as_bool()).unwrap_or(true),
            cache: v.get("cache").and_then(|x| x.as_bool()).unwrap_or(true),
        },
        "ntp_save_shortcut" if trusted_internal => Cmd::NtpSaveShortcut {
            orig_url: s.chars().take(2048).collect(),
            title: name.chars().take(120).collect(),
            url: u.chars().take(2048).collect(),
        },
        "ntp_remove_shortcut" if trusted_internal => {
            Cmd::NtpRemoveShortcut(u.chars().take(2048).collect())
        }
        "ntp_restore_shortcuts" if trusted_internal => Cmd::NtpRestoreShortcuts,
        "set_perm" if trusted_internal => Cmd::SetSitePermission {
            host: u.chars().take(256).collect(),
            kind: k.chars().take(32).collect(),
            state: s.chars().take(16).collect(),
        },
        "reset_perms" if trusted_internal => {
            Cmd::ResetSitePermissions(u.chars().take(256).collect())
        }
        "clear_site_data" if trusted_internal => Cmd::ClearSiteData(u.chars().take(256).collect()),
        "site_settings" if trusted_internal => Cmd::SiteSettings,
        "create_desktop_shortcut" if trusted_internal => Cmd::CreateDesktopShortcut,
        "ext_install" if trusted_internal => Cmd::InstallExtension(u.chars().take(1024).collect()),
        "ext_pick" if trusted_internal => Cmd::PickExtensionDir,
        "ext_pick_zip" if trusted_internal => Cmd::PickExtensionZip,
        "ext_toggle" if trusted_internal => {
            Cmd::ToggleExtension(s.chars().take(128).collect(), b)
        }
        "ext_pin" if trusted_internal => {
            Cmd::TogglePinExtension(s.chars().take(128).collect())
        }
        "ext_pause_heavy" if trusted_internal => Cmd::PauseHeavyExtensions,
        "ext_remove" if trusted_internal => Cmd::RemoveExtension(s.chars().take(128).collect()),
        "ext_open" if trusted_internal => Cmd::OpenExtensionPage {
            id: s.chars().take(128).collect(),
            path: u.chars().take(512).collect(),
            popup: b,
        },
        "ext_action" if trusted_internal => Cmd::RunExtensionAction(s.chars().take(128).collect()),
        "ext_sync_chrome" if trusted_internal => {
            let clean = s.trim();
            Cmd::SyncChromeExtensions((!clean.is_empty()).then(|| clean.chars().take(64).collect()))
        }
        "sync_chrome_data" if trusted_internal => {
            let clean = s.trim();
            Cmd::SyncChromeData((!clean.is_empty()).then(|| clean.chars().take(64).collect()))
        }
        "link_chrome_profile" if trusted_internal => {
            let clean = s.trim();
            if clean.is_empty() {
                return None;
            }
            Cmd::LinkChromeProfile {
                chrome_dir: clean.chars().take(64).collect(),
                create_new: b,
            }
        }
        "unlink_chrome_profile" if trusted_internal => Cmd::UnlinkChromeProfile,
        "auto_sync_chrome" if trusted_internal => Cmd::ToggleAutoSyncChrome,
        "skip_chrome_onboarding" if trusted_internal => Cmd::SkipChromeOnboarding,
        "sync_linked_chrome" if trusted_internal => Cmd::SyncLinkedChromeNow,
        "toggle_autofill_addr" if trusted_internal => Cmd::ToggleAutofillAddresses,
        "safety_check_run" if trusted_internal => Cmd::SafetyCheckRun,
        "safety_fix_protections" if trusted_internal => Cmd::SafetyCheckEnableProtections,
        "toggle_autofill_pay" if trusted_internal => Cmd::ToggleAutofillPayments,
        "add_saved_address" if trusted_internal => Cmd::AddSavedAddress {
            name: name.chars().take(100).collect(),
            phone: v.get("phone").and_then(|x| x.as_str()).unwrap_or("").chars().take(40).collect(),
            email: v.get("email").and_then(|x| x.as_str()).unwrap_or("").chars().take(120).collect(),
            street: s.chars().take(200).collect(),
            city: v.get("city").and_then(|x| x.as_str()).unwrap_or("").chars().take(80).collect(),
            postal: v.get("postal").and_then(|x| x.as_str()).unwrap_or("").chars().take(24).collect(),
        },
        "del_saved_address" if trusted_internal => Cmd::RemoveSavedAddress(i),
        "set_fonts" if trusted_internal => Cmd::SetFontSettings {
            size: v.get("i").and_then(|x| x.as_u64()).unwrap_or(16) as u8,
            min_size: v.get("min").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
            standard: s.chars().take(48).collect(),
            serif: v.get("serif").and_then(|x| x.as_str()).unwrap_or("Times New Roman").chars().take(48).collect(),
            sans: v.get("sans").and_then(|x| x.as_str()).unwrap_or("Arial").chars().take(48).collect(),
            mono: v.get("mono").and_then(|x| x.as_str()).unwrap_or("Consolas").chars().take(48).collect(),
        },
        "add_site_search" if trusted_internal => Cmd::AddSiteSearch {
            keyword: g_name.chars().take(24).collect(),
            name: name.chars().take(48).collect(),
            url: u.chars().take(1024).collect(),
        },
        "del_site_search" if trusted_internal => Cmd::RemoveSiteSearch(s.chars().take(24).collect()),
        "toggle_https_first" if trusted_internal => Cmd::ToggleHttpsFirst,
        "toggle_dnt" if trusted_internal => Cmd::ToggleSendDnt,
        "set_cookie_mode" if trusted_internal => Cmd::SetThirdPartyCookiesMode(s.chars().take(32).collect()),
        "toggle_clear_on_exit" if trusted_internal => Cmd::ToggleClearCookiesOnExit,
        "open_default_apps" if trusted_internal => Cmd::OpenWindowsDefaultApps,
        "register_default_browser" if trusted_internal => Cmd::RegisterDefaultBrowser,
        "open_profile_picker" if trusted_internal => Cmd::OpenProfilePicker,
        "pick_startup_profile" if trusted_internal => {
            Cmd::PickStartupProfile(s.chars().take(64).collect())
        }
        "pick_startup_guest" if trusted_internal => Cmd::PickStartupGuest,
        "set_profile_picker_on_startup" if trusted_internal => {
            Cmd::SetProfilePickerOnStartup(v.get("b").and_then(|x| x.as_bool()).unwrap_or(true))
        }
        "open_proxy_settings" if trusted_internal => Cmd::OpenWindowsProxySettings,
        "toggle_caret" if trusted_internal => Cmd::ToggleCaretBrowsing,
        "toggle_focus_outline" if trusted_internal => Cmd::ToggleFocusOutline,
        "toggle_confirm_close" if trusted_internal => Cmd::ToggleConfirmCloseMultiTab,
        "reset_all_settings" if trusted_internal => Cmd::ResetAllSettings,
        "print" => Cmd::Print,
        "find" => Cmd::Find,
        "history" => Cmd::History,
        "downloads" => Cmd::Downloads,
        "bookmarks" => Cmd::Bookmarks,
        "passwords" if trusted_internal => Cmd::Passwords,
        "settings" => Cmd::Settings,
        "extensions" => Cmd::Extensions,
        "pw_upsert" if trusted_internal => Cmd::PasswordUpsert {
            id: v.get("i").and_then(|x| x.as_u64()).unwrap_or(0),
            origin: u.chars().take(2048).collect(),
            name: g_name.chars().take(120).collect(),
            username: name.chars().take(160).collect(),
            password: s.chars().take(512).collect(),
            note: v
                .get("note")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .chars()
                .take(512)
                .collect(),
        },
        "pw_delete" if trusted_internal => Cmd::PasswordDelete(i),
        "pw_import_csv" if trusted_internal => Cmd::PasswordImportCsvPick,
        "pw_scan_dl" if trusted_internal => Cmd::PasswordScanDownloads,
        "pw_import_scanned" if trusted_internal => Cmd::PasswordImportScanned { remove_file: b },
        "pw_export_csv" if trusted_internal => Cmd::PasswordExportCsv,
        "pw_open_chrome_export" if trusted_internal => Cmd::PasswordOpenChromeExport,
        "pw_capture" => {
            let un = name.trim();
            if un.is_empty() || s.is_empty() || un.len() > 160 || s.len() > 512 {
                return None;
            }
            Cmd::PasswordCapture {
                tab_id: tab,
                username: un.to_string(),
                password: s.to_string(),
            }
        }
        "addr_prompt" => {
            if !crate::passwords::is_autofillable_origin(source_uri) {
                return None;
            }
            Cmd::AddressAutofillPrompt(tab)
        }
        "view_source" if trusted_internal => Cmd::ViewSource,
        "copy_highlight" if trusted_internal => Cmd::CopySelectionHighlight,
        "addr_fill_exec" if trusted_internal => Cmd::AddressAutofillExec(i),
        "addr_fill_dismiss" if trusted_internal => Cmd::AddressAutofillDismiss,
        "toggle_cookie_banners" if trusted_internal => Cmd::ToggleCookieBanners,
        "toggle_filter_auto_update" if trusted_internal => Cmd::ToggleFilterAutoUpdate,
        "update_filter_lists" if trusted_internal => Cmd::UpdateFilterListsNow,
        "copy_clean_link" if trusted_internal => Cmd::CopyCleanLink,
        "screenshot" if trusted_internal => Cmd::CaptureScreenshot {
            full_page: b,
            copy_to_clipboard: k == "copy" || v.get("copy").and_then(|x| x.as_bool()).unwrap_or(false),
        },
        "close_duplicates" if trusted_internal => Cmd::CloseDuplicateTabs,
        "set_shortcut" if trusted_internal => {
            if !crate::storage::is_valid_shortcut_action(k) {
                return None;
            }
            let cleaned = if s.trim().is_empty() {
                String::new()
            } else {
                crate::storage::sanitize_shortcut_combo(s)?
            };
            Cmd::SetCustomShortcut {
                action: k.to_string(),
                combo: cleaned,
            }
        }
        "reset_shortcuts" if trusted_internal => Cmd::ResetCustomShortcuts,
        "incognito" => Cmd::Incognito,
        "fullscreen" => Cmd::Fullscreen,
        "key" => match k {
            "l" | "r" | "t" | "w" | "reopen" | "devtools" | "p" | "f" | "back" | "forward"
            | "next_tab" | "prev_tab" | "zoom_in" | "zoom_out" | "zoom_reset" | "tab_search"
            | "command_palette" | "bookmarks_bar" | "tab_1" | "tab_2" | "tab_3" | "tab_4"
            | "tab_5" | "tab_6" | "tab_7" | "tab_8" | "tab_9" => {
                Cmd::Key(k.to_string())
            }
            _ => return None,
        },
        _ => return None,
    };
    Some(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untrusted_web_origin_cannot_invoke_privileged_ipc() {
        let evil = "https://evil.example/login";
        assert!(parse_content_cmd(1, evil, r#"{"c":"proceed","s":"t1"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"cancel","s":"t1"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"nav","u":"https://attacker.com"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"open_download","i":1}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"reveal_download","i":1}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"clear_downloads"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"cleardata"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"set_perm","u":"example.com","k":"camera","s":"allow"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"reset_perms","u":"example.com"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"clear_site_data","u":"example.com"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"bookmark_add_folder","name":"Work"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"bookmark_delete_folder","name":"Work"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"bookmark_rename","i":0,"name":"X","s":""}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"bookmark_sort","s":""}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"reopen_closed_group","i":0}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"open_history_group","name":"Work","color":1}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"pw_upsert","u":"https://x.com","name":"a","s":"b"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"pw_delete","i":1}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"pw_import_scanned","b":false}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"toggle_https_first"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"add_site_search","g_name":"gh","u":"https://github.com/search?q={}"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"set_fonts","i":18}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"reset_all_settings"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"open_default_apps"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"history_delete","i":0}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"history_delete_day","s":"Today"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"set_startup_mode","s":"new_tab"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"pick_dl_dir"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"ask_dl_location"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"set_lang","s":"id"}"#).is_none());
        assert!(parse_content_cmd(1, "about:blank", r#"{"c":"proceed","s":"t1"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"ext_install","u":"C:\\ext"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"clear_site_zoom","s":"github.com"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"install_app"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"open_in_browser"}"#).is_none());
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"install_app"}"#),
            Some(Cmd::InstallApp)
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"open_in_browser"}"#),
            Some(Cmd::OpenInBrowserWindow)
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"clear_site_zoom","s":"github.com"}"#),
            Some(Cmd::ClearSiteZoom(ref h)) if h == "github.com"
        ));
        assert!(parse_content_cmd(1, evil, r#"{"c":"view_source"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"copy_highlight"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"addr_fill_exec","i":1}"#).is_none());
        assert!(parse_content_cmd(1, "http://insecure.example/form", r#"{"c":"addr_prompt","k":"address"}"#).is_none());
        assert!(matches!(
            parse_content_cmd(7, "https://checkout.example/form", r#"{"c":"addr_prompt","k":"street"}"#),
            Some(Cmd::AddressAutofillPrompt(7))
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"view_source"}"#), Some(Cmd::ViewSource)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"copy_highlight"}"#), Some(Cmd::CopySelectionHighlight)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"addr_fill_exec","i":3}"#), Some(Cmd::AddressAutofillExec(3))));
        assert!(parse_content_cmd(1, evil, r#"{"c":"toggle_cookie_banners"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"copy_clean_link"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"screenshot","b":true}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"close_duplicates"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"toggle_cookie_banners"}"#), Some(Cmd::ToggleCookieBanners)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"copy_clean_link"}"#), Some(Cmd::CopyCleanLink)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"screenshot","b":true,"k":"copy"}"#),
            Some(Cmd::CaptureScreenshot { full_page: true, copy_to_clipboard: true })
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"close_duplicates"}"#), Some(Cmd::CloseDuplicateTabs)));
        assert!(parse_content_cmd(1, evil, r#"{"c":"ws_switch","s":"work"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"ws_create","name":"Work"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"set_shortcut","k":"new_tab","s":"Ctrl+Alt+T"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"reset_shortcuts"}"#).is_none());
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/shortcuts", r#"{"c":"set_shortcut","k":"sleep_tab","s":"alt+q"}"#),
            Some(Cmd::SetCustomShortcut { ref action, ref combo }) if action == "sleep_tab" && combo == "Alt+Q"
        ));
        assert!(parse_ui_cmd(r#"{"c":"set_shortcut","k":"bad_action","s":"Alt+Q"}"#).is_none());
        assert!(parse_ui_cmd(r#"{"c":"set_shortcut","k":"new_tab","s":"x"}"#).is_none());
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"ws_create","name":"  Research  ","color":2}"#),
            Some(Cmd::CreateWorkspace { ref name, color: 2 }) if name == "Research"
        ));
        if cfg!(target_os = "windows") {
            assert!(parse_content_cmd(1, evil, r#"{"c":"find"}"#).is_none());
            assert!(parse_content_cmd(1, evil, r#"{"c":"fullscreen"}"#).is_none());
            assert!(parse_content_cmd(1, evil, r#"{"c":"key","k":"w"}"#).is_none());
        } else {
            assert!(parse_content_cmd(1, evil, r#"{"c":"find"}"#).is_some());
        }
    }

    #[test]
    fn group_commands_parse_with_sanitized_fields() {
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"group_new","i":5}"#),
            Some(Cmd::GroupNewTab(5))
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"group_add","i":5,"name":"  Work \n ","color":2}"#),
            Some(Cmd::GroupAssign { id: 5, ref group }) if group.name == "Work" && group.color == 2
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"group_update","g_name":"Old","g_color":1,"name":"New","color":99}"#),
            Some(Cmd::GroupUpdate { ref group, ref name, color })
                if group.name == "Old" && group.color == 1 && name == "New" && color == 8
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"group_close","name":"x","color":0}"#),
            Some(Cmd::GroupClose(ref g)) if g.name == "x"
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"group_ungroup","name":"x","color":0}"#),
            Some(Cmd::GroupUngroup(_))
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"group_new_tab","name":"","color":4}"#),
            Some(Cmd::NewTabInGroup(_))
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"tab_search"}"#),
            Some(Cmd::TabSearch)
        ));
        assert!(parse_content_cmd(9, "https://evil.example", r#"{"c":"group_close"}"#).is_none());
    }

    #[test]
    fn internal_origin_can_invoke_nav_and_warning_actions() {
        let internal = "https://rustchrome.localhost/warning?token=abc";
        assert!(matches!(
            parse_content_cmd(1, internal, r#"{"c":"proceed","s":"abc"}"#),
            Some(Cmd::Proceed(1, ref tok)) if tok == "abc"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/newtab", r#"{"c":"nav","u":"example.com"}"#),
            Some(Cmd::Nav(_))
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/downloads", r#"{"c":"reveal_download","i":42}"#),
            Some(Cmd::RevealDownload(42))
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"set_perm","u":"meet.google.com","k":"camera","s":"allow"}"#),
            Some(Cmd::SetSitePermission { ref host, ref kind, ref state })
                if host == "meet.google.com" && kind == "camera" && state == "allow"
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"reset_perms","u":"meet.google.com"}"#),
            Some(Cmd::ResetSitePermissions(ref h)) if h == "meet.google.com"
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"site_settings"}"#),
            Some(Cmd::SiteSettings)
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/bookmarks", r#"{"c":"bookmark_add_folder","name":"Work"}"#),
            Some(Cmd::BookmarkAddFolder(ref f)) if f == "Work"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/bookmarks", r#"{"c":"bookmark_rename_folder","g_name":"Work","name":"Projects"}"#),
            Some(Cmd::BookmarkRenameFolder { ref old, ref new }) if old == "Work" && new == "Projects"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/history", r#"{"c":"history_delete_day","s":"Today","tz":25200}"#),
            Some(Cmd::HistoryDeleteDay { ref bucket, tz_offset }) if bucket == "Today" && tz_offset == 25200
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/history", r#"{"c":"history_delete","i":2,"ts":1700000,"u":"https://example.com/"}"#),
            Some(Cmd::HistoryDeleteItem { idx: 2, ts: 1700000, ref url }) if url == "https://example.com/"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/bookmarks", r#"{"c":"bookmark_rename","i":1,"name":"New","u":"https://example.com","s":"Work"}"#),
            Some(Cmd::BookmarkRename { idx: 1, ref title, ref url, ref folder })
                if title == "New" && url == "https://example.com" && folder == "Work"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/newtab", r#"{"c":"bookmark"}"#),
            Some(Cmd::BookmarkAdd)
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"set_startup_mode","s":"specific"}"#),
            Some(Cmd::SetStartupMode(ref m)) if m == "specific"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"pick_dl_dir"}"#),
            Some(Cmd::PickDownloadsDir)
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"close_left","i":5}"#), Some(Cmd::CloseLeft(5))));
        assert!(matches!(parse_ui_cmd(r#"{"c":"stop"}"#), Some(Cmd::StopTab)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"save_page"}"#), Some(Cmd::SavePage)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"bookmark_all"}"#), Some(Cmd::BookmarkAllTabs)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"reload_mode","i":2}"#), Some(Cmd::ReloadMode(2))));
        assert!(matches!(parse_ui_cmd(r#"{"c":"history_go","s":"-3"}"#), Some(Cmd::HistoryGoSteps(-3))));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"account_rename","g_name":"Default","s":"Work"}"#),
            Some(Cmd::AccountRename { ref old, ref new }) if old == "Default" && new == "Work"
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"account_delete","s":"Work"}"#),
            Some(Cmd::AccountDelete(ref n)) if n == "Work"
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"reopen_closed_at","i":2}"#), Some(Cmd::ReopenClosedAt(2))));
        assert!(matches!(parse_ui_cmd(r#"{"c":"toggle_gpc"}"#), Some(Cmd::ToggleGpc)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"toggle_tp_block"}"#), Some(Cmd::ToggleThirdPartyBlock)));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"pick_filter_list"}"#),
            Some(Cmd::PickFilterList)
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"remove_filter_list","s":"hosts.txt"}"#),
            Some(Cmd::RemoveFilterList(ref n)) if n == "hosts.txt"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"toggle_filter_auto_update"}"#),
            Some(Cmd::ToggleFilterAutoUpdate)
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"update_filter_lists"}"#),
            Some(Cmd::UpdateFilterListsNow)
        ));
        // Only the browser's own pages may change the setting or start downloads.
        assert!(parse_content_cmd(1, "https://evil.example/", r#"{"c":"update_filter_lists"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example/", r#"{"c":"toggle_filter_auto_update"}"#).is_none());
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"set_sleep_timeout","i":300}"#),
            Some(Cmd::SetSleepTimeout(300))
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/tasks", r#"{"c":"sleep_tab","i":7}"#),
            Some(Cmd::SleepTab(7))
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"tasks"}"#), Some(Cmd::Tasks)));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"sleep_tab","i":7}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"add_sleep_ex","u":"a.com"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"save_page"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"toggle_gpc"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"pick_filter_list"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"vertical_tabs"}"#), Some(Cmd::ToggleVerticalTabs)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"sidebar_collapsed"}"#), Some(Cmd::ToggleSidebarCollapsed)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"open_tab_menu","i":4,"x":40.0,"y":120.0}"#),
            Some(Cmd::OpenTabMenu { id: 4, .. })
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"move_tab","i":2,"to":0,"ug":true,"has_g":true,"name":"Dev","color":2}"#),
            Some(Cmd::MoveTab { id: 2, to_index: 0, update_group: true, group: Some(ref g) }) if g.name == "Dev" && g.color == 2
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"vertical_tabs"}"#),
            Some(Cmd::ToggleVerticalTabs)
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"vertical_tabs"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"move_tab","i":1,"to":0}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"bookmarks_bar"}"#), Some(Cmd::ToggleBookmarksBar)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"command_palette"}"#), Some(Cmd::CommandPalette)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"reading_mode"}"#), Some(Cmd::ReadingMode)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"qr_code","u":"https://example.com"}"#),
            Some(Cmd::ShowQrCode(Some(ref u))) if u == "https://example.com"
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"paste_clipboard","b":true}"#),
            Some(Cmd::PasteClipboard { and_go: true })
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"keep_download","i":3}"#), Some(Cmd::KeepDangerousDownload(3))));
        assert!(matches!(parse_ui_cmd(r#"{"c":"discard_download","i":3}"#), Some(Cmd::DiscardDangerousDownload(3))));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/newtab", r#"{"c":"dismiss_top_site","u":"example.com"}"#),
            Some(Cmd::DismissTopSite(ref h)) if h == "example.com"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/bookmarks", r#"{"c":"export_bookmarks_html"}"#),
            Some(Cmd::ExportBookmarksHtml)
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"dismiss_top_site","u":"a.com"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"keep_download","i":1}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"bookmarks_bar"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"new_window"}"#), Some(Cmd::NewWindow)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"move_tab_new_window","i":9}"#), Some(Cmd::MoveTabToNewWindow(9))));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"move_group_new_window","name":"Work","color":1}"#),
            Some(Cmd::MoveGroupToNewWindow(ref g)) if g.name == "Work" && g.color == 1
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"split_with","i":4}"#), Some(Cmd::SplitWithTab(4))));
        assert!(matches!(parse_ui_cmd(r#"{"c":"split_new_tab"}"#), Some(Cmd::SplitNewTab)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"split_swap"}"#), Some(Cmd::SplitSwap)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"split_close"}"#), Some(Cmd::SplitClose)));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"new_window"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"split_new_tab"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"key","k":"tab_1"}"#), Some(Cmd::Key(ref k)) if k == "tab_1"));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/newtab", r#"{"c":"key","k":"tab_9"}"#),
            Some(Cmd::Key(ref k)) if k == "tab_9"
        ));
        assert!(parse_content_cmd(1, "https://rustchrome.localhost/newtab", r#"{"c":"key","k":"tab_10"}"#).is_none());
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"clear_data_exec","s":"day","history":true,"cookies":false,"cache":true}"#),
            Some(Cmd::ClearDataOptions { ref range, history: true, cookies: false, cache: true }) if range == "day"
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"move_tab_to_window","i":5,"to":2}"#),
            Some(Cmd::MoveTabToWindow { id: 5, target_win: 2 })
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"bookmark_add_entry","name":"Rust","u":"https://rust-lang.org","s":"Dev"}"#),
            Some(Cmd::BookmarkAddEntry { ref title, ref url, ref folder }) if title == "Rust" && url == "https://rust-lang.org" && folder == "Dev"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/newtab", r#"{"c":"ntp_save_shortcut","s":"","name":"Docs","u":"https://docs.rs"}"#),
            Some(Cmd::NtpSaveShortcut { ref title, ref url, .. }) if title == "Docs" && url == "https://docs.rs"
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"clear_data_exec","s":"all"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"ntp_save_shortcut","name":"X","u":"https://x.test"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"ntp_restore_shortcuts"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"ext_bridge","op":"tabs.query","req_id":1}"#).is_none());
        assert!(parse_content_cmd(1, "chrome-extension://abcdefghijklmnop/popup.html", r#"{"c":"ext_install","u":"C:\\bad"}"#).is_none());
        assert!(parse_content_cmd(1, "chrome-extension://abcdefghijklmnop/popup.html", r#"{"c":"settings"}"#).is_none());
        assert!(matches!(
            parse_content_cmd(0, "chrome-extension://abcdefghijklmnop/popup.html", r#"{"c":"ext_bridge","req_id":7,"op":"tabs.query","args":{"active":true}}"#),
            Some(Cmd::ExtBridgeRequest { source_tab_id: 0, ref ext_id, req_id: 7, ref op, .. }) if ext_id == "abcdefghijklmnop" && op == "tabs.query"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/extensions", r#"{"c":"ext_action","s":"abc"}"#),
            Some(Cmd::RunExtensionAction(ref id)) if id == "abc"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"create_desktop_shortcut"}"#),
            Some(Cmd::CreateDesktopShortcut)
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"create_desktop_shortcut"}"#).is_none());
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"toggle_doh"}"#),
            Some(Cmd::ToggleSecureDns)
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"set_doh_provider","s":"google"}"#),
            Some(Cmd::SetSecureDnsProvider(ref p)) if p == "google"
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"toggle_doh"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"set_doh_provider","s":"google"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"mute_site","i":7}"#), Some(Cmd::ToggleMuteSite(7))));
        assert!(matches!(parse_ui_cmd(r#"{"c":"media_refresh"}"#), Some(Cmd::MediaRefresh)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"media_ctl","i":3,"s":"toggle"}"#),
            Some(Cmd::MediaControl { id: 3, ref action }) if action == "toggle"
        ));
        assert!(parse_ui_cmd(r#"{"c":"media_ctl","i":3,"s":"evil"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"pip","i":5}"#), Some(Cmd::TogglePip(5))));
        assert!(matches!(parse_ui_cmd(r#"{"c":"tab_hover_mem"}"#), Some(Cmd::TabHoverMemProbe)));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"mute_site","i":1}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"media_ctl","i":1,"s":"toggle"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"pip","i":1}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"side_panel_toggle"}"#), Some(Cmd::ToggleSidePanel)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"side_panel_open","s":"bookmarks"}"#),
            Some(Cmd::OpenSidePanelTab(ref t)) if t == "bookmarks"
        ));
        assert!(matches!(parse_ui_cmd(r#"{"c":"rl_add_current"}"#), Some(Cmd::ReadingListAddCurrent)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"rl_set_read","u":"https://docs.rs","b":true}"#),
            Some(Cmd::ReadingListSetRead { ref url, read: true }) if url == "https://docs.rs"
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"saved_group_save","name":"Work","color":2,"b":true}"#),
            Some(Cmd::SaveTabGroup { ref group, pin_to_bar: true }) if group.name == "Work" && group.color == 2
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"saved_group_open","i":5,"b":true}"#),
            Some(Cmd::OpenSavedGroup { id: 5, new_window: true })
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"side_panel_toggle"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"rl_add_current"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"saved_group_del","i":1}"#).is_none());
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"translate_page","s":"ja","b":true}"#),
            Some(Cmd::TranslatePage { ref target_lang, new_tab: true }) if target_lang == "ja"
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"safety_check_run"}"#),
            Some(Cmd::SafetyCheckRun)
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"safety_fix_protections"}"#),
            Some(Cmd::SafetyCheckEnableProtections)
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"translate_page","s":"en"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"safety_check_run"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"safety_fix_protections"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"guest"}"#), Some(Cmd::OpenGuest)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"exit_guest"}"#), Some(Cmd::ExitGuest)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"ext_pin","s":"my-ext"}"#),
            Some(Cmd::TogglePinExtension(ref id)) if id == "my-ext"
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"guest"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"ext_pin","s":"my-ext"}"#).is_none());
        assert!(matches!(parse_ui_cmd(r#"{"c":"win_drag"}"#), Some(Cmd::WinDrag)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"win_min"}"#), Some(Cmd::WinMinimize)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"win_max"}"#), Some(Cmd::WinMaximizeToggle)));
        assert!(matches!(parse_ui_cmd(r#"{"c":"win_close"}"#), Some(Cmd::WinClose)));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"win_resize","s":"nw"}"#),
            Some(Cmd::WinResize(ref d)) if d == "nw"
        ));
        assert!(parse_ui_cmd(r#"{"c":"win_resize","s":"invalid"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"win_close"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"win_drag"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"win_resize","s":"n"}"#).is_none());
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"tear_off_tab","i":9,"x":320.5,"y":140.0}"#),
            Some(Cmd::TearOffTab { id: 9, screen_x, screen_y })
                if (screen_x - 320.5).abs() < 1e-6 && (screen_y - 140.0).abs() < 1e-6
        ));
        assert!(matches!(
            parse_ui_cmd(r#"{"c":"tab_hover_preview","i":4}"#),
            Some(Cmd::TabHoverPreview(4))
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"tear_off_tab","i":1,"x":0,"y":0}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"tab_hover_preview","i":1}"#).is_none());
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/settings", r#"{"c":"register_default_browser"}"#),
            Some(Cmd::RegisterDefaultBrowser)
        ));
        assert!(matches!(
            parse_content_cmd(1, "https://rustchrome.localhost/profile-picker", r#"{"c":"pick_startup_profile","s":"Work"}"#),
            Some(Cmd::PickStartupProfile(ref n)) if n == "Work"
        ));
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"register_default_browser"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"pick_startup_profile","s":"Work"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"pick_startup_guest"}"#).is_none());
        assert!(parse_content_cmd(1, "https://evil.example", r#"{"c":"set_profile_picker_on_startup","b":false}"#).is_none());
        assert!(matches!(
            parse_content_cmd(0, "chrome-extension://abcdefghijklmnop/popup.html", r#"{"c":"ext_popup_resize","w":420,"h":320}"#),
            Some(Cmd::ResizeExtPopup { width, height }) if (width - 420.0).abs() < 1e-6 && (height - 320.0).abs() < 1e-6
        ));
        assert!(parse_content_cmd(0, "https://evil.example", r#"{"c":"ext_popup_resize","w":420,"h":320}"#).is_none());
    }
}
