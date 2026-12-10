# REA — History & Bookmark Manager (Chrome 160.0.8195.19)

Source: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (parser v5 pak).

## Exact matches (`en-US.pak`)

| ID | Verbatim | Dipakai untuk |
|---|---|---|
| 3888 | `History` | judul halaman & sidebar `rustchrome://history` |
| 396 | `Bookmarks` | judul halaman & root folder `rustchrome://bookmarks` |
| 5335 | `Search history` | placeholder kotak pencarian di `rustchrome://history` |
| 46912 | `Today` | grup tanggal hari ini di History |
| 32666 | `Yesterday` | grup tanggal kemarin di History |
| 32996 | `Previous` | navigasi halaman History (older) |
| 3241 | `Next` | navigasi halaman History (newer) |
| 2720 | `Delete` | hapus item / hapus grup hari di History & hapus bookmark/folder |
| 498 | `More actions` | menu aksi tambahan per grup / item |
| 2040 | `Add folder` | tombol tambah folder baru di Bookmark manager |
| 2074 | `Rename` | tombol ganti nama bookmark atau folder |
| 2076 | `Sort by name` | urutkan bookmark di folder aktif berdasarkan nama |
| 2055 | `Import bookmarks` | impor / sync bookmark dari Chrome |
| 7669 | `Recently closed` | label referensi tab yang baru ditutup |
| 2031 | `Search bookmarks` | placeholder kotak pencarian di Bookmark manager |
| 50850 | `Empty` | state kosong pada folder / hasil pencarian |

## Terkait yang ditemukan di pak

| ID | Verbatim | Catatan |
|---|---|---|
| 50837 | `{DAYS, plural, =1 {1 day ago} other {# days ago}}` | pola label `<n> days ago` untuk grup tanggal History (>1 hari lalu) |
| 147 | `Bookmarks bar` | nama folder root Chrome |
| 148 | `Other bookmarks` | nama folder sekunder Chrome |
| 2032 | `&Open bookmark manager` | referensi shortcut/menu |
| 151 | `Delete browsing data button…` | padanan WebUI untuk `Clear browsing data` |

## MISS di `en-US.pak`

| Label yang dicari | Status | Padanan yang dipakai |
|---|---|---|
| `Clear browsing data` | MISS exact (string WebUI `history.js`; `[151]`–`[153]` pakai `Delete browsing data`) | `Clear browsing data` (label tombol standar Slice 7) |
| `Bookmark manager` | MISS exact (`[2032]` `&Open bookmark manager`) | `Bookmark manager` |
| `Newest first` | MISS (0 exact, 0 substr) | `Newest first` (opsi urutan/sort history/tampilan) |
| `Oldest first` | MISS (0 exact, 0 substr) | `Oldest first` (opsi urutan/sort history/tampilan) |
