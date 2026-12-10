# REA — Slice 1: Context Menu Strings

Sumber: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (latin1 scan)

## Page / general menu (verbatim, accelerator `&` dipertahankan sebagai bukti)
- `&Back` `&Forward` `&Reload` — plus `Normal Reload` `Hard Reload` `Empty Cache and Hard Reload`
- `Save &as…` `&Print…` `&Print text selection…` (ellipsis = U+2026)
- `&View page source` `Inspect &background page` `&Developer tools`
- `&Translate to $1` (link-context: `&Translate to $1`), `Translate selection to `
- `Create &QR code` `Report an &unsafe site…` `Manage extensions`
- `Open in reading mode` `Listen to this page`
- `Exit full screen`

## Link menu
- `Open link in new &tab`
- `Open link in new &window`
- `Open link in inco&gnito window`
- `Open link in i&solated window` (new in 160)
- `Open link in split view` / left / right / top / bottom view
- `Open link as $1` / `Open link in $1` / `Open link in new $1 window` / `Open link in new $1 tab`
- `Save lin&k as…`
- `Copy link addr&ess`
- `Copy &email address`
- `Copy link te&xt`
- `Copy link to highlight` / `Copy link to "$1"`
- `Add link to reading list` / `Remove highlight`
- `Open link with…`

## Image menu
- `Sa&ve image as…`
- `C&opy image address`
- `Cop&y image`
- `Open &image in new tab`
- `Load image`
- `Search im&age with $1`  ($1 = "Google Lens"/"Google")

## Video menu
- `&Loop` `Show all &controls` `Rotate &clockwise` `Rotate c&ounterclockwise`
- `&Video frame` `Save video &frame as…` `Sa&ve video as…` `C&opy video address` `Cop&y video frame`
- `&Search video frame with $1` `&Open video in new tab` `Picture in picture`

## Audio menu
- `Sa&ve audio as…` `C&opy audio address` `&Open audio in new tab`

## Editable / selection
- `&Undo` `&Redo` `Cu&t` `&Paste` `Paste as plain text`
- `&Add to dictionary` `Always` `Just once` `Use enhanced spell check` `Turn on enhanced spell check`
- `&Search with Google Lens` (new) — legacy: `Search Google for "$1"`

## Mapping implementasi (label final, tanpa accelerator)
| Konteks | Item |
|---|---|
| page | Back, Forward, Reload, Save as…, Print…, View page source, Inspect, Search with Google Lens |
| link | Open link in new tab, Open link in new window, Open link in incognito window, Save link as…, Copy link address |
| image | Open image in new tab, Save image as…, Copy image, Copy image address, Search image with Google |
| selection | Copy, Search Google for "…" |
