# REA — Slice 2: Omnibox suggestions

Sumber: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (latin1 scan)

## String yang dikonfirmasi (verbatim)
- `Switch to this tab` — hint di baris saran untuk tab yang sedang terbuka
- `Search Google or type a URL` — placeholder omnibox
- `Remove suggestion` — (singular; bukan "Remove suggestions")
- `Bookmarked` — badge bookmark
- `Recently closed` / `Open all in new tab` / `Open all ($1) in new window` — menu bookmark

## Model ranking Chrome (history/bookmark/tab provider)
Chrome mengurutkan kandidat berdasarkan kualitas match, lalu recency:
1. Prefix URL (termasuk tanpa skema dan tanpa `www.`) — paling kuat
2. Prefix kata pada judul
3. Substring pada judul/URL
Tie → urutan recency (history terbaru dulu).

Implementasi: `security::omnibox_rank(query, title, url) -> Option<u8>` (0/1/2), dipakai
`send_omnibox_suggestions` untuk sort stabil per grup. Test: `omnibox_ranking_matches_chrome_order`.

## Layout baris saran
```
[ikon] [judul (match di-highlight)]              [URL]             <- bookmark/history/visit/search
[ikon] [judul tab]                         [Switch to this tab]   <- tab
```
Ikon per sumber: 🌐 visit · 🔍 search · ⇄ tab · ⭐ bookmark · 🕐 history.
Highlight match: `<mark>` (accent, bold), client-side, di-escape dulu.

## Gap yang tercatat
- "Paste and go" via klik kanan omnibox belum bisa: UI webview mematikan default context menu,
  dan `document.execCommand('paste')` diblokir Chromium. Perlu izin clipboard-read
  (`ICoreWebView2_PermissionRequested`) khusus UI webview. Ctrl+V + Enter sudah bekerja.