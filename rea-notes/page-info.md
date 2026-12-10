# REA — Page Info Bubble + Permissions (Chrome 160.0.8195.19)

Source: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (parser v5 pak).

## Exact matches (`en-US.pak`)

| ID | Verbatim | Dipakai untuk |
|---|---|---|
| 439 | `View site information` | tooltip/aria-label tombol `#lock` di omnibox |
| 33515 | `Secure` | ringkasan keamanan internal / HTTPS |
| 33516 | `Not secure` | chip `#lock` & header saat HTTP |
| 33517 | `Dangerous` | chip `#lock` & header saat ancaman |
| 33762 | `Connection is secure` | header page info saat HTTPS valid |
| 33765 | `Your connection to this site is not secure` | header page info saat HTTP / tidak aman |
| 33767 | `Dangerous site` | judul peringatan saat threat |
| 33782 | `Your information (for example, passwords or credit card numbers) is private when it is sent to this site.` | deskripsi sub-panel `Connection is secure` |
| 33784 | `You should not enter any sensitive information on this site (for example, passwords or credit cards), because it could be stolen by attackers.` | deskripsi `Your connection to this site is not secure` |
| 33810 | `Certificate is valid` | baris sertifikat di sub-panel keamanan |
| 33808 | `Certificate information` | label / judul bagian sertifikat |
| 3343 | `Site settings` | tombol menuju pengaturan izin situs (`rustchrome://settings#privacy`) |
| 34012 | `Cookies and site data` | baris `Cookies and site data` + tombol/ringkasan |
| 1939 | `Permissions` | heading daftar izin di page info |
| 1935 | `Location` | label izin Geolocation |
| 1934 | `Camera` | label izin Camera |
| 1936 | `Microphone` | label izin Microphone |
| 1937 | `Notifications` | label izin Notifications |
| 36023 | `Clipboard` | label izin Clipboard |
| 36045 | `Motion sensors` | label izin Motion sensors / Sensors |
| 3731 | `Allow` | opsi izin Allow |
| 3732 | `Block` | opsi izin Block |
| 3734 | `Ask (default)` | opsi izin default Ask |
| 3759 | `Reset permissions` | tombol reset semua izin host aktif ke Ask (default) |
| 5575 | `What's new` | catatan rilis / link fitur (`rustchrome://help`) |

## Terkait yang ditemukan di rentang ID berdekatan

| ID | Verbatim | Catatan |
|---|---|---|
| 33813 | `Show certificate` | fallback jika bukan popup sertifikat OS |
| 34005 | `Go to permission settings` | a11y / link tambahan |
| 33772 | `You're viewing an extension page` | referensi internal page info |
| 33781 | `You're viewing a local or shared file` | referensi file:// |
| 3590–3594, 34442 | `Control and reprogram your MIDI devices` | label panjang MIDI devices |

## MISS di `en-US.pak`

| Label yang dicari | Status | Padanan yang dipakai |
|---|---|---|
| `Connection is not secure` | MISS (0 exact, 0 substr) | `[33765]` `Your connection to this site is not secure` / `[33516]` `Not secure` |
| `This site is not secure` | MISS exact (substr → `[33765]`) | `[33765]` `Your connection to this site is not secure` |
| `Automatic fullscreen` | MISS (0 exact, 0 substr) | Tidak ditampilkan sebagai izin terpisah (fullscreen dikontrol F11/esc + tab) |
| `MIDI devices` | MISS exact (hanya kalimat panjang `Control and reprogram your MIDI devices` `[34442]`) | Tidak ada di panel ringkas atau pakai `MIDI devices` hanya jika dibutuhkan |
| `Certificate (invalid)` | MISS (hanya `[36155]` `Server's certificate is invalid.`) | `Server's certificate is invalid.` / `Not secure` |
