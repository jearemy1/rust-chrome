<div align="center">
  <img src="assets/rust-chrome.png" alt="rust-chrome logo" width="112" height="112" />
  <h1>rust-chrome</h1>
  <p>A fast, privacy-first Windows desktop browser built with a ~5.2 MB native <strong>Rust</strong> shell and the system <strong>WebView2 (Chromium)</strong> runtime.</p>
  <p>
    <a href="https://github.com/jearemy1/rust-chrome/releases/latest">
      <img src="https://img.shields.io/github/v/release/jearemy1/rust-chrome?label=Release&color=1a73e8&style=flat-square" alt="Latest Release" />
    </a>
    <a href="https://github.com/jearemy1/rust-chrome/actions/workflows/release.yml">
      <img src="https://img.shields.io/github/actions/workflow/status/jearemy1/rust-chrome/release.yml?label=Windows%20Build&style=flat-square" alt="Windows Build" />
    </a>
    <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078d4?style=flat-square" alt="Platform Windows x64" />
    <img src="https://img.shields.io/badge/Rust-Edition%202024-dea584?style=flat-square" alt="Rust Edition 2024" />
  </p>
  <p>
    <a href="https://github.com/jearemy1/rust-chrome/releases/latest/download/rust-chrome-win-x64.exe"><strong>Download Windows x64 (.exe)</strong></a> &middot;
    <a href="#flagship-highlights">Highlights</a> &middot;
    <a href="#features">Features</a> &middot;
    <a href="#cli-flags--internal-pages">CLI &amp; Pages</a> &middot;
    <a href="#shortcuts">Shortcuts</a> &middot;
    <a href="#build-from-source">Build</a>
  </p>
</div>

---

## Overview

`rust-chrome` pairs a compact native Windows executable written in Rust (`winit` + `wry` + `webview2-com` + Win32) with the system's Microsoft Edge WebView2 (Chromium) runtime. You get a familiar Chrome-style experience—Tabs-in-Titlebar, Split View, Workspaces, Extensions, and a DPAPI Password Manager—without bundling a 300 MB browser binary.

<div align="center">
  <img src="assets/preview.png" alt="rust-chrome UI preview showing Tabs-in-Titlebar, Workspaces, and New Tab page" width="900" />
</div>

---

## Flagship Highlights

| Pillar | What Makes `rust-chrome` Different |
|---|---|
| **~5.2 MB Portable Binary** | Single `.exe` with zero installer required. Lazy session restore, background `SetMemoryUsageTargetLevel` throttling, **Sleeping Tabs**, and a native Win32 **Task Manager** (`Shift+Esc`) keep RAM usage lean. |
| **Privacy-First by Default** | Powered by Brave's `adblock-rust` engine (uBlock Origin, EasyList, EasyPrivacy, YouTube `##+js` scriptlets, `$redirect=`, and procedural cosmetic filters), **Auto-Hide Cookie & GDPR Banners**, **DNS-over-HTTPS** (`Cloudflare 1.1.1.1` / `Google` / `Quad9`), `Sec-GPC: 1`, `DNT: 1`, **Windows DPAPI** encrypted password vault, and strict origin-isolated `rustchrome://*` IPC. |
| **Power-User Workspace** | Frameless **Tabs-in-Titlebar** (Win11 DWM rounded frame), **Tab Tear-Off** across windows, **Live Hover Thumbnails**, resizable **Split View**, **Lightweight Workspaces (*Spaces*)**, **Side Panel**, and standalone **PWA App Mode** (`--app=<url>`). |
| **Chrome Extension Bridge** | Install unpacked folders, `.crx` (CRX2/CRX3) / `.zip` packages, or Chrome Web Store URLs/IDs. Supports toolbar pinning, **auto-sizing popups**, and `chrome.tabs` / `windows` / `cookies` / `storage` / `runtime` APIs. |
| **Native Windows Integration** | **`ITaskbarList3` download progress** on the taskbar icon, **Windows Jump List** quick tasks, **Startup Profile Picker** for multi-profile setups, and 1-click **Default Browser** (`http`/`https`) registration. |

---

## Download & Quick Start

### Option A: Direct Prebuilt Download (Windows 10/11 x64)
1. Download **[`rust-chrome-win-x64.exe`](https://github.com/jearemy1/rust-chrome/releases/latest/download/rust-chrome-win-x64.exe)** directly from the [Latest GitHub Release](https://github.com/jearemy1/rust-chrome/releases/latest) (all releases & checksums are on [GitHub Releases](https://github.com/jearemy1/rust-chrome/releases)).
2. *(Optional)* Verify integrity against `rust-chrome-win-x64.sha256` in PowerShell:
   ```powershell
   Get-FileHash .\rust-chrome-win-x64.exe -Algorithm SHA256
   ```
3. **First-run SmartScreen note**: Because the release binary is currently unsigned, Windows Defender SmartScreen may show *"Windows protected your PC"*. Click **More info** -> **Run anyway** (or verify the SHA-256 hash above first).
4. **Runtime requirement**: Windows 10/11 (x64) with Microsoft Edge **WebView2 Runtime** (pre-installed on Windows 11 and modern Windows 10).

### Create Desktop & Start Menu Shortcuts
- **In-app**: Open `rustchrome://settings` -> **You & Chrome** -> click **Create Desktop shortcut**.
- **CLI flag**:
  ```powershell
  .\rust-chrome-win-x64.exe --create-desktop-shortcut
  ```

---

## Features

### Tabs, Windows & Layout
- **Tabs-in-Titlebar & Multi-Window**: Frameless Win11 DWM rounded frame with flicker-free startup, native caption controls, smooth tab/menu/popup animations (`prefers-reduced-motion` aware), tab tear-off drag across windows, live tab hover thumbnail previews, and **Guest Mode**.
- **Horizontal & Vertical Tabs**: Drag-and-drop tab reordering, pinned tabs, audio/mute indicators, **Workspaces (*Spaces*)**, tab search & command palette (`Ctrl+Shift+A` / `Ctrl+K`), **Close duplicate tabs**, and collapsible left sidebar mode.
- **Tab Groups, Side Panel & Customization**: Color-coded collapsible tab groups, **Saved Tab Groups** on the Bookmarks Bar, New Tab wallpaper & per-component color customization, and a Chrome-style **Side Panel** (Reading List, Bookmarks, History with site favicons).
- **Split View & PWA Mode**: Side-by-side resizable split panes (`ColResize` drag divider) and standalone PWA app windows (*"Install page as app…"* / `--app=<url>`).
- **Sleeping Tabs (Memory Saver)**: Automatically releases background WebView2 renderer processes after configurable inactivity with site allowlisting and a live **Task Manager** (`Shift+Esc`).

### Privacy, Passwords & Security
- **Origin-Isolated Internal Pages (`rustchrome://`)**: Strict IPC origin separation in `cmd.rs` — external websites cannot invoke privileged browser commands, and `chrome-extension://` origins are restricted to extension bridge calls and popup auto-sizing only.
- **Threat & Phishing Protection**: Brand-imitation / lookalike domain heuristics, punycode detection, raw IP warnings, insecure HTTP form alerts, **Safety Check** (`rustchrome://settings#sec-safety`), and isolated `rustchrome://warning` interstitials.
- **Privacy Shield (`adblock.rs`, `brave_engine.rs`)**: Brave `adblock-rust` engine + fast host-set filtering, uBlock Origin / EasyList / EasyPrivacy filter lists with manual *Update now* & auto-update toggle, YouTube `##+js` scriptlet injection, `$redirect=` 200 replacements, procedural cosmetic filters (`procedural.js`), **Auto-Hide Cookie & GDPR Banners**, per-site pause toggle, strict third-party tracker blocking, `DNT: 1`, and `Sec-GPC: 1`.
- **Built-in Password Manager & Address Autofill (`passwords.rs`)**: Windows DPAPI encrypted vault (`passwords.vault`), origin-scoped login & address autofill, password audit, and Chrome Passwords CSV import/export.
- **Site Permissions & Per-Site Zoom**: Per-origin controls for Location, Camera, Microphone, Notifications, Clipboard, Motion, JavaScript, Pop-ups, Images, Sound, and persistent per-site zoom map.

### Productivity & Tools
- **Omnibox Calculator & Search**: Instant math evaluator in the omnibox dropdown (`= 24 * 7`, `sqrt(144)`), configurable search engines (Google, Bing, DuckDuckGo, Yahoo, custom `@keyword` site search).
- **Share & Capture**: **Copy Clean Link** (strips `utm_*`, `fbclid`, `gclid`, etc.), **Copy Link to Highlight** (`#:~:text=`), **Visible & Full-Page PNG Screenshot** (saved to Downloads + copied to Clipboard), and local **SVG QR Code** generator.
- **Media, Reading & Translation**: Global Media Controls & Picture-in-Picture (`PiP`), **Mute site**, Reading mode, Page Translate helper, View Page Source (`Ctrl+U`), Find in page (`Ctrl+F` with `Aa` match case), and DevTools (`F12`).

---

## CLI Flags & Internal Pages

### Command-Line Flags
| Flag | Description |
|---|---|
| `--app=<url>` | Launch a website in a minimal standalone PWA app window |
| `--profile=<name>` | Launch directly into a specific profile |
| `--profile-picker` | Open the Startup Profile Picker window |
| `--incognito` | Launch directly in a private Incognito window |
| `--new-window` | Bypass startup profile picker and open a browser window |
| `--create-desktop-shortcut` | Create Desktop and Start Menu shortcuts with the app icon |
| `<url \| file.html>` | Open a URL or local `.html`/`.htm`/`.svg`/`.pdf` file directly |

### Internal Pages (`rustchrome://*`)
| URL | Purpose |
|---|---|
| `rustchrome://newtab` | Customizable New Tab Page with search box & shortcuts |
| `rustchrome://settings` | Appearance, Privacy Shield, DoH, Default Browser, Zoom & Safety Check |
| `rustchrome://passwords` | DPAPI Password Manager, audit & Chrome CSV import/export |
| `rustchrome://extensions` | Extension manager, `.crx`/Web Store installer & toolbar pinning |
| `rustchrome://history` | Browsing history with site favicons (*By date* & collapsible *By group*) + recently closed tabs/groups |
| `rustchrome://bookmarks` | Bookmark manager with folders & Netscape HTML import/export |
| `rustchrome://downloads` | Download manager with progress, safety prompts & file actions |
| `rustchrome://tasks` | Live Task Manager showing WebView2 & subprocess RAM usage |
| `rustchrome://shortcuts` | Interactive keyboard shortcut viewer & custom rebind editor |
| `rustchrome://profile-picker` | Multi-profile switcher & Guest mode launcher |

---

## Shortcuts

> All core keyboard shortcuts can be viewed and rebound at `rustchrome://shortcuts`.

### Keyboard
| Shortcut | Action |
|---|---|
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | New tab / Close tab / Reopen closed tab or group |
| `Ctrl+N` / `Ctrl+Shift+N` | New window / New Incognito window |
| `Ctrl+Shift+A` / `Ctrl+K` | Tab search / Command palette |
| `Ctrl+Tab` / `Ctrl+1`–`9` | Cycle tabs / Jump to tab |
| `Ctrl+L` / `Alt+Enter` | Focus address bar / Open URL in new tab |
| `Ctrl+R` / `Ctrl+Shift+R` | Reload / Hard reload |
| `Alt+Left` / `Alt+Right` | Back / Forward |
| `Ctrl+D` / `Ctrl+Shift+O` / `Ctrl+Shift+B` | Bookmark tab / Bookmark manager / Bookmarks bar |
| `Ctrl+H` / `Ctrl+J` | History / Downloads |
| `Ctrl+F` / `Ctrl+P` / `Ctrl+S` / `Ctrl+U` | Find in page / Print / Save page as… / View page source |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Ctrl+Shift+Del` | Delete browsing data |
| `F11` / `F12` / `Shift+Esc` | Fullscreen / DevTools / Task Manager |

### Mouse
| Action | Behavior |
|---|---|
| **Mouse MB4 / MB5** | Navigate Back / Forward (works on web pages, internal chrome, and sidebar) |
| **Middle-click (MB3)** on Tab | Close tab |
| **Middle-click (MB3)** on Bookmark / Home | Open in new tab |
| **Drag Tab out of Tab Strip** | Tear off tab into a new window or merge into another window |

---

## Architecture

| Module | Responsibility |
|---|---|
| `src/main.rs` | Windows GUI subsystem entry point & CLI launch flag parsing |
| `src/browser.rs` | `winit` event loop, multi-window/split-view/workspace manager, WebView2 hosting, adblock & DoH |
| `src/ui.rs` | Top browser chrome, omnibox, popovers, command palette, and vertical tabs/side panel (`ui_html` / `sidebar_html` / `side_panel_html`) |
| `src/pages.rs` | Isolated `rustchrome://*` HTML pages (New Tab, Settings, Passwords, Extensions, Downloads, History, Bookmarks, Tasks, Shortcuts, Profile Picker, Reader, Error/Warning) |
| `src/cmd.rs` | Typed `Cmd` enum and origin-checked UI/content/extension IPC parsers |
| `src/security.rs` | URL normalization, search templates, omnibox ranking, phishing/threat heuristics, clean link & text fragments |
| `src/extensions.rs` | Chrome extension discovery, CRX2/CRX3 unpacker, manifest/i18n parser, per-extension storage & action bridge |
| `src/passwords.rs` | Windows DPAPI encrypted password vault, address autofill scripts, Chrome CSV import/export |
| `src/win_integration.rs` | Win32 `ITaskbarList3` download progress, Jump List, Default Browser protocol registration & CLI options |
| `src/adblock.rs` | Unified `FilterEngine` routing hosts to fast sets and complex rules to Brave's engine, plus cosmetic/GPC scripts |
| `src/brave_engine.rs` | Brave `adblock-rust` wrapper with uBlock Origin/EasyList/EasyPrivacy, `##+js` scriptlets, `$redirect=`, and procedural filters |
| `src/procedural.js` | In-page procedural cosmetic filter runner (`:has-text`, `:upward`, `:remove`, `:style`) |
| `src/storage.rs` | Atomic per-profile JSON persistence, workspaces, custom shortcuts, history buckets, bookmarks, DoH & session state |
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

---

## Disclaimer

`rust-chrome` is an independent open-source project built on top of Microsoft Edge WebView2 and is not affiliated with or endorsed by Google LLC or Google Chrome.
