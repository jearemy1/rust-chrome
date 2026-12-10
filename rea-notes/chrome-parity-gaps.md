# REA — Chrome 160 Parity Gap Scan (`en-US.pak`)

Source: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (parser v5 pak).

## Fitur Chrome yang terlewat dan relevan masuk Slice 9.5 / Phase 2

| ID | Verbatim (`en-US.pak`) | Target Slice | Fungsi |
|---|---|---|---|
| 695 / 2424 | `Stop loading this page` / `Stop` | **9.5b** | Ganti tombol `#reload` jadi Stop saat `loading == true` |
| 415 / 416 / 417 | `Normal Reload` / `Hard Reload` / `Empty Cache and Hard Reload` | **9.5c** | Menu klik kanan pada tombol Reload |
| 409 / 411 / 412 / 414 | `Click to go back, hold to see history` / `Press to go forward, context menu to see history` | **9.5c** | Dropdown riwayat Back/Forward pada tombol `#back` & `#forward` |
| 8013 | `Close tabs to the left` | **9.5b** | Pasangan menu klik kanan tab (`Close`, `Close other tabs`, `Close tabs to the right`) |
| 2010 / 2011 / 2098 | `Bookmark added` / `Edit bookmark` / `Edit bookmark for this tab` | **9.5b** | Popover edit/hapus bookmark saat klik ★ / `Ctrl+D` |
| 2094 | `Bookmark all tabs…` | **9.5c** | Shortcut `Ctrl+Shift+D` simpan semua tab terbuka ke folder baru |
| 5386 / 8383 | `Save page &as…` / `Save page as…` | **9.5c** | Shortcut `Ctrl+S` simpan halaman aktif ke disk (`SaveFileDialog`) |
| 33029 / 5413 | `To exit full screen, press |$1|` / `Exit full screen` | **9.5b** | Toast saat masuk `F11` Fullscreen + tombol keluar |
| 2642 / 1193 | `Delete profile` / `Manage Chrome profiles` | **9.5c** | Lengkapi UI profil (Rename & Delete profil lokal) |
| 5379 / 936 | `&Task manager` / `Task Manager - Google Chrome` | **11** | Lihat daftar tab/ekstensi & kontrol tidur tab (Memory Saver) |
| 1984 / 2888 / 2053 | `&Show bookmarks bar` / `Show bookmarks bar` / `Export bookmarks` | **13a** | Bar bookmark `Ctrl+Shift+B` & Export HTML |
| 5406 / 7423 | `Open in reading mode` / `Reading mode` | **13b** | Mode baca artikel bersih bebas clutter |
| 5396 / 8371 | `Create &QR code` / `Create QR Code for this page` | **13b** | Generator QR Code SVG lokal untuk URL halaman aktif |

## Di luar cakupan engine WebView2 (dicatat, tidak dikerjakan)

| ID | Verbatim | Alasan |
|---|---|---|
| 1802 / 428 | `Cast` / `Display on another screen` | Butuh protokol Google Cast / mDNS hardware proprietary |
| 395 / 5383 | `Reading list` / `&Sync is on` | Butuh backend cloud Google Account Sync resmi Chrome |
| 5375 / 486 | `Enable Live Caption` / `Use passkey from another device` | Model ML caption Chrome / WebAuthn sync proprietary Google |
| 5394 | `Report an &unsafe site…` | Mengirim laporan ke server Google Safe Browsing |
