# REA — Downloads + Status Bubble (Chrome 160.0.8195.19)

Source: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak`
Parser: v5 data pack, entries gzip/brotli/raw per entry (`opencode/rea19.js`–`rea21.js`).
Note: toolbar-bubble JS strings live in the downloads WebUI, bukan di locale pak → tidak bisa
diverbatim dari pak. Yang di bawah = pesan locale (IDS_DOWNLOAD_*).

## Verbatim string table (locale pak)

| ID | Verbatim | Dipakai untuk |
|---|---|---|
| 3102 | `Downloads` | judul bubble + tooltip ikon idle |
| 5776 | `Recent download history` | a11y section (backlog) |
| 5777 | `Full download history` | a11y section (backlog) |
| 5778 | `Show full download history in a new tab` | tooltip tombol "Full page" |
| 5693 | `Search download history` | placeholder search rustchrome://downloads |
| 5694 | `Files you download appear here` | empty state bubble + page |
| 5706 | `Open downloads folder` | backlog (aksi buka folder) |
| 2075 | `Show in folder` | tombol per item completed |
| 2081 | `Open` | tombol per item completed |
| 9165 | `Open download` | backlog (a11y) |
| 2416 | `Pause` | tombol in-progress |
| 2420 | `Resume` | tombol paused |
| 491 | `Cancel` | tombol in-progress |
| 2924 | `Retry` | tombol failed |
| 1876 | `Paused` | badge status |
| 4564 | `Clear all` | tombol bersihkan list |
| 498 | `More actions` | a11y kebab (backlog) |
| 5721 | `Copy download link` | backlog (menu item) |
| 5711 | `Downloaded in Incognito` | badge incognito (backlog) |
| 5873 | `{COUNT, plural, =1 {1 download in progress} other {# downloads in progress}}` | tooltip ikon saat aktif |
| 5730/5731/5732 | `Download paused` / `Download resumed` / `Download canceled` | backlog (toast) |
| 5735/5736 | `Downloading $1, $2` / `Downloading $1, $2% remaining` | backlog (bubble text) |
| 5738–5741 | `Download unsuccessful: $1` / `Download cancelled: $1` / `Download complete: $1.` / `Download paused: $1.` | backlog (toast) |
| 5594 | `Download error` | badge error |
| 5617/5618 | `Already downloaded` / `The file already exists in your download folder.` | backlog (reason) |
| 5620 | `The download was taking too long and was stopped by the network.` | backlog (reason) |
| 5632/5634 | `The browser was shut down before the download completed.` / `…crashed…` | backlog (reason) |
| 5609 | `Local download blocked` | backlog (reason) |
| 5654 | `$1 is not commonly downloaded and may be dangerous.` | backlog (danger reason) |
| 5662/5744 | `$1 can't be downloaded securely` | backlog (insecure warning) |
| 5716–5719 | `Download dangerous file` / `suspicious` / `unverified` / `insecure` | backlog (dialog title) |
| 5722–5725 | `Dangerous download blocked` / `Suspicious…` / `Insecure…` / `Unverified…` | backlog (block title) |
| 5779 | `Chrome just blocked a dangerous file from downloading…` | backlog |
| 5795/5805 | `Continue download` / `Download anyway` | backlog |
| 5891 | `Cancel download` | backlog (a11y) |
| 5814 | `Needs permission to download` | backlog |
| 5811 | `Free up space on your device. Then, try to download again` | backlog |
| 5821 | `Try to sign in to the site. Then, download again` | backlog |
| 5822 | `Couldn’t finish download` | backlog |
| 5685 | `Confirm download` | backlog |
| 1052 | `This file may be dangerous…` | backlog (danger dialog body) |
| 3105/3106/3107 | `Ask where to save each file before downloading` / `Open certain file types automatically…` / `Show downloads when they're done` | backlog (settings parity) |
| 5870 | `Don't show when downloads finish` | backlog |
| 2357 | `Downloading… $1%` | format progress |
| 3989 | `Downloading…` | status in-progress tanpa total |
| 6712 | `Downloading` | — |
| 8377 | `Download` | — |
| 5677/5678 | `Deleted $1 from download history, but it's still on your device` / `Deleted $1 from download history` | backlog (toast remove) |
| 5580 | `&Downloads` | menu label |

## MISS di locale pak (string WebUI downloads.js — bukti: tidak ada di 10927 entries)

`Open file`, `Remove from list`, `Show all downloads`, `Recent downloads`, `Failed`, `Search downloads`
→ UI kita pakai padanan terdekat yang verbatim: `Open` (2081), `Clear all` (4564),
`Search download history` (5693), `Files you download appear here` (5694).

## Status bubble (hover URL)

Bukan string — WebView2 memberi teks via `ICoreWebView2_12::add_StatusBarTextChanged`
(+ `StatusBarText()`), handler `StatusBarTextChangedEventHandler` (webview2-com 0.39.1).
Implementasi: `attach_status_bar()` per tab → `Cmd::StatusTextChanged { id, text }` →
`window.showStatus(text)` di UI webview (`#status-bubble`, kiri-bawah, `pointer-events:none`).
Cleared saat `Activate` dan `UrlChanged` (tab aktif) — sama seperti Chrome menyembunyikan
bubble saat pindah tab/navigasi.
