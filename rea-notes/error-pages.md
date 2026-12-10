# REA — Slice 3: Error pages + New Tab Page

Sumber: `C:\Program Files\Google\Chrome\Application\160.0.8195.19\Locales\en-US.pak` (latin1 scan)

## Error page copy (verbatim from pak)

### Titles (U+2019 = curly apostrophe)
- "This site couldn't be reached" (enterprise-protection variant of canonical "This site can't be reached")
- "This page isn't working" (ERR_INVALID_RESPONSE / ERR_TOO_MANY_REDIRECTS / hung-page)
- "Aw, Snap!" / "Something went wrong while displaying this webpage." (renderer crash)
- "Your connection is not private" / "Attackers might be trying to steal your information from <$1>" (cert)
- "No internet connection" / "Check your connection, then try again." (ERR_INTERNET_DISCONNECTED)

### Messages with <strong>$1</strong> ($1 = host) or <span>$1</span>
- "<strong>$1</strong> took too long to respond." (TIMED_OUT)
- "<strong>$1</strong> refused to connect." (CONNECTION_REFUSED)
- "<strong>$1</strong>'s server IP address could not be found." + "Check if there is a typo in <span>$1</span>." (NAME_NOT_RESOLVED)
- "The connection was reset." / "...unexpectedly closed..." (CONNECTION_RESET)
- "The webpage at <strong>$1</strong> might be temporarily down or it may have moved permanently to a new web address." (generic fallback + INVALID_RESPONSE)
- href="javascript:diagnoseErrors()" id="diagnose-link" (Details disclosure toggles the ERR code)

### Cert interstitial (already implemented in pages.rs warning_html)
- "Back to safety" / "Proceed to $1 (unsafe)" / "Advanced" / "Mark as safe" (new in Chrome 160)

## Mapping implemented (pages.rs::error_copy -> pages.rs::error_html)
| our reason string -> code | title | message |
|---|---|---|
| (ERR_NAME_NOT_RESOLVED) | This site can't be reached | server IP could not be found + typo hint |
| (ERR_CONNECTION_TIMED_OUT) | This site can't be reached | took too long to respond |
| (ERR_CONNECTION_REFUSED) | This site can't be reached | refused to connect |
| (ERR_CONNECTION_RESET) | This site can't be reached | The connection was reset. |
| (ERR_CONNECTION_ABORTED) | This site can't be reached | The connection was aborted. |
| (ERR_INTERNET_DISCONNECTED) | No internet connection | Check your connection, then try again. |
| (ERR_INVALID_RESPONSE) / (ERR_TOO_MANY_REDIRECTS) | This page isn't working | might be temporarily down ... |
| contains "SSL certificate" / ERR_CERT_* | Your connection is not private | Attackers might be trying to steal your information ... |
| other (with or without code) | This site can't be reached | might be temporarily down ... |

Button label "Reload" (kept — matches Chrome's primary button on net-error pages).
"Details" disclosure shows the parsed ERR_* code when present; empty when reason is a cert
message that carries no ERR_ prefix.

## New Tab Page
- Chrome NTP tiles: 4-column grid of circles, first-letter avatar, site label, click navigates.
- Incognito NTP shows NO tiles (privacy, matches Chrome).
- Fresh profile (no history) falls back to a neutral set (Google/YouTube/Gmail/Wikipedia/Tokopedia/Shopee).
  Chrome's own defaults are server-configured per locale, so the neutral set is our product decision,
  not a REA-extracted value.
- Most-visited source: `crate::storage::top_sites(history, 8)` — one tile per host (www. folded in),
  ranked by visit count then recency, newest URL kept.
