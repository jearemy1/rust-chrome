use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use url::Url;
use wry::http::{Request, Response, header};

use crate::extensions::ExtensionRecord;
use crate::security::{Threat, html_escape};
use crate::storage::{Bookmark, DownloadEntry, DownloadStatus, HistoryEntry, Settings};

pub const SCHEME: &str = "rustchrome";
pub const INTERNAL_HOST: &str = "rustchrome.localhost";

#[derive(Clone)]
pub struct WarningEntry {
    pub url: String,
    pub threat: Threat,
}

#[derive(Clone)]
pub struct ErrorEntry {
    pub url: String,
    pub reason: String,
}

#[derive(Default)]
pub struct InternalState {
    pub incognito: bool,
    pub history: Vec<HistoryEntry>,
    pub downloads: Vec<DownloadEntry>,
    pub bookmarks: Vec<Bookmark>,
    pub settings: Settings,
    pub env_hw_accel: bool,
    pub extensions: Vec<ExtensionRecord>,
    pub extensions_status: String,
    pub warnings: HashMap<String, WarningEntry>,
    pub errors: HashMap<String, ErrorEntry>,
}

/// Convert display URL `rustchrome://page?q` into WebView2 HTTPS workaround URL
/// `https://rustchrome.localhost/page?q`.
pub fn to_webview_url(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != SCHEME {
        return None;
    }
    let host = parsed.host_str().unwrap_or("");
    let path = parsed.path();
    let route = if host.eq_ignore_ascii_case("localhost") || host.is_empty() {
        if path.is_empty() || path == "/" {
            "/newtab".to_string()
        } else {
            path.to_string()
        }
    } else if path.is_empty() || path == "/" {
        format!("/{host}")
    } else {
        format!("/{host}{path}")
    };
    let mut out = format!("https://{INTERNAL_HOST}{route}");
    if let Some(q) = parsed.query() {
        out.push('?');
        out.push_str(q);
    }
    Some(out)
}

/// Convert WebView2 internal URL `https://rustchrome.localhost/page?q` back into
/// clean display URL `rustchrome://page?q`.
pub fn from_webview_url(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "https" || parsed.host_str() != Some(INTERNAL_HOST) {
        return None;
    }
    let route = parsed.path().trim_start_matches('/');
    let route = if route.is_empty() { "newtab" } else { route };
    let mut out = format!("{SCHEME}://{route}");
    if let Some(q) = parsed.query() {
        out.push('?');
        out.push_str(q);
    }
    Some(out)
}

pub fn is_internal_webview_url(raw: &str) -> bool {
    Url::parse(raw.trim())
        .is_ok_and(|u| u.scheme() == "https" && u.host_str() == Some(INTERNAL_HOST))
}

pub fn initial_builder_url(route: &str) -> String {
    format!("{SCHEME}://localhost/{}", route.trim_start_matches('/'))
}

pub fn handle_protocol_request(
    state: &Arc<Mutex<InternalState>>,
    req: Request<Vec<u8>>,
) -> Response<Cow<'static, [u8]>> {
    let uri = req.uri().to_string();
    let (route, query) = parse_route_and_query(&uri);
    let html = {
        let guard = state.lock().ok();
        match route.as_str() {
            "newtab" | "" => start_html(guard.as_ref().is_some_and(|s| s.incognito)),
            "history" => {
                let entries = guard.map(|s| s.history.clone()).unwrap_or_default();
                history_html(&entries)
            }
            "downloads" => {
                let entries = guard.map(|s| s.downloads.clone()).unwrap_or_default();
                downloads_html(&entries)
            }
            "bookmarks" => {
                let entries = guard.map(|s| s.bookmarks.clone()).unwrap_or_default();
                bookmarks_html(&entries)
            }
            "settings" => {
                let (st, inco, env_hw) = guard
                    .map(|s| (s.settings.clone(), s.incognito, s.env_hw_accel))
                    .unwrap_or_else(|| (Settings::default(), false, true));
                settings_html(&st, inco, env_hw)
            }
            "extensions" => {
                let (exts, inco, status) = guard
                    .map(|s| (s.extensions.clone(), s.incognito, s.extensions_status.clone()))
                    .unwrap_or_default();
                extensions_html(&exts, inco, &status)
            }
            "help" => HELP_HTML.to_string(),
            "shortcuts" => SHORTCUTS_HTML.to_string(),
            "warning" => {
                let token = query_param(&query, "token").unwrap_or_default();
                if let Some(entry) = guard.and_then(|s| s.warnings.get(&token).cloned()) {
                    warning_html(&entry.url, &entry.threat, &token)
                } else {
                    not_found_html("Warning expired or invalid.")
                }
            }
            "error" => {
                let token = query_param(&query, "token").unwrap_or_default();
                if let Some(entry) = guard.and_then(|s| s.errors.get(&token).cloned()) {
                    error_html(&entry.url, &entry.reason)
                } else {
                    not_found_html("Error details unavailable.")
                }
            }
            other => not_found_html(&format!("Unknown internal page: {other}")),
        }
    };

    Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Frame-Options", "DENY")
        .header("Content-Security-Policy", "frame-ancestors 'none'")
        .body(Cow::Owned(html.into_bytes()))
        .unwrap_or_else(|_| Response::new(Cow::Borrowed(b"Internal error" as &[u8])))
}

fn parse_route_and_query(uri: &str) -> (String, String) {
    if let Ok(parsed) = Url::parse(uri) {
        let host = parsed.host_str().unwrap_or("");
        let path = parsed.path().trim_matches('/');
        let route = if host.eq_ignore_ascii_case("localhost") || host.is_empty() {
            path.to_string()
        } else if path.is_empty() {
            host.to_string()
        } else {
            format!("{host}/{path}")
        };
        let query = parsed.query().unwrap_or("").to_string();
        return (route, query);
    }
    ("newtab".into(), String::new())
}

fn query_param(query: &str, key: &str) -> Option<String> {
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

fn not_found_html(msg: &str) -> String {
    let escaped = html_escape(msg);
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>rust-chrome</title><style>
  body {{ margin:0; height:100vh; display:flex; flex-direction:column; align-items:center; justify-content:center;
         font:14px system-ui,sans-serif; color:#202124; background:#fff; gap:12px; }}
  button {{ border:0; border-radius:18px; padding:8px 18px; background:#1a73e8; color:#fff; cursor:pointer; font:600 13px system-ui,sans-serif; }}
</style></head>
<body>
  <div>{escaped}</div>
  <button onclick="window.ipc.postMessage(JSON.stringify({{c:'nav',u:'rustchrome://newtab'}}))">Back to New Tab</button>
</body></html>"#
    )
}

fn json_for_script(s: &str, fallback: &str) -> String {
    serde_json::to_string(s)
        .unwrap_or_else(|_| fallback.into())
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

pub fn warning_html(url: &str, t: &Threat, token: &str) -> String {
    let shown = html_escape(&url.chars().take(300).collect::<String>());
    let host = html_escape(
        &crate::security::host_of(url)
            .chars()
            .take(120)
            .collect::<String>(),
    );
    let reason = html_escape(&t.reason);
    let headline = if t.fake {
        "Fake site ahead"
    } else {
        "Dangerous site blocked"
    };
    let suggest = t
        .suggested
        .as_deref()
        .map(|s| {
            let s_html = html_escape(s);
            let s_json = json_for_script(s, "\"\"");
            format!(
                "<div class=\"suggest\">Did you mean <a id=\"sug\" href=\"#\" data-sug=\"{s_html}\">{s_html}</a>?</div>",
            )
            + &format!("<script>window.__RC_SUG = {s_json};</script>")
        })
        .unwrap_or_default();
    let token_json = json_for_script(token, "\"\"");
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Security warning</title><style>
  html,body {{ margin:0; height:100%; }}
  body {{
    display:flex; flex-direction:column; align-items:center; justify-content:center; gap:16px;
    background:#fff; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    padding:32px; text-align:center;
  }}
  .icon {{ font-size:52px; color:#d93025; }}
  h1 {{ margin:0; font-size:24px; font-weight:600; }}
  .reason {{ color:#3c4043; max-width:580px; line-height:1.55; }}
  .url {{ font-family:ui-monospace,Consolas,monospace; font-size:12.5px; color:#c5221f;
          background:#fce8e6; border-radius:8px; padding:8px 12px; max-width:640px; word-break:break-all; }}
  .suggest {{ color:#5f6368; }}
  .suggest a {{ color:#1a73e8; }}
  .row {{ display:flex; gap:10px; margin-top:10px; }}
  button {{ border:0; border-radius:18px; padding:9px 22px; font:600 13px system-ui,sans-serif; cursor:pointer; }}
  #back {{ background:#1a73e8; color:#fff; }}
  #go {{ background:transparent; color:#5f6368; text-decoration:underline; }}
  .adv {{ color:#80868b; font-size:11.5px; margin-top:6px; }}
</style></head>
<body>
  <div class="icon">&#9888;</div>
  <h1>{headline}</h1>
  <div class="url">{shown}</div>
  <div class="reason">{reason}</div>
  {suggest}
  <div class="row">
    <button id="back">Back to safety</button>
    <button id="go">Proceed to {host} (unsafe)</button>
  </div>
  <div class="adv">Checked locally by rust-chrome heuristics &middot; not a Google Safe Browsing verdict</div>
<script>
  const TOKEN = {token_json};
  document.getElementById('back').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'cancel', s: TOKEN }}));
  document.getElementById('go').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'proceed', s: TOKEN }}));
  var sug = document.getElementById('sug');
  if (sug) sug.onclick = (e) => {{ e.preventDefault(); window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: window.__RC_SUG || sug.textContent }})); }};
</script>
</body></html>"#,
    )
}

pub fn history_html(entries: &[HistoryEntry]) -> String {
    let mut rows = String::new();
    for e in entries.iter().rev().take(200) {
        let title = html_escape(if e.title.is_empty() { &e.url } else { &e.title });
        let url = html_escape(&e.url);
        rows.push_str(&format!(
            "<div class=\"row\" data-u=\"{url}\"><span class=\"dot\">&#128279;</span><span class=\"grow\"><div class=\"t\">{title}</div><div class=\"u\">{url}</div></span></div>"
        ));
    }
    let empty = if entries.is_empty() {
        "<div class=\"empty\">No history yet</div>"
    } else {
        ""
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>History</title><style>
  html,body {{ margin:0; height:100%; }}
  body {{ background:#fff; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  header {{ padding:22px 28px 12px; border-bottom:1px solid #dadce0; }}
  h1 {{ margin:0 0 4px; font-size:20px; font-weight:500; }}
  .sub {{ color:#5f6368; font-size:12px; }}
  .row {{ display:flex; gap:12px; align-items:center; padding:10px 28px; cursor:pointer; border-bottom:1px solid #f1f3f4; }}
  .row:hover {{ background:#f8f9fa; }}
  .dot {{ color:#5f6368; }}
  .grow {{ flex:1 1 auto; overflow:hidden; }}
  .t {{ white-space:nowrap; text-overflow:ellipsis; overflow:hidden; }}
  .u {{ color:#5f6368; font-size:12px; white-space:nowrap; text-overflow:ellipsis; overflow:hidden; }}
  .empty {{ padding:40px; color:#5f6368; text-align:center; }}
</style></head>
<body>
  <header><h1>History</h1><div class="sub">{n} entries &middot; Ctrl+H</div></header>
  {empty}{rows}
<script>
  document.querySelectorAll('.row[data-u]').forEach(r => {{
    r.onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: r.getAttribute('data-u') }}));
  }});
</script>
</body></html>"#,
        n = entries.len(),
    )
}

pub fn downloads_html(entries: &[DownloadEntry]) -> String {
    let mut rows = String::new();
    for d in entries.iter().rev() {
        let name = html_escape(if d.filename.is_empty() { "download" } else { &d.filename });
        let url = html_escape(&d.url);
        let path = html_escape(&d.path);
        let (badge_cls, status_text) = match d.status {
            DownloadStatus::InProgress => ("prog", "Downloading..."),
            DownloadStatus::Completed => ("ok", "Completed"),
            DownloadStatus::Failed => ("err", "Failed / Cancelled"),
        };
        let warn = if d.dangerous {
            "<span class=\"warn\">&#9888; Executable / potentially dangerous</span>"
        } else {
            ""
        };
        let actions = if d.status == DownloadStatus::Completed {
            if d.dangerous {
                format!(
                    "<button class=\"btn\" data-rev=\"{}\">Show in folder</button>",
                    d.id
                )
            } else {
                format!(
                    "<button class=\"btn pri\" data-open=\"{}\">Open</button><button class=\"btn\" data-rev=\"{}\">Show in folder</button>",
                    d.id, d.id
                )
            }
        } else {
            String::new()
        };
        rows.push_str(&format!(
            "<div class=\"card\"><div class=\"top\"><span class=\"name\">{name}</span><span class=\"badge {badge_cls}\">{status_text}</span>{warn}</div><div class=\"meta\">{url}</div><div class=\"meta\">{path}</div><div class=\"acts\">{actions}</div></div>"
        ));
    }
    let empty = if entries.is_empty() {
        "<div class=\"empty\">No downloads yet</div>"
    } else {
        ""
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Downloads</title><style>
  html,body {{ margin:0; height:100%; }}
  body {{ background:#fff; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  header {{ display:flex; align-items:center; justify-content:space-between; padding:22px 28px 12px; border-bottom:1px solid #dadce0; }}
  h1 {{ margin:0 0 4px; font-size:20px; font-weight:500; }}
  .sub {{ color:#5f6368; font-size:12px; }}
  .wrap {{ padding:16px 28px; display:flex; flex-direction:column; gap:10px; max-width:840px; }}
  .card {{ border:1px solid #dadce0; border-radius:10px; padding:12px 16px; display:flex; flex-direction:column; gap:5px; }}
  .top {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}
  .name {{ font-weight:600; font-size:14px; word-break:break-all; }}
  .badge {{ font-size:11px; padding:2px 8px; border-radius:10px; background:#f1f3f4; color:#5f6368; }}
  .badge.prog {{ background:#e8f0fe; color:#1967d2; }}
  .badge.ok {{ background:#e6f4ea; color:#137333; }}
  .badge.err {{ background:#fce8e6; color:#c5221f; }}
  .warn {{ font-size:11px; padding:2px 8px; border-radius:10px; background:#fef7e0; color:#b06000; font-weight:600; }}
  .meta {{ color:#5f6368; font-size:12px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }}
  .acts {{ display:flex; gap:8px; margin-top:4px; }}
  .btn {{ border:1px solid #dadce0; background:#fff; color:#202124; border-radius:16px; padding:5px 14px; font:12px system-ui,sans-serif; cursor:pointer; }}
  .btn:hover {{ background:#f1f3f4; }}
  .btn.pri {{ background:#1a73e8; border-color:#1a73e8; color:#fff; }}
  .btn.pri:hover {{ background:#1765cc; }}
  .empty {{ padding:40px; color:#5f6368; text-align:center; }}
</style></head>
<body>
  <header>
    <div><h1>Downloads</h1><div class="sub">{n} items &middot; Ctrl+J</div></div>
    <button class="btn" id="clear">Clear list</button>
  </header>
  <div class="wrap">{empty}{rows}</div>
<script>
  document.getElementById('clear').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'clear_downloads' }}));
  document.querySelectorAll('[data-open]').forEach(b => {{
    b.onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'open_download', i: +b.getAttribute('data-open') }}));
  }});
  document.querySelectorAll('[data-rev]').forEach(b => {{
    b.onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'reveal_download', i: +b.getAttribute('data-rev') }}));
  }});
</script>
</body></html>"#,
        n = entries.len(),
    )
}

pub fn bookmarks_html(entries: &[Bookmark]) -> String {
    let mut rows = String::new();
    for (idx, b) in entries.iter().enumerate() {
        let title = html_escape(if b.title.is_empty() { &b.url } else { &b.title });
        let url = html_escape(&b.url);
        rows.push_str(&format!(
            "<div class=\"row\" data-u=\"{url}\"><span class=\"dot\">&#9733;</span><span class=\"grow\"><div class=\"t\">{title}</div><div class=\"u\">{url}</div></span><button class=\"btn\" data-del=\"{idx}\">Remove</button></div>"
        ));
    }
    let empty = if entries.is_empty() {
        "<div class=\"empty\">No bookmarks yet</div>"
    } else {
        ""
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Bookmarks</title><style>
  html,body {{ margin:0; height:100%; }}
  body {{ background:#fff; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  header {{ padding:22px 28px 12px; border-bottom:1px solid #dadce0; }}
  h1 {{ margin:0 0 4px; font-size:20px; font-weight:500; }}
  .sub {{ color:#5f6368; font-size:12px; }}
  .row {{ display:flex; gap:12px; align-items:center; padding:10px 28px; cursor:pointer; border-bottom:1px solid #f1f3f4; }}
  .row:hover {{ background:#f8f9fa; }}
  .dot {{ color:#f4b400; font-size:16px; }}
  .grow {{ flex:1 1 auto; overflow:hidden; }}
  .t {{ white-space:nowrap; text-overflow:ellipsis; overflow:hidden; font-weight:500; }}
  .u {{ color:#5f6368; font-size:12px; white-space:nowrap; text-overflow:ellipsis; overflow:hidden; }}
  .btn {{ border:1px solid #dadce0; background:#fff; color:#202124; border-radius:16px; padding:4px 12px; font:12px system-ui,sans-serif; cursor:pointer; }}
  .btn:hover {{ background:#fce8e6; border-color:#f28b82; color:#c5221f; }}
  .empty {{ padding:40px; color:#5f6368; text-align:center; }}
</style></head>
<body>
  <header><h1>Bookmarks</h1><div class="sub">{n} saved</div></header>
  {empty}{rows}
<script>
  document.querySelectorAll('.row[data-u]').forEach(r => {{
    r.onclick = (e) => {{
      if (e.target.hasAttribute('data-del')) return;
      window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: r.getAttribute('data-u') }}));
    }};
  }});
  document.querySelectorAll('[data-del]').forEach(b => {{
    b.onclick = (e) => {{
      e.stopPropagation();
      window.ipc.postMessage(JSON.stringify({{ c: 'bookmark_remove', i: +b.getAttribute('data-del') }}));
    }};
  }});
</script>
</body></html>"#,
        n = entries.len(),
    )
}

pub fn error_html(url: &str, reason: &str) -> String {
    let shown_url = html_escape(&url.chars().take(300).collect::<String>());
    let shown_reason = html_escape(reason);
    let url_json = json_for_script(url, "\"rustchrome://newtab\"");
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Page failed to load</title><style>
  html,body {{ margin:0; height:100%; }}
  body {{
    display:flex; flex-direction:column; align-items:center; justify-content:center; gap:14px;
    background:#fff; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; padding:32px; text-align:center;
  }}
  .icon {{ font-size:48px; color:#5f6368; }}
  h1 {{ margin:0; font-size:22px; font-weight:500; }}
  .url {{ font-family:ui-monospace,Consolas,monospace; font-size:12.5px; color:#5f6368;
          background:#f1f3f4; border-radius:8px; padding:8px 12px; max-width:640px; word-break:break-all; }}
  .reason {{ color:#c5221f; font-size:13px; }}
  .row {{ display:flex; gap:10px; margin-top:8px; }}
  button {{ border:1px solid #dadce0; border-radius:18px; padding:8px 20px; font:600 13px system-ui,sans-serif; cursor:pointer; background:#fff; color:#202124; }}
  button.pri {{ border:0; background:#1a73e8; color:#fff; }}
</style></head>
<body>
  <div class="icon">&#9888;</div>
  <h1>This site can&rsquo;t be reached</h1>
  <div class="url">{shown_url}</div>
  <div class="reason">{shown_reason}</div>
  <div class="row">
    <button class="pri" id="retry">Reload</button>
    <button id="home">Back to New Tab</button>
  </div>
<script>
  const TARGET = {url_json};
  document.getElementById('retry').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: TARGET }}));
  document.getElementById('home').onclick = () => window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: 'rustchrome://newtab' }}));
</script>
</body></html>"#
    )
}

pub fn settings_html(s: &Settings, incognito: bool, env_hw_accel: bool) -> String {
    let home = html_escape(&s.home);
    let search_val = html_escape(&s.search_url);
    let dark_checked = if s.theme == "dark" { "checked" } else { "" };
    let ad_checked = if s.adblock { "checked" } else { "" };
    let restore_checked = if s.restore_session { "checked" } else { "" };
    let hw_checked = if s.hardware_acceleration { "checked" } else { "" };
    let hw_restart_note = if s.hardware_acceleration != env_hw_accel {
        "<div class=\"note\">Hardware acceleration changed. Restart rust-chrome for this change to take effect.</div>"
    } else {
        ""
    };
    let presets = [
        ("Google", "https://www.google.com/search?q={}"),
        ("Bing", "https://www.bing.com/search?q={}"),
        ("DuckDuckGo", "https://duckduckgo.com/?q={}"),
    ];
    let mut matched_preset = false;
    let mut search_opts = String::new();
    for (label, url) in presets {
        let sel = if s.search_url == url {
            matched_preset = true;
            " selected"
        } else {
            ""
        };
        let url_esc = html_escape(url);
        search_opts.push_str(&format!("<option value=\"{url_esc}\"{sel}>{label}</option>"));
    }
    let custom_sel = if matched_preset { "" } else { " selected" };
    search_opts.push_str(&format!("<option value=\"\" {custom_sel}>Custom</option>"));
    let mut ex_rows = String::new();
    for site in &s.adblock_exceptions {
        let esc_site = html_escape(site);
        ex_rows.push_str(&format!(
            "<div class=\"ex-row\"><span>{esc_site}</span><button class=\"btn\" data-unpause=\"{esc_site}\">Resume blocking</button></div>"
        ));
    }
    if ex_rows.is_empty() {
        ex_rows = "<div class=\"muted\">No paused sites</div>".into();
    }
    let inco_note = if incognito {
        "<div class=\"note\">Incognito session: changes apply to this session only.</div>"
    } else {
        ""
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Settings</title><style>
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:#f8f9fa; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  header {{ background:#fff; padding:22px 28px 14px; border-bottom:1px solid #dadce0; }}
  h1 {{ margin:0 0 4px; font-size:20px; font-weight:500; }}
  .sub {{ color:#5f6368; font-size:12px; }}
  .wrap {{ max-width:760px; padding:20px 28px 40px; display:flex; flex-direction:column; gap:14px; }}
  .card {{ background:#fff; border:1px solid #dadce0; border-radius:12px; padding:14px 18px; display:flex; flex-direction:column; gap:12px; }}
  .card h2 {{ margin:0; font-size:14px; color:#1a73e8; }}
  .row {{ display:flex; align-items:center; justify-content:space-between; gap:12px; }}
  .ex-row {{ display:flex; align-items:center; justify-content:space-between; padding:6px 0; border-top:1px solid #f1f3f4; }}
  .inp {{ width:320px; height:32px; border:1px solid #dadce0; border-radius:8px; padding:0 10px; font:13px system-ui,sans-serif; }}
  .btn {{ border:1px solid #dadce0; background:#fff; color:#202124; border-radius:16px; padding:6px 14px; font:12px system-ui,sans-serif; cursor:pointer; }}
  .btn:hover {{ background:#f1f3f4; }}
  .btn.pri {{ background:#1a73e8; border-color:#1a73e8; color:#fff; }}
  .btn.danger {{ color:#c5221f; border-color:#f28b82; }}
  .muted {{ color:#5f6368; font-size:12px; }}
  .note {{ background:#fef7e0; color:#b06000; padding:10px 14px; border-radius:8px; font-size:12px; }}
</style></head>
<body>
  <header><h1>Settings</h1><div class="sub">rustchrome://settings</div></header>
  <div class="wrap">
    {inco_note}
    {hw_restart_note}
    <div class="card">
      <h2>Appearance &amp; Startup</h2>
      <div class="row"><span>Dark theme</span><input type="checkbox" id="s-theme" {dark_checked}></div>
      <div class="row"><span>Restore previous session tabs on launch</span><input type="checkbox" id="s-restore" {restore_checked}></div>
      <div class="row"><span>Use hardware acceleration when available (requires restart)</span><input type="checkbox" id="s-hw" {hw_checked}></div>
      <div class="row"><span>Home page</span><div style="display:flex;gap:6px;"><input class="inp" id="s-home" value="{home}"><button class="btn pri" id="save-home">Save</button></div></div>
      <div class="row"><span>Search preset</span><select class="inp" id="s-search-preset">{search_opts}</select></div>
      <div class="row"><span>Search URL template (use &#123;&#125;)</span><div style="display:flex;gap:6px;"><input class="inp" id="s-search" value="{search_val}"><button class="btn pri" id="save-search">Save</button></div></div>
    </div>
    <div class="card">
      <h2>Privacy, Adblock &amp; Security</h2>
      <div class="row"><span>Block ads and trackers</span><input type="checkbox" id="s-ad" {ad_checked}></div>
      <div><div class="muted" style="margin-bottom:6px;">Sites with adblock paused:</div>{ex_rows}</div>
      <div class="row"><span>Security warning bypass list</span><button class="btn" id="s-reset">Reset allowed sites</button></div>
      <div class="row"><span>Clear browsing data (cookies, cache, history, downloads)</span><button class="btn danger" id="s-clear">Clear browsing data</button></div>
    </div>
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  document.getElementById('s-theme').onchange = () => post({{ c: 'theme' }});
  document.getElementById('s-restore').onchange = () => post({{ c: 'restore_session' }});
  document.getElementById('s-hw').onchange = () => post({{ c: 'hw_accel' }});
  document.getElementById('s-ad').onchange = () => post({{ c: 'adblock' }});
  document.getElementById('save-home').onclick = () => post({{ c: 'set_home', u: document.getElementById('s-home').value }});
  const searchInp = document.getElementById('s-search');
  document.getElementById('s-search-preset').onchange = (e) => {{
    if (e.target.value) {{
      searchInp.value = e.target.value;
      post({{ c: 'set_search', u: e.target.value }});
    }}
  }};
  document.getElementById('save-search').onclick = () => post({{ c: 'set_search', u: searchInp.value }});
  document.getElementById('s-reset').onclick = () => post({{ c: 'reset_warnings' }});
  document.getElementById('s-clear').onclick = () => post({{ c: 'cleardata' }});
  document.querySelectorAll('[data-unpause]').forEach(b => {{
    b.onclick = () => post({{ c: 'adblock_unpause', s: b.getAttribute('data-unpause') }});
  }});
</script>
</body></html>"#
    )
}

pub fn extensions_html(entries: &[ExtensionRecord], incognito: bool, status_msg: &str) -> String {
    let mut cards = String::new();
    for ext in entries {
        let id = html_escape(&ext.id);
        let name = html_escape(&ext.name);
        let ver = html_escape(&ext.version);
        let desc = html_escape(&ext.description);
        let path = html_escape(&ext.path);
        let checked = if ext.enabled { "checked" } else { "" };
        let mv = ext.manifest_version;
        let popup_btn = ext
            .popup_path
            .as_deref()
            .filter(|_| ext.enabled)
            .map(|p| {
                let p_esc = html_escape(p);
                format!("<button class=\"btn pri\" data-open-id=\"{id}\" data-open-page=\"{p_esc}\">Open popup</button>")
            })
            .unwrap_or_default();
        let opt_btn = ext
            .options_path
            .as_deref()
            .filter(|_| ext.enabled)
            .map(|p| {
                let p_esc = html_escape(p);
                format!("<button class=\"btn\" data-open-id=\"{id}\" data-open-page=\"{p_esc}\">Options</button>")
            })
            .unwrap_or_default();
        cards.push_str(&format!(
            "<div class=\"card\"><div class=\"top\"><span class=\"name\">{name}</span><span class=\"badge\">v{ver}</span><span class=\"badge\">MV{mv}</span><label class=\"tog\"><input type=\"checkbox\" data-toggle=\"{id}\" {checked}> Enabled</label></div><div class=\"desc\">{desc}</div><div class=\"meta\">ID: {id}</div><div class=\"meta\">Path: {path}</div><div class=\"acts\">{popup_btn}{opt_btn}<button class=\"btn danger\" data-rem=\"{id}\">Remove</button></div></div>"
        ));
    }
    let empty = if entries.is_empty() {
        "<div class=\"empty\">No Chrome extensions loaded yet. Load an unpacked extension folder containing <code>manifest.json</code>.</div>"
    } else {
        ""
    };
    let status_banner = if status_msg.trim().is_empty() {
        String::new()
    } else {
        let esc = html_escape(status_msg);
        format!("<div class=\"status\">{esc}</div>")
    };
    let loader_box = if incognito {
        "<div class=\"status warn\">Extensions are disabled in Incognito sessions. Switch to a regular profile to install or manage Chrome extensions.</div>".to_string()
    } else {
        r#"<div class="loader">
          <input id="ext-path" placeholder="Path to unpacked Chrome extension folder (manifest.json) or .zip package">
          <button class="btn" id="pick">Browse folder...</button>
          <button class="btn" id="pick-zip">Install .zip...</button>
          <button class="btn pri" id="load">Load</button>
        </div>"#.to_string()
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Extensions</title><style>
  html,body {{ margin:0; min-height:100%; }}
  body {{ background:#f8f9fa; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif; }}
  header {{ background:#fff; padding:22px 28px 14px; border-bottom:1px solid #dadce0; }}
  h1 {{ margin:0 0 4px; font-size:20px; font-weight:500; }}
  .sub {{ color:#5f6368; font-size:12px; }}
  .wrap {{ padding:18px 28px 40px; max-width:860px; display:flex; flex-direction:column; gap:12px; }}
  .loader {{ display:flex; gap:8px; background:#fff; border:1px solid #dadce0; border-radius:12px; padding:12px; }}
  .loader input {{ flex:1 1 auto; height:34px; border:1px solid #dadce0; border-radius:8px; padding:0 10px; font:13px system-ui,sans-serif; }}
  .status {{ background:#e8f0fe; color:#1967d2; padding:10px 14px; border-radius:8px; font-size:12.5px; }}
  .status.warn {{ background:#fef7e0; color:#b06000; }}
  .card {{ background:#fff; border:1px solid #dadce0; border-radius:12px; padding:14px 18px; display:flex; flex-direction:column; gap:6px; }}
  .top {{ display:flex; align-items:center; gap:8px; flex-wrap:wrap; }}
  .name {{ font-weight:600; font-size:15px; }}
  .badge {{ font-size:11px; padding:2px 8px; border-radius:10px; background:#f1f3f4; color:#5f6368; }}
  .tog {{ margin-left:auto; display:flex; align-items:center; gap:6px; font-size:12.5px; cursor:pointer; }}
  .desc {{ color:#3c4043; font-size:13px; }}
  .meta {{ color:#5f6368; font-size:12px; font-family:ui-monospace,Consolas,monospace; word-break:break-all; }}
  .acts {{ display:flex; gap:8px; margin-top:4px; }}
  .btn {{ border:1px solid #dadce0; background:#fff; color:#202124; border-radius:16px; padding:6px 14px; font:12px system-ui,sans-serif; cursor:pointer; white-space:nowrap; }}
  .btn:hover {{ background:#f1f3f4; }}
  .btn.pri {{ background:#1a73e8; border-color:#1a73e8; color:#fff; }}
  .btn.danger {{ color:#c5221f; border-color:#f28b82; }}
  .empty {{ padding:36px; text-align:center; color:#5f6368; background:#fff; border:1px dashed #dadce0; border-radius:12px; }}
  code {{ background:#f1f3f4; padding:2px 6px; border-radius:4px; }}
</style></head>
<body>
  <header>
    <h1>Chrome Extensions</h1>
    <div class="sub">{n} installed &middot; Unpacked Manifest V2 / V3 via Chromium WebView2</div>
  </header>
  <div class="wrap">
    {loader_box}
    {status_banner}
    {empty}
    {cards}
  </div>
<script>
  const post = (o) => window.ipc.postMessage(JSON.stringify(o));
  const pick = document.getElementById('pick');
  if (pick) pick.onclick = () => post({{ c: 'ext_pick' }});
  const pickZip = document.getElementById('pick-zip');
  if (pickZip) pickZip.onclick = () => post({{ c: 'ext_pick_zip' }});
  const load = document.getElementById('load');
  const inp = document.getElementById('ext-path');
  if (load && inp) {{
    load.onclick = () => {{ if (inp.value.trim()) post({{ c: 'ext_install', u: inp.value.trim() }}); }};
    inp.addEventListener('keydown', e => {{ if (e.key === 'Enter' && inp.value.trim()) post({{ c: 'ext_install', u: inp.value.trim() }}); }});
  }}
  document.querySelectorAll('[data-toggle]').forEach(el => {{
    el.onchange = () => post({{ c: 'ext_toggle', s: el.getAttribute('data-toggle'), b: el.checked }});
  }});
  document.querySelectorAll('[data-rem]').forEach(el => {{
    el.onclick = () => post({{ c: 'ext_remove', s: el.getAttribute('data-rem') }});
  }});
  document.querySelectorAll('[data-open-id]').forEach(el => {{
    el.onclick = () => post({{ c: 'ext_open', s: el.getAttribute('data-open-id'), u: el.getAttribute('data-open-page') }});
  }});
</script>
</body></html>"#,
        n = entries.len(),
    )
}

pub const HELP_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Help</title><style>
  html,body{margin:0;height:100%;}
  body{background:#fff;color:#202124;font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;padding:40px;box-sizing:border-box;}
  h1{font-size:22px;font-weight:500;}
  .card{border:1px solid #dadce0;border-radius:12px;padding:20px 24px;max-width:640px;margin-bottom:16px;}
  .card h2{margin:0 0 8px;font-size:16px;font-weight:500;}
  .card p{color:#5f6368;line-height:1.5;margin:0;}
  code{background:#f1f3f4;padding:2px 6px;border-radius:4px;}
</style></head>
<body>
  <h1>rust-chrome Help</h1>
  <div class="card"><h2>A lightweight Chromium browser</h2><p>Shell custom Rust + engine WebView2 (Chromium). Fitur: tab, profil terpisah, incognito, bookmark, riwayat, ad-block, peringatan keamanan, print, find, mode layar penuh.</p></div>
  <div class="card"><h2>Shortcut utama</h2><p><code>Ctrl+T</code> tab baru &middot; <code>Ctrl+W</code> tutup tab &middot; <code>Ctrl+L</code> url bar &middot; <code>Ctrl+R</code>/<code>F5</code> reload &middot; <code>Ctrl+Shift+N</code> incognito &middot; <code>Ctrl+P</code> print &middot; <code>Ctrl+F</code> cari di halaman &middot; <code>Ctrl+H</code> riwayat &middot; <code>F12</code> devtools.</p></div>
  <div class="card"><h2>Tentang keamanan</h2><p>Indikator aman/tidak-aman mengikuti model Chrome. Situs yang tampak berbahaya (lookalike/imitasi brand, TLD abusif, IP mentah) diblokir dengan interstitial <code>rustchrome://warning</code> yang terisolasi origin-nya.</p></div>
</body></html>"#;

pub const SHORTCUTS_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Keyboard shortcuts</title><style>
  html,body{margin:0;height:100%;}
  body{background:#fff;color:#202124;font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;padding:40px;box-sizing:border-box;}
  h1{font-size:22px;font-weight:500;}
  table{border-collapse:collapse;min-width:560px;}
  td{padding:9px 16px 9px 0;border-bottom:1px solid #f1f3f4;}
  kbd{background:#f1f3f4;border:1px solid #dadce0;border-radius:4px;padding:2px 7px;font:12px ui-monospace,Consolas,monospace;}
</style></head>
<body>
  <h1>Keyboard shortcuts</h1>
  <table>
  <tr><td><kbd>Ctrl</kbd>+<kbd>T</kbd></td><td>New tab</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>W</kbd></td><td>Close tab</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd></td><td>Reopen closed tab</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>N</kbd></td><td>New Incognito session</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>Tab</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd></td><td>Next / previous tab</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>L</kbd></td><td>Focus address bar</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>R</kbd> / <kbd>F5</kbd></td><td>Reload</td></tr>
  <tr><td><kbd>Alt</kbd>+<kbd>Left</kbd> / <kbd>Alt</kbd>+<kbd>Right</kbd></td><td>Back / Forward</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>-</kbd> / <kbd>Ctrl</kbd>+<kbd>0</kbd></td><td>Zoom in / out / reset</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>H</kbd></td><td>History</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>J</kbd></td><td>Downloads</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>P</kbd></td><td>Print</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>F</kbd></td><td>Find in page</td></tr>
  <tr><td><kbd>F11</kbd></td><td>Full screen</td></tr>
  <tr><td><kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Del</kbd></td><td>Delete browsing data</td></tr>
  <tr><td><kbd>F12</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd></td><td>Developer tools</td></tr>
  </table>
</body></html>"#;

pub fn start_html(incognito: bool) -> String {
    let hint = if incognito {
        "Incognito — history and cookies are not saved"
    } else {
        "Chromium engine via WebView2 &middot; Rust shell &middot; ads blocked"
    };
    let logo = if incognito { "\u{1F575} " } else { "" };
    let title = if incognito { "Incognito" } else { "New Tab" };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>{title}</title><style>
  html,body {{ margin:0; height:100%; }}
  body {{
    display:flex; flex-direction:column; align-items:center; justify-content:center; gap:24px;
    background:#fff; color:#202124; font:14px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
  }}
  .logo {{ font:600 52px system-ui,"Segoe UI",Roboto,Arial,sans-serif; letter-spacing:-2.5px; }}
  .logo b {{ color:#4285f4; }}
  form {{ display:flex; gap:10px; }}
  input {{
    width:min(580px,72vw); height:46px; border-radius:23px; border:1px solid #dfe1e5;
    padding:0 20px; font:15px system-ui,"Segoe UI",Roboto,Arial,sans-serif; outline:none;
  }}
  input:focus {{ border-color:rgba(32,33,36,0); box-shadow:0 1px 8px rgba(32,33,36,.24); }}
  .hint {{ color:#5f6368; font-size:12px; }}
</style></head>
<body>
  <div class="logo">{logo}<span>rust</span><b>-chrome</b></div>
  <form id="f"><input id="q" autofocus spellcheck="false" autocomplete="off" placeholder="Search or type a URL"></form>
  <div class="hint">{hint}</div>
<script>
  const q = document.getElementById('q');
  document.getElementById('f').addEventListener('submit', e => {{
    e.preventDefault();
    window.ipc.postMessage(JSON.stringify({{ c: 'nav', u: q.value }}));
  }});
</script>
</body></html>"#,
    )
}

#[cfg(not(target_os = "windows"))]
pub const HOTKEY_JS: &str = r#"document.addEventListener('keydown', function(e){
    var k = (e.key || '').toLowerCase();
    var mod = e.ctrlKey && !e.shiftKey && !e.altKey;
    var send = function(x){ window.ipc.postMessage(JSON.stringify(x)); };
    if (mod && k === 'l') { e.preventDefault(); send({c:'key', k:'l'}); }
    else if (mod && k === 't') { e.preventDefault(); send({c:'key', k:'t'}); }
    else if (mod && k === 'w') { e.preventDefault(); send({c:'key', k:'w'}); }
    else if ((mod && k === 'r') || e.key === 'F5') { e.preventDefault(); send({c:'key', k:'r'}); }
    else if (mod && k === 'p') { e.preventDefault(); send({c:'print'}); }
    else if (mod && k === 'f') { e.preventDefault(); send({c:'find'}); }
    else if (mod && k === 'h') { e.preventDefault(); send({c:'history'}); }
    else if (mod && k === 'j') { e.preventDefault(); send({c:'downloads'}); }
    else if (e.ctrlKey && e.shiftKey && k === 't') { e.preventDefault(); send({c:'key', k:'reopen'}); }
    else if (e.ctrlKey && e.shiftKey && k === 'n') { e.preventDefault(); send({c:'incognito'}); }
    else if (e.ctrlKey && e.key === 'Tab') { e.preventDefault(); send({c:'key', k: e.shiftKey ? 'prev_tab' : 'next_tab'}); }
    else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); send({c:'key', k:'back'}); }
    else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); send({c:'key', k:'forward'}); }
    else if (mod && (k === '=' || k === '+')) { e.preventDefault(); send({c:'key', k:'zoom_in'}); }
    else if (mod && k === '-') { e.preventDefault(); send({c:'key', k:'zoom_out'}); }
    else if (mod && k === '0') { e.preventDefault(); send({c:'key', k:'zoom_reset'}); }
    else if (e.key === 'F11') { e.preventDefault(); send({c:'fullscreen'}); }
    else if ((e.ctrlKey && e.shiftKey && k === 'i') || e.key === 'F12') { e.preventDefault(); send({c:'key', k:'devtools'}); }
  }, true);"#;

pub const HTTP_WARN_JS: &str = r#"(function(){
  if (location.protocol !== 'http:') return;
  function update(){
    var pw = document.querySelector('input[type=password]');
    var msg = pw
      ? '\u26A0 Not secure: this connection is unencrypted. Do not enter passwords or card details.'
      : '\u26A0 Not secure: this connection is unencrypted and can be intercepted or modified.';
    var d = document.getElementById('__rc_http_warn');
    if (!d) {
      d = document.createElement('div');
      d.id = '__rc_http_warn';
      d.style.cssText = 'position:fixed;top:0;left:0;right:0;z-index:2147483647;'
        + 'background:#c5221f;color:#fff;font:600 12px system-ui,sans-serif;'
        + 'padding:7px 14px;text-align:center;';
      (document.body || document.documentElement).appendChild(d);
    }
    if (d.textContent !== msg) d.textContent = msg;
  }
  function boot(){
    update();
    if (!window.__rc_http_mo && (document.body || document.documentElement)) {
      window.__rc_http_mo = new MutationObserver(function(muts){
        for (var i = 0; i < muts.length; i++) {
          var t = muts[i].target;
          if (t && t.id === '__rc_http_warn') continue;
          if (document.querySelector('input[type=password]')) { update(); break; }
        }
      });
      window.__rc_http_mo.observe(document.body || document.documentElement, {childList:true, subtree:true});
    }
  }
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot, {once:true});
  } else { boot(); }
})();"#;

pub const FIND_BAR_JS: &str = r#"(function(){
  var id='__rc_find';
  var ex=document.getElementById(id);
  if(ex){ ex.remove(); return; }
  var d=document.createElement('div');
  d.id=id;
  d.innerHTML='<input id="__rc_find_q" placeholder="Find in page"><span id="__rc_find_prev">&#8593;</span><span id="__rc_find_next">&#8595;</span><span id="__rc_find_close">&#10005;</span>';
  d.style.cssText='position:fixed;top:10px;right:14px;z-index:2147483647;display:flex;gap:6px;align-items:center;background:#fff;border:1px solid #dadce0;border-radius:8px;padding:6px 8px;box-shadow:0 2px 10px rgba(0,0,0,.28);';
  document.documentElement.appendChild(d);
  var q=d.querySelector('#__rc_find_q');
  q.style.cssText='border:0;outline:none;width:170px;background:transparent;color:#202124;font:13px system-ui,sans-serif;';
  var step=d.querySelectorAll('span'); for(var i=0;i<step.length;i++){ step[i].style.cssText='cursor:pointer;padding:2px 6px;border-radius:4px;color:#5f6368;'; }
  var go=function(back){ if(q.value) window.find(q.value, false, back, true); };
  d.querySelector('#__rc_find_next').onclick=function(){go(false);};
  d.querySelector('#__rc_find_prev').onclick=function(){go(true);};
  d.querySelector('#__rc_find_close').onclick=function(){d.remove();};
  q.addEventListener('keydown',function(e){ if(e.key==='Enter'){e.preventDefault(); go(e.shiftKey);} if(e.key==='Escape'){d.remove();} });
  q.focus(); q.select();
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_protocol_url_roundtrip() {
        let wv = to_webview_url("rustchrome://history").unwrap();
        assert_eq!(wv, "https://rustchrome.localhost/history");
        assert!(is_internal_webview_url(&wv));
        assert_eq!(from_webview_url(&wv).as_deref(), Some("rustchrome://history"));

        let warn = to_webview_url("rustchrome://warning?token=abc123").unwrap();
        assert_eq!(warn, "https://rustchrome.localhost/warning?token=abc123");
        assert_eq!(
            from_webview_url(&warn).as_deref(),
            Some("rustchrome://warning?token=abc123")
        );
    }

    #[test]
    fn rejects_spoofed_internal_urls() {
        assert!(!is_internal_webview_url("http://rustchrome.localhost/newtab"));
        assert!(!is_internal_webview_url("https://rustchrome.localhost.evil.com/newtab"));
        assert!(!is_internal_webview_url("about:blank"));
    }

    #[test]
    fn warning_html_escapes_xss_payloads() {
        let t = Threat {
            fake: true,
            reason: "bad <img src=x onerror=alert(1)>".into(),
            suggested: Some("https://google.com".into()),
        };
        let html = warning_html("https://evil.com/<script>alert(1)</script>", &t, "tok1");
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("<img src=x"));
    }

    #[test]
    fn downloads_html_escapes_and_guards_executables() {
        let items = vec![
            DownloadEntry {
                id: 1,
                url: "https://example.com/<bad>.exe".into(),
                filename: "<evil>.exe".into(),
                path: "C:\\Downloads\\evil.exe".into(),
                status: DownloadStatus::Completed,
                dangerous: true,
            },
            DownloadEntry {
                id: 2,
                url: "https://example.com/doc.pdf".into(),
                filename: "doc.pdf".into(),
                path: "C:\\Downloads\\doc.pdf".into(),
                status: DownloadStatus::Completed,
                dangerous: false,
            },
        ];
        let html = downloads_html(&items);
        assert!(!html.contains("<evil>.exe"));
        assert!(html.contains("&lt;evil&gt;.exe"));
        assert!(!html.contains(r#"data-open="1""#));
        assert!(html.contains(r#"data-rev="1""#));
        assert!(html.contains(r#"data-open="2""#));
    }

    #[test]
    fn extensions_and_settings_html_escape_fields() {
        let exts = vec![ExtensionRecord {
            id: "ext1".into(),
            name: "<script>Ext</script>".into(),
            version: "1.0".into(),
            description: "Desc <b>ok</b>".into(),
            manifest_version: 3,
            path: "C:\\ext".into(),
            popup_path: Some("popup.html".into()),
            options_path: Some("options.html".into()),
            enabled: true,
        }];
        let html = extensions_html(&exts, false, "Loaded <ok>");
        assert!(!html.contains("<script>Ext</script>"));
        assert!(html.contains("&lt;script&gt;Ext&lt;/script&gt;"));
        assert!(html.contains(r#"data-open-page="popup.html""#));
        assert!(html.contains(r#"data-open-page="options.html""#));
        assert!(html.contains("Loaded &lt;ok&gt;"));

        let s_html = settings_html(&Settings::default(), false, true);
        assert!(s_html.contains("rustchrome://settings"));
        assert!(s_html.contains("s-search-preset"));
        assert!(s_html.contains("s-hw"));
        assert!(!s_html.contains("Restart rust-chrome"));

        let s_restart = settings_html(
            &Settings {
                hardware_acceleration: false,
                ..Settings::default()
            },
            false,
            true,
        );
        assert!(s_restart.contains("Restart rust-chrome"));

        let err = error_html("https://bad.</script><script>alert(1)</script>.test/", "ERR_NAME_NOT_RESOLVED");
        assert!(!err.contains("</script><script>"));
        assert!(!err.contains("<script>alert(1)</script>"));
        assert!(err.contains("&lt;/script&gt;"));
        assert!(err.contains("ERR_NAME_NOT_RESOLVED"));
    }
}
