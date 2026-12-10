# rust-chrome — Chrome Parity Roadmap

> **Mulai dari sini kalau kamu `agy`:** baca `HANDOFF.md` untuk arsitektur terbaru, command verify 60s, gotchas COM/WebView2, dan ringkasan seluruh slice (**Slice 1–20 ✅ SELESAI**).

Metode: slice per slice. Setiap slice wajib lewat 4 gerbang:
**REA → IMPLEMENT → VERIFY (build+test+clippy+runtime) → CHECKLIST**.
Tidak boleh lanjut slice berikut sebelum checklist slice aktif 100% ✅.

---

## INVENTORY — yang SUDAH ada (jangan dibuat ulang)

| Fitur | Status |
|---|---|
| Multi-tab (create/switch/close, hidden webview) | ✅ |
| Tab context menu: New tab to the right, Reload, Duplicate, Pin/Unpin, Close tab, Close other tabs, Close tabs to the right | ✅ |
| Profil (multi data dir) + Incognito (temp dir, cleared) | ✅ |
| Omnibox: navigate, Google search, security indicator (🔒/⚠/Dangerous) | ✅ |
| Threat heuristics + interstitial (Fake site ahead / Dangerous site) + persisted allowlist | ✅ |
| HTTP warning banner | ✅ |
| Bookmarks (bar + manager sederhana, bookmarks.json) | ✅ |
| History per-profil (history_<profile>.json) | ✅ |
| Settings (theme/home/search_url/adblock/zoom, settings.json) | ✅ |
| Ad-block (host blocklist + cosmetic) | ✅ |
| Zoom 75–150%, find bar, print, fullscreen | ✅ |
| Menu ⋮ (REA-verified labels) | ✅ |
| Shortcuts (Ctrl+T/W/L/R/P/F/H, F11, F12, Ctrl+Shift+Del) | ✅ |
| Clear browsing data | ✅ |
| Help + Shortcuts page | ✅ |

---

## REKONSILIASI (dibaca ulang dari kode, 2026-12-10)
Roadmap awal ditulis dari memori yang usang. Setelah dibaca ulang, beberapa slice TERNYATA SUDAH ADA
di kode (extensions.rs, chrome_sync.rs, downloads, error pages). Slice-slice itu di-mark ulang
di bawah; jangan dikerjakan dua kali.

| Fitur | Bukti di kode | Status |
|---|---|---|
| Downloads lengkap (start/progress/pause/resume/cancel/retry/reveal) | `browser.rs` download handlers + `ICoreWebView2_4` + `LIVE_DOWNLOADS` | ✅ SUDAH ADA |
| Error pages per ERR_* (nama koneksi, SSL, timeout, dsb.) | `attach_tab_audio_and_errors` + `Cmd::NavigationFailed` → `pages.rs` | ✅ SUDAH ADA |
| Tab audio (mute tab, indikator audio) | `TabAudioChanged`, `toggle_webview_mute` | ✅ SUDAH ADA |
| Adblock level subresource (bukan cuma host blocklist) | `attach_subresource_adblock` (`WebResourceRequested`) | ✅ SUDAH ADA |
| Extensions Chrome (install/sync/enable/popup) | `extensions.rs` (21 KB) | ✅ SUDAH ADA |
| Chrome profile link + sync data | `chrome_sync.rs` (12 KB) | ✅ SUDAH ADA |
| Password autosave / autofill toggle | `configure_password_autosave` (Settings4 + Profile6) | ✅ SUDAH ADA |
| Page context menu (native Chromium + item branded Chrome) | `attach_context_menu` | ✅ SLICE 1 BARU |

## SLICES — urutan eksekusi

### SLICE 1 — Page context menu (klik kanan di halaman) ✅ SELESAI
- [x] 1a. REA: extract string menu halaman dari `en-US.pak` (Chrome 160.0.8195.19)
- [x] 1b. Copy persis + accelerator tersimpan di `rea-notes/context-menu.md`
- [x] 1c. **TEMUAN**: content webview TIDAK mematikan menu default → WebView2 sudah merender menu Chromium asli
      (Back/Forward/Reload/Save as/Print/View page source/Inspect/Copy link address/Save image as/Copy image … = paritas penuh)
- [x] 1d. **KOREKSI RENCANA**: menu HTML buatan sendiri akan MENURUNKAN paritas (hilang spelling suggestion, paste native,
      look OS). Jadi: menu native dipertahankan, hanya item branded Chrome yang ditambahkan lewat
      `ICoreWebView2_11::add_ContextMenuRequested` + `ICoreWebView2Environment9::CreateContextMenuItem`
- [x] 1e. Item tambahan: link → `Open link in incognito window` (`Cmd::OpenUrlIncognito`);
      image → `Search image with Google` (lens.google.com/uploadbyurl); selection → `Search Google for "…"`;
      page → `Translate to Indonesian` (translate.google.com/translate?sl=auto&tl=id)
- [x] 1f. Helper URL murni + percent-encoding ketat (`%20`, bukan `+`) di `security.rs`: `lens_url`, `translate_url`, `google_search_url`, `trunc_label`
- [x] 1g. VERIFY: `cargo build --release` 0 warning · `cargo test --release` **33/33** · clippy 0 · runtime alive 8s · binary 2378 KB
- Catatan: incognito di arsitektur single-window = sesi swap (tab lama disimpan, dipulihkan saat keluar incognito).
  Paritas Chrome sejati butuh multi-window → backlog.
- Catatan: bila sudah di sesi incognito, item incognito tetap tampil (tidak berbahaya, buka tab di sesi incognito yang sama).

### SLICE 2 — Omnibox cerdas ✅ SELESAI (2d = backlog)
- [x] 2a. REA: string suggestion (`rea-notes/omnibox.md`): `Switch to this tab`, `Search Google or type a URL`,
      `Remove suggestion` (singular), `Bookmarked`
- [x] 2b. Dropdown sudah ada (search/visit + bookmark + history, max 6). Sekarang: + **open tabs** (`Switch to this tab`,
      klik = `Cmd::Activate`), max **8**, urut grup: nav/search → tab → bookmark → history
- [x] 2c. Ranking ala Chrome (`security::omnibox_rank`): prefix URL (termasuk `www.`/tanpa skema) > word-start di judul >
      substring; highlight `<mark>` di judul+URL; ikon per sumber (🌐 visit, 🔍 search, ⇄ tab, ⭐ bookmark, 🕐 history)
- [ ] 2d. **BACKLOG**: klik kanan di omnibox ("Paste and go", "Paste") — UI strip mematikan `default_context_menus`,
      dan `execCommand('paste')` diblokir Chromium. Butuh izin clipboard-read lewat
      `ICoreWebView2_PermissionRequested` khusus UI webview. Ctrl+V + Enter sudah berfungsi normal.
- [x] 2e. Alt+Enter = open in new tab (`nav_new_tab` → `Cmd::OpenUrlNewTab`)
- [x] 2f. VERIFY: build 0 warning · `cargo test --release` **34/34** (test ranking baru) · clippy 0 · runtime alive 8s · 2380 KB

### SLICE 3 — Error pages + New Tab Page ✅ SELESAI
- [x] 3a. REA error copy (`rea-notes/error-pages.md`): titles + messages verbatim, termasuk
      `<strong>$1</strong> took too long to respond`, `Check if there is a typo in`, `No internet connection`
- [x] 3b. Deteksi navigasi gagal SUDAH ADA (`Cmd::NavigationFailed` → `show_error_page`). Ditambah:
      `error_copy()` classifier → judul/pesan per ERR_* (ala Chrome), `Details` disclosure berisi kode,
      layout baru (sad glyph, pesan dengan host, tombol `Reload`)
- [x] 3c. REA NTP: layout tile Chrome (grid lingkaran, label, klik = nav). String NTP tidak ada di pak
      (server-side), jadi tile dibangun dari perilaku, bukan copy.
- [x] 3d. NTP tiles: `storage::top_sites(history, 8)` — satu tile per host (`www.` digabung), ranking
      visits lalu recency, URL terbaru dipakai; incognito = tanpa tile (privacy); profile kosong = fallback
      netral (Google/YouTube/Gmail/Wikipedia/Tokopedia/Shopee)
- [x] 3e. VERIFY: build 0 warning · `cargo test --release` **36/36** (3 test baru: `top_sites`,
      `error_copy` classifier, error page XSS) · clippy 0 · runtime alive 8s · 2429 KB

### SLICE 4 — Downloads ✅ SELESAI
- [x] 4a. REA: `rea-notes/downloads.md` — 50+ verbatim IDS_DOWNLOAD_* dari en-US.pak 160.0.8195.19
      (parser v5 pak gzip/brotli `rea19.js`–`rea21.js`). MISS dicatat: `Open file`/`Remove from list`/
      `Show all downloads`/`Recent downloads` → string WebUI, pakai padanan verbatim (`Open` 2081, `Clear all` 4564,
      `Search download history` 5693, `Files you download appear here` 5694).
- [x] 4b. Download handler SUDAH ADA (REKONSILIASI): `with_download_started_handler` + `with_download_completed_handler`
      di `build_tab_from_env` (browser.rs), `attach_download_tracker` (LIVE_DOWNLOADS `ICoreWebView2DownloadOperation`,
      BytesReceivedChanged throttle 0.18s), simpan `%USERPROFILE%\Downloads`, `Cmd::DownloadStarted/Progress/Completed`.
- [x] 4c. Bubble + toolbar indicator parity: header `Downloads` [3102], empty `Files you download appear here` [5694],
      per-item `Open`[2081]/`Show in folder`[2075]/`Resume`[2420]/`Pause`[2416]/`Cancel`[491]/`Retry`[2924]/`Paused`[1876],
      `Clear all`[4564], `Downloading…`[3989] \u2026; full-page `Search download history`[5693]/`Clear all`[4564]/
      `Show in folder`[2075]; tooltip aktif `1 download in progress`/`N downloads in progress`[5873], idle `Downloads`[3102];
      tombol `Full page` title `Show full download history in a new tab`[5778].
- [x] 4d. Status bubble kiri-bawah (hover URL): `attach_status_bar` per tab via `ICoreWebView2_12::add_StatusBarTextChanged`
      + `StatusBarTextChangedEventHandler` (webview2-com 0.39.1) → `Cmd::StatusTextChanged { id, text }` →
      `window.showStatus(text)` (`#status-bubble`, `pointer-events:none`, cleared on Activate/UrlChanged active tab).
      `Cmd::StatusTextChanged` = internal-only (tidak diparse dari IPC).
- [x] 4e. VERIFY: build 0 warning · `cargo test --release` **38/38** (2 baru: `downloads_page_uses_chrome_copy`,
      `status_bubble_and_chrome_download_copy_present`) · clippy 0 · runtime alive 8s · 2437 KB

### SLICE 5 — Tab groups + Tab search ✅ SELESAI
- [x] 5a. REA: `rea-notes/tab-groups.md` — verbatim `New group`[8028], `Remove from group`[8029],
      `Ungroup`[8118], `Close group`[8137], `New tab in group`[8097], `Name this group`[8143],
      `Right-click on a tab and select "Add tab to new group"`[7811], `Click the group name to expand or
      collapse it`[7815]; 9 warna (Grey/Blue/Red/Yellow/Green/Pink/Purple/Cyan/Orange) + hex palet Chrome
- [x] 5b. REA tab search: `Search tabs`[405], `Search Tabs`[8065], `Tab search`[8089],
      `Recently closed`[7669], `Open in new tab`[2068]
- [x] 5c. `TabGroup { name, color }` di storage.rs (`sanitize_group_name`, `clamp_group_color`,
      `TAB_GROUP_COLORS`), `Tab.group`, `SessionTab.group` (`serde(default)` → session lama tetap valid).
      Menu tab: `Add tab to new group` / `Move to new group` + daftar grup existing (dot warna + nama) +
      `Remove from group`. Cmd: `GroupNewTab`/`GroupAssign`/`GroupRemoveTab`/`GroupUpdate`/`GroupClose`/
      `NewTabInGroup`/`GroupUngroup`/`TabSearch`
- [x] 5d. Render chip grup sebelum tab pertama (dot warna + nama + jumlah tab), click = collapse/expand
      (grup berisi tab aktif dipaksa terbuka), tab bergrup dapat garis atas warna; chip right-click =
      rename input + 9 swatch + `New tab in group`/`Ungroup`/`Close group`
- [x] 5e. Ctrl+Shift+A → panel tab search (`#tab-search`): filter judul+URL, arrow-key nav, Enter activate,
      section `Recently closed` (klik = reopen, grup ikut dipulihkan); accelerator Win32 `0x41`
      (Ctrl+Shift+A) + keydown UI + `Cmd::Key("tab_search")`
- [x] 5f. VERIFY: build 0 warning · `cargo test --release` **40/40** (2 baru: `group_commands_parse_with_sanitized_fields`,
      `tab_group_names_and_colors_are_bounded`; ui test diperluas) · clippy 0 · runtime alive 9s · 2471 KB

### SLICE 6 — Page info bubble + permissions ✅ SELESAI
- [x] 6a. REA: string page info (`rea-notes/page-info.md`) — `Connection is secure`[33762], `Certificate is valid`[33810], `Certificate information`[33808], `Permissions`[1939], `Location`[1935], `Camera`[1934], `Microphone`[1936], `Notifications`[1937], `Clipboard`[36023], `Motion sensors`[36045], `Allow`[3731], `Block`[3732], `Ask (default)`[3734], `Reset permissions`[3759], `Site settings`[3343], `Cookies and site data`[34012], `View site information`[439], `What's new`[5575], `Your connection to this site is not secure`[33765], `Dangerous`[33517]; MISS dicatat (`Connection is not secure`, `Automatic fullscreen`, `MIDI devices`, `Certificate (invalid)`)
- [x] 6b. Implement: klik `#lock` → bubble `#site-info` (`Connection is secure` + expandable `Certificate is valid` / `Certificate information`, atau warning `Your connection to this site is not secure` / `Dangerous`), `Cookies and site data` (hapus cookie per host lewat `ICoreWebView2CookieManager`), `Site settings` (navigasi `rustchrome://settings#permissions`), `What's new`
- [x] 6c. Implement: model izin per-site (`storage::PermissionState` & `SitePermissions` pada `Settings.permissions` dengan `#[serde(default)]`) + UI state `Ask (default)` / `Allow` / `Block` + `Reset permissions` + penegakan nyata WebView2 lewat `ICoreWebView2::add_PermissionRequested` (`SetSavesInProfile(false)` + `SetState`), `ICoreWebView2Profile4::SetPermissionState`, dan panel `Permissions & Site Settings` di `rustchrome://settings`; `set_perm` / `reset_perms` / `clear_site_data` dipagari `trusted_internal` + diuji negatif di `cmd::tests`
- [x] 6d. VERIFY: `cargo build --release` 0 warning · `cargo clippy --release --all-targets -- -D warnings` 0 warning · `cargo test --release` **41/41** (test baru: `site_permissions_normalize_roundtrip_and_cleanup`, plus perluasan test `cmd.rs`, `pages.rs`, `ui.rs`) · runtime ALIVE 9s · binary 2546.5 KB

### SLICE 7 — History & Bookmark manager Chrome-style ✅ SELESAI
- [x] 7a. REA: string (`rea-notes/history-bookmarks.md`) — `History`[3888], `Bookmarks`[396], `Search history`[5335], `Today`[46912], `Yesterday`[32666], `Previous`[32996], `Next`[3241], `Delete`[2720], `More actions`[498], `Add folder`[2040], `Rename`[2074], `Sort by name`[2076], `Import bookmarks`[2055], `Recently closed`[7669], `Search bookmarks`[2031], `Empty`[50850], `{DAYS}` (`1 day ago` / `# days ago`)[50837]; MISS dicatat (`Clear browsing data`, `Bookmark manager`, `Newest first`, `Oldest first`)
- [x] 7b. History: `HistoryEntry.visited_at` (`#[serde(default)]`) + `history_day_bucket` (`Today` / `Yesterday` / `<n> days ago` / `Earlier`), filter live `Search history`, sort `Newest first` / `Oldest first`, pagination `Previous` / `Next`, `Delete` per item (`history_delete`), `Delete` per hari (`history_delete_day`), dan `Clear browsing data`
- [x] 7c. Bookmark manager: `Bookmark.folder` + `Settings.bookmark_folders` (`#[serde(default)]`), `chrome_sync` impor nama folder Chrome; sidebar folder tree (`Bookmarks`, `Bookmarks bar`, custom folders) + `Add folder`, inline `Rename` folder & item (title + pindah folder), `Delete` folder & item, `Sort by name`, `Search bookmarks`, dan `Import bookmarks` (`trusted_internal` + test negatif di `cmd.rs`)
- [x] 7d. VERIFY lengkap: `cargo build --release` 0 warning · `cargo clippy --release --all-targets -- -D warnings` 0 warning · `cargo test --release` **43/43** (test baru: `history_day_buckets_and_bookmark_folders`, `history_and_bookmarks_pages_render_chrome_manager_controls`, plus perluasan test `chrome_sync.rs` & `cmd.rs`) · runtime ALIVE 9s · binary 2610.5 KB

### SLICE 8 — Settings paritas ✅ SELESAI
- [x] 8a. REA: string settings (`rea-notes/settings.md`) — `On startup`[3109], `Open the new tab page`[3110], `Continue where you left off`[3111], `Open a specific page or set of pages`[3112], `Add a new page`[3115], `Search engine`[3374], `Privacy and security`[3210], `Appearance`[2866], `Theme`[2870], `Show home button`[2883], `Page zoom`[3954], `Zoom`[5529], `Downloads`[3102], `Location`[1935], `Change`[1953], `Reset to default`[2877], `Languages`[3160], `Ask where to save each file before downloading`[3105], `Open certain file types automatically after downloading`[3106], `Show downloads when they're done`[3107]; MISS dicatat (`Open the New Tab page` kapital, `Clear browsing data`)
- [x] 8b. Settings page Chrome-style (sidebar kiri `You & Chrome` / `Appearance` / `Search engine` / `On startup` / `Privacy and security` / `Downloads` / `Languages` + panel kanan + `Show home button` wire ke `#home` toolbar + `Page zoom` selector)
- [x] 8c. On startup: 3 opsi (`storage::StartupMode`: `NewTab | Continue | Specific` dengan `#[serde(default)]` `effective_startup_mode()` kompatibel `restore_session` lama) + kelola `startup_urls` + restore session on exit/start
- [x] 8d. Search engine pilihan: `Google`, `Bing`, `DuckDuckGo`, `Yahoo` + Custom template di Settings maupun quick menu
- [x] 8e. Downloads location picker + Save As + Preferences: `pick_windows_path` (FolderBrowserDialog STA), reset ke default, `Ask where to save each file before downloading` (`pick_save_file_sync` via env var aman tanpa shell interpolation), `Show downloads when they're done` (wire ke `sync_downloads_ui`), plus `Languages` (`Settings.language`)
- [x] 8f. VERIFY lengkap: `cargo build --release` 0 warning · `cargo clippy --release --all-targets -- -D warnings` 0 warning · `cargo test --release` **44/44** (test baru: `startup_mode_and_settings_defaults_backward_compatible`, perluasan `cmd.rs` & `pages.rs`) · runtime ALIVE 9s · binary 2658 KB

### SLICE 9 — Finishing ✅ SELESAI
- [x] 9a. Bug sweep: audit shortcut (`attach_accelerators`, `ui.rs` keydown, `pages.rs::HOTKEY_JS`, `pages.rs::shortcuts_html`, `help_html`) → memperbaiki mismatch `Ctrl+Shift+A` (`tab_search`), `Ctrl+Shift+Del` (`cleardata`), `Alt+Enter`, dan `Esc`, serta memperbaiki `reopen_closed_tab` agar memanggil `sync_ui()` setelah mengembalikan `group`; seluruh menu (`#menu-panel`, tab/group context menu, `#site-info`, context menu halaman) dan interstitial (`warning_html`, `error_html`) diverifikasi konsisten
- [x] 9b. Session restore: open tabs + pinned + `group` + `active_index` + `closed` disimpan saat `save_session()` / exit / perubahan tab dan dipulihkan di `restore_or_start()`, diuji lewat `session_state_persists_tabs_pinned_groups_active_and_closed` & `tab_group_names_and_colors_are_bounded`
- [x] 9c. Final: `cargo build --release` 0 warning · `cargo clippy --release --all-targets -- -D warnings` 0 warning · `cargo test --release` **46/46** · binary `2658 KB` · runtime **ALIVE 60s** (`1m1s`, clean stop)
- [x] 9d. Update ROADMAP ini: seluruh slice aktif (1–9) ✅ (`2d Paste-and-go` tetap di backlog sesuai keputusan awal)

---

## PHASE 2 — Stabilisasi & "Better than Chrome" (Timeline Terurut)

| Urutan | Slice | Fokus | Status |
|---|---|---|---|
| **1** | **SLICE 9.5** | **Core Bug Fix & Baseline Polish** (audit full-scan sebelum fitur baru) | ✅ SELESAI |
| **2** | **SLICE 10** | **Privacy Shield & Filter Engine** ("Better than MV3 Chrome" + de-tracking) | ✅ SELESAI |
| **3** | **SLICE 11** | **Sleeping Tabs & Memory Saver** ("Anti-RAM Hog") | ✅ SELESAI |
| **4** | **SLICE 12** | **Vertical Tabs & Drag-and-Drop Tabs** ("Tab Hoarder UX") | ✅ SELESAI |
| **5** | **SLICE 13** | **Bookmarks Bar, Command Palette & Polish UX** (`Ctrl+Shift+B`, `Ctrl+K`, Paste-and-go, modal `.exe`) | ✅ SELESAI |
| **6** | **SLICE 14** | **Split View & True Multi-Window Architecture** (window registry, Incognito terpisah, Split View aman) | ✅ SELESAI |

---

### SLICE 9.5 — Core Bug Fix & Baseline Polish (Full-Scan Stabilization) ✅
- [x] **9.5a. SPA, Popup, Adblock & Security Fixes:**
  - SPA navigation sync: pasang WebView2 `add_SourceChanged` + `add_HistoryChanged` agar perpindahan URL SPA (`pushState` / `#` di YouTube/GitHub/React) memperbarui omnibox, `canBack`/`canFwd`, `#star`, dan history.
  - Izinkan popup `about:blank` / `""` (`window.open('', ...)`) di `with_new_window_req_handler` untuk OAuth/payment/print preview.
  - Perbaiki `COSMETIC_JS`: hormati `adblock` & `adblock_exceptions` secara dinamis per tab (jangan tetap menyembunyikan elemen saat situs di-pause), + aktifkan/nonaktifkan langsung saat reload.
  - Perbaiki false-positive brand check (`security.rs` untuk brand ≥5 huruf seperti `apple`, `amazon`) agar menggunakan batas kata/label domain, bukan substring sembarangan; sinkronkan `translate_url` & label menu konteks dengan `settings.language`.
  - Perbaiki stabilitas indeks delete History saat entri > 500 (hapus memakai ID/timestamp+URL atau refresh halaman history saat rollover).
- [x] **9.5b. Tab, UI, Extension Popup & Chrome Sync Polish:**
  - Tab Search (`Ctrl+Shift+A`) `Recently closed`: dukung `reopen_closed_at(idx)` agar klik item ke-*N* benar-benar membuka item itu lalu menutup `#tab-search`.
  - `Duplicate` tab menyalin `group` & menyisipkan tepat di sebelah kanan tab asal.
  - `TogglePin`: lepaskan `group` saat di-pin dan saat unpin kembalikan ke posisi tepat setelah tab pinned terakhir (tidak melempar ke ujung kanan dan membelah grup lain).
  - `CloseOthers` & `CloseRight`: bersihkan `self.pending` dan `internal.warnings` untuk tab yang ditutup + `clear_status_text()`.
  - Tombol Reload berubah menjadi **Stop** (`Stop loading this page` [695] / `Stop` [2424]) saat `activeTab.loading === true`.
  - Menu Tab Strip: tambahkan `Close tabs to the left` [8013] melengkapi `Close` [404], `Close other tabs` [8011], `Close tabs to the right` [8012].
  - Tombol ★ / `Ctrl+D` pada halaman yang sudah ter-bookmark membuka popover **Bookmark added / Edit bookmark** ([2010]/[2011]/[2098]: ubah nama, folder, atau remove), bukan no-op.
  - Mode **Fullscreen (`F11`)** sejati (sembunyikan bar `CHROME_H` + tampilkan toast `To exit full screen, press F11` [33029] & tombol `Exit full screen` [5413]).
  - `Cookies and site data -> Clear`: bersihkan juga site storage (`localStorage`/`sessionStorage`/`IndexedDB`/`CacheStorage` origin via script/CDP) + pertahankan status `Cleared` saat render ulang; tambah catatan `(requires restart)` di `Settings -> Languages`.
  - `Find bar` (`Ctrl+F`): tampilkan counter temuan (`1/N`), next/prev bersih, serta bersihkan highlight saat ditutup.
  - Tab strip overflow: tombol scroll kiri/kanan saat tab melebihi lebar `#strip`.
  - Popup ekstensi Chrome (`OpenExtensionPage` untuk `popup_path`): buka sebagai window/overlay popup ringkas atau preserve active tab context agar ekstensi bisa berinteraksi dengan tab aktif.
  - Chrome Sync (`chrome_sync.rs` + `ChromeDataReady`): sinkronkan `startup_mode` & `startup_urls` dari Chrome `Preferences`.
- [x] **9.5c. Baseline Browser Features yang Kelewat (REA Chrome 160 + audit):**
  - Crash recovery (`Aw, Snap!`): pasang `ICoreWebView2::add_ProcessFailed` + halaman recovery chrome-style ([error-pages.md](file:///C:/Users/LENOVO/tmp-proto/rust-chrome/rea-notes/error-pages.md)).
  - `Save page as…` [8383] (`Ctrl+S`): simpan snapshot HTML halaman aktif lewat Windows Save As dialog.
  - `Bookmark all tabs…` [2094] (`Ctrl+Shift+D`): simpan semua tab terbuka di window ke dalam folder bookmark baru.
  - Back/Forward hold/context menu (`Click to go back, hold to see history` [409]/[412]) & Reload context menu (`Normal Reload` [415] / `Hard Reload` [416] / `Empty Cache and Hard Reload` [417]).
  - Manajemen profil lengkap: Rename & Delete profil (`Delete profile` [2642] beserta folder datanya di `profiles/`).
  - Konfirmasi sebelum keluar aplikasi bila masih ada download `InProgress`.
  - Info halaman internal (`rustchrome://*` / `file://`) & ringkasan sertifikat yang lebih jelas di `#site-info`.
- [x] **9.5d. VERIFY lengkap:** `cargo build --release` 0 warning (`2778 KB`) · `cargo clippy --release --all-targets -- -D warnings` 0 warning · `cargo test --release` **47/47** · runtime **ALIVE 9s** (`clean stop`).

### SLICE 10 — Privacy Shield & Filter Engine ("Better than MV3 Chrome") ✅
- [x] 10a. Upgrade `adblock.rs`: matcher `HashSet` ribuan host + subdomain wildcard + import/load filter list lokal (`hosts` / domain list) tanpa membebani UI thread.
- [x] 10b. De-tracking WebView2: nonaktifkan Privacy Sandbox / Ad Topics / attribution args + toggle Global Privacy Control (`Sec-GPC`) / third-party tracker block.
- [x] 10c. Shield Popover (`#ad-badge` click): rincian domain tracker yang diblokir di tab aktif + switch *Shields Up / Down* per situs.
- [x] 10d. VERIFY lengkap (`cargo build --release` 0 warning `2886 KB` · `cargo clippy --release --all-targets -- -D warnings` 0 warning · `cargo test --release` **48/48** · runtime **ALIVE 9s**).

### SLICE 11 — Sleeping Tabs & Memory Saver ("Anti-RAM Hog") ✅
- [x] 11a. Track `last_active_at` per tab + setting timeout tidur (`Off` / `5m` / `15m` / `30m`).
- [x] 11b. Tab hibernation nyata: lepas `WebView` tab menganggur dari RAM while keeping tab state (`url`, `title`, `pinned`, `group`), restore instan saat diklik.
- [x] 11c. Guard: jangan tidurkan tab aktif, `pinned`, atau `audible` + daftar host pengecualian di Settings + panel ringan **Task Manager** (`Shift+Esc` [5379]) status tab/ekstensi.
- [x] 11d. VERIFY lengkap (`cargo build --release` 0 warning `2929 KB` · `cargo clippy --release --all-targets -- -D warnings` 0 warning · `cargo test --release` **49/49** · runtime **ALIVE 9s**).

### SLICE 12 — Vertical Tabs & Drag-and-Drop Tabs ("Tab Hoarder UX") ✅
- [x] 12a. Layout toggle Horizontal vs Vertical sidebar (`layout()` inset kiri, `sidebar` WebView `NAV_H` 46px + 244px/56px sidebar) + collapse/expand animasi halus (`160ms` transisi CSS + guard timer `SidebarAnimDone`) + Tab Group vertikal & pinned strip.
- [x] 12b. Drag-and-drop tab pointer-based di horizontal `#strip` maupun vertical `#vstrip`/`#vs-pins` (`reorder_tab` menghormati batas pinned) + drag masuk/keluar Tab Group & context menu sidebar (`openTabMenuAt`/`openGroupMenuAt`).
- [x] 12c. VERIFY lengkap (`cargo build --release` · `cargo clippy --release --all-targets -- -D warnings` · `cargo test --release` **50/50** · runtime smoke 9s).

### SLICE 13 — Bookmarks Bar, Command Palette & Backlog Polish ✅
- [x] 13a. Bookmarks Bar opsional (`Ctrl+Shift+B`, `Show bookmarks bar`, `BM_BAR_H = 32px` di `#bmbar`) + Import/Export `bookmarks.html` Netscape (`export_netscape_bookmarks_html`/`parse_netscape_bookmarks_html`) + NTP tile dismiss (`×` via `dismissed_top_sites` & `top_sites_filtered`).
- [x] 13b. Command Palette (`Ctrl+K`) di atas `#tab-search` + `Open in reading mode` (`rustchrome://reader`) & `Create QR Code for this page` (`src/qr.rs` SVG lokal + Download SVG).
- [x] 13c. Backlog 2d `Paste and go`: izin `COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ` khusus UI webview + Win32 `CF_UNICODETEXT` fallback (`read_clipboard_text_win32`) + context menu `#omni-menu` klik kanan di omnibox.
- [x] 13d. Download safety modal confirmation (`#dl-danger-modal` `Keep anyway` / `Discard file` untuk `.exe`/skrip berisiko + `danger_kept`).
- [x] 13e. VERIFY lengkap (`cargo build --release` · `cargo clippy --release --all-targets -- -D warnings` · `cargo test --release` **52/52** · runtime smoke 9s).

### SLICE 14 — Split View & True Multi-Window Architecture ✅
- [x] 14a. Refactor Window Registry (`BrowserWindow` di `src/browser.rs`, `Cmd::ForWindow`) untuk multi-window sejati (`NewWindow` `Ctrl+N`, Incognito terpisah via `incognito_ctx`, `MoveTabToNewWindow`, & `MoveGroupToNewWindow` dengan `TabSeed`).
- [x] 14b. Side-by-Side Split View (`split_tab`, `split_ratio`, 2 WebView berdampingan + badge `◫`, `#split-btn`, `SplitWithTab`, `SplitNewTab`, `SplitSwap`, `SplitClose`, `SetSplitRatio`) dengan menu `#tab-menu` & `#menu-panel` / Command Palette terpisah yang menjaga *Open link in new window* / *Move tab to new window* tetap utuh.
- [x] 14c. VERIFY lengkap (`cargo build --release` **3350 KB** · `cargo clippy --release --all-targets -- -D warnings` **0 warning** · `cargo test --release` **52/52** · gate runtime 60s `ALIVE_60S=True`).

---

## PHASE 3 — 1:1 Chrome 160 Visual & UX Parity

| Urutan | Slice | Fokus | Status |
|---|---|---|---|
| **1** | **SLICE 15** | **Chrome Material UI, SVG Icons, Favicon & Titlebar Blend** (ikon Material SVG, favicon nyata + throbber, curved tabs, avatar toolbar, `Ctrl+1..9`, DWM blend) | ✅ SELESAI |
| **2** | **SLICE 16** | **Menu `⋮` 1:1 Submenu, Delete Browsing Data Dialog & Downloads Ring** (menu ramping ber-submenu ala Chrome 160, modal Clear Data bertimed, progress ring) | ✅ SELESAI |
| **3** | **SLICE 17** | **New Tab Page 1:1, Bookmarks Bar Folder/Context Menu & Customize Chrome Drawer** (NTP pill search + Add shortcut, folder dropdown di `#bmbar`, side drawer tema) | ✅ SELESAI |

### SLICE 15 — Chrome Material Refresh UI, SVG Icons, Favicon & Tab Strip Polish ✅
- [x] 15a. Ganti seluruh ikon toolbar/tab/sidebar/omnibox dari emoji/Unicode ke vector SVG Chrome Material (`ui.rs`: `#tab-search-btn` di strip kiri, tune icon di `#lock`, `#zoom-pill`, `#profile-btn` + `#profile-pop`, `#star` SVG, `#menu` SVG, serta memindahkan DevTools ke `#menu-panel`).
- [x] 15b. Tab Strip 1:1 Chrome: favicon tab nyata via `ICoreWebView2_15::add_FaviconChanged` + `sanitize_favicon_uri` (`browser.rs`), animasi loading `.throbber` / `.vspin`, sudut melengkung tab aktif + pemisah tab non-aktif, middle-click tutup tab (termasuk pinned), serta shortcut `Ctrl+1`–`9` (`tab_1`..`tab_9` di `browser.rs`, `cmd.rs`, `ui.rs`, `pages.rs`).
- [x] 15c. Blend native titlebar Windows 11 (`apply_titlebar_blend` memakai `DwmSetWindowAttribute` `DWMWA_CAPTION_COLOR` / `DWMWA_TEXT_COLOR` / `DWMWA_USE_IMMERSIVE_DARK_MODE` di `browser.rs` + `strip_colorref`/`fg_colorref` di `theme.rs`).
- [x] 15d. VERIFY lengkap (`cargo build --release` **3374 KB** · `cargo clippy --release --all-targets -- -D warnings` **0 warning** · `cargo test --release` **52/52** · gate runtime 60s `ALIVE_60S=True`).

### SLICE 16 — Menu `⋮` 1:1 Submenu, Delete Browsing Data Dialog & Downloads Ring ✅
- [x] 16a. Rombak `#menu-panel` (`280px`) dengan submenu melayang `#menu-sub` berlabel Chrome 160 REA (`Bookmarks and lists ›`, `History ›` + Recently closed, `Extensions ›`, `Find and edit ›`, `Cast, save, and share ›`, `More tools ›`, `Help ›`, baris `Zoom`) + `Move tab to another window` (`Cmd::MoveTabToWindow`) di `#tab-menu` dan catatan REA di [menu-clear-ntp.md](file:///C:/Users/LENOVO/tmp-proto/rust-chrome/rea-notes/menu-clear-ntp.md).
- [x] 16b. Dialog modal *Delete browsing data* (`#clear-modal`, `Time range` `Last hour`/`Last 24 hours`/`Last 7 days`/`Last 4 weeks`/`All time` + checkboxes `Browsing history`/`Cookies and other site data`/`Cached images and files`) terhubung ke `ICoreWebView2Profile2::ClearBrowsingDataInTimeRange` / `ClearBrowsingData` & `prune_history_for_range`, plus progress ring SVG (`dlRingSvg`, `dlProgress`) di tombol Downloads.
- [x] 16c. VERIFY lengkap (`cargo build --release` **3446 KB** · `cargo clippy --release --all-targets -- -D warnings` **0 warning** · `cargo test --release` **52/52** · gate runtime 60s `ALIVE_60S=True` pada profil terisolasi).

### SLICE 17 — New Tab Page 1:1, Bookmarks Bar Folder/Context Menu & Customize Chrome Drawer ✅
- [x] 17a. Upgrade `rustchrome://newtab` (`start_html`, header `Gmail | Images`, logo warna Google-style, kapsul pencarian, grid 5 kolom dengan tile menu `⋮` *Edit shortcut* / *Remove*, modal *Add shortcut* (`NtpShortcut` / `NtpSaveShortcut` / `NtpRemoveShortcut` / `NtpRestoreShortcuts`), serta drawer `Customize Chrome` lengkap dengan toggle Bookmarks bar / Home button / Vertical tabs & *Restore default shortcuts*).
- [x] 17b. Folder dropdown (`#bm-folder-drop`), context menu (`#bm-menu`: *Open in new tab/window/Incognito window*, *Edit…*, *Delete*, *Open all*, *Open all in new window* via `OpenUrlsNewWindow`, *Rename…*, *Add page…* via `BookmarkAddEntry`, *Add folder…*, *Show bookmarks bar*), dan popover `#bm-edit-pop` di `#bmbar`.
- [x] 17c. VERIFY lengkap (`cargo build --release` **3446 KB** · `cargo clippy --release --all-targets -- -D warnings` **0 warning** · `cargo test --release` **52/52** · gate runtime 60s `ALIVE_60S=True` pada profil terisolasi).

---

## PHASE 4 — Extension Onboarding, CRX Installer, Host Bridge & Mouse Shortcuts

| Urutan | Slice | Fokus | Status |
|---|---|---|---|
| **1** | **SLICE 18** | **Installer `.crx` / Chrome Web Store URL & Onboarding Ekstensi** (unpack CRX2/CRX3, install lewat URL/ID Web Store, tag dampak RAM) | ✅ SELESAI |
| **2** | **SLICE 19** | **Chrome Extension Host Bridge (`chrome.*` Auto-Shim, Opsi 1)** (`chrome.tabs`/`cookies`/`windows`/`captureVisibleTab` IPC bridge + trigger `action`) | ✅ SELESAI |
| **3** | **SLICE 20** | **Mouse Shortcuts (`MB3` Middle-Click & `MB4`/`MB5` Back/Forward Navigation)** (navigasi mouse di konten, UI, sidebar & `rustchrome://`) | ✅ SELESAI |

### SLICE 18 — Installer `.crx` / Chrome Web Store URL & Onboarding Ekstensi ✅
- [x] **18a.** Parser arsip **`.crx` (CRX2/CRX3)** di `extensions.rs` + picker `.crx / .zip` & auto-unpack di `Cmd::InstallExtension`.
- [x] **18b.** Installer lewat **URL / 32-char Extension ID Chrome Web Store** di `rustchrome://extensions` (`parse_chrome_store_extension_id`, download `.crx` resmi Google update, verifikasi ZIP/manifest, stage permanen ke `profiles/<name>/extensions/store-<id>` lalu daftar via `AddBrowserExtension`).
- [x] **18c.** Penanda **dampak RAM** (`All sites` / `Background` / `Light`) + tombol quick toggle *"Pause heavy extensions"* di `rustchrome://extensions`.
- [x] **18d.** VERIFY lengkap (`cargo build --release` **3495 KB** · `cargo clippy --release --all-targets -- -D warnings` **0 warning** · `cargo test --release` **54/54** · smoke test runtime 60s `ALIVE_60S=True` dengan `ram_impact: "all_sites"`).

### SLICE 19 — Chrome Extension Host Bridge (`chrome.*` Auto-Shim, Opsi 1) ✅
- [x] **19a.** Host IPC bridge khusus origin `chrome-extension://` di `cmd.rs` & `browser.rs` (`trusted_extension_id`, `Cmd::ExtBridgeRequest` / `ExtBridgeReply`, hanya profil normal & ekstensi aktif).
- [x] **19b.** Auto-shim `chrome.*` pada halaman `chrome-extension://` & hook service worker (`EXT_BRIDGE_JS`: `chrome.tabs` query/get/getCurrent/create/update/reload/remove/captureVisibleTab, `chrome.windows` getCurrent/getLastFocused/getAll, `chrome.cookies` getAll/get/set/remove via `ICoreWebView2CookieManager` & `CapturePreview`).
- [x] **19c.** Trigger manual **Run action** (`Cmd::RunExtensionAction`, `ensure_staged_action_hook`, `rc_sw_shim.js`, `rc_action_runner.html`) untuk ekstensi *Background / action-only* tanpa popup di UI dropdown & `rustchrome://extensions`.
- [x] **19d.** VERIFY lengkap (`cargo build --release` **3646 KB** · `cargo clippy --release --all-targets -- -D warnings` **0 warning** · `cargo test --release` **55/55** · smoke test runtime 60s `ALIVE_60S=True`, `HAS_HOOK=True`).

### SLICE 20 — Mouse Shortcuts (`MB3` Middle-Click & `MB4`/`MB5` Back/Forward) ✅
- [x] **20a.** Tangkap tombol mouse **Back / Forward (`MB4` / `MB5`, `XButton1`/`XButton2`, `VK_BROWSER_BACK` `0xA6` / `VK_BROWSER_FORWARD` `0xA7`)** di `WindowEvent::MouseInput`, `attach_accelerators`, `ui.rs` (`ui_html` & `sidebar_html`), serta `attach_tab_internal_nav_guard` (`COREWEBVIEW2_NAVIGATION_KIND_BACK_OR_FORWARD`) agar kembali ke `rustchrome://*` tidak diblokir.
- [x] **20b.** Lengkapi **MB3 (Middle-click)** di UI (`#home` buka Home di tab baru, `#bm-folder-drop` buka bookmark folder item di tab baru) melengkapi close tab & bookmark bar, plus dokumentasikan di `rustchrome://shortcuts`.
- [x] **20c.** VERIFY lengkap (`cargo build --release` **3656 KB** · `cargo clippy --release --all-targets -- -D warnings` **0 warning** · `cargo test --release` **55/55** · smoke test runtime 60s `ALIVE_60S=True`).

---

## OUT OF SCOPE (butuh engine Chromium penuh — jangan buang waktu)
chrome://flags, Safe Browsing realtime network, Google cloud sync akun Google,
nativeMessaging desktop binary bridge penuh, cast, translate backend.

## ATURAN ANTI-LEWAT
1. Slice aktif SATU saja. Selesai semua checkbox → baru slice berikut.
2. Setiap implement wajib diikuti VERIFY pada sesi yang sama.
3. Temuan REA baru yang tidak masuk slice aktif → catat di `rea-notes/backlog.md`, jangan kerjakan sekarang.
4. Kalau checkbox tidak bisa dikerjakan (API wry gak ada), tandai ⛔ + tulis alasannya — jangan dihapus.
