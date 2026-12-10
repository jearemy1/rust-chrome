# HANDOFF — rust-chrome (untuk `agy`)

Ditulis: 2026-12-10. Sesi ini menyelesaikan **Slice 3, 4, 5** dari `ROADMAP.md`.
Sisa: **Slice 6, 7, 8, 9**.

---

## 1. STATE SAAT INI (verified, bukan klaim)

| Item | Nilai |
|---|---|
| Repo | `C:\Users\LENOVO\tmp-proto\rust-chrome` |
| Build | `cargo build --release` → **0 warning** |
| Test | `cargo test --release` → **40/40 pass** |
| Clippy | `cargo clippy --release --all-targets` → **0 warning** |
| Runtime | alive 9s, exit bersih (di-stop manual) |
| Binary | `target\release\rust-chrome.exe` **2471.0 KB** |
| Slices selesai | 1, 2, 3, 4, 5 (dari 9) |

Perintah verify (PowerShell, workdir = repo):

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build --release
cargo test --release
cargo clippy --release --all-targets
$p = Start-Process -FilePath ".\target\release\rust-chrome.exe" -PassThru
Start-Sleep -Seconds 9
if (-not $p.HasExited) { "ALIVE"; Stop-Process -Id $p.Id -Force } else { "EXITED $($p.ExitCode)" }
```

`rg` TIDAK terpasang di mesin ini. Pakai `Select-String` atau tool `grep`.

---

## 2. ARSITEKTUR — fakta yang mengatur semua slice

- `main.rs` 14 baris. Modul: `browser.rs` (~170 KB), `pages.rs` (~90 KB), `ui.rs` (~48 KB),
  `cmd.rs`, `security.rs`, `storage.rs`, `extensions.rs`, `chrome_sync.rs`, `theme.rs`, `adblock.rs`.
- **Dua webview**: UI strip (HTML di `ui.rs::ui_html()`, tinggi 84px `CHROME_H`) + satu webview
  konten per tab (hidden, `set_visible` per tab aktif).
- Komunikasi: JS `window.ipc.postMessage(JSON)` → `cmd.rs::parse_ui_cmd` / `parse_content_cmd`.
  **`parse_content_cmd` menolak semua perintah privileged dari origin tak tepercaya**
  (`cfg!(windows) && !trusted_internal` → `None`). Test `untrusted_web_origin_cannot_invoke_privileged_ipc`
  mengunci aturan ini — jangan dilonggarkan.
- Content webview **mempertahankan context menu Chromium native** (`with_default_context_menus`
  tidak pernah di-set false). UI strip mematikannya (`browser.rs` ~1504) + deny popup (~1497).
- Incognito = **session swap** (`open_incognito` / `leave_incognito`), bukan window kedua.
  Session normal disimpan lalu dipulihkan. Multi-window incognito = backlog.
- Installer COM per tab dipasang di `build_tab_from_env` (~3067-3090). Urutan penting:
  `attach_subresource_adblock` **mengonsumsi** `env.proxy` (move), jadi harus terakhir.
- Semua handler COM Windows di-gate `#[cfg(target_os = "windows")]`.
- Clippy strict: `-D warnings` efektif → pakai let-chains (`if let ... && let ...`) supaya
  `collapsible_if` tidak muncul.

### Deps (jangan naikkan tanpa alasan)
`wry 0.58.2` (feature `devtools`), `winit 0.30.13`, `webview2-com 0.39`, `webview2-com-sys 0.39.1`,
`windows 0.62`, `windows-core 0.62`, `serde`, `serde_json 1.0.157`, `url 2.5`.

---

## 3. REA TOOLKIT — cara ambil string Chrome (INI YANG PALING MAHAL)

Chrome terpasang: **`160.0.8195.19`**
`C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak`

### Parser pak v5 yang TERBUKTI JALAN

Header: `u32 version(=5)`, `u32 encoding(=1)`, `u16 resource_count`, `u16 alias_count`,
lalu entry 6 byte: `u16 id` + `u32 offset`. Payload per-entry bisa **gzip** (`1f 8b`),
**brotli**, atau raw. **JANGAN** coba brotli-decompress seluruh file — gagal.

Simpan sebagai `rea-pak.js`, jalankan `node rea-pak.js "C:\...\en-US.pak" "search tabs"`:

```js
const fs=require("fs"), zlib=require("zlib");
function loadPak(p){
  const b=fs.readFileSync(p);
  const rc=b.readUInt16LE(8);
  const offs=[],ids=[];
  for(let i=0;i<rc;i++){ ids.push(b.readUInt16LE(12+i*6)); offs.push(b.readUInt32LE(12+i*6+2)); }
  const out=[];
  for(let i=0;i<rc;i++){
    const s0=offs[i], s1=(i+1<rc)?offs[i+1]:b.length;
    if(s1<=s0) continue;
    const d=b.subarray(s0,s1);
    let t=null;
    if(d[0]===0x1f&&d[1]===0x8b){ try{ t=zlib.gunzipSync(d).toString("utf8"); }catch(e){} }
    if(t===null){ try{ t=zlib.brotliDecompressSync(d).toString("utf8"); }catch(e){} }
    if(t===null){ try{ t=zlib.inflateRawSync(d).toString("utf8"); }catch(e){} }
    if(t===null){ t=d.toString("utf8"); }
    out.push({id:ids[i], t});
  }
  return out;
}
const [,,pak,q]=process.argv;
const entries=loadPak(pak);
console.log("entries",entries.length);
if(q){
  for(const e of entries){
    if(e.t.toLowerCase().includes(q.toLowerCase()) && e.t.length<400)
      console.log("["+e.id+"] "+JSON.stringify(e.t));
  }
}
```

### Aturan REA yang sudah dipelajari
1. **Cari exact match dulu** (`e.t.trim()===label`), bukan substring — substring bikin noise.
2. Kalau MISS: string itu milik **WebUI** (`downloads.js`, `tab_search.js`, `history.js`), ada di
   `resources.pak` sebagai bundle gzip — bisa dicari tapi mahal. Kebanyakan label WebUI yang
   kita butuh TIDAK ada di locale pak; pakai padanan verbatim terdekat dan **catat MISS-nya**.
3. Selalu tulis hasil ke `rea-notes/<topik>.md` dengan tabel `ID | Verbatim | Dipakai untuk`,
   plus section **MISS** yang eksplisit. Ini yang membuat slice bisa diaudit.
4. Jangan pakai `...` (tiga titik ASCII) untuk elipsis UI — pakai `\u2026` (`…`), sama seperti Chrome.

---

## 4. YANG DIKERJAKAN SESI INI (detail teknis)

### SLICE 3 — Error pages + NTP ✅
- `pages::error_copy(url, reason) -> ErrorCopy { title, message, code }` — klasifikasi copy Chrome verbatim:
  `This site can’t be reached`, `This page isn’t working`, `No internet connection`,
  `Your connection is not private` (+ kalimat "Attackers might be trying to steal your information from …"),
  `<strong>{host}</strong> took too long to respond.` / `refused to connect.` /
  `’s server IP address could not be found. Check if there is a typo in …`, `The connection was reset.`
- `error_html` ditulis ulang: glyph sedih, judul, pesan (host `<strong>`), chip URL, `Reload` +
  `Back to New Tab`, `<details>` "Details" berisi kode `ERR_*`.
- `storage::TopSite` + `top_sites(history, max)` — satu tile per host (`www.` digabung), ranking
  visits lalu recency, URL terbaru, skip non-http/internal.
- `pages::ntp_tiles_html` — grid 4 kolom, avatar huruf, fallback netral
  (Google/YouTube/Gmail/Wikipedia/Tokopedia/Shopee) saat history kosong, **tanpa tile di incognito**.
- `start_html` signature berubah: `(incognito, settings, chrome_profiles, sites: &[TopSite], pal)`.

### SLICE 4 — Downloads + status bubble ✅
- **Status bubble** (fitur baru): `attach_status_bar()` per tab →
  `ICoreWebView2_12::add_StatusBarTextChanged` + `StatusBarTextChangedEventHandler` +
  `StatusBarText()` → `Cmd::StatusTextChanged { id, text }` (internal-only, TIDAK diparse dari IPC)
  → `window.showStatus(text)` → `#status-bubble` (fixed kiri-bawah, `pointer-events:none`).
  Dibersihkan lewat `App::clear_status_text()` saat `Activate` dan `UrlChanged` tab aktif.
- Label parity dari pak: `Downloads`[3102], `Files you download appear here`[5694],
  `Search download history`[5693], `Clear all`[4564], `Show in folder`[2075], `Open`[2081],
  `Pause`[2416], `Resume`[2420], `Cancel`[491], `Retry`[2924], `Paused`[1876],
  `1 download in progress`/`N downloads in progress`[5873],
  `Show full download history in a new tab`[5778].
- Download handler sendiri SUDAH ADA sebelumnya (`with_download_started_handler` +
  `with_download_completed_handler` + `attach_download_tracker`, throttle 0.18s, `LIVE_DOWNLOADS`).

### SLICE 5 — Tab groups + Tab search ✅
- `storage.rs`: `TabGroup { name, color }`, `TAB_GROUP_COLORS` (9: Grey `#5f6368`, Blue `#1a73e8`,
  Red `#d93025`, Yellow `#f9ab00`, Green `#1e8e3e`, Pink `#f06292`, Purple `#a142f4`,
  Cyan `#00acc1`, Orange `#fa903e`), `sanitize_group_name` (≤40 char, newline→spasi),
  `clamp_group_color`, `MAX_GROUP_NAME`.
- `Tab.group: Option<TabGroup>`, `SessionTab.group` dengan `#[serde(default)]`
  → `session.json` lama tetap terbaca (ada test).
- `cmd.rs`: `GroupNewTab`, `GroupAssign{id,group}`, `GroupRemoveTab`, `GroupUpdate{group,name,color}`,
  `GroupClose`, `NewTabInGroup`, `GroupUngroup`, `TabSearch`. Parser UI:
  `group_new`, `group_add` (`name`,`color`), `group_remove`, `group_update` (`g_name`,`g_color`,`name`,`color`),
  `group_close`, `group_new_tab`, `group_ungroup`, `tab_search`.
- `ui.rs`: chip grup (`buildChip`) dirender sebelum tab pertama grup, klik = collapse/expand
  (grup berisi tab aktif dipaksa terbuka), right-click chip = rename + 9 swatch + `New tab in group`/
  `Ungroup`/`Close group`. Menu tab: `Add tab to new group` / `Move to new group` + daftar grup existing
  (dot warna) + `Remove from group`.
- Ctrl+Shift+A → `#tab-search`: filter judul+URL, ArrowUp/Down, Enter activate, section
  `Recently closed` (klik = reopen, grup ikut dipulihkan). Jalan dari accelerator Win32 `0x41`,
  keydown UI, dan `Cmd::Key("tab_search")`.
- `sync_ui` sekarang mengirim `tabs[].group` dan `closedTabs` (8 terakhir).

---

## 5. FILE YANG BERUBAH / BARU SESI INI

| File | Perubahan |
|---|---|
| `src/pages.rs` | `error_copy`, `error_html` baru, `TopSite`/`ntp_tiles_html`, `start_html` signature, copy downloads page, 2 test |
| `src/storage.rs` | `TopSite`+`top_sites`, `TabGroup`, `TAB_GROUP_COLORS`, `sanitize_group_name`, `clamp_group_color`, `SessionTab.group`, test grup |
| `src/browser.rs` | `attach_status_bar`, `Cmd::StatusTextChanged` handler, `clear_status_text`, grup handler (6 varian), `tab_mut`, `Tab.group`, group persist/restore, `closedTabs` di sync_ui, accelerator Ctrl+Shift+A |
| `src/cmd.rs` | `StatusTextChanged`, 7 varian grup + `TabSearch`, parser grup, test `group_commands_parse_with_sanitized_fields` |
| `src/ui.rs` | `#status-bubble` + `showStatus`, `#tab-search` + `toggleTabSearch`/`renderTabSearch`, `buildChip`/`buildTab`/`parseGroup`/`openGroupMenu`/`existingGroups`, CSS chip/tab-search/swatch-mini/gname, label downloads Chrome, modul test `ui_html` |
| `rea-notes/error-pages.md` | BARU |
| `rea-notes/downloads.md` | BARU — 50+ IDS_DOWNLOAD_* + tabel MISS |
| `rea-notes/tab-groups.md` | BARU — 25+ string grup/search + tabel MISS |
| `ROADMAP.md` | Slice 3, 4, 5 di-tick dengan bukti |

---

## 6. LANGKAH SELURUHNYA — SLICE 6

### 6a. REA (jalankan parser di §3)

Cari exact match, lalu substring kalau MISS:

```
Connection is secure      Certificate is valid        Connection is not secure
Dangerous                Not secure                  Cookies and site data
Permissions              Location                    Camera
Microphone               Notifications               Motion sensors
Automatic fullscreen     Clipboard                   MIDI devices
Allow                    Block                       Ask (default)
Reset permissions        Site settings               View site information
What's new               Your connection to this site is not secure
This site is not secure  Certificate (invalid)       Certificate information
```

Target file: `rea-notes/page-info.md` (tabel ID | Verbatim | Dipakai + MISS).

### 6b. Implement — page info bubble
- Klik indikator `#lock` di `ui.rs` (sekarang cuma teks `🔒` / `⚠ Not secure` / `⚠ Dangerous`,
  di-set di `window.render`) → bubble `#site-info` (pop, mirip `#dl-drop`).
- Isi: baris koneksi (`Connection is secure` / `Not secure`), tombol `Cookies and site data` +
  `Site settings`, lalu daftar permission dengan state (`Allow` / `Block` / `Ask (default)`).
- Butuh data baru di payload `sync_ui`: `sec`, `host`, `permissions` per site. `sec` sudah ada.

### 6c. Implement — permission model
- Simpan di `Settings`: `permissions: HashMap<String, SitePermissions>` (key = host),
  `SitePermissions { camera, mic, location, notifications, ... }` nilai enum `Ask|Allow|Block`.
- **WAJIB** pakai `ICoreWebView2::add_PermissionRequested` untuk benar-benar menegakkan allow/block;
  `COREWEBVIEW2_PERMISSION_KIND` (CAMERA, MICROPHONE, GEOLOCATION, NOTIFICATIONS, CLIPBOARD_READ, …)
  + `ICoreWebView2PermissionRequestedEventArgs::SetState(ALLOW/DENY/DEFAULT)`.
  Kalau tidak di-set, WebView2 pakai default (biasanya prompt) — jadi bubble akan bohong.
- Handler ini juga jadi jalan untuk **backlog 2d (Paste-and-go)**: butuh
  `COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ` di-allow untuk UI webview.

### 6d. VERIFY + tick ROADMAP + tulis `rea-notes/page-info.md`.

---

## 7. SLICE 7 — History & Bookmark manager Chrome-style

REA dulu (`rea-notes/history-bookmarks.md`), target exact match:

```
History            Bookmarks          Search history       Clear browsing data
Today              Yesterday          Previous             Next
Delete             More actions       Bookmark manager     Add folder
Rename             Sort by name       Import bookmarks     Recently closed
Newest first       Oldest first       Search bookmarks     Empty
```

Implementasi:
- `pages::history_html` sekarang satu list datar. Ubah jadi **grouped by day**
  (`Today` / `Yesterday` / `<n> days ago`), search box, hapus per item + hapus per hari.
- `pages::bookmarks_html` sekarang list + tombol Remove. Tambah folder tree, rename, add folder,
  dan hapus folder. Ini butuh perubahan model `Bookmark` → `BookmarkNode { id, kind: Folder|Url, children }`
  **atau** tambah field `folder: String` (lebih murah, migrasi `#[serde(default)]` aman).
  Pilih yang murah dulu; tree penuh hanya kalau Jack minta.
- Semua aksi lewat `Cmd` baru + `parse_content_cmd` gate `trusted_internal` (jangan lupa tambahkan
  ke test negatif `untrusted_web_origin_cannot_invoke_privileged_ipc`).

---

## 8. SLICE 8 — Settings paritas

REA (`rea-notes/settings.md`), target:

```
On startup                 Open the New Tab page    Continue where you left off
Open a specific page or set of pages
Search engine              Privacy and security     Clear browsing data
Appearance                 Theme                    Show home button
Zoom                       Downloads                Location
Languages                  Ask where to save each file before downloading
Open certain file types automatically after downloading
Show downloads when they're done
```

Implementasi:
- `pages::settings_html` sekarang satu halaman datar. Ubah jadi **sidebar kiri + panel kanan**
  (Appearance / On startup / Privacy / Downloads / Languages).
- `On startup`: 3 opsi. `restore_session` sudah ada (bool) — tambah `startup_mode` enum
  `NewTab | Continue | Specific` + `startup_urls: Vec<String>`. `restore_or_start()` sudah
  menangani `restore_session`; tinggal dipetakan.
- `Downloads location picker`: butuh dialog folder. `wry` tidak punya; pakai
  `windows::Win32::UI::Shell::IFileOpenDialog` (sudah ada `PickExtensionDir` — **tiru pola itu**).
- `Ask where to save each file` → WebView2 punya `ICoreWebView2_4` download args
  (`SetResultFilePath` + `SetHandled`); saat ini `with_download_started_handler` selalu pakai
  `unique_download_path`. Tambah cabang: kalau setting aktif → tampilkan `IFileSaveDialog`.

---

## 9. SLICE 9 — Finishing

- Bug sweep: setiap shortcut (`browser.rs::attach_accelerators` + `ui.rs` keydown +
  `pages.rs::HOTKEY_JS` non-Windows) harus punya pasangan di `pages.rs::shortcuts_html`.
- Session restore: open tabs + pinned + **group** + active index (sudah ada; tinggal diuji
  end-to-end dengan close → reopen aplikasi).
- Final gate: clippy 0, test lulus, binary size, runtime **60 detik** (bukan 8s).
- Update `ROADMAP.md`: semua checkbox ✅.

---

## 10. BACKLOG (jangan dikerjakan tanpa instruksi Jack)

| Item | Alasan ditunda |
|---|---|
| **2d Paste-and-go** di omnibox right-click | `execCommand('paste')` diblok Chromium; butuh `CLIPBOARD_READ` permission untuk UI webview lewat `PermissionRequested`. Ctrl+V + Enter sudah jalan. |
| True multi-window incognito | Arsitektur sekarang single-window session swap. Perlu refactor window registry. |
| NTP tile remove/dismissal | Chrome simpan dismissal per tile; butuh storage tambahan + UI `×`. |
| `Move group to new window` [8139], `Share group`, `Pin group to bookmarks bar` | Butuh multi-window / backend share. |
| Drag tab ke dalam grup | Butuh drag-drop antar elemen HTML; sekarang grup diatur lewat menu. |
| Downloads WebUI strings (`Open file`, `Remove from list`, `Recent downloads`) | Tidak ada di locale pak — milik `downloads.js`. Pakai padanan verbatim terdekat (sudah dicatat di `rea-notes/downloads.md`). |
| `Show downloads when they're done` / auto-open bubble | `sync_downloads_ui(auto_open_bubble)` sudah punya parameter; tinggal wiring ke setting. |
| Danger dialog (`This type of file can harm your computer…`[1052], `Keep`/`Discard`[279491]) | Perlu dialog modal sebelum download `.exe`. Sekarang cuma badge ⚠ + tombol Open disembunyikan. |

---

## 11. GOTCHAS — baca sebelum nulis kode

1. `cargo clippy --release` **wajib 0 warning**. Pakai let-chain, bukan nested `if let`.
2. Setiap `Cmd` baru: tambah di `cmd.rs` enum **dan** parser **dan** handler di `browser.rs`.
   Kalau bisa dipicu dari halaman internal, tambah ke `parse_content_cmd` dengan guard
   `if trusted_internal` **dan** ke test negatif.
3. `sync_ui()` mengirim satu JSON besar ke `window.render(st)`. Menambah field = aman;
   menghapus field = `ui.rs` harus ikut diubah (JS pakai `||` fallback, jadi toleran).
4. Setiap handler COM baru harus `#[cfg(target_os = "windows")]` pada definisi **dan** pemanggilannya.
5. Jangan mengubah `with_default_context_menus` untuk webview konten — itu yang memberi paritas
   menu Chromium native.
6. `attach_subresource_adblock` memindahkan `env.proxy`; jangan taruh handler baru setelahnya
   kalau butuh proxy.
7. Test yang ada (40) mengunci perilaku keamanan — jangan dilonggarkan untuk "mudah".
8. Elipsis UI = `\u2026`, bukan `...`.

---

## 12. URUTAN KERJA YANG DISARANKAN

```
Slice 6  (page info + permissions)  ← permission handler = fondasi, juga membuka backlog 2d
Slice 7  (history/bookmarks manager) ← murni pages.rs, risiko rendah
Slice 8  (settings paritas)          ← dialog Win32, risiko sedang
Slice 9  (finishing + gate 60s)
```

Setelah tiap slice: verify 4 gerbang → tick `ROADMAP.md` → tulis `rea-notes/<topik>.md`.
Jangan lanjut slice berikut sebelum gerbang hijau.
