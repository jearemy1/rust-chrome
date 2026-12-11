use std::net::IpAddr;
use url::Url;

pub const MAX_TITLE: usize = 512;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sec {
    Secure,
    Insecure,
    Dangerous,
    Neutral,
}

const SUSPICIOUS_TLDS: &[&str] = &[
    "zip", "mov", "tk", "gq", "ml", "cf", "top", "click", "work", "rest", "buzz", "surf",
    "cam", "review", "country", "stream", "download", "loan", "xyz",
];

const BRANDS: &[(&str, &str)] = &[
    ("google", "google.com"),
    ("microsoft", "microsoft.com"),
    ("apple", "apple.com"),
    ("paypal", "paypal.com"),
    ("facebook", "facebook.com"),
    ("instagram", "instagram.com"),
    ("whatsapp", "whatsapp.com"),
    ("netflix", "netflix.com"),
    ("amazon", "amazon.com"),
    ("bca", "bca.co.id"),
    ("bri", "bri.co.id"),
    ("mandiri", "mandiri.co.id"),
    ("bni", "bni.co.id"),
    ("tokopedia", "tokopedia.com"),
    ("shopee", "shopee.co.id"),
    ("dana", "dana.id"),
    ("ovo", "ovo.id"),
    ("gopay", "gopay.co.id"),
];

#[derive(Clone, Debug)]
pub struct Threat {
    pub fake: bool,
    pub reason: String,
    pub suggested: Option<String>,
}

/// Extract normalized lowercase host (without port, userinfo, or trailing dot).
pub fn parse_host(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    let host = parsed.host_str()?;
    let clean = host.trim_end_matches('.').to_ascii_lowercase();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

pub fn host_of(url: &str) -> String {
    parse_host(url).unwrap_or_default()
}

pub fn is_ip_literal(host: &str) -> bool {
    let h = host.trim_start_matches('[').trim_end_matches(']');
    h.parse::<IpAddr>().is_ok()
}

fn is_regional_brand_domain(host: &str, brand: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let cc = labels[labels.len() - 1];
    if cc.len() != 2 || !cc.chars().all(|c| c.is_ascii_lowercase()) || SUSPICIOUS_TLDS.contains(&cc) {
        return false;
    }
    let idx = labels.len();
    let matches_cc = labels[idx - 2] == brand;
    let matches_co_cc =
        idx >= 3 && (labels[idx - 2] == "co" || labels[idx - 2] == "com") && labels[idx - 3] == brand;
    matches_cc || matches_co_cc
}

const PHISH_AFFIXES: &[&str] = &[
    "fake", "login", "signin", "sign", "verify", "verifikasi", "secure", "security", "auth",
    "account", "akun", "support", "billing", "update", "official", "service", "help", "recovery",
    "reset", "confirm", "claim", "promo", "bonus", "store", "shop", "pay", "id", "web", "online",
    "portal", "alert",
];

fn is_phish_affix(part: &str) -> bool {
    part.is_empty()
        || PHISH_AFFIXES.contains(&part)
        || part.chars().all(|c| c.is_ascii_digit())
}

fn is_brand_impersonation(host: &str, brand: &str, real: &str) -> bool {
    let matches_real = host == real || host.ends_with(&format!(".{real}"));
    if matches_real {
        return false;
    }
    if is_regional_brand_domain(host, brand) {
        return false;
    }
    if brand == "google"
        && (host == "googleusercontent.com"
            || host.ends_with(".googleusercontent.com")
            || host == "googleapis.com"
            || host.ends_with(".googleapis.com"))
    {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    let check_len = labels.len().saturating_sub(1).max(1);
    labels[..check_len]
        .iter()
        .flat_map(|lbl| lbl.split(['-', '_']))
        .any(|tok| {
            if tok == brand {
                return true;
            }
            if brand.len() >= 5
                && let Some(pos) = tok.find(brand)
            {
                let before = &tok[..pos];
                let after = &tok[pos + brand.len()..];
                return is_phish_affix(before) && is_phish_affix(after);
            }
            false
        })
}

pub fn is_internal_host(host: &str) -> bool {
    host == "rustchrome.localhost"
}

pub fn threat(url: &str) -> Option<Threat> {
    let parsed = Url::parse(url.trim()).ok()?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let host = parsed.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || is_internal_host(&host) {
        return None;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Some(Threat {
            fake: true,
            reason: "This URL embeds a username before '@', a trick often used to disguise the real destination site.".into(),
            suggested: None,
        });
    }
    if host.contains("xn--") || !host.is_ascii() {
        return Some(Threat {
            fake: true,
            reason: "Attackers sometimes mimic sites by making small, hard-to-see changes to the URL. This address contains lookalike characters.".into(),
            suggested: None,
        });
    }
    if is_ip_literal(&host) {
        return Some(Threat {
            fake: false,
            reason: "The address points to a raw IP number instead of a named site. Legitimate sites almost never ask you to visit a bare IP address.".into(),
            suggested: None,
        });
    }
    for (brand, real) in BRANDS {
        if is_brand_impersonation(&host, brand, real) {
            return Some(Threat {
                fake: true,
                reason: format!("Attackers sometimes mimic sites by making small, hard-to-see changes to the URL. This site is not the real {real}."),
                suggested: Some(format!("https://{real}")),
            });
        }
    }
    let tld = host.rsplit('.').next().unwrap_or_default();
    if SUSPICIOUS_TLDS.contains(&tld) {
        return Some(Threat {
            fake: false,
            reason: "This domain extension is frequently abused for scams and harmful downloads.".into(),
            suggested: None,
        });
    }
    if host.matches('-').count() >= 4 {
        return Some(Threat {
            fake: false,
            reason: "Domains stuffed with many hyphens are commonly used in scam campaigns.".into(),
            suggested: None,
        });
    }
    if host.split('.').any(|label| label.len() > 40) {
        return Some(Threat {
            fake: false,
            reason: "This domain label is unusually long, a pattern typical of deceptive sites.".into(),
            suggested: None,
        });
    }
    None
}

pub fn assess(url: &str) -> Sec {
    let Ok(parsed) = Url::parse(url.trim()) else {
        return Sec::Neutral;
    };
    if parsed
        .host_str()
        .is_some_and(|h| is_internal_host(&h.to_ascii_lowercase()))
    {
        return Sec::Neutral;
    }
    match parsed.scheme() {
        "http" => {
            if threat(url).is_some() {
                Sec::Dangerous
            } else {
                Sec::Insecure
            }
        }
        "https" => {
            if threat(url).is_some() {
                Sec::Dangerous
            } else {
                Sec::Secure
            }
        }
        _ => Sec::Neutral,
    }
}

pub fn encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Strict percent-encoder for values embedded inside a query string
/// (space becomes `%20`, never `+`, so every consumer decodes it the same way).
fn pct(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Chrome "Search image with Google": Google Lens reverse image lookup by URL.
pub fn lens_url(src: &str) -> String {
    format!("https://lens.google.com/uploadbyurl?url={}", pct(src))
}

/// Rank an omnibox match the way Chrome's history/bookmark provider does:
/// `0` = the typed text is a prefix of the URL (after scheme and `www.`),
/// `1` = the typed text starts a word of the title,
/// `2` = plain substring match,
/// `None` = no match at all.
/// Lower ranks float to the top; ties keep the caller's order (recency).
pub fn omnibox_rank(query: &str, title: &str, url: &str) -> Option<u8> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let url_l = url.to_ascii_lowercase();
    let bare = url_l.split_once("://").map(|(_, rest)| rest).unwrap_or(&url_l);
    let host_only = bare.strip_prefix("www.").unwrap_or(bare);
    if bare.starts_with(&q) || host_only.starts_with(&q) || url_l.starts_with(&q) {
        return Some(0);
    }
    let title_l = title.to_ascii_lowercase();
    if title_l
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(&q))
    {
        return Some(1);
    }
    if title_l.contains(&q) || url_l.contains(&q) {
        return Some(2);
    }
    None
}

pub const TRANSLATE_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("id", "Indonesian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh-CN", "Chinese"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("pt", "Portuguese"),
    ("ar", "Arabic"),
    ("ru", "Russian"),
    ("vi", "Vietnamese"),
    ("th", "Thai"),
    ("hi", "Hindi"),
];

/// Map a browser language setting (e.g. `en-US`, `id`, `ja`) to Google Translate code + English UI label.
pub fn translate_language_info(lang: &str) -> (&'static str, &'static str) {
    let norm = lang.trim().to_ascii_lowercase();
    match norm.as_str() {
        "id" | "id-id" => ("id", "Indonesian"),
        "ja" | "ja-jp" => ("ja", "Japanese"),
        "ko" | "ko-kr" => ("ko", "Korean"),
        "zh-cn" | "zh" | "zh-hans" => ("zh-CN", "Chinese"),
        "es" | "es-es" | "es-419" => ("es", "Spanish"),
        "fr" | "fr-fr" => ("fr", "French"),
        "de" | "de-de" => ("de", "German"),
        "pt-br" | "pt" | "pt-pt" => ("pt", "Portuguese"),
        "ar" | "ar-sa" => ("ar", "Arabic"),
        "ru" | "ru-ru" => ("ru", "Russian"),
        "vi" | "vi-vn" => ("vi", "Vietnamese"),
        "th" | "th-th" => ("th", "Thai"),
        "hi" | "hi-in" => ("hi", "Hindi"),
        _ => ("en", "English"),
    }
}

pub fn translate_label(lang: &str) -> String {
    format!("Translate to {}", translate_language_info(lang).1)
}

/// Chrome "Translate to <language>": page translation through the public endpoint.
pub fn translate_url_to(page: &str, target_lang: &str) -> String {
    let tl = translate_language_info(target_lang).0;
    format!(
        "https://translate.google.com/translate?sl=auto&tl={tl}&u={}",
        pct(page)
    )
}

/// Extract the original HTTP(S) page URL from a `translate.google.com/translate?u=...` URL.
pub fn unwrap_translate_original_url(raw: &str) -> Option<String> {
    let parsed = url::Url::parse(raw.trim()).ok()?;
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host != "translate.google.com" && !host.starts_with("translate.google.") {
        return None;
    }
    if parsed.path() != "/translate" {
        return None;
    }
    let orig = parsed.query_pairs().find(|(k, _)| k == "u")?.1.into_owned();
    let clean = sanitize_bookmark_url(&orig);
    if clean.is_empty() { None } else { Some(clean) }
}

/// Chrome "Search Google for ...": plain web search for arbitrary text.
pub fn google_search_url(query: &str) -> String {
    format!("https://www.google.com/search?q={}", pct(query))
}

/// Trim a context-menu label the way Chrome does before building
/// `Search Google for "…"`: collapse whitespace and cap the length with an ellipsis.
pub fn trunc_label(s: &str, max: usize) -> String {
    let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max {
        return collapsed;
    }
    let head: String = collapsed.chars().take(max.saturating_sub(1)).collect();
    format!("{head}\u{2026}")
}

pub fn normalize_with(search: &str, input: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return "rustchrome://newtab".into();
    }
    let lower = s.to_ascii_lowercase();
    if lower == "about:blank" {
        return "about:blank".into();
    }
    for p in ["http://", "https://", "rustchrome://", "chrome-extension://"] {
        if lower.starts_with(p) {
            return s.to_string();
        }
    }
    if lower.starts_with("view-source:http://") || lower.starts_with("view-source:https://") {
        return s.to_string();
    }
    if !s.contains(' ') {
        let has_port = s
            .split_once(':')
            .is_some_and(|(host, rest)| !host.is_empty() && !host.contains('/') && rest.split('/').next().is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())));
        let blocked_scheme = [
            "javascript:",
            "data:",
            "vbscript:",
            "file:",
            "blob:",
            "chrome:",
            "edge:",
            "view-source:",
        ]
        .iter()
        .any(|p| lower.starts_with(p));
        if !blocked_scheme
            && (!s.contains(':') || has_port)
            && (s.contains('.') || s.eq_ignore_ascii_case("localhost") || lower.starts_with("localhost:") || lower.starts_with("localhost/"))
        {
            return format!("https://{s}");
        }
    }
    search_url_with(search, s)
}

/// Friendly display name for the configured search engine template URL.
pub fn search_engine_name(search: &str) -> String {
    let probe = if search.contains("{}") {
        search.replacen("{}", "test", 1)
    } else if search.contains("%s") {
        search.replacen("%s", "test", 1)
    } else {
        search.to_string()
    };
    let host = host_of(&probe);
    if host.is_empty() {
        return "Google".into();
    }
    if host == "google.com" || host.ends_with(".google.com") || host.starts_with("google.") || host.contains(".google.") {
        "Google".into()
    } else if host == "bing.com" || host.ends_with(".bing.com") {
        "Bing".into()
    } else if host == "duckduckgo.com" || host.ends_with(".duckduckgo.com") {
        "DuckDuckGo".into()
    } else if host == "yahoo.com" || host.ends_with(".yahoo.com") || host.contains(".yahoo.") {
        "Yahoo".into()
    } else if host == "search.brave.com" || host == "brave.com" || host.ends_with(".brave.com") {
        "Brave".into()
    } else if host == "ecosia.org" || host.ends_with(".ecosia.org") {
        "Ecosia".into()
    } else if host == "startpage.com" || host.ends_with(".startpage.com") {
        "Startpage".into()
    } else if host == "kagi.com" || host.ends_with(".kagi.com") {
        "Kagi".into()
    } else if host == "perplexity.ai" || host.ends_with(".perplexity.ai") {
        "Perplexity".into()
    } else if host == "yandex.com" || host == "yandex.ru" || host.ends_with(".yandex.com") || host.ends_with(".yandex.ru") {
        "Yandex".into()
    } else if host == "baidu.com" || host.ends_with(".baidu.com") {
        "Baidu".into()
    } else {
        host.strip_prefix("www.")
            .or_else(|| host.strip_prefix("search."))
            .unwrap_or(&host)
            .to_string()
    }
}

/// Build a web search URL using the configured search engine template (`{}` or `%s`).
pub fn search_url_with(search: &str, query: &str) -> String {
    let encoded = encode_query(query);
    if search.contains("{}") {
        search.replacen("{}", &encoded, 1)
    } else if search.contains("%s") {
        search.replacen("%s", &encoded, 1)
    } else {
        google_search_url(query)
    }
}

pub fn is_nav_url(u: &str) -> bool {
    let lower = u.trim().to_ascii_lowercase();
    lower == "about:blank"
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("rustchrome://")
        || lower.starts_with("chrome-extension://")
        || lower.starts_with("view-source:http://")
        || lower.starts_with("view-source:https://")
}

pub fn build_text_fragment_url(base_url: &str, selected_text: &str) -> Option<String> {
    let mut parsed = url::Url::parse(base_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let collapsed: String = selected_text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect();
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return None;
    }
    parsed.set_fragment(None);
    let mut enc = String::with_capacity(trimmed.len() + 16);
    for b in trimmed.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')') {
            enc.push(*b as char);
        } else {
            enc.push('%');
            enc.push_str(&format!("{b:02X}"));
        }
    }
    Some(format!("{parsed}#:~:text={enc}"))
}

pub fn strip_tracking_params(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    let Ok(mut parsed) = url::Url::parse(trimmed) else {
        return trimmed.to_string();
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return trimmed.to_string();
    }
    let kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| {
            let low = k.to_ascii_lowercase();
            !(low.starts_with("utm_")
                || matches!(
                    low.as_str(),
                    "fbclid"
                        | "gclid"
                        | "dclid"
                        | "gbraid"
                        | "wbraid"
                        | "msclkid"
                        | "mc_cid"
                        | "mc_eid"
                        | "igshid"
                        | "si"
                        | "ref_src"
                        | "ref_url"
                        | "yclid"
                        | "_hsenc"
                        | "_hsmi"
                        | "mkt_tok"
                        | "vero_conv"
                        | "vero_id"
                        | "_openstat"
                ))
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        parsed.set_query(None);
    } else {
        let mut pairs = parsed.query_pairs_mut();
        pairs.clear();
        for (k, v) in kept {
            pairs.append_pair(&k, &v);
        }
    }
    parsed.to_string()
}

pub fn sanitize_search_url(raw: &str) -> Option<String> {
    let mut normalized = raw.trim().to_string();
    if normalized.is_empty() || normalized.len() > 256 {
        return None;
    }
    if !normalized.contains("{}") && normalized.contains("%s") {
        normalized = normalized.replacen("%s", "{}", 1);
    }
    if !normalized.contains("{}") {
        return None;
    }
    let probe = normalized.replacen("{}", "test", 1);
    let parsed = Url::parse(&probe).ok()?;
    if (parsed.scheme() != "http" && parsed.scheme() != "https") || parsed.host_str().is_none() {
        return None;
    }
    Some(normalized)
}

pub fn sanitize_home_url(search: &str, raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t.len() > 2048 {
        return None;
    }
    let norm = normalize_with(search, t);
    let parsed = Url::parse(&norm).ok()?;
    match parsed.scheme() {
        "http" | "https" | "rustchrome" => Some(norm),
        _ => None,
    }
}

pub fn sanitize_bookmark_url(u: &str) -> String {
    let t = u.trim();
    if t.len() > 2048 || !is_nav_url(t) {
        String::new()
    } else {
        t.to_string()
    }
}

pub fn safe_title(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).take(MAX_TITLE).collect()
}

pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secure_https_is_clean() {
        assert!(matches!(assess("https://google.com/"), Sec::Secure));
        assert!(matches!(assess("https://mail.google.com/"), Sec::Secure));
        assert!(threat("https://github.com/x").is_none());
    }

    #[test]
    fn context_menu_urls_percent_encode_values() {
        let lens = lens_url("https://img.example.com/a b.png?q=x&y=1");
        assert_eq!(
            lens,
            "https://lens.google.com/uploadbyurl?url=https%3A%2F%2Fimg.example.com%2Fa%20b.png%3Fq%3Dx%26y%3D1"
        );
        assert!(!lens.contains(' '));
        assert!(!lens.contains('+'), "space must stay %20, not +");
        let tr = translate_url_to("https://id.example.com/berita?judul=kopi", "id");
        assert!(tr.starts_with("https://translate.google.com/translate?sl=auto&tl=id&u="));
        assert!(tr.ends_with("u=https%3A%2F%2Fid.example.com%2Fberita%3Fjudul%3Dkopi"));
        let g = google_search_url("rusak & \"banget\"");
        assert_eq!(g, "https://www.google.com/search?q=rusak%20%26%20%22banget%22");
        let uni = google_search_url("makan siang");
        assert_eq!(uni, "https://www.google.com/search?q=makan%20siang");
    }

    #[test]
    fn context_menu_label_truncates_like_chrome() {
        assert_eq!(trunc_label("hello", 30), "hello");
        assert_eq!(trunc_label("  a   b  ", 30), "a b");
        let long = "x".repeat(40);
        let out = trunc_label(&long, 15);
        assert_eq!(out.chars().count(), 15);
        assert!(out.ends_with('\u{2026}'));
        assert_eq!(trunc_label("terlalu panjang sekali", 10), "terlalu p\u{2026}");
    }

    #[test]
    fn internal_urls_are_neutral_and_safe() {
        assert!(matches!(assess("rustchrome://history"), Sec::Neutral));
        assert!(matches!(assess("https://rustchrome.localhost/newtab"), Sec::Neutral));
        assert!(threat("https://rustchrome.localhost/newtab").is_none());
    }

    #[test]
    fn plain_http_is_insecure() {
        assert!(matches!(assess("http://example.com"), Sec::Insecure));
        assert!(threat("http://example.com").is_none());
    }

    #[test]
    fn brand_imitation_catches_prefix_and_suffix_domains() {
        let t1 = threat("https://paypal-login-secure.com/signin").expect("should be flagged");
        assert!(t1.fake);
        assert_eq!(t1.suggested.as_deref(), Some("https://paypal.com"));

        let t2 = threat("https://fakegoogle.com/login").expect("prefix impersonation should be flagged");
        assert!(t2.fake);
        assert_eq!(t2.suggested.as_deref(), Some("https://google.com"));

        let t3 = threat("https://google.com@evil.test/").expect("userinfo trick should be flagged");
        assert!(t3.fake);
    }

    #[test]
    fn raw_ip_with_port_or_ipv6_is_dangerous() {
        let t1 = threat("http://203.0.113.7:8080/login").expect("IPv4 with port should be flagged");
        assert!(!t1.fake);

        let t2 = threat("http://[::1]:3000/admin").expect("IPv6 with port should be flagged");
        assert!(!t2.fake);
    }

    #[test]
    fn punycode_lookalike_is_fake() {
        let t = threat("https://xn--80ak6aa92e.com/").expect("should be flagged");
        assert!(t.fake);
    }

    #[test]
    fn suspicious_tld_and_hyphens_flagged() {
        assert!(threat("https://free-prize-now-limited.xyz").is_some());
        assert!(threat("https://a-b-c-d-e.com").is_some());
        assert!(threat("https://cheap-phone.zip").is_some());
        assert!(threat("https://cheap-phone.zip:8443/offer").is_some());
    }

    #[test]
    fn normalize_uses_search_and_scheme() {
        let search = "https://www.google.com/search?q={}";
        assert_eq!(normalize_with(search, "example.com"), "https://example.com");
        assert_eq!(
            normalize_with(search, "how to rust"),
            "https://www.google.com/search?q=how+to+rust"
        );
        assert_eq!(
            normalize_with(search, "https://a.test/?x=1"),
            "https://a.test/?x=1"
        );
        assert_eq!(
            normalize_with(search, "rustchrome://history"),
            "rustchrome://history"
        );
    }

    #[test]
    fn bookmark_urls_reject_non_navigation_schemes() {
        assert!(sanitize_bookmark_url("javascript:alert(1)").is_empty());
        assert!(sanitize_bookmark_url("data:text/html,<script>").is_empty());
        assert_eq!(sanitize_bookmark_url("https://ok.test/"), "https://ok.test/");
    }

    #[test]
    fn omnibox_ranking_matches_chrome_order() {
        assert_eq!(omnibox_rank("git", "GitHub", "https://github.com/"), Some(0));
        assert_eq!(
            omnibox_rank("hub", "Git Hub Stuff", "https://git-hub.test/"),
            Some(1),
            "word start in title outranks a plain substring"
        );
        assert_eq!(
            omnibox_rank("thub", "GitHub", "https://github.com/"),
            Some(2),
            "plain substring ranks last"
        );
        assert_eq!(omnibox_rank("www.", "", "https://www.example.com/"), Some(0));
        assert_eq!(omnibox_rank("zoom", "GitHub", "https://github.com/"), None);
        assert_eq!(omnibox_rank("   ", "GitHub", "https://github.com/"), None);
        assert_eq!(
            omnibox_rank("BERITA", "Berita Hari Ini", "https://news.test/"),
            Some(1),
            "ranking is case-insensitive"
        );
    }

    #[test]
    fn brand_imitation_avoids_substring_false_positives() {
        assert!(threat("https://www.lenovo.com/id/en").is_none());
        assert!(threat("https://www.cambridge.org/").is_none());
        assert!(threat("https://library.example.org/").is_none());
        assert!(threat("https://www.canada.ca/").is_none());
        assert!(threat("https://www.google.co.id/search?q=test").is_none());
        assert!(threat("https://www.google.co.uk/").is_none());
        assert!(threat("https://www.google.de/").is_none());
        assert!(threat("https://www.amazon.co.jp/").is_none());
        assert!(threat("https://pineapple.com/recipes").is_none());
        assert!(threat("https://amazonas.org/rainforest").is_none());
        assert!(threat("https://snapple.com/").is_none());

        assert!(threat("https://appleid-verify.com/signin").is_some());
        assert!(threat("https://googlelogin.com/").is_some());
        assert!(threat("https://google-verify-login.co.id/").is_some());
        assert!(threat("https://google.tk/").is_some());
        assert!(threat("https://bri-verifikasi-akun.com/").is_some());
        assert!(threat("https://promo-ovo.com/claim").is_some());

        let tr_ja = translate_url_to("https://example.com/", "ja");
        assert!(tr_ja.starts_with("https://translate.google.com/translate?sl=auto&tl=ja&u="));
        assert_eq!(translate_label("en-US"), "Translate to English");
        assert_eq!(translate_label("id"), "Translate to Indonesian");
        assert_eq!(
            unwrap_translate_original_url(&tr_ja).as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            unwrap_translate_original_url("https://translate.google.com/translate?sl=auto&tl=en&u=javascript:alert(1)"),
            None
        );
    }

    #[test]
    fn settings_urls_reject_unsafe_schemes() {
        assert!(sanitize_search_url("javascript:alert(1)//{}").is_none());
        assert!(sanitize_search_url("https://duckduckgo.com/?q={}").is_some());
        assert_eq!(
            sanitize_search_url("https://search.brave.com/search?q=%s").as_deref(),
            Some("https://search.brave.com/search?q={}")
        );
        assert_eq!(search_engine_name("https://www.bing.com/search?q={}"), "Bing");
        assert_eq!(search_engine_name("https://duckduckgo.com/?q={}"), "DuckDuckGo");
        assert_eq!(search_engine_name("https://search.yahoo.com/search?p={}"), "Yahoo");
        assert_eq!(search_engine_name("https://searx.example.org/search?q={}"), "searx.example.org");
        assert_eq!(
            search_url_with("https://duckduckgo.com/?q={}", "hello rust"),
            "https://duckduckgo.com/?q=hello+rust"
        );

        let search = "https://www.google.com/search?q={}";
        assert!(sanitize_home_url(search, "javascript:alert(1)").is_some()); // treated as search query
        assert!(sanitize_home_url(search, "file:///C:/Windows/win.ini").is_some()); // treated as search query
        assert!(!is_nav_url("file:///C:/Windows/win.ini"));
        assert!(!is_nav_url("view-source:file:///C:/Windows/win.ini"));
        assert!(!is_nav_url("view-source:rustchrome://settings"));
        assert!(is_nav_url("view-source:https://example.com"));
        assert_eq!(
            build_text_fragment_url("https://example.com/post#old", "  hello - world  ").as_deref(),
            Some("https://example.com/post#:~:text=hello%20%2D%20world")
        );
        assert!(build_text_fragment_url("rustchrome://settings", "hello").is_none());
        assert_eq!(
            strip_tracking_params("https://www.youtube.com/watch?v=dQw4&si=track123&utm_source=x#t=5"),
            "https://www.youtube.com/watch?v=dQw4#t=5"
        );
        assert_eq!(
            strip_tracking_params("https://example.com/post?fbclid=abc&gclid=def"),
            "https://example.com/post"
        );
        assert_eq!(
            strip_tracking_params("rustchrome://settings?utm_source=x"),
            "rustchrome://settings?utm_source=x"
        );
        assert!(is_nav_url("chrome-extension://abcdefghijklmnop/popup.html"));
        assert!(matches!(assess("chrome-extension://abc/popup.html"), Sec::Neutral));
    }

    #[test]
    fn html_escape_escapes_special_chars() {
        assert_eq!(
            html_escape(r#"<script>"a"&'b'</script>"#),
            "&lt;script&gt;&quot;a&quot;&amp;&#39;b&#39;&lt;/script&gt;"
        );
    }
}
