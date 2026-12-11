use std::path::Path;

use crate::storage::{DownloadEntry, DownloadStatus};

pub const APP_USER_MODEL_ID: &str = "rust-chrome.DesktopBrowser";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    pub app_url: Option<String>,
    pub open_urls: Vec<String>,
    pub incognito: bool,
    pub new_window: bool,
    pub profile: Option<String>,
    pub profile_picker: bool,
}

pub fn parse_launch_options<I, S>(args: I) -> LaunchOptions
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = LaunchOptions::default();
    let iter = args.into_iter().skip(1);
    for arg in iter {
        let s = arg.as_ref().trim();
        if s.is_empty() {
            continue;
        }
        if let Some(u) = s.strip_prefix("--app=") {
            let u = u.trim();
            if !u.is_empty() {
                opts.app_url = Some(u.to_string());
            }
        } else if let Some(p) = s.strip_prefix("--profile=") {
            let p = p.trim();
            if !p.is_empty() {
                opts.profile = Some(p.to_string());
            }
        } else if s == "--incognito" {
            opts.incognito = true;
        } else if s == "--new-window" || s == "--new-tab" {
            opts.new_window = true;
        } else if s == "--profile-picker" {
            opts.profile_picker = true;
        } else if s.starts_with("--") || s == "-no-remote" {
            continue;
        } else if is_launch_url_arg(s) {
            opts.open_urls.push(s.to_string());
        } else if Path::new(s).is_file()
            && let Some(ext) = Path::new(s).extension().and_then(|e| e.to_str())
            && matches!(ext.to_ascii_lowercase().as_str(), "html" | "htm" | "svg" | "pdf")
            && let Ok(abs) = std::fs::canonicalize(s)
            && let Ok(file_url) = url::Url::from_file_path(abs)
        {
            opts.open_urls.push(file_url.to_string());
        }
    }
    opts
}

fn is_launch_url_arg(raw: &str) -> bool {
    let low = raw.to_ascii_lowercase();
    low.starts_with("http://") || low.starts_with("https://") || low.starts_with("file://")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskbarProgressState {
    NoProgress,
    Indeterminate,
    Normal(u64, u64),
    Paused(u64, u64),
}

pub fn compute_download_taskbar_state(downloads: &[DownloadEntry]) -> TaskbarProgressState {
    let mut active_count = 0usize;
    let mut all_paused = true;
    let mut known_received = 0u64;
    let mut known_total = 0u64;

    for d in downloads {
        if !matches!(d.status, DownloadStatus::InProgress) {
            continue;
        }
        active_count += 1;
        if !d.paused {
            all_paused = false;
        }
        if d.total_bytes > 0 {
            known_total = known_total.saturating_add(d.total_bytes);
            known_received = known_received.saturating_add(d.bytes_received.min(d.total_bytes));
        }
    }

    if active_count == 0 {
        return TaskbarProgressState::NoProgress;
    }
    if all_paused {
        if known_total > 0 {
            return TaskbarProgressState::Paused(known_received, known_total);
        }
        return TaskbarProgressState::Paused(1, 100);
    }
    if known_total > 0 {
        TaskbarProgressState::Normal(known_received, known_total)
    } else {
        TaskbarProgressState::Indeterminate
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DefaultBrowserStatus {
    pub registered: bool,
    pub is_default_http: bool,
    pub is_default_https: bool,
}

impl DefaultBrowserStatus {
    pub fn is_default(&self) -> bool {
        self.is_default_http && self.is_default_https
    }
}

#[cfg(target_os = "windows")]
mod win32 {
    use super::{APP_USER_MODEL_ID, DefaultBrowserStatus, TaskbarProgressState};
    use crate::storage::Profile;
    use std::path::Path;
    use windows::Win32::Foundation::{HWND, PROPERTYKEY};
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        IPersistFile,
    };
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
        RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW,
        ITaskbarList3, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellLink, TBPF_INDETERMINATE,
        TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TaskbarList,
    };
    use windows_core::{GUID, HSTRING, Interface, PCWSTR, w};

    // PKEY_Title = {F29F85E0-4FF9-1068-AB91-08002B27B3D9}, pid = 2
    const PKEY_TITLE: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xF29F_85E0_4FF9_1068_AB91_0800_2B27_B3D9),
        pid: 2,
    };

    #[derive(Default)]
    pub struct TaskbarProgress {
        list: Option<ITaskbarList3>,
        init_attempted: bool,
    }

    impl TaskbarProgress {
        fn ensure(&mut self) -> Option<&ITaskbarList3> {
            if !self.init_attempted {
                self.init_attempted = true;
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    if let Ok(tb) =
                        CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                        && tb.HrInit().is_ok()
                    {
                        self.list = Some(tb);
                    }
                }
            }
            self.list.as_ref()
        }

        pub fn set_window_progress(&mut self, hwnd_raw: isize, state: TaskbarProgressState) {
            if hwnd_raw == 0 {
                return;
            }
            let Some(tb) = self.ensure() else {
                return;
            };
            let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
            unsafe {
                match state {
                    TaskbarProgressState::NoProgress => {
                        let _ = tb.SetProgressState(hwnd, TBPF_NOPROGRESS);
                    }
                    TaskbarProgressState::Indeterminate => {
                        let _ = tb.SetProgressState(hwnd, TBPF_INDETERMINATE);
                    }
                    TaskbarProgressState::Normal(completed, total) => {
                        let _ = tb.SetProgressState(hwnd, TBPF_NORMAL);
                        let _ = tb.SetProgressValue(hwnd, completed, total.max(1));
                    }
                    TaskbarProgressState::Paused(completed, total) => {
                        let _ = tb.SetProgressState(hwnd, TBPF_PAUSED);
                        let _ = tb.SetProgressValue(hwnd, completed, total.max(1));
                    }
                }
            }
        }
    }

    fn make_shell_link(
        exe_path: &Path,
        args: &str,
        title: &str,
        description: &str,
    ) -> windows_core::Result<IShellLinkW> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let exe_h = HSTRING::from(exe_path.to_string_lossy().as_ref());
            let args_h = HSTRING::from(args);
            let desc_h = HSTRING::from(description);
            link.SetPath(&exe_h)?;
            if !args.is_empty() {
                link.SetArguments(&args_h)?;
            }
            link.SetIconLocation(&exe_h, 0)?;
            link.SetDescription(&desc_h)?;
            if let Some(dir) = exe_path.parent() {
                let dir_h = HSTRING::from(dir.to_string_lossy().as_ref());
                let _ = link.SetWorkingDirectory(&dir_h);
            }
            if let Ok(store) = link.cast::<IPropertyStore>() {
                let pv = PROPVARIANT::from(title);
                let _ = store.SetValue(&PKEY_TITLE, &pv);
                let _ = store.Commit();
            }
            // Ensure IPersistFile interface is valid if queried by DestinationList
            let _ = link.cast::<IPersistFile>();
            Ok(link)
        }
    }

    pub fn update_jump_list(exe_path: &Path, profiles: &[Profile]) -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let dest: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("DestinationList init failed: {e}"))?;
            let app_id = HSTRING::from(APP_USER_MODEL_ID);
            dest.SetAppID(&app_id)
                .map_err(|e| format!("SetAppID failed: {e}"))?;
            let mut min_slots = 0u32;
            let _removed: IObjectArray = dest
                .BeginList(&mut min_slots)
                .map_err(|e| format!("BeginList failed: {e}"))?;

            let tasks: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("ObjectCollection failed: {e}"))?;

            if let Ok(l) = make_shell_link(exe_path, "--new-tab", "New tab", "Open a new tab in rust-chrome") {
                let _ = tasks.AddObject(&l);
            }
            if let Ok(l) = make_shell_link(
                exe_path,
                "--new-window",
                "New window",
                "Open a new rust-chrome window",
            ) {
                let _ = tasks.AddObject(&l);
            }
            if let Ok(l) = make_shell_link(
                exe_path,
                "--incognito",
                "New Incognito window",
                "Browse privately in Incognito mode",
            ) {
                let _ = tasks.AddObject(&l);
            }
            if profiles.iter().filter(|p| !p.incognito).count() > 1
                && let Ok(l) = make_shell_link(
                    exe_path,
                    "--profile-picker",
                    "Switch profile",
                    "Choose a rust-chrome profile",
                )
            {
                let _ = tasks.AddObject(&l);
            }

            let array: IObjectArray = tasks
                .cast()
                .map_err(|e| format!("Cast IObjectArray failed: {e}"))?;
            dest.AddUserTasks(&array)
                .map_err(|e| format!("AddUserTasks failed: {e}"))?;
            dest.CommitList()
                .map_err(|e| format!("CommitList failed: {e}"))?;
            Ok(())
        }
    }

    fn reg_set_sz(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let sub_h = HSTRING::from(subkey);
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &sub_h,
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if status.is_err() {
            return Err(format!("RegCreateKeyExW({subkey}) failed: {:?}", status));
        }
        let mut wide: Vec<u16> = value.encode_utf16().collect();
        wide.push(0);
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        let name_h = name.map(HSTRING::from);
        let name_pcw = name_h
            .as_ref()
            .map(|h| PCWSTR(h.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let set_status = unsafe { RegSetValueExW(hkey, name_pcw, None, REG_SZ, Some(bytes)) };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if set_status.is_err() {
            return Err(format!("RegSetValueExW({subkey}) failed: {:?}", set_status));
        }
        Ok(())
    }

    fn reg_query_sz(subkey: &str, name: Option<&str>) -> Option<String> {
        let sub_h = HSTRING::from(subkey);
        let mut hkey = HKEY::default();
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &sub_h, None, KEY_READ, &mut hkey) };
        if status.is_err() {
            return None;
        }
        let name_h = name.map(HSTRING::from);
        let name_pcw = name_h
            .as_ref()
            .map(|h| PCWSTR(h.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let mut buf = [0u8; 512];
        let mut len = buf.len() as u32;
        let q = unsafe { RegQueryValueExW(hkey, name_pcw, None, None, Some(buf.as_mut_ptr()), Some(&mut len)) };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if q.is_err() || len < 2 {
            return None;
        }
        let u16_len = (len as usize) / 2;
        let slice = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u16, u16_len) };
        let trimmed = slice.split(|&c| c == 0).next().unwrap_or(slice);
        Some(String::from_utf16_lossy(trimmed))
    }

    pub fn query_default_browser_status() -> DefaultBrowserStatus {
        let registered = reg_query_sz(
            r"Software\RegisteredApplications",
            Some("rust-chrome"),
        )
        .is_some();
        let http_prog = reg_query_sz(
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice",
            Some("ProgId"),
        );
        let https_prog = reg_query_sz(
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            Some("ProgId"),
        );
        DefaultBrowserStatus {
            registered,
            is_default_http: http_prog.as_deref() == Some("RustChromeHTML"),
            is_default_https: https_prog.as_deref() == Some("RustChromeHTML"),
        }
    }

    pub fn register_default_browser_protocol(exe_path: &Path) -> Result<(), String> {
        let exe = exe_path.to_string_lossy();
        let icon = format!("\"{exe}\",0");
        let open_cmd = format!("\"{exe}\" \"%1\"");

        reg_set_sz(
            r"Software\Classes\RustChromeHTML",
            None,
            "rust-chrome HTML Document",
        )?;
        reg_set_sz(r"Software\Classes\RustChromeHTML", Some("URL Protocol"), "")?;
        reg_set_sz(
            r"Software\Classes\RustChromeHTML\DefaultIcon",
            None,
            &icon,
        )?;
        reg_set_sz(
            r"Software\Classes\RustChromeHTML\shell\open\command",
            None,
            &open_cmd,
        )?;

        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome",
            None,
            "rust-chrome",
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities",
            Some("ApplicationName"),
            "rust-chrome",
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities",
            Some("ApplicationDescription"),
            "Fast desktop browser powered by Rust and WebView2",
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities",
            Some("ApplicationIcon"),
            &icon,
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities\URLAssociations",
            Some("http"),
            "RustChromeHTML",
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities\URLAssociations",
            Some("https"),
            "RustChromeHTML",
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities\FileAssociations",
            Some(".htm"),
            "RustChromeHTML",
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities\FileAssociations",
            Some(".html"),
            "RustChromeHTML",
        )?;
        reg_set_sz(
            r"Software\Clients\StartMenuInternet\rust-chrome\shell\open\command",
            None,
            &open_cmd,
        )?;
        reg_set_sz(
            r"Software\RegisteredApplications",
            Some("rust-chrome"),
            r"Software\Clients\StartMenuInternet\rust-chrome\Capabilities",
        )?;

        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        let _ = w!("rust-chrome.DesktopBrowser");
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod win32 {
    use super::{DefaultBrowserStatus, TaskbarProgressState};
    use crate::storage::Profile;
    use std::path::Path;

    #[derive(Default)]
    pub struct TaskbarProgress;

    impl TaskbarProgress {
        pub fn set_window_progress(&mut self, _hwnd_raw: isize, _state: TaskbarProgressState) {}
    }

    pub fn update_jump_list(_exe_path: &Path, _profiles: &[Profile]) -> Result<(), String> {
        Ok(())
    }

    pub fn query_default_browser_status() -> DefaultBrowserStatus {
        DefaultBrowserStatus::default()
    }

    pub fn register_default_browser_protocol(_exe_path: &Path) -> Result<(), String> {
        Err("Default browser protocol registration is only supported on Windows".into())
    }
}

pub use win32::{
    TaskbarProgress, query_default_browser_status, register_default_browser_protocol,
    update_jump_list,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dl(id: u64, status: DownloadStatus, received: u64, total: u64, paused: bool) -> DownloadEntry {
        DownloadEntry {
            id,
            url: "https://example.com/file.zip".into(),
            filename: "file.zip".into(),
            path: "file.zip".into(),
            status,
            dangerous: false,
            danger_kept: false,
            bytes_received: received,
            total_bytes: total,
            paused,
            speed_bps: 0,
        }
    }

    #[test]
    fn computes_taskbar_download_progress_states() {
        assert_eq!(
            compute_download_taskbar_state(&[]),
            TaskbarProgressState::NoProgress
        );
        assert_eq!(
            compute_download_taskbar_state(&[sample_dl(1, DownloadStatus::Completed, 100, 100, false)]),
            TaskbarProgressState::NoProgress
        );
        assert_eq!(
            compute_download_taskbar_state(&[sample_dl(1, DownloadStatus::InProgress, 0, 0, false)]),
            TaskbarProgressState::Indeterminate
        );
        assert_eq!(
            compute_download_taskbar_state(&[
                sample_dl(1, DownloadStatus::InProgress, 250, 1000, false),
                sample_dl(2, DownloadStatus::InProgress, 500, 1000, true),
            ]),
            TaskbarProgressState::Normal(750, 2000)
        );
        assert_eq!(
            compute_download_taskbar_state(&[sample_dl(1, DownloadStatus::InProgress, 400, 1000, true)]),
            TaskbarProgressState::Paused(400, 1000)
        );
    }

    #[test]
    fn parses_cli_launch_options_for_urls_and_flags() {
        let opts = parse_launch_options([
            "rust-chrome.exe",
            "--profile=Work",
            "--new-window",
            "https://example.com/docs",
        ]);
        assert_eq!(opts.profile.as_deref(), Some("Work"));
        assert!(opts.new_window);
        assert!(!opts.incognito);
        assert_eq!(opts.open_urls, vec!["https://example.com/docs"]);

        let inco = parse_launch_options(["rust-chrome.exe", "--incognito", "--profile-picker"]);
        assert!(inco.incognito);
        assert!(inco.profile_picker);
    }
}
