# REA — Chrome 160 Menu, Delete Browsing Data, NTP & Bookmarks Bar

Source: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (parser v5 pak).

## Verbatim Chrome Strings (Slices 16–17)

| ID | Verbatim (`en-US.pak`) | Dipakai untuk |
|---|---|---|
| 393 / 5378 | `New tab` / `New &tab` | Menu `⋮` |
| 5380 / 8037 | `&New window` / `New window` | Menu `⋮` & Tab menu |
| 5381 | `New &Incognito window` | Menu `⋮` & Bookmarks bar context menu |
| 2091 | `&Bookmarks and lists` | Submenu Bookmarks bar & manager |
| 3888 / 8579 | `History` / `&History` | Submenu History + Recently closed |
| 3102 / 5580 | `Downloads` / `&Downloads` | Menu `⋮` & toolbar |
| 421 / 5582 | `Extensions` / `&Extensions` | Submenu Manage extensions / Sync |
| 5576 / 154 | `&Delete browsing data…` / `Delete browsing data` | Menu `⋮` & dialog `#clear-modal` |
| 5529 | `Zoom` | Baris Zoom + Fullscreen di menu `⋮` |
| 5400 | `&Print…` | Menu `⋮` |
| 5384 | `&Find and edit` | Submenu Find / Copy link |
| 5385 | `Cast, save, and share` | Submenu Save page / QR Code / Reading mode |
| 5387 / 5506 | `More too&ls` / `More tools` | Submenu DevTools / Task manager / Command palette / Vertical tabs |
| 5393 / 31987 | `&Developer tools` / `Developer tools` | Submenu More tools |
| 5379 | `&Task manager` | Submenu More tools |
| 387 / 5587 | `Settings` / `Settin&gs` | Menu `⋮` |
| 424 / 5568 | `Help` / `H&elp` | Submenu Help / Keyboard shortcuts |
| 1335 / 5589 | `Exit` / `E&xit` | Menu `⋮` |
| 3069 | `Time range` | Select `#cd-range` di `#clear-modal` |
| 3088–3092 | `Last hour`, `Last 24 hours`, `Last 7 days`, `Last 4 weeks`, `All time` | Opsi rentang waktu Clear Data |
| 2734 | `Browsing history` | Checkbox `#cd-hist` |
| 3081 | `Cookies and other site data` | Checkbox `#cd-cook` |
| 3080 | `Cached images and files` | Checkbox `#cd-cach` |
| 3345 / 491 | `Delete data` / `Cancel` | Tombol dialog Clear Data |
| 32214 / 7442 | `Gmail` / `Images` | Link header New Tab Page |
| 671 | `Search Google or type a URL` | Placeholder kapsul pencarian NTP & omnibox |
| 487 / 488 / 496 | `Add shortcut` / `Edit shortcut` / `Remove` | Tile & modal NTP shortcut |
| 500 | `Restore default shortcuts` | Drawer `#drawer` Customize Chrome |
| 278 | `Customize Chrome` | Tombol & drawer kanan NTP |
| 2058 / 2060 | `Open all` / `Open all in new window` | Folder dropdown & context menu `#bmbar` |
| 2068 | `Open in new tab` | Context menu item `#bmbar` |
| 2003 / 2004 | `Add pa&ge…` / `Add &folder…` | Context menu `#bmbar` |
| 2032 | `&Open bookmark manager` | Submenu `Bookmarks and lists` |
| 2093 | `Bookmark this tab…` | Submenu `Bookmarks and lists` |
| 5395 | `Manage extensions` | Submenu `Extensions` |

## MISS yang Dicatat
- `Move tab to another window` — tidak ditemukan verbatim persis di `en-US.pak`, dipakai label deskriptif `Move tab to another window` pada `#tab-menu` saat >1 window terbuka.
- `Show all bookmarks` — memakai padanan verbatim `Open bookmark manager` (`2032`).
