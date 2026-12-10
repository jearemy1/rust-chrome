#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod browser;
mod chrome_sync;
mod cmd;
mod extensions;
mod pages;
mod qr;
mod security;
mod storage;
mod theme;
mod ui;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|a| a == "--create-desktop-shortcut") {
        let exe = std::env::current_exe()?;
        browser::create_desktop_shortcut_for_exe(&exe).map_err(std::io::Error::other)?;
        return Ok(());
    }
    browser::run()
}
