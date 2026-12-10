<div align="center">
  <img src="assets/rust-chrome.png" alt="rust-chrome logo" width="112" height="112" />
  <h1>rust-chrome</h1>
  <p>A lightweight, privacy-focused Windows desktop browser built with a compact <strong>Rust</strong> shell and the Chromium-based <strong>WebView2</strong> engine.</p>
  <p>
    <a href="#features">Features</a> &middot;
    <a href="#download--desktop-shortcut">Download</a> &middot;
    <a href="#shortcuts">Shortcuts</a> &middot;
    <a href="#architecture">Architecture</a> &middot;
    <a href="#build-from-source">Build</a>
  </p>
</div>

---

## Overview

`rust-chrome` pairs a ~4 MB native Windows executable written in Rust (`winit` + `wry` + `webview2-com`) with the system's Microsoft Edge WebView2 (Chromium) runtime, delivering a familiar Chrome-style experience with low memory overhead, built-in ad/tracker blocking, encrypted Secure DNS (DoH), Chrome profile & extension compatibility, and strict origin-isolated internal pages (`rustchrome://`).

---

## Features

### Tabs, Windows & Layout
- **Horizontal & Vertical Tabs**: Drag-and-drop tab reordering, pinned tabs, audio/mute indicators, tab search & command palette (`Ctrl+Shift+A` / `Ctrl+K`), and collapsible left sidebar mode.
- **Tab Groups**: Color-coded collapsible tab groups with rename, move-to-window, and group context menus.
- **Multi-Window & Split View**: Multiple independent windows (`Ctrl+N`), Incognito sessions (`Ctrl+Shift+N`), and side-by-side resizable split panes.
- **Sleeping Tabs (Memory Saver)**: Automatically releases background WebView2 renderer processes after configurable inactivity (`5 / 15 / 30 min`) with site allowlisting and a live **Task Manager** (`Shift+Esc`).

### Privacy & Security
- **Origin-Isolated Internal Pages (`rustchrome://`)**: Strict IPC origin separation in `cmd.rs` — external websites cannot invoke privileged browser commands, and `chrome-extension://` origins are restricted to extension bridge calls only.
- **Threat & Phishing Protection**: Brand-imitation / lookalike domain heuristics, punycode detection, raw IP warnings, insecure HTTP form alerts, and isolated `rustchrome://warning` interstitials.
- **Privacy Shield (`adblock.rs`)**: Subresource request filtering (built-in rules + custom hosts/ABP filter list imports), per-site pause toggle, cosmetic hiding, strict third-party tracker blocking, and `Sec-GPC: 1` (Global Privacy Control).
- **Built-in Secure DNS (DNS-over-HTTPS)**: Enabled by default (`Cloudflare 1.1.1.1`, `Google`, `Quad9`, or `Automatic`) in `rustchrome://settings` to encrypt DNS lookups and protect against ISP DNS hijacking.
- **Site Permissions**: Per-origin controls for Location, Camera, Microphone, Notifications, Clipboard, and Motion sensors.

### Customization, Sync & Tools
- **Chrome Refresh / Material You UI**: Light & Dark themes, color presets, custom hex color picker, Windows 11 DWM titlebar blending, customizable New Tab Page shortcuts, and Bookmarks Bar with folders (`Ctrl+Shift+B`).
- **Configurable Search Engine**: Google, Bing, DuckDuckGo, Yahoo, or custom URL templates supporting both `{}` and `%s` across the omnibox, New Tab page, and right-click context menu.
- **Chrome Profile & Extension Support**:
  - 1-to-1 Chrome profile sync (themes, colors, bookmarks, search engine, startup pages).
  - Load unpacked extensions, `.crx` (CRX2/CRX3) / `.zip` packages, or install from Chrome Web Store URLs/IDs, with per-extension RAM impact badges and a host `chrome.tabs` / `chrome.windows` / `chrome.cookies` runtime bridge.
- **Built-in Productivity**: Download manager (`Ctrl+J`) with progress ring and executable safety prompts, Bookmark manager (`Ctrl+Shift+O`, Netscape HTML import/export), History (`Ctrl+H`), Reading mode, Local SVG QR Code generator, Find in page (`Ctrl+F`), Save page as (`Ctrl+S`), and DevTools (`F12`).

---

## Download & Desktop Shortcut

### Option A: Prebuilt Windows x64 Binary
1. Download `rust-chrome-win-x64.exe` from [GitHub Releases](https://github.com/jearemy1/rust-chrome/releases) (or locate it in `dist/rust-chrome-win-x64.exe` after building).
2. Optional checksum verification in PowerShell:
   ```powershell
   Get-FileHash .\rust-chrome-win-x64.exe -Algorithm SHA256
   ```
3. Requires Windows 10/11 (x64) with the standard Microsoft Edge **WebView2 Runtime** (pre-installed on Windows 11 and modern Windows 10).

### Create a Desktop Shortcut
- **In-app**: Open `rustchrome://settings` -> **Account, Sign-In & Chrome Profile Mirror** -> click **Create Desktop shortcut**.
- **CLI flag**:
  ```powershell
  .\rust-chrome-win-x64.exe --create-desktop-shortcut
  ```

---

## Shortcuts

### Keyboard
| Shortcut | Action |
|---|---|
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | New tab / Close tab / Reopen closed tab |
| `Ctrl+N` / `Ctrl+Shift+N` | New window / New Incognito window |
| `Ctrl+Shift+A` / `Ctrl+K` | Tab search / Command palette |
| `Ctrl+Tab` / `Ctrl+1`–`9` | Cycle tabs / Jump to tab |
| `Ctrl+L` / `Alt+Enter` | Focus address bar / Open URL in new tab |
| `Ctrl+R` / `Ctrl+Shift+R` | Reload / Hard reload |
| `Alt+Left` / `Alt+Right` | Back / Forward |
| `Ctrl+D` / `Ctrl+Shift+O` / `Ctrl+Shift+B` | Bookmark tab / Bookmark manager / Bookmarks bar |
| `Ctrl+H` / `Ctrl+J` | History / Downloads |
| `Ctrl+F` / `Ctrl+P` / `Ctrl+S` | Find in page / Print / Save page as… |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `F11` / `F12` / `Shift+Esc` | Fullscreen / DevTools / Task Manager |

### Mouse
| Action | Behavior |
|---|---|
| **Mouse MB4 / MB5** | Navigate Back / Forward (works on web pages, internal chrome, and sidebar) |
| **Middle-click (MB3)** on Tab | Close tab |
| **Middle-click (MB3)** on Bookmark / Home | Open in new tab |

---

## Architecture

| Module | Responsibility |
|---|---|
| `src/main.rs` | Windows GUI subsystem entry point & `--create-desktop-shortcut` CLI flag |
| `src/browser.rs` | `winit` event loop, multi-window/split-view manager, WebView2 hosting, adblock & DoH integration |
| `src/ui.rs` | Top browser chrome, omnibox, popovers, command palette, and vertical tabs sidebar (`ui_html` / `sidebar_html`) |
| `src/pages.rs` | Isolated `rustchrome://*` HTML pages (New Tab, Settings, Extensions, Downloads, History, Bookmarks, Tasks, Reader, Error/Warning) |
| `src/cmd.rs` | Typed `Cmd` enum and origin-checked UI/content IPC parsers |
| `src/security.rs` | URL normalization, search templates, omnibox ranking, phishing/threat heuristics, HTML escaping |
| `src/extensions.rs` | Chrome extension discovery, CRX2/CRX3 unpacker, manifest/i18n parser, action bridge |
| `src/adblock.rs` | Host & ABP subresource filter engine, cosmetic script, Global Privacy Control |
| `src/storage.rs` | Atomic per-profile JSON persistence, history buckets, bookmarks, DoH & session state |
| `src/theme.rs` | Material You light/dark/incognito palette generation and Win32 DWM colors |
| `src/chrome_sync.rs` | Safe local import from installed Google Chrome profiles |
| `src/qr.rs` | Pure-Rust local SVG QR Code generator |

---

## Build from Source

Prerequisites on Windows 10/11:
- **Rust toolchain** (`x86_64-pc-windows-msvc`, Rust 1.85+ / Edition 2024)
- **Visual Studio Build Tools** with Windows 10/11 SDK (`rc.exe` is used automatically by `build.rs` to embed `assets/rust-chrome.ico` and version metadata)

```powershell
# Lint & run unit tests
cargo clippy --release --all-targets -- -D warnings
cargo test --release

# Build standalone release binary
cargo build --release
```

Automated GitHub Releases are configured in [`.github/workflows/release.yml`](.github/workflows/release.yml) for `v*` tags (`dist/rust-chrome-win-x64.exe` + `.sha256`).
