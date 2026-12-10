# HANDOFF — rust-chrome (untuk `agy`)

Diperbarui: 2026-12-10. Seluruh **Slice 1–20** di `ROADMAP.md` sudah berstatus **✅ SELESAI** (Phase 1–4).

---

## 1. STATE SAAT INI (terverifikasi dari repo)

| Item | Nilai |
|---|---|
| Repo | `C:\Users\LENOVO\tmp-proto\rust-chrome` |
| Build | `cargo build --release` -> **0 warning** |
| Clippy | `cargo clippy --release --all-targets -- -D warnings` -> **0 warning** |
| Test | `cargo test --release` -> **55/55 pass** |
| Runtime 60s | `ALIVE_60S=True` (profil terisolasi `target\release\rust-chrome.exe`) |
| Binary | `target\release\rust-chrome.exe` **3655.5 KB** (`3743232` bytes) |
| Slices selesai | **1 – 20** (semua slice aktif di `ROADMAP.md` selesai) |

Perintah verify standar (PowerShell, workdir = repo, disarankan pakai temp `LOCALAPPDATA` supaya tidak bentrok jika ada instance lain yang sedang berjalan):

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build --release
cargo clippy --release --all-targets -- -D warnings
cargo test --release

$tmpLocal = Join-Path $env:TEMP ("rc-verify-" + [guid]::NewGuid().ToString("N").Substring(0,8))
New-Item -ItemType Directory -Path $tmpLocal -Force | Out-Null
$oldLocal = $env:LOCALAPPDATA; $env:LOCALAPPDATA = $tmpLocal
$p = Start-Process -FilePath ".\target\release\rust-chrome.exe" -PassThru
$env:LOCALAPPDATA = $oldLocal
Start-Sleep -Seconds 60
if (-not $p.HasExited) { "ALIVE_60S=True"; Stop-Process -Id $p.Id -Force } else { "EXITED $($p.ExitCode)" }
Start-Sleep -Milliseconds 300
Remove-Item -Recurse -Force $tmpLocal -ErrorAction SilentlyContinue
```

> Catatan: `rg` tidak terpasang di mesin ini; gunakan `Select-String`.

---

## 2. ARSITEKTUR & MODUL (`src\*.rs`)

| File | Ukuran | Peran Utama |
|---|---|---|
| `src/browser.rs` | 386.6 KB | Event loop `winit`, registry multi-window (`BrowserWindow`), split view, WebView2 tabs/UI/sidebar/ext_popup, adblock WebResourceRequested, CookieManager & CapturePreview bridge, sleeping tabs, mouse & keyboard accelerators |
| `src/ui.rs` | 167.1 KB | Toolbar/tab strip/omnibox (`ui_html`) + vertical tabs sidebar (`sidebar_html`), SVG Material Chrome 160, `#menu-panel` + `#menu-sub`, `#clear-modal`, `#bm-folder-drop`/`#bm-menu`, mouse MB3/MB4/MB5 |
| `src/pages.rs` | 162.0 KB | Halaman internal `rustchrome://*` (NTP 5-kolom + Customize Chrome drawer, Settings, History, Bookmarks, Downloads, Extensions, Tasks, Shortcuts, Help, Reader, Error & Warning interstitial) |
| `src/cmd.rs` | 49.3 KB | Enum `Cmd`, parser UI & content IPC (`parse_ui_cmd`, `parse_content_cmd`, `dispatch_ext_popup`, `trusted_extension_id`) |
| `src/storage.rs` | 46.4 KB | Persistensi profil JSON atomik, tab groups, top sites, sleeping guards, Netscape bookmarks HTML, filter lists |
| `src/extensions.rs` | 34.8 KB | Chrome profile/extension discovery, staging copy, CRX2/CRX3 ZIP payload extractor, Web Store URL/ID parser, manifest + `__MSG_` + `side_panel` fallback + BOM strip, `ram_impact`, `ensure_staged_action_hook` |
| `src/security.rs` | 21.5 KB | URL normalization, omnibox ranking, threat heuristics, strict URL/scheme sanitizers, `encode_query` |
| `src/qr.rs` | 16.6 KB | Generator QR Code SVG lokal |
| `src/chrome_sync.rs` | 14.7 KB | Import bookmarks, startup pages, theme colors, search engine, & settings dari Chrome |
| `src/adblock.rs` | 12.0 KB | `FilterEngine` host + ABP parser, `COSMETIC_JS`, `GPC_JS` |
| `src/theme.rs` | 11.3 KB | `ThemePalette` (light/dark/incognito, preset & custom hex) + RGB/COLORREF helper titlebar DWM |
| `src/main.rs` | 0.2 KB | Entry point |

### Prinsip Teknis Penting
- **Multi-window & Split View**: `BrowserWindow` mengelola `tabs`, `active`, `split_tab`, `split_ratio`, `ui`, `sidebar`, `ext_popup`, dan `ext_action_runner` per window (`Cmd::ForWindow`). Incognito memakai `incognito_ctx` terpisah.
- **Isolasi IPC (`cmd.rs`)**:
  - `trusted_internal` (`https://rustchrome.localhost`) -> boleh memanggil perintah `rustchrome://`.
  - `trusted_extension_id(source_uri)` (`chrome-extension://<id>/`) -> **hanya** boleh memanggil `ext_bridge` (`Cmd::ExtBridgeRequest`), **tidak** bisa memanggil perintah `rustchrome://` seperti `settings` atau `ext_install`.
  - Origin web publik (`http://`/`https://`) ditolak dari seluruh IPC istimewa.
- **Konsistensi Environment WebView2**: semua `WebView` yang berbagi `WebContext` profil (`build_tab_from_env`, `Cmd::OpenExtensionPage`, `Cmd::RunExtensionAction`) wajib memakai `.with_https_scheme(true)` dan `browser_additional_args(env_hw_accel, &env_language)` yang identik agar `CreateCoreWebView2EnvironmentWithOptions` tidak gagal `ERROR_INVALID_STATE` (`0x8007139f`).
- **Z-order Child HWND**: `BrowserWindow::raise_ui` menjaga urutan `sidebar` -> `ui` -> `ext_popup` di `HWND_TOP`.
- **Navigasi Internal (`rustchrome://*`)**: di Windows dijaga oleh `attach_tab_internal_nav_guard` (`ICoreWebView2NavigationStartingEventArgs3::NavigationKind`), yang memblokir redirect/link dokumen baru dari situs web luar tetapi mengizinkan navigasi `BackOrForward` / `Reload` (seperti tombol mouse MB4/MB5 kembali ke `rustchrome://newtab`).
- **Context Menu Konten**: webview konten mempertahankan menu native Chromium + item tambahan via `attach_context_menu`.
- **Clippy Strict**: `-D warnings` aktif; gunakan let-chain dan hindari argumen fungsi berlebih (>7 parameter).

### Deps (`Cargo.toml`)
`wry 0.58.2` (`devtools`), `winit 0.30.13`, `webview2-com 0.39`, `windows 0.62` (`Win32_Foundation`, `Win32_Graphics_Dwm`, `Win32_System_Com`, `Win32_System_Com_StructuredStorage`, `Win32_System_DataExchange`, `Win32_System_Memory`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_UI_WindowsAndMessaging`), `windows-core 0.62`, `serde`, `serde_json 1.0.157`, `url 2.5`.

---

## 3. RINGKASAN SLICE YANG SELESAI (`SLICE 1` – `SLICE 20`)

- **Phase 1 (`Slice 1–9.5`)**: Context menu native + Chrome actions (`rea-notes/context-menu.md`), omnibox ranking + open tabs + `Alt+Enter`, error pages & NTP tiles, downloads + `#status-bubble`, tab groups + `Ctrl+Shift+A`, page info + `PermissionRequested`, history grouped-by-day + bookmark folders, Settings multi-panel + Save As + Startup pages, plus tab/nav polish, crash recovery `Aw, Snap!`, `Ctrl+S`, `Ctrl+Shift+D`, profil management, & `chrome_sync`.
- **Phase 2 (`Slice 10–14`)**: Privacy Shield (`adblock.rs` ABP/hosts + `Sec-GPC` + per-site shields popover), Sleeping Tabs (`last_active_at` hibernation + `Shift+Esc` Task Manager), Vertical Tabs + pointer DnD, Bookmarks Bar + Command Palette (`Ctrl+K`) + Reading Mode + QR Code + `Paste and go` + Download danger modal, serta True Multi-Window & Split View (`BrowserWindow` + `split_tab`).
- **Phase 3 (`Slice 15–17`)**: Chrome 160 Material SVG icons + tab favicon (`ICoreWebView2_15`) + throbber + `Ctrl+1..9` + Win11 DWM titlebar blend, Menu `⋮` submenu melayang + modal *Delete browsing data* + Downloads SVG ring, NTP 1:1 dengan *Add shortcut* & drawer *Customize Chrome*, serta `#bmbar` folder dropdown & context menu (`rea-notes/menu-clear-ntp.md`).
- **Phase 4 (`Slice 18–20`)**:
  - **Slice 18**: Unpacker `.crx` (CRX2/CRX3), installer Chrome Web Store URL / ID di `rustchrome://extensions`, tag `ram_impact` (`all_sites`/`background`/`light`) + tombol pause ekstensi high-RAM, fix popup WebView2 (`browser_additional_args`, `raise_ui` Z-order, adblock bypass `chrome-extension://`, BOM strip & `side_panel` fallback).
  - **Slice 19**: Host bridge `chrome-extension://` (`EXT_BRIDGE_JS` + `Cmd::ExtBridgeRequest`/`ExtBridgeReply`) untuk `chrome.tabs` (termasuk `captureVisibleTab` via `CapturePreview`), `chrome.windows`, dan `chrome.cookies` (via `ICoreWebView2CookieManager`), plus `ensure_staged_action_hook` & tombol **Run action** untuk ekstensi *action-only*.
  - **Slice 20**: Mouse shortcuts lengkap — **MB4/MB5** (`WindowEvent::MouseInput`, `VK_BROWSER_BACK`/`FORWARD`, global UI & sidebar `mousedown`, serta `attach_tab_internal_nav_guard` agar history back ke `rustchrome://*` lolos) dan **MB3** middle-click pada tab, bookmark bar, folder dropdown, dan `#home`.

---

## 4. REA TOOLKIT (`en-US.pak` Chrome `160.0.8195.19`)

Lokasi pak: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak`.
Catatan ekstraksi tersimpan lengkap di `rea-notes/`:
`chrome-parity-gaps.md`, `context-menu.md`, `ctx-strings.json`, `downloads.md`, `error-pages.md`, `history-bookmarks.md`, `menu-clear-ntp.md`, `omnibox.md`, `page-info.md`, `settings.md`, `tab-groups.md`.

Aturan REA:
1. Cari exact match di `en-US.pak` (v5 header + per-entry gzip/brotli/raw) dulu, lalu substring bila MISS; catat MISS di `rea-notes/<topik>.md`.
2. Gunakan `\u2026` (`…`) untuk elipsis UI, bukan `...`.

---

## 5. GOTCHAS — WAJIB DIPERHATIKAN SEBELUM UBAH KODE

1. **Clippy `-D warnings`** wajib bersih 0 warning.
2. Setiap `Cmd` baru: tambah di `cmd.rs` enum + parser + handler `browser.rs`, serta pertahankan guard `trusted_internal` vs `trusted_extension_id` beserta unit test negatifnya di `cmd.rs`.
3. Semua WebView pada `WebContext` profil normal/incognito wajib memiliki argumen `with_additional_browser_args` dan `with_https_scheme(true)` yang sama persis (`env_hw_accel`, `env_language`).
4. Handler COM Windows wajib ber-atribut `#[cfg(target_os = "windows")]` pada definisi dan pemanggilannya.
5. Jangan mematikan `with_default_context_menus` pada webview konten (itu memberi menu Chromium native penuh).
6. `attach_subresource_adblock` memindahkan `env.proxy`; taruh handler baru yang butuh `env.proxy` sebelumnya.
7. Jangan ubah folder ekstensi Chrome asli pengguna; semua patch (seperti `ensure_staged_action_hook`) hanya boleh menyentuh salinan di `profiles/<nama>/extensions/`.
