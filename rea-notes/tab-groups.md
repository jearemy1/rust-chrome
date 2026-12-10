# REA — Tab Groups + Tab Search (Chrome 160.0.8195.19)

Source: `...\160.0.8195.19\Locales\en-US.pak` (parser v5 pak, `opencode/rea22.js`).

## Tab group — verbatim

| ID | Verbatim | Dipakai |
|---|---|---|
| 7811 | `Right-click on a tab and select "Add tab to new group"` | bukti teks menu item → `Add tab to new group` |
| 8028 | `New group` | submenu "buat grup baru" |
| 8029 | `Remove from group` | menu item tab yang sudah bergrup |
| 8118 | `Ungroup` | menu chip grup |
| 8137 | `Close group` | menu chip grup |
| 8097 | `New tab in group` | menu chip grup |
| 8143 | `Name this group` | header input rename |
| 7813 | `Name your group, choose a color, then press Esc` | perilaku edit nama/warna |
| 7815 | `Click the group name to expand or collapse it` | chip click = collapse/expand |
| 8091 | `Tabs in group` | a11y |
| 8139 | `Move group to new window` | backlog (single-window arch) |
| 8132 | `Add Tabs to New Group` | a11y plural |
| 8119 | `Tab-group title` | a11y |
| 8030/8031 | `Focus on group` / `Unfocus group` | backlog |
| 5554/5557 | `Reopen closed group` / `&Restore group` | backlog |
| 8077 | `Recently Closed Tab Group` | backlog (tab search section) |
| 9023/9024 | `$1 - Part of unnamed group` / `$1 - Part of group $2` | a11y tab title saat bergrup |
| 655/2067/2072 | `Open all in new tab group` / `Open all ($1) in new tab group` / `Open in new tab group` | backlog (bookmark→group) |

Warna (label verbatim, id): Grey 6975 · Blue 4201 · Red 4199 · Yellow 4202 · Green 4200 ·
Pink 6967 · Purple 36254 · Cyan 4203 · Orange 6963.

Hex yang dipakai (palet tab-group Chrome, Material): grey `#5f6368`, blue `#1a73e8`,
red `#d93025`, yellow `#f9ab00`, green `#1e8e3e`, pink `#f06292`, purple `#a142f4`,
cyan `#00acc1`, orange `#fa903e`.

MISS di pak: `Add tab to group` (label submenu grup yang sudah ada). Chrome menampilkan
nama grup langsung; UI kita juga (nama + dot warna, tanpa label submenu).

## Tab search — verbatim

| ID | Verbatim | Dipakai |
|---|---|---|
| 405 | `Search tabs` | placeholder input |
| 8065 | `Search Tabs` | a11y panel |
| 8089 | `Tab search` | a11y |
| 7669 | `Recently closed` | header section |
| 2068 | `Open in new tab` | a11y (klik = activate) |

## Model & persistensi

`TabGroup { name, color }` (storage.rs) — grup diidentifikasi oleh pasangan nilai (name,color);
rename/recolor memperbarui semua tab dengan pasangan lama. `SessionTab.group: Option<TabGroup>`
dengan `#[serde(default)]` → session.json lama tetap terbaca (diuji). Grup ikut disimpan di
`save_session()` dan dipulihkan `restore_or_start()` / `reopen_closed_tab()`.

Chip grup dirender sebelum tab pertama grup; chip click = collapse/expand (grup berisi tab aktif
dipaksa terbuka, seperti Chrome); chip right-click = rename + 9 swatch warna + `New tab in group`,
`Ungroup`, `Close group`. Ctrl+Shift+A = panel tab search (accelerator + keydown).