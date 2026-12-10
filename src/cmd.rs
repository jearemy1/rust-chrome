use winit::event_loop::EventLoopProxy;

use crate::extensions::ExtensionRecord;
use crate::pages::is_internal_webview_url;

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
    AdoptPopup(u64),
    Key(String),
    BookmarkAdd,
    BookmarkRemove(usize),
    AccountSwitch(String),
    AccountNew(String),
    Incognito,
    Theme,
    Adblock,
    ToggleAdblockSite,
    RemoveAdblockException(String),
    ToggleRestoreSession,
    ToggleHardwareAcceleration,
    SetHome(String),
    SetSearch(String),
    SetUiOverlay(bool),
    OmniboxQuery(String),
    Proceed(u64, String),
    Cancel(u64, String),
    LinkBlocked(u64, String),
    ResetWarnings,
    Print,
    Find,
    Fullscreen,
    ClearData,
    ZoomStep(f64),
    History,
    Downloads,
    Bookmarks,
    Settings,
    Extensions,
    Help,
    Shortcuts,
    Exit,
    ReloadTab(u64),
    Duplicate(u64),
    TogglePin(u64),
    ToggleMute(u64),
    TabAudioChanged(u64, bool, bool),
    NavigationFailed {
        id: u64,
        url: String,
        status: String,
    },
    CloseOthers(u64),
    CloseRight(u64),
    UrlChanged(u64, String),
    TitleChanged(u64, String),
    LoadStateChanged(u64, bool, String),
    AdBlocked(u64),
    DownloadStarted {
        id: u64,
        url: String,
        filename: String,
        path: String,
    },
    DownloadCompleted {
        id: u64,
        url: String,
        path: Option<String>,
        success: bool,
    },
    OpenDownload(u64),
    RevealDownload(u64),
    ClearDownloads,
    InstallExtension(String),
    PickExtensionDir,
    PickExtensionZip,
    ExtensionPicked(Option<String>),
    ExtensionInstalled(ExtensionRecord),
    ToggleExtension(String, bool),
    RemoveExtension(String),
    OpenExtensionPage(String, String),
    ExtensionsSynced(Vec<ExtensionRecord>),
    ExtensionStatus(String),
}

pub fn dispatch_ui(proxy: &EventLoopProxy<Cmd>, body: &str) {
    if let Some(cmd) = parse_ui_cmd(body) {
        let _ = proxy.send_event(cmd);
    }
}

pub fn dispatch_content(proxy: &EventLoopProxy<Cmd>, tab: u64, source_uri: &str, body: &str) {
    if let Some(cmd) = parse_content_cmd(tab, source_uri, body) {
        let _ = proxy.send_event(cmd);
    }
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
        "incognito" => Cmd::Incognito,
        "theme" => Cmd::Theme,
        "adblock" => Cmd::Adblock,
        "adblock_site" => Cmd::ToggleAdblockSite,
        "adblock_unpause" => Cmd::RemoveAdblockException(s.chars().take(256).collect()),
        "restore_session" => Cmd::ToggleRestoreSession,
        "hw_accel" => Cmd::ToggleHardwareAcceleration,
        "set_home" => Cmd::SetHome(u.chars().take(2048).collect()),
        "set_search" => Cmd::SetSearch(u.chars().take(256).collect()),
        "ui_overlay" => Cmd::SetUiOverlay(b),
        "omni_query" => Cmd::OmniboxQuery(s.chars().take(256).collect()),
        "reset_warnings" => Cmd::ResetWarnings,
        "print" => Cmd::Print,
        "find" => Cmd::Find,
        "fullscreen" => Cmd::Fullscreen,
        "cleardata" => Cmd::ClearData,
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
        "settings" => Cmd::Settings,
        "extensions" => Cmd::Extensions,
        "help" => Cmd::Help,
        "shortcuts" => Cmd::Shortcuts,
        "exit" => Cmd::Exit,
        "reload_tab" => Cmd::ReloadTab(i),
        "duplicate" => Cmd::Duplicate(i),
        "pin" => Cmd::TogglePin(i),
        "mute" => Cmd::ToggleMute(i),
        "close_others" => Cmd::CloseOthers(i),
        "close_right" => Cmd::CloseRight(i),
        "ext_open" => Cmd::OpenExtensionPage(
            s.chars().take(128).collect(),
            u.chars().take(512).collect(),
        ),
        _ => return None,
    };
    Some(cmd)
}

/// Content WebView IPC parser. Privileged commands are accepted ONLY from
/// trusted `rustchrome://` origins (`https://rustchrome.localhost`).
pub fn parse_content_cmd(tab: u64, source_uri: &str, body: &str) -> Option<Cmd> {
    if body.len() > 4096 {
        return None;
    }
    let trusted_internal = is_internal_webview_url(source_uri);
    if cfg!(target_os = "windows") && !trusted_internal {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let c = v.get("c").and_then(|x| x.as_str()).unwrap_or("");
    let u = v.get("u").and_then(|x| x.as_str()).unwrap_or("");
    let k = v.get("k").and_then(|x| x.as_str()).unwrap_or("");
    let s = v.get("s").and_then(|x| x.as_str()).unwrap_or("");
    let i = v.get("i").and_then(|x| x.as_u64()).unwrap_or(u64::MAX);
    let b = v.get("b").and_then(|x| x.as_bool()).unwrap_or(false);

    let cmd = match c {
        "nav" if trusted_internal => Cmd::Nav(u.chars().take(2048).collect()),
        "proceed" if trusted_internal => Cmd::Proceed(tab, s.chars().take(64).collect()),
        "cancel" if trusted_internal => Cmd::Cancel(tab, s.chars().take(64).collect()),
        "open_download" if trusted_internal => Cmd::OpenDownload(i),
        "reveal_download" if trusted_internal => Cmd::RevealDownload(i),
        "clear_downloads" if trusted_internal => Cmd::ClearDownloads,
        "bookmark_remove" if trusted_internal => Cmd::BookmarkRemove(
            v.get("i")
                .and_then(|x| x.as_u64())
                .map(|x| x as usize)
                .unwrap_or(usize::MAX),
        ),
        "theme" if trusted_internal => Cmd::Theme,
        "adblock" if trusted_internal => Cmd::Adblock,
        "adblock_unpause" if trusted_internal => {
            Cmd::RemoveAdblockException(s.chars().take(256).collect())
        }
        "restore_session" if trusted_internal => Cmd::ToggleRestoreSession,
        "hw_accel" if trusted_internal => Cmd::ToggleHardwareAcceleration,
        "set_home" if trusted_internal => Cmd::SetHome(u.chars().take(2048).collect()),
        "set_search" if trusted_internal => Cmd::SetSearch(u.chars().take(256).collect()),
        "reset_warnings" if trusted_internal => Cmd::ResetWarnings,
        "cleardata" if trusted_internal => Cmd::ClearData,
        "ext_install" if trusted_internal => Cmd::InstallExtension(u.chars().take(1024).collect()),
        "ext_pick" if trusted_internal => Cmd::PickExtensionDir,
        "ext_pick_zip" if trusted_internal => Cmd::PickExtensionZip,
        "ext_toggle" if trusted_internal => {
            Cmd::ToggleExtension(s.chars().take(128).collect(), b)
        }
        "ext_remove" if trusted_internal => Cmd::RemoveExtension(s.chars().take(128).collect()),
        "ext_open" if trusted_internal => Cmd::OpenExtensionPage(
            s.chars().take(128).collect(),
            u.chars().take(512).collect(),
        ),
        "print" => Cmd::Print,
        "find" => Cmd::Find,
        "history" => Cmd::History,
        "downloads" => Cmd::Downloads,
        "bookmarks" => Cmd::Bookmarks,
        "settings" => Cmd::Settings,
        "extensions" => Cmd::Extensions,
        "incognito" => Cmd::Incognito,
        "fullscreen" => Cmd::Fullscreen,
        "key" => match k {
            "l" | "r" | "t" | "w" | "reopen" | "devtools" | "p" | "f" | "back" | "forward"
            | "next_tab" | "prev_tab" | "zoom_in" | "zoom_out" | "zoom_reset" => {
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
        assert!(parse_content_cmd(1, "about:blank", r#"{"c":"proceed","s":"t1"}"#).is_none());
        assert!(parse_content_cmd(1, evil, r#"{"c":"ext_install","u":"C:\\ext"}"#).is_none());
        if cfg!(target_os = "windows") {
            assert!(parse_content_cmd(1, evil, r#"{"c":"find"}"#).is_none());
            assert!(parse_content_cmd(1, evil, r#"{"c":"fullscreen"}"#).is_none());
            assert!(parse_content_cmd(1, evil, r#"{"c":"key","k":"w"}"#).is_none());
        } else {
            assert!(parse_content_cmd(1, evil, r#"{"c":"find"}"#).is_some());
        }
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
    }
}
