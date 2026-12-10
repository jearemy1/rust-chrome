# REA — Settings Parity (Chrome 160.0.8195.19)

Source: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (parser v5 pak).

## Exact matches (`en-US.pak`)

| ID | Verbatim | Dipakai untuk |
|---|---|---|
| 387 | `Settings` | judul halaman & header `rustchrome://settings` |
| 3109 | `On startup` | kategori sidebar & kartu `On startup` |
| 3110 | `Open the new tab page` | radio opsi 1 pada `On startup` |
| 3111 | `Continue where you left off` | radio opsi 2 pada `On startup` |
| 3112 | `Open a specific page or set of pages` | radio opsi 3 pada `On startup` |
| 3115 | `Add a new page` | tombol tambah URL startup spesifik |
| 3374 | `Search engine` | kategori sidebar & kartu `Search engine` |
| 3210 | `Privacy and security` | kategori sidebar & kartu `Privacy and security` |
| 2866 | `Appearance` | kategori sidebar & kartu `Appearance` |
| 2870 | `Theme` | label baris tema & warna |
| 2877 | `Reset to default` | tombol reset tema/lokasi download ke default |
| 2883 | `Show home button` | toggle tampilkan/sembunyikan tombol `#home` di toolbar |
| 3954 | `Page zoom` | label pengatur zoom per-profil (`5529` `Zoom`) |
| 5529 | `Zoom` | referensi zoom |
| 3102 | `Downloads` | kategori sidebar & kartu `Downloads` |
| 1935 | `Location` | label direktori download |
| 1953 | `Change` | tombol pemilih folder `Downloads` |
| 3105 | `Ask where to save each file before downloading` | toggle dialog Save As tiap download |
| 3106 | `Open certain file types automatically after downloading` | keterangan/referensi file aman vs berbahaya |
| 3107 | `Show downloads when they're done` | toggle buka bubble Downloads otomatis saat selesai |
| 3160 | `Languages` | kategori sidebar & kartu `Languages` |

## MISS di `en-US.pak`

| Label yang dicari | Status | Padanan yang dipakai |
|---|---|---|
| `Open the New Tab page` (kapital) | MISS case exact (`[3110]` pakai `"Open the new tab page"`) | Pakai `[3110]` verbatim `"Open the new tab page"` |
| `Clear browsing data` | MISS exact (`settings.js` WebUI; `[151]`–`[153]` pakai `Delete browsing data`) | `Clear browsing data` |
