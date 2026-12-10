mod adblock;
mod browser;
mod cmd;
mod extensions;
mod pages;
mod security;
mod storage;
mod ui;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    browser::run()
}
