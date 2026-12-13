use std::collections::HashSet;
use std::sync::Arc;

use crate::brave_engine::{BraveEngine, Verdict};

pub const BLOCKED: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "ads.google.com",
    "googletagservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "amazon-adsystem.com",
    "adsystem.amazon.com",
    "facebook.net",
    "connect.facebook.net",
    "pixel.facebook.com",
    "an.facebook.com",
    "scorecardresearch.com",
    "comscore.com",
    "adnxs.com",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "rubiconproject.com",
    "pubmatic.com",
    "quantserve.com",
    "quantcount.com",
    "zedo.com",
    "moatads.com",
    "hotjar.com",
    "ads-twitter.com",
    "adroll.com",
    "casalemedia.com",
    "openx.net",
    "advertising.com",
    "ads.yahoo.com",
    "bat.bing.com",
    "ads.linkedin.com",
    "px.ads.linkedin.com",
    "analytics.tiktok.com",
    "ads.tiktok.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "clarity.ms",
    "fullstory.com",
    "logrocket.com",
    "bugsnag.com",
    "sentry.io",
    "appsflyer.com",
    "adjust.com",
    "branch.io",
    "applovin.com",
    "adcolony.com",
    "media.net",
    "bidswitch.net",
    "demdex.net",
    "omtrdc.net",
    "2o7.net",
    "chartbeat.com",
    "newrelic.com",
    "nr-data.net",
    "bluekai.com",
    "krxd.net",
    "rlcdn.com",
    "liveramp.com",
    "tapad.com",
    "sharethrough.com",
    "triplelift.com",
    "indexww.com",
    "smartadserver.com",
    "yieldmo.com",
    "spotxchange.com",
    "revcontent.com",
    "mgid.com",
    "propellerads.com",
    "popads.net",
];

pub const MAX_CUSTOM_FILTER_DOMAINS: usize = 100_000;

/// Page-side interpreter for `FilterEngine::procedural_filters`: a function expression to call
/// with `[filter, ...]`.
pub const PROCEDURAL_RUNTIME_JS: &str = include_str!("procedural.js");

/// A request that must not reach the network as asked.
#[derive(Debug, PartialEq, Eq)]
pub struct Blocked {
    /// The host to report in the blocked-requests counters.
    pub host: String,
    /// What to answer with instead of an error, when a `$redirect=` rule names one.
    pub replacement: Option<Replacement>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Replacement {
    pub mime: String,
    pub body: Vec<u8>,
}

/// One entry point for blocking: a fast host-suffix set for plain domains and hosts
/// lists, and the Brave engine for everything that needs real rule logic
/// (`$third-party`, `@@`, paths, wildcards, cosmetic filters).
#[derive(Clone, Debug)]
pub struct FilterEngine {
    domains: HashSet<String>,
    builtin_count: usize,
    custom_count: usize,
    custom_rules: usize,
    scriptlet_resources: usize,
    brave: Arc<BraveEngine>,
}

impl Default for FilterEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl FilterEngine {
    pub fn new() -> Self {
        let mut domains = HashSet::with_capacity(BLOCKED.len());
        for &d in BLOCKED {
            domains.insert(d.to_ascii_lowercase());
        }
        let builtin_count = domains.len();
        Self {
            domains,
            builtin_count,
            custom_count: 0,
            custom_rules: 0,
            scriptlet_resources: 0,
            brave: Arc::new(BraveEngine::from_lists(&[])),
        }
    }

    #[cfg(test)]
    pub fn from_custom_texts(texts: &[String]) -> Self {
        Self::from_sources(texts, None)
    }

    /// `scriptlets` is a resources JSON (see `BraveEngine::use_resources_json`); without it
    /// scriptlet rules (`##+js(...)`) are loaded but have nothing to run.
    pub fn from_sources(texts: &[String], scriptlets: Option<&str>) -> Self {
        let mut eng = Self::new();
        let cap = eng.builtin_count + MAX_CUSTOM_FILTER_DOMAINS;
        let mut rules = String::new();
        for text in texts {
            rules.push_str(&split_filter_list(text, &mut eng.domains, cap));
            rules.push('\n');
        }
        eng.custom_count = eng.domains.len().saturating_sub(eng.builtin_count);
        eng.custom_rules = rules.lines().filter(|l| !l.trim().is_empty()).count();
        let mut brave = BraveEngine::from_lists(&[rules]);
        if let Some(json) = scriptlets {
            eng.scriptlet_resources = brave.use_resources_json(json);
        }
        eng.brave = Arc::new(brave);
        eng
    }

    pub fn total_domains(&self) -> usize {
        self.domains.len()
    }

    pub fn custom_domains(&self) -> usize {
        self.custom_count
    }

    /// Imported rules that need the full engine (everything that is not a plain domain).
    pub fn custom_rules(&self) -> usize {
        self.custom_rules
    }

    /// Check `host` and every parent suffix in `domains` (e.g. `a.b.doubleclick.net` -> `doubleclick.net`).
    pub fn match_host(&self, host: &str) -> Option<String> {
        let clean = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if clean.is_empty() || clean.eq_ignore_ascii_case(crate::pages::INTERNAL_HOST) {
            return None;
        }
        if self.domains.contains(&clean) {
            return Some(clean);
        }
        let mut tail: &str = &clean;
        while let Some(dot) = tail.find('.') {
            tail = &tail[dot + 1..];
            if tail.is_empty() || !tail.contains('.') {
                break;
            }
            if self.domains.contains(tail) {
                return Some(tail.to_string());
            }
        }
        None
    }

    /// Decide whether a request must be blocked, and what to answer instead if the rule
    /// provides a replacement. `source_url` is the page making the request (the URL itself
    /// for a navigation) and `request_type` uses webRequest names such as "script".
    pub fn check_resource(&self, url: &str, source_url: &str, request_type: &str) -> Option<Blocked> {
        let host = fast_http_host(url)?;
        if host.eq_ignore_ascii_case(crate::pages::INTERNAL_HOST) {
            return None;
        }
        // A host in the set is blocked outright, but a `$redirect=` rule for this particular
        // request may still say what to answer with, so the engine is asked either way.
        let listed = self.match_host(host);
        let reported = |listed: Option<String>| listed.unwrap_or_else(|| host.to_ascii_lowercase());
        match self.brave.check(url, source_url, request_type) {
            Verdict::Replace { mime, body } => Some(Blocked {
                host: reported(listed),
                replacement: Some(Replacement { mime, body }),
            }),
            Verdict::Block => Some(Blocked { host: reported(listed), replacement: None }),
            Verdict::Allow => listed.map(|host| Blocked { host, replacement: None }),
        }
    }

    /// The host to report when a request is blocked (navigations are never replaced).
    pub fn check_request(&self, url: &str, source_url: &str, request_type: &str) -> Option<String> {
        self.check_resource(url, source_url, request_type).map(|b| b.host)
    }

    /// Scriptlet resources loaded into the engine (0 when none were provided).
    pub fn scriptlet_resources(&self) -> usize {
        self.scriptlet_resources
    }

    /// Scriptlet JavaScript to run on `url` before the page's own scripts, or "".
    pub fn injected_script(&self, url: &str) -> String {
        self.brave.injected_script(url)
    }

    /// Procedural cosmetic filters for `url` as JSON objects (see `PROCEDURAL_RUNTIME_JS`).
    pub fn procedural_filters(&self, url: &str) -> Vec<String> {
        self.brave.procedural_filters(url)
    }

    pub fn cosmetic_css(&self, url: &str) -> String {
        self.brave.cosmetic_css(url)
    }
}

/// The host part of a hosts-file line (`0.0.0.0 domain`), or the line itself.
fn strip_hosts_prefix(line: &str) -> &str {
    ["0.0.0.0", "127.0.0.1", "::1", "::"]
        .iter()
        .find_map(|ip| line.strip_prefix(ip).filter(|r| r.starts_with(char::is_whitespace)))
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or(line)
}

fn sanitize_filter_domain(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    // Rules with options only apply conditionally; the Brave engine handles those.
    if s.is_empty() || s.contains('$') {
        return None;
    }
    if let Some(rest) = s.strip_prefix("||") {
        s = rest;
    } else if let Some(rest) = s.strip_prefix("*.") {
        s = rest;
    }
    s = s.trim_end_matches('^').trim_end_matches('/').trim_end_matches('.');
    if s.is_empty()
        || s.contains('*')
        || s.contains('/')
        || s.contains(':')
        || s.contains('?')
        || s.contains('=')
        || s.contains('#')
        || s.contains(' ')
        || !s.is_ascii()
    {
        return None;
    }
    let low = s.to_ascii_lowercase();
    if low == "localhost"
        || low == "local"
        || low == crate::pages::INTERNAL_HOST
        || !low.contains('.')
        || low.starts_with('.')
        || low.contains("..")
    {
        return None;
    }
    if low
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
    {
        Some(low)
    } else {
        None
    }
}

/// Sort a filter list into plain domains (added to `domains`, up to `cap`) and rules that
/// need the full engine (returned as text). Comments and junk lines are dropped.
fn split_filter_list(raw: &str, domains: &mut HashSet<String>, cap: usize) -> String {
    let mut rules = String::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(['!', '[', '#']) {
            continue;
        }
        let entry = line.split_once(" #").map_or(line, |(a, _)| a.trim_end());
        let host = strip_hosts_prefix(entry);
        if host != entry {
            // hosts-file line: a domain, or e.g. `127.0.0.1 localhost`
            if let Some(dom) = sanitize_filter_domain(host)
                && domains.len() < cap
            {
                domains.insert(dom);
            }
        } else if let Some(dom) = sanitize_filter_domain(entry) {
            if domains.len() < cap {
                domains.insert(dom);
            }
        } else if is_filter_rule(line) {
            rules.push_str(line);
            rules.push('\n');
        }
    }
    rules
}

/// Whether a line carries ABP/uBlock syntax. A bare word that is not a valid domain
/// (e.g. `localhost`) would otherwise become a substring rule matching any URL.
fn is_filter_rule(line: &str) -> bool {
    line.starts_with(['|', '/']) || line.contains(['$', '^', '*', '@']) || line.contains("##") || line.contains("#@#") || line.contains("#?#") || line.contains("#$#")
}

/// Count of plain domains in a list, for the per-list totals in settings.
pub fn parse_filter_list_into(raw: &str, out: &mut HashSet<String>, cap: usize) {
    split_filter_list(raw, out, cap);
}

#[inline]
fn host_matches_domain(host: &str, domain: &str) -> bool {
    if host.len() == domain.len() {
        return host.eq_ignore_ascii_case(domain);
    }
    if host.len() > domain.len() {
        let prefix_len = host.len() - domain.len();
        let (prefix, tail) = host.split_at(prefix_len);
        return prefix.ends_with('.') && tail.eq_ignore_ascii_case(domain);
    }
    false
}

/// Fast, zero-allocation host extraction for `http://` and `https://` URLs.
#[inline]
pub fn fast_http_host(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    let rest = if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("http://") {
        &trimmed[7..]
    } else if trimmed.len() >= 8 && trimmed[..8].eq_ignore_ascii_case("https://") {
        &trimmed[8..]
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    if host_port.starts_with('[') {
        return parse_host_ipv6_slice(host_port);
    }
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches('.');
    if host.is_empty() { None } else { Some(host) }
}

#[inline]
fn parse_host_ipv6_slice(host_port: &str) -> Option<&str> {
    let end = host_port.find(']')?;
    let inner = &host_port[..=end];
    if inner.len() <= 2 { None } else { Some(inner) }
}

pub fn host_is_whitelisted(host: &str, exceptions: &HashSet<String>) -> bool {
    if exceptions.is_empty() {
        return false;
    }
    let clean = host.trim().trim_end_matches('.');
    if clean.is_empty() {
        return false;
    }
    exceptions.iter().any(|ex| {
        let e = ex.trim().trim_end_matches('.');
        !e.is_empty() && host_matches_domain(clean, e)
    })
}

/// Expose Global Privacy Control (`navigator.globalPrivacyControl = true`) on web pages.
pub const GPC_JS: &str = r#"(function(){
  if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
  try {
    if (!('globalPrivacyControl' in Navigator.prototype)) {
      Object.defineProperty(Navigator.prototype, 'globalPrivacyControl', {
        get: function(){ return true; },
        configurable: true,
        enumerable: true
      });
    }
  } catch (e) {}
})();"#;

/// Native CSS cosmetic ad-hiding rule injected once per page (zero MutationObserver lag).
pub const COSMETIC_JS: &str = r#"(function(){
  if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
  var id = '__rc_cosmetic_css';
  if (document.getElementById(id)) return;
  var css = 'ins.adsbygoogle,iframe[src*="doubleclick"],iframe[src*="googlesyndication"],'
    + 'iframe[src*="amazon-adsystem"],iframe[src*="taboola"],iframe[src*="outbrain"],'
    + '[id^="google_ads"],[id^="div-gpt-ad"],[id^="ad-slot"],[class^="ad-slot"],'
    + '[data-ad-slot],[data-google-query-id],div[id^="taboola"],div[id^="outbrain"],'
    + '.OUTBRAIN,.trc_rbox{display:none!important;}';
  var s = document.createElement('style');
  s.id = id;
  s.textContent = css;
  var parent = document.head || document.documentElement;
  if (parent) { parent.appendChild(s); }
  else { document.addEventListener('DOMContentLoaded', function(){ (document.head || document.documentElement).appendChild(s); }, {once:true}); }
})();"#;

pub const COOKIE_BANNER_COSMETIC_JS: &str = r#"(function(){
  if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
  var id = '__rc_cookie_css';
  if (document.getElementById(id)) return;
  var sels = [
    '#onetrust-consent-sdk', '#onetrust-banner-sdk', '.onetrust-pc-dark-filter',
    '#CybotCookiebotDialog', '#CybotCookiebotDialogBodyUnderlay',
    '.fc-consent-root', '.qc-cmp2-container', '#didomi-host', '.didomi-popup-container',
    '[id^="sp_message_container"]', '#truste-consent-track', '.osano-cm-window',
    '#cookie-law-info-bar', '#cmplz-cookiebanner-container', '#cookieConsent',
    '.cc-window', '.cc-banner', '[aria-label*="cookie consent" i]',
    '[class*="cookie-consent" i]', '[id*="cookie-consent" i]'
  ];
  var s = document.createElement('style');
  s.id = id;
  s.textContent = sels.join(',') + '{display:none!important;visibility:hidden!important;pointer-events:none!important;}';
  var parent = document.head || document.documentElement;
  if (parent) { parent.appendChild(s); }
  else { document.addEventListener('DOMContentLoaded', function(){ (document.head || document.documentElement).appendChild(s); }, {once:true}); }
  var unlock = function(){
    try {
      var found = document.querySelector(sels.slice(0, 12).join(','));
      if (!found) return;
      if (document.documentElement && getComputedStyle(document.documentElement).overflow === 'hidden') {
        document.documentElement.style.setProperty('overflow', 'auto', 'important');
      }
      if (document.body && getComputedStyle(document.body).overflow === 'hidden') {
        document.body.style.setProperty('overflow', 'auto', 'important');
      }
    } catch (_) {}
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', unlock, {once:true});
  else unlock();
  setTimeout(unlock, 900);
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_exact_and_subdomain_with_ports() {
        let eng = FilterEngine::new();
        assert!(eng.check_request("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js", "https://site.example/", "script").is_some());
        assert!(eng.check_request("https://doubleclick.net:443/pixel", "https://site.example/", "script").is_some());
        assert!(eng.check_request("https://www.googletagmanager.com/gtm.js?id=GTM-123", "https://site.example/", "script").is_some());
        assert!(eng.check_request("https://notdoubleclick.net/", "https://site.example/", "script").is_none());
        assert!(eng.check_request("https://example.com/", "https://site.example/", "script").is_none());
    }

    #[test]
    fn subresource_filter_skips_internal_and_non_http() {
        let eng = FilterEngine::new();
        assert!(eng.check_request("https://securepubads.g.doubleclick.net/gampad/ads", "https://site.example/", "script").is_some());
        assert!(eng.check_request("https://rustchrome.localhost/newtab", "https://site.example/", "script").is_none());
        assert!(eng.check_request("data:image/png;base64,AAA", "https://site.example/", "script").is_none());
        assert!(eng.check_request("blob:https://example.com/123", "https://site.example/", "script").is_none());

        let mut ex = HashSet::new();
        ex.insert("example.com".into());
        assert!(host_is_whitelisted("example.com", &ex));
        assert!(host_is_whitelisted("sub.example.com", &ex));
        assert!(!host_is_whitelisted("evil.com", &ex));
    }

    #[test]
    fn filter_engine_parses_hosts_and_abp_lists_fast() {
        let list = "\
# Comment line
! Adblock header
127.0.0.1 localhost
0.0.0.0 tracker.bad.example # inline comment
127.0.0.1 telemetry.evil.org
||adserver.net^$third-party
*.beacon.sample.io
@@||allow.example^
example.com##.ad
rustchrome.localhost
";
        let eng = FilterEngine::from_custom_texts(&[list.into()]);
        let page = "https://site.example/";
        let blocked = |url: &str, src: &str, ty: &str| eng.check_request(url, src, ty);
        // Plain domains and hosts lines: fast set.
        assert_eq!(blocked("https://sub.tracker.bad.example/px.gif", page, "image").as_deref(), Some("tracker.bad.example"));
        assert_eq!(blocked("https://a.b.beacon.sample.io/log", page, "script").as_deref(), Some("beacon.sample.io"));
        assert_eq!(blocked("https://telemetry.evil.org/v1", page, "script").as_deref(), Some("telemetry.evil.org"));
        assert_eq!(blocked("https://analytics.tiktok.com/i18n/pixel/events.js", page, "script").as_deref(), Some("analytics.tiktok.com"));
        // `$third-party` is conditional: only the full engine applies it.
        assert!(blocked("https://cdn.adserver.net/ad.js", page, "script").is_some());
        assert!(blocked("https://cdn.adserver.net/ad.js", "https://adserver.net/", "script").is_none());
        // Navigation to a listed domain is blocked too.
        assert!(blocked("https://tracker.bad.example/", "https://tracker.bad.example/", "document").is_some());
        // Exceptions, internal pages, localhost and bare words never block.
        assert!(blocked("https://rustchrome.localhost/settings", page, "document").is_none());
        assert!(blocked("https://allow.example/", page, "script").is_none());
        assert!(blocked("http://localhost/app", page, "script").is_none());
        assert_eq!(eng.custom_domains(), 3);
        assert_eq!(eng.custom_rules(), 3); // $third-party, @@, ##
        assert!(COOKIE_BANNER_COSMETIC_JS.contains("__rc_cookie_css"));
        assert!(COOKIE_BANNER_COSMETIC_JS.contains("#onetrust-consent-sdk"));
    }

    // base64 of: window.__rc_hit='{{1}}';
    const MINI_SCRIPTLET: &str = r#"[{"name":"mark.js","aliases":[],"kind":"template","content":"d2luZG93Ll9fcmNfaGl0PSd7ezF9fSc7"}]"#;

    #[test]
    fn scriptlet_rule_yields_script_only_for_its_site() {
        let list = "example.org##+js(mark, hello)\n";
        let eng = FilterEngine::from_sources(&[list.into()], Some(MINI_SCRIPTLET));
        assert_eq!(eng.scriptlet_resources(), 1);
        assert_eq!(eng.custom_rules(), 1);
        assert!(eng.injected_script("https://example.org/page").contains("__rc_hit"));
        assert!(eng.injected_script("https://other.example/").is_empty());
    }

    #[test]
    fn scriptlet_rule_is_inert_without_resources_or_with_bad_json() {
        let list = "example.org##+js(mark, hello)\n";
        let none = FilterEngine::from_sources(&[list.into()], None);
        assert_eq!(none.scriptlet_resources(), 0);
        assert!(none.injected_script("https://example.org/").is_empty());
        let bad = FilterEngine::from_sources(&[list.into()], Some("not json"));
        assert_eq!(bad.scriptlet_resources(), 0);
    }

    /// Needs the files the browser downloads into `filters-default`: point `RC_FILTERS_DIR`
    /// at a copy, or run the browser once and it reads the Default profile.
    /// `cargo test real_lists -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_lists_inject_youtube_scriptlets() {
        let dir = std::env::var_os("RC_FILTERS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap())
                .join("rust-chrome/profiles/Default/filters-default")
        });
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_else(|_| panic!("missing {n}"));
        let lists: Vec<String> = ["easylist.txt", "easyprivacy.txt", "ubo-filters.txt", "ubo-quick-fixes.txt"]
            .iter()
            .map(|n| read(n))
            .collect();
        let started = std::time::Instant::now();
        let eng = FilterEngine::from_sources(&lists, Some(&read("brave-resources.json")));
        println!(
            "built in {:?}: {} domains, {} rules, {} scriptlets",
            started.elapsed(),
            eng.total_domains(),
            eng.custom_rules(),
            eng.scriptlet_resources()
        );
        let js = eng.injected_script("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        println!("youtube script: {} bytes", js.len());
        assert!(js.contains("adPlacements"), "no ad-pruning scriptlet for youtube");
        assert!(eng.injected_script("https://example.com/").len() < js.len());
    }

    // base64 of: window.noop=1;
    const NOOP_JS: &str = r#"[{"name":"noopjs","aliases":["noop.js"],"kind":{"mime":"application/javascript"},"content":"d2luZG93Lm5vb3A9MTs="}]"#;

    #[test]
    fn redirect_rule_from_a_list_yields_a_replacement() {
        let list = "||stats.example^$script,redirect=noopjs\n||ads.example^\n";
        let eng = FilterEngine::from_sources(&[list.into()], Some(NOOP_JS));
        let page = "https://site.example/";
        let hit = eng.check_resource("https://stats.example/a.js", page, "script").unwrap();
        assert_eq!(hit.host, "stats.example");
        assert_eq!(hit.replacement.unwrap().body, b"window.noop=1;");
        // A plain rule is blocked with no replacement.
        let plain = eng.check_resource("https://ads.example/a.js", page, "script").unwrap();
        assert!(plain.replacement.is_none());
        // Domain-only entries never carry a replacement.
        assert!(eng
            .check_resource("https://doubleclick.net/x", page, "script")
            .is_some_and(|b| b.replacement.is_none()));
        assert!(eng.check_resource("https://fine.example/a.js", page, "script").is_none());
    }

    #[test]
    fn a_listed_host_still_gets_its_redirect() {
        // `stats.example` is a plain entry (blocked outright) *and* has a script redirect.
        let list = "||stats.example^
||stats.example^$script,redirect=noopjs
";
        let eng = FilterEngine::from_sources(&[list.into()], Some(NOOP_JS));
        let page = "https://site.example/";
        let script = eng.check_resource("https://stats.example/a.js", page, "script").unwrap();
        assert_eq!(script.replacement.unwrap().body, b"window.noop=1;");
        // Other request types from that host are blocked with no replacement.
        let image = eng.check_resource("https://stats.example/p.gif", page, "image").unwrap();
        assert!(image.replacement.is_none());
    }

    /// Same inputs as `real_lists_inject_youtube_scriptlets`; prints what the engine decides.
    #[test]
    #[ignore]
    fn real_lists_redirects() {
        let dir = std::env::var_os("RC_FILTERS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap())
                .join("rust-chrome/profiles/Default/filters-default")
        });
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_else(|_| panic!("missing {n}"));
        let lists: Vec<String> = ["easylist.txt", "easyprivacy.txt", "ubo-filters.txt", "ubo-quick-fixes.txt"]
            .iter()
            .map(|n| read(n))
            .collect();
        let eng = FilterEngine::from_sources(&lists, Some(&read("brave-resources.json")));
        let page = "https://example.com/";
        for url in [
            "https://onclkds.com/apu.php",
            "https://popads.net/pop.js",
            "https://doubleclick.net/x.js",
        ] {
            let r = eng.check_resource(url, page, "script");
            println!(
                "{url} -> {}",
                match &r {
                    None => "allowed".to_string(),
                    Some(b) => match &b.replacement {
                        Some(rep) => format!("REPLACE {} ({} bytes)", rep.mime, rep.body.len()),
                        None => format!("block ({})", b.host),
                    },
                }
            );
        }
    }

    /// How many procedural filters the real lists give for some well-known sites.
    #[test]
    #[ignore]
    fn real_lists_procedural() {
        let dir = std::env::var_os("RC_FILTERS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap())
                .join("rust-chrome/profiles/Default/filters-default")
        });
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_else(|_| panic!("missing {n}"));
        let lists: Vec<String> = ["easylist.txt", "easyprivacy.txt", "ubo-filters.txt", "ubo-quick-fixes.txt"]
            .iter()
            .map(|n| read(n))
            .collect();
        let eng = FilterEngine::from_sources(&lists, Some(&read("brave-resources.json")));
        for url in [
            "https://www.quora.com/",
            "https://www.instagram.com/",
            "https://www.youtube.com/watch?v=x",
            "https://www.reddit.com/",
            "https://example.com/",
        ] {
            let f = eng.procedural_filters(url);
            println!("{url}: {} procedural filters, {} bytes of JSON", f.len(), f.iter().map(String::len).sum::<usize>());
            if let Some(first) = f.first() {
                println!("    e.g. {}", &first[..first.len().min(150)]);
            }
        }
    }

    /// Cost of the per-request check with the real lists (`--ignored --nocapture`, release).
    #[test]
    #[ignore]
    fn real_lists_check_cost() {
        let dir = std::env::var_os("RC_FILTERS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap())
                .join("rust-chrome/profiles/Default/filters-default")
        });
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_else(|_| panic!("missing {n}"));
        let lists: Vec<String> = ["easylist.txt", "easyprivacy.txt", "ubo-filters.txt", "ubo-quick-fixes.txt"]
            .iter()
            .map(|n| read(n))
            .collect();
        let eng = FilterEngine::from_sources(&lists, Some(&read("brave-resources.json")));
        let page = "https://www.detik.com/";
        let mut urls = Vec::new();
        for i in 0..2_000 {
            urls.push((format!("https://cdn.detik.net.id/images/{i}/photo.jpg"), "image"));
            urls.push((format!("https://www.googletagmanager.com/gtm.js?id=GTM-{i}"), "script"));
            urls.push((format!("https://securepubads.g.doubleclick.net/tag/js/gpt{i}.js"), "script"));
            urls.push((format!("https://static.example-cdn.com/app/{i}/bundle.js"), "script"));
            urls.push((format!("https://api.detik.com/v1/news?page={i}&ref=home"), "xmlhttprequest"));
        }
        let started = std::time::Instant::now();
        let mut blocked = 0usize;
        for (u, ty) in &urls {
            if eng.check_resource(u, page, ty).is_some() {
                blocked += 1;
            }
        }
        let per = started.elapsed().as_nanos() as f64 / urls.len() as f64;
        println!("{} requests, {blocked} blocked, {:.2} us per check", urls.len(), per / 1000.0);
        let started = std::time::Instant::now();
        for _ in 0..200 {
            std::hint::black_box(eng.injected_script("https://www.youtube.com/watch?v=x"));
        }
        println!("injected_script(youtube): {:.2} ms per navigation", started.elapsed().as_secs_f64() * 1000.0 / 200.0);
        let started = std::time::Instant::now();
        for _ in 0..200 {
            std::hint::black_box(eng.cosmetic_css(page));
            std::hint::black_box(eng.procedural_filters(page));
        }
        println!("cosmetic_css + procedural_filters: {:.2} ms per page", started.elapsed().as_secs_f64() * 1000.0 / 200.0);
    }
}
