use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::storage::{data_dir_for, unix_now_secs};

pub const MAX_SAVED_PASSWORDS: usize = 2000;
const VAULT_MAGIC: &[u8] = b"RC_DPAPI_V1\0";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SavedCredential {
    pub id: u64,
    pub origin: String,
    pub name: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScannedCsvInfo {
    pub path: String,
    pub filename: String,
    pub total_rows: usize,
    pub new_rows: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPasswordSave {
    pub tab_id: u64,
    pub origin: String,
    pub name: String,
    pub username: String,
    pub password: String,
    pub is_update: bool,
}

pub fn canonical_credential_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme).ok()?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = parsed.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host == "rustchrome.localhost" {
        return None;
    }
    let port_suffix = match parsed.port() {
        Some(p) if !((scheme == "https" && p == 443) || (scheme == "http" && p == 80)) => {
            format!(":{p}")
        }
        _ => String::new(),
    };
    Some(format!("{scheme}://{host}{port_suffix}"))
}

pub fn is_autofillable_origin(origin: &str) -> bool {
    let Ok(parsed) = Url::parse(origin) else {
        return false;
    };
    let scheme = parsed.scheme();
    if scheme == "https" {
        return true;
    }
    if scheme == "http" {
        let host = parsed.host_str().unwrap_or("");
        return host == "localhost" || host == "127.0.0.1";
    }
    false
}

pub fn display_site_name(raw_name: &str, origin: &str) -> String {
    let clean: String = raw_name
        .trim()
        .replace(['\r', '\n', '\t'], " ")
        .chars()
        .take(80)
        .collect();
    if !clean.is_empty() {
        return clean;
    }
    Url::parse(origin)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| origin.to_string())
}

#[cfg(target_os = "windows")]
fn dpapi_protect(plain: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len().try_into().ok()?,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptProtectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok.is_err() || output.pbData.is_null() {
        return None;
    }
    let out = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe {
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(output.pbData as _)));
    }
    Some(out)
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(cipher: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: cipher.len().try_into().ok()?,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok.is_err() || output.pbData.is_null() {
        return None;
    }
    let out = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe {
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(output.pbData as _)));
    }
    Some(out)
}

#[cfg(not(target_os = "windows"))]
fn dpapi_protect(plain: &[u8]) -> Option<Vec<u8>> {
    Some(plain.to_vec())
}

#[cfg(not(target_os = "windows"))]
fn dpapi_unprotect(cipher: &[u8]) -> Option<Vec<u8>> {
    Some(cipher.to_vec())
}

pub fn save_vault_at(path: &Path, creds: &[SavedCredential]) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    let Ok(json) = serde_json::to_vec(creds) else {
        return false;
    };
    let Some(protected) = dpapi_protect(&json) else {
        return false;
    };
    let mut blob = Vec::with_capacity(VAULT_MAGIC.len() + protected.len());
    blob.extend_from_slice(VAULT_MAGIC);
    blob.extend_from_slice(&protected);
    let tmp = path.with_extension("vault.tmp");
    if std::fs::write(&tmp, &blob).is_err() {
        return false;
    }
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return std::fs::write(path, &blob).is_ok();
    }
    true
}

pub fn load_vault_at(path: &Path) -> Vec<SavedCredential> {
    let Ok(raw) = std::fs::read(path) else {
        return Vec::new();
    };
    let Some(cipher) = raw.strip_prefix(VAULT_MAGIC) else {
        return Vec::new();
    };
    let Some(plain) = dpapi_unprotect(cipher) else {
        return Vec::new();
    };
    serde_json::from_slice::<Vec<SavedCredential>>(&plain).unwrap_or_default()
}

pub fn load_vault(profile: &str) -> Vec<SavedCredential> {
    load_vault_at(&data_dir_for(profile).join("passwords.vault"))
}

pub fn save_vault(profile: &str, creds: &[SavedCredential]) {
    let _ = save_vault_at(&data_dir_for(profile).join("passwords.vault"), creds);
}

pub fn upsert_credential(
    creds: &mut Vec<SavedCredential>,
    origin_raw: &str,
    name_raw: &str,
    username_raw: &str,
    password: &str,
    note_raw: &str,
) -> Option<bool> {
    let origin = canonical_credential_origin(origin_raw)?;
    let username: String = username_raw.trim().chars().take(160).collect();
    if username.is_empty() || password.is_empty() || password.len() > 512 {
        return None;
    }
    let name = display_site_name(name_raw, &origin);
    let note: String = note_raw.trim().chars().take(512).collect();
    let now = unix_now_secs();
    if let Some(existing) = creds
        .iter_mut()
        .find(|c| c.origin == origin && c.username == username)
    {
        let changed = existing.password != password || existing.name != name || existing.note != note;
        existing.password = password.to_string();
        existing.name = name;
        if !note.is_empty() {
            existing.note = note;
        }
        existing.updated_at = now;
        return Some(changed);
    }
    if creds.len() >= MAX_SAVED_PASSWORDS {
        return None;
    }
    let next_id = creds.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    creds.push(SavedCredential {
        id: next_id,
        origin,
        name,
        username,
        password: password.to_string(),
        note,
        created_at: now,
        updated_at: now,
    });
    Some(true)
}

fn parse_csv_rows(raw: &str) -> Vec<Vec<String>> {
    let text = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' => in_quotes = true,
                ',' => {
                    cur_row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    cur_row.push(std::mem::take(&mut field));
                    if cur_row.iter().any(|c| !c.trim().is_empty()) {
                        rows.push(std::mem::take(&mut cur_row));
                    } else {
                        cur_row.clear();
                    }
                }
                '\n' => {
                    cur_row.push(std::mem::take(&mut field));
                    if cur_row.iter().any(|c| !c.trim().is_empty()) {
                        rows.push(std::mem::take(&mut cur_row));
                    } else {
                        cur_row.clear();
                    }
                }
                _ => field.push(ch),
            }
        }
    }
    if !field.is_empty() || !cur_row.is_empty() {
        cur_row.push(field);
        if cur_row.iter().any(|c| !c.trim().is_empty()) {
            rows.push(cur_row);
        }
    }
    rows
}

/// Parse Chrome Passwords CSV (`name,url,username,password,note`).
/// Returns `(origin, name, username, password, note)` tuples.
pub fn parse_chrome_passwords_csv(raw: &str) -> Vec<(String, String, String, String, String)> {
    let rows = parse_csv_rows(raw);
    if rows.is_empty() {
        return Vec::new();
    }
    let header: Vec<String> = rows[0]
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let idx_url = header
        .iter()
        .position(|h| h == "url" || h == "origin" || h == "signon_realm" || h == "website");
    let idx_user = header
        .iter()
        .position(|h| h == "username" || h == "user" || h == "login_uri_username" || h == "email");
    let idx_pass = header.iter().position(|h| h == "password" || h == "pass");
    let idx_name = header.iter().position(|h| h == "name" || h == "title");
    let idx_note = header.iter().position(|h| h == "note" || h == "notes");

    let (Some(u_i), Some(usr_i), Some(pw_i)) = (idx_url, idx_user, idx_pass) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for r in rows.iter().skip(1).take(MAX_SAVED_PASSWORDS) {
        let Some(raw_url) = r.get(u_i) else {
            continue;
        };
        let Some(origin) = canonical_credential_origin(raw_url) else {
            continue;
        };
        let username = r.get(usr_i).map(|s| s.trim()).unwrap_or("");
        let password = r.get(pw_i).map(String::as_str).unwrap_or("");
        if username.is_empty() || password.is_empty() {
            continue;
        }
        let name = idx_name
            .and_then(|i| r.get(i))
            .map(|s| display_site_name(s, &origin))
            .unwrap_or_else(|| display_site_name("", &origin));
        let note = idx_note
            .and_then(|i| r.get(i))
            .map(|s| s.trim().chars().take(512).collect())
            .unwrap_or_default();
        out.push((origin, name, username.to_string(), password.to_string(), note));
    }
    out
}

fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

pub fn export_chrome_passwords_csv(creds: &[SavedCredential]) -> String {
    let mut out = String::from("name,url,username,password,note\r\n");
    for c in creds {
        out.push_str(&format!(
            "{},{},{},{},{}\r\n",
            csv_escape(&c.name),
            csv_escape(&c.origin),
            csv_escape(&c.username),
            csv_escape(&c.password),
            csv_escape(&c.note)
        ));
    }
    out
}

pub fn import_chrome_csv_into(
    creds: &mut Vec<SavedCredential>,
    raw: &str,
) -> (usize, usize) {
    let parsed = parse_chrome_passwords_csv(raw);
    let total = parsed.len();
    let mut added_or_updated = 0usize;
    for (origin, name, username, password, note) in parsed {
        if let Some(true) = upsert_credential(creds, &origin, &name, &username, &password, &note) {
            added_or_updated += 1;
        }
    }
    (total, added_or_updated)
}

fn looks_like_chrome_password_csv(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > 8 * 1024 * 1024 {
        return false;
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return false;
    };
    let first_line = raw
        .strip_prefix('\u{feff}')
        .unwrap_or(&raw)
        .lines()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    first_line.contains("username") && first_line.contains("password") && first_line.contains("url")
}

pub fn scan_downloads_for_chrome_csv(
    extra_dl_dir: Option<&str>,
    existing: &[SavedCredential],
) -> Option<ScannedCsvInfo> {
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(custom) = extra_dl_dir.map(str::trim).filter(|s| !s.is_empty()) {
        search_dirs.push(PathBuf::from(custom));
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let dl = PathBuf::from(home).join("Downloads");
        if !search_dirs.iter().any(|d| d == &dl) {
            search_dirs.push(dl);
        }
    }
    let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for dir in search_dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for ent in entries.flatten() {
            let p = ent.path();
            if !p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
            {
                continue;
            }
            if !looks_like_chrome_password_csv(&p) {
                continue;
            }
            let modified = ent
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            candidates.push((modified, p));
        }
    }
    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    let (_, best) = candidates.into_iter().next()?;
    let raw = std::fs::read_to_string(&best).ok()?;
    let parsed = parse_chrome_passwords_csv(&raw);
    if parsed.is_empty() {
        return None;
    }
    let new_rows = parsed
        .iter()
        .filter(|(origin, _, username, password, _)| {
            !existing
                .iter()
                .any(|c| &c.origin == origin && &c.username == username && &c.password == password)
        })
        .count();
    let filename = best
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("passwords.csv")
        .to_string();
    Some(ScannedCsvInfo {
        path: best.to_string_lossy().to_string(),
        filename,
        total_rows: parsed.len(),
        new_rows,
    })
}

pub fn build_address_autofill_script(
    expected_origin: &str,
    addr: &crate::storage::SavedAddress,
) -> Option<String> {
    if !is_autofillable_origin(expected_origin) {
        return None;
    }
    let origin_js = serde_json::to_string(expected_origin).ok()?;
    let payload_js = serde_json::to_string(&serde_json::json!({
        "name": addr.name,
        "phone": addr.phone,
        "email": addr.email,
        "street": addr.street,
        "city": addr.city,
        "postal": addr.postal,
    }))
    .ok()?;
    Some(format!(
        r#"(function(){{
  if (location.origin !== {origin_js}) return 0;
  var a = {payload_js};
  function setVal(el, val) {{
    if (!el || !val) return false;
    var proto = el instanceof HTMLTextAreaElement
      ? HTMLTextAreaElement.prototype
      : (el instanceof HTMLInputElement ? HTMLInputElement.prototype : null);
    var desc = proto && Object.getOwnPropertyDescriptor(proto, 'value');
    if (desc && desc.set) desc.set.call(el, val);
    else el.value = val;
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
    return true;
  }}
  var filled = 0;
  var els = Array.from(document.querySelectorAll('input,textarea')).filter(function(el) {{
    if (el.disabled || el.readOnly || el.offsetParent === null) return false;
    var t = (el.type || 'text').toLowerCase();
    return ['hidden','password','submit','button','reset','file','checkbox','radio','image'].indexOf(t) < 0;
  }});
  function hint(el) {{
    return ((el.getAttribute('autocomplete') || '') + ' ' + (el.name || '') + ' ' + (el.id || '') + ' ' + (el.placeholder || '')).toLowerCase();
  }}
  for (var i = 0; i < els.length; i++) {{
    var el = els[i];
    var h = hint(el);
    var t = (el.type || '').toLowerCase();
    var val = '';
    if (t === 'email' || /\bemail\b|e-mail/.test(h)) val = a.email;
    else if (t === 'tel' || /tel|phone|mobile|hp/.test(h)) val = a.phone;
    else if (/postal|zip|kode.?pos/.test(h)) val = a.postal;
    else if (/address-level2|\bcity\b|\bkota\b|town/.test(h)) val = a.city;
    else if (/street|address-line1|\baddress\b|alamat/.test(h)) val = a.street;
    else if (/\bname\b|full.?name|nama|recipient/.test(h) && !/user|city|street|company/.test(h)) val = a.name;
    if (val && setVal(el, val)) filled++;
  }}
  return filled;
}})();"#
    ))
}

pub const ADDR_DETECT_JS: &str = r#"(function(){
  if (window.__rcAddrDetectInstalled) return;
  window.__rcAddrDetectInstalled = true;
  if (location.protocol !== 'https:' && location.hostname !== 'localhost' && location.hostname !== '127.0.0.1') return;
  var lastTs = 0;
  document.addEventListener('focusin', function(e) {
    var el = e.target;
    if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) return;
    if (el.disabled || el.readOnly) return;
    var t = (el.type || 'text').toLowerCase();
    if (['hidden','password','submit','button','search','checkbox','radio','file'].indexOf(t) >= 0) return;
    var h = ((el.getAttribute('autocomplete') || '') + ' ' + (el.name || '') + ' ' + (el.id || '') + ' ' + (el.placeholder || '')).toLowerCase();
    if (!/(street|address|postal|zip|city|kota|alamat|phone|tel|email|recipient|full.?name)/.test(h) && t !== 'tel') return;
    var now = Date.now();
    if (now - lastTs < 1500) return;
    lastTs = now;
    try { window.ipc.postMessage(JSON.stringify({ c: 'addr_prompt', k: h.slice(0, 64) })); } catch (_) {}
  }, true);
})();"#;

pub fn build_origin_autofill_script(expected_origin: &str, creds: &[&SavedCredential]) -> Option<String> {
    if creds.is_empty() || !is_autofillable_origin(expected_origin) {
        return None;
    }
    // Use the most recently updated credential for this exact origin.
    let best = creds.iter().max_by_key(|c| c.updated_at)?;
    let origin_js = serde_json::to_string(expected_origin).ok()?;
    let user_js = serde_json::to_string(&best.username).ok()?;
    let pass_js = serde_json::to_string(&best.password).ok()?;
    Some(format!(
        r#"(function(){{
  if (location.origin !== {origin_js}) return;
  var u = {user_js}, p = {pass_js};
  function setVal(el, val) {{
    if (!el || (el.value && el.value.length > 0)) return false;
    var proto = el instanceof HTMLInputElement ? HTMLInputElement.prototype : null;
    var desc = proto && Object.getOwnPropertyDescriptor(proto, 'value');
    if (desc && desc.set) desc.set.call(el, val);
    else el.value = val;
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
    return true;
  }}
  function tryFill() {{
    var pws = Array.from(document.querySelectorAll('input[type="password"]'))
      .filter(function(el) {{ return !el.disabled && !el.readOnly && el.offsetParent !== null; }});
    if (!pws.length) return false;
    var pw = pws[0];
    setVal(pw, p);
    var scope = pw.form || document;
    var users = Array.from(scope.querySelectorAll('input[type="email"],input[autocomplete*="username" i],input[name*="user" i],input[name*="email" i],input[name*="login" i],input[type="text"]'))
      .filter(function(el) {{ return el !== pw && !el.disabled && !el.readOnly && el.offsetParent !== null; }});
    if (users.length) setVal(users[0], u);
    return true;
  }}
  if (!tryFill()) {{
    var n = 0;
    var obs = new MutationObserver(function() {{
      if (tryFill() || ++n > 15) obs.disconnect();
    }});
    if (document.documentElement) obs.observe(document.documentElement, {{ childList: true, subtree: true }});
  }}
}})();"#
    ))
}

pub const PW_CAPTURE_JS: &str = r#"(function(){
  if (window.__rcPwCaptureInstalled) return;
  window.__rcPwCaptureInstalled = true;
  if (location.protocol !== 'https:' && location.hostname !== 'localhost' && location.hostname !== '127.0.0.1') return;
  var lastSent = '';
  function captureFrom(scope) {
    var root = scope || document;
    var pws = Array.from(root.querySelectorAll('input[type="password"]'));
    var pwEl = pws.find(function(el) { return el.value && el.value.length >= 1 && el.value.length <= 512; });
    if (!pwEl) return;
    var form = pwEl.form || root;
    var userEl = Array.from(form.querySelectorAll('input[type="email"],input[autocomplete*="username" i],input[name*="user" i],input[name*="email" i],input[name*="login" i],input[type="text"]'))
      .find(function(el) { return el !== pwEl && el.value && el.value.trim().length > 0 && el.value.trim().length <= 160; });
    if (!userEl) return;
    var u = userEl.value.trim();
    var p = pwEl.value;
    var sig = location.origin + '\0' + u + '\0' + p;
    if (sig === lastSent) return;
    lastSent = sig;
    if (window.ipc && window.ipc.postMessage) {
      window.ipc.postMessage(JSON.stringify({ c: 'pw_capture', name: u, s: p }));
    }
  }
  document.addEventListener('submit', function(e) {
    captureFrom(e.target && e.target.querySelectorAll ? e.target : document);
  }, true);
  document.addEventListener('click', function(e) {
    var btn = e.target && e.target.closest ? e.target.closest('button,[type="submit"],[role="button"]') : null;
    if (btn) setTimeout(function() { captureFrom(btn.form || document); }, 50);
  }, true);
})();"#;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordAudit {
    pub total: usize,
    pub weak_count: usize,
    pub reused_count: usize,
}

fn is_weak_password(pw: &str) -> bool {
    let trimmed = pw.trim();
    if trimmed.chars().count() < 8 {
        return true;
    }
    let low = trimmed.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "password" | "password123" | "12345678" | "123456789" | "qwerty123" | "admin123" | "letmein1"
    ) {
        return true;
    }
    let mut chars = trimmed.chars();
    if let Some(first) = chars.next()
        && chars.all(|c| c == first)
    {
        return true;
    }
    false
}

/// Offline Safety Check audit over saved credentials in the current profile.
pub fn audit_passwords(creds: &[SavedCredential]) -> PasswordAudit {
    let mut weak_count = 0usize;
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for c in creds {
        if is_weak_password(&c.password) {
            weak_count += 1;
        }
        *seen.entry(c.password.as_str()).or_insert(0) += 1;
    }
    let reused_count: usize = seen
        .values()
        .filter(|&&cnt| cnt > 1)
        .copied()
        .sum();
    PasswordAudit {
        total: creds.len(),
        weak_count,
        reused_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_origin_and_csv_roundtrip_work() {
        assert_eq!(
            canonical_credential_origin("https://Accounts.Google.com:443/signin/v2"),
            Some("https://accounts.google.com".into())
        );
        assert_eq!(
            canonical_credential_origin("http://localhost:3000/login"),
            Some("http://localhost:3000".into())
        );
        assert_eq!(canonical_credential_origin("javascript:alert(1)"), None);
        assert_eq!(canonical_credential_origin("rustchrome://settings"), None);

        assert!(is_autofillable_origin("https://example.com"));
        assert!(is_autofillable_origin("http://localhost:8080"));
        assert!(!is_autofillable_origin("http://example.com"));
        assert!(build_address_autofill_script("http://example.com", &crate::storage::SavedAddress {
            id: 1, name: "Budi".into(), phone: "081".into(), email: "a@b.c".into(),
            street: "Jl 1".into(), city: "Jakarta".into(), postal: "10110".into(),
        }).is_none());
        let addr_js = build_address_autofill_script("https://shop.example", &crate::storage::SavedAddress {
            id: 1, name: "Budi".into(), phone: "081".into(), email: "a@b.c".into(),
            street: "Jl 1".into(), city: "Jakarta".into(), postal: "10110".into(),
        }).unwrap();
        assert!(addr_js.contains("https://shop.example"));
        assert!(addr_js.contains("Jakarta"));

        let csv = "\u{feff}name,url,username,password,note\r\nGitHub,https://github.com/login,alice,\"p@ss,word\"\"1\",work acct\r\nBad,javascript:alert(1),bob,123,\r\n";
        let mut creds = Vec::new();
        let (total, changed) = import_chrome_csv_into(&mut creds, csv);
        assert_eq!(total, 1);
        assert_eq!(changed, 1);
        assert_eq!(creds[0].origin, "https://github.com");
        assert_eq!(creds[0].username, "alice");
        assert_eq!(creds[0].password, "p@ss,word\"1");
        assert_eq!(creds[0].note, "work acct");

        let exported = export_chrome_passwords_csv(&creds);
        assert!(exported.starts_with("name,url,username,password,note\r\n"));
        let mut reimported = Vec::new();
        let (t2, _) = import_chrome_csv_into(&mut reimported, &exported);
        assert_eq!(t2, 1);
        assert_eq!(reimported[0].password, "p@ss,word\"1");
    }

    #[test]
    fn vault_dpapi_roundtrip_and_downloads_scan() {
        let dir = std::env::temp_dir().join("rust-chrome-pw-vault-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let vault_path = dir.join("passwords.vault");

        let mut creds = Vec::new();
        upsert_credential(&mut creds, "https://example.com/login", "Example", "user@example.com", "Sup3rS3cret!", "note");
        assert!(save_vault_at(&vault_path, &creds));

        let raw_bytes = std::fs::read(&vault_path).unwrap();
        assert!(raw_bytes.starts_with(VAULT_MAGIC));
        assert!(!String::from_utf8_lossy(&raw_bytes).contains("Sup3rS3cret!"));

        let loaded = load_vault_at(&vault_path);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].password, "Sup3rS3cret!");

        let csv_path = dir.join("Chrome Passwords.csv");
        std::fs::write(&csv_path, "name,url,username,password,note\nGitLab,https://gitlab.com,dev,pw123,\n").unwrap();
        let scan = scan_downloads_for_chrome_csv(Some(dir.to_str().unwrap()), &loaded).unwrap();
        assert_eq!(scan.filename, "Chrome Passwords.csv");
        assert_eq!(scan.total_rows, 1);
        assert_eq!(scan.new_rows, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn password_audit_detects_weak_and_reused_passwords() {
        let creds = vec![
            SavedCredential {
                id: 1,
                origin: "https://a.example".into(),
                name: "A".into(),
                username: "u1".into(),
                password: "123".into(),
                note: String::new(),
                created_at: 0,
                updated_at: 0,
            },
            SavedCredential {
                id: 2,
                origin: "https://b.example".into(),
                name: "B".into(),
                username: "u2".into(),
                password: "SharedStrongPassword9!".into(),
                note: String::new(),
                created_at: 0,
                updated_at: 0,
            },
            SavedCredential {
                id: 3,
                origin: "https://c.example".into(),
                name: "C".into(),
                username: "u3".into(),
                password: "SharedStrongPassword9!".into(),
                note: String::new(),
                created_at: 0,
                updated_at: 0,
            },
        ];
        let audit = audit_passwords(&creds);
        assert_eq!(audit.total, 3);
        assert_eq!(audit.weak_count, 1);
        assert_eq!(audit.reused_count, 2);
    }
}
