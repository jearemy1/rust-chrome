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
    browser::run()
}
