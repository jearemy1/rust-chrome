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
    if brand.len() >= 5 {
        return host.contains(brand);
    }
    let labels: Vec<&str> = host.split('.').collect();
    let check_len = labels.len().saturating_sub(1).max(1);
    labels[..check_len]
        .iter()
        .flat_map(|lbl| lbl.split(['-', '_']))
        .any(|tok| tok == brand)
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
    search.replacen("{}", &encode_query(s), 1)
}

pub fn is_nav_url(u: &str) -> bool {
    let lower = u.trim().to_ascii_lowercase();
    lower == "about:blank"
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("rustchrome://")
        || lower.starts_with("chrome-extension://")
}

pub fn sanitize_search_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t.len() > 256 || !t.contains("{}") {
        return None;
    }
    let probe = t.replacen("{}", "test", 1);
    let parsed = Url::parse(&probe).ok()?;
    if (parsed.scheme() != "http" && parsed.scheme() != "https") || parsed.host_str().is_none() {
        return None;
    }
    Some(t.to_string())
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
    fn brand_imitation_avoids_substring_false_positives() {
        assert!(threat("https://www.lenovo.com/id/en").is_none());
        assert!(threat("https://www.cambridge.org/").is_none());
        assert!(threat("https://library.example.org/").is_none());
        assert!(threat("https://www.canada.ca/").is_none());
        assert!(threat("https://www.google.co.id/search?q=test").is_none());
        assert!(threat("https://www.google.co.uk/").is_none());
        assert!(threat("https://www.google.de/").is_none());
        assert!(threat("https://www.amazon.co.jp/").is_none());

        assert!(threat("https://google-verify-login.co.id/").is_some());
        assert!(threat("https://google.tk/").is_some());
        assert!(threat("https://bri-verifikasi-akun.com/").is_some());
        assert!(threat("https://promo-ovo.com/claim").is_some());
    }

    #[test]
    fn settings_urls_reject_unsafe_schemes() {
        assert!(sanitize_search_url("javascript:alert(1)//{}").is_none());
        assert!(sanitize_search_url("https://duckduckgo.com/?q={}").is_some());

        let search = "https://www.google.com/search?q={}";
        assert!(sanitize_home_url(search, "javascript:alert(1)").is_some()); // treated as search query
        assert!(sanitize_home_url(search, "file:///C:/Windows/win.ini").is_some()); // treated as search query
        assert!(!is_nav_url("file:///C:/Windows/win.ini"));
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
