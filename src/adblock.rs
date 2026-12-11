use std::collections::HashSet;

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

/// Fast O(label-depth) HashSet matcher combining built-in tracker hosts + custom filter lists.
#[derive(Clone, Debug)]
pub struct FilterEngine {
    domains: HashSet<String>,
    builtin_count: usize,
    custom_count: usize,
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
        }
    }

    pub fn from_custom_texts(texts: &[String]) -> Self {
        let mut eng = Self::new();
        for text in texts {
            parse_filter_list_into(text, &mut eng.domains, eng.builtin_count + MAX_CUSTOM_FILTER_DOMAINS);
        }
        eng.custom_count = eng.domains.len().saturating_sub(eng.builtin_count);
        eng
    }

    pub fn total_domains(&self) -> usize {
        self.domains.len()
    }

    pub fn custom_domains(&self) -> usize {
        self.custom_count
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

    pub fn match_subresource(&self, url: &str) -> Option<String> {
        let h = fast_http_host(url)?;
        self.match_host(h)
    }
}

fn sanitize_filter_domain(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix("||") {
        s = rest;
    } else if let Some(rest) = s.strip_prefix("*.") {
        s = rest;
    }
    if let Some((before_opt, _)) = s.split_once('$') {
        s = before_opt;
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

/// Parse hosts-file entries (`0.0.0.0 domain`), Adblock Plus domain rules (`||domain^`), or plain host lines.
pub fn parse_filter_list_into(raw: &str, out: &mut HashSet<String>, cap: usize) {
    for line in raw.lines() {
        if out.len() >= cap {
            break;
        }
        let no_comment = line.split('#').next().unwrap_or("").trim();
        if no_comment.is_empty()
            || no_comment.starts_with('!')
            || no_comment.starts_with('[')
            || no_comment.starts_with("@@")
            || no_comment.contains("##")
            || no_comment.contains("#@#")
            || no_comment.contains("#?#")
            || no_comment.starts_with('/')
        {
            continue;
        }
        let candidate = if let Some(rest) = no_comment
            .strip_prefix("0.0.0.0")
            .or_else(|| no_comment.strip_prefix("127.0.0.1"))
            .or_else(|| no_comment.strip_prefix("::1"))
            .or_else(|| no_comment.strip_prefix("::"))
            .filter(|r| r.starts_with(char::is_whitespace))
        {
            rest.split_whitespace().next().unwrap_or("")
        } else {
            no_comment
        };
        if let Some(dom) = sanitize_filter_domain(candidate) {
            out.insert(dom);
        }
    }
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
        assert!(eng.match_subresource("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js").is_some());
        assert!(eng.match_subresource("https://doubleclick.net:443/pixel").is_some());
        assert!(eng.match_subresource("https://www.googletagmanager.com/gtm.js?id=GTM-123").is_some());
        assert!(eng.match_subresource("https://notdoubleclick.net/").is_none());
        assert!(eng.match_subresource("https://example.com/").is_none());
    }

    #[test]
    fn subresource_filter_skips_internal_and_non_http() {
        let eng = FilterEngine::new();
        assert!(eng.match_subresource("https://securepubads.g.doubleclick.net/gampad/ads").is_some());
        assert!(eng.match_subresource("https://rustchrome.localhost/newtab").is_none());
        assert!(eng.match_subresource("data:image/png;base64,AAA").is_none());
        assert!(eng.match_subresource("blob:https://example.com/123").is_none());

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
        assert_eq!(
            eng.match_subresource("https://sub.tracker.bad.example/px.gif").as_deref(),
            Some("tracker.bad.example")
        );
        assert_eq!(
            eng.match_subresource("https://cdn.adserver.net/ad.js").as_deref(),
            Some("adserver.net")
        );
        assert_eq!(
            eng.match_subresource("https://a.b.beacon.sample.io/log").as_deref(),
            Some("beacon.sample.io")
        );
        assert_eq!(
            eng.match_subresource("https://telemetry.evil.org/v1").as_deref(),
            Some("telemetry.evil.org")
        );
        assert_eq!(
            eng.match_subresource("https://analytics.tiktok.com/i18n/pixel/events.js").as_deref(),
            Some("analytics.tiktok.com")
        );
        assert!(eng.match_subresource("https://rustchrome.localhost/settings").is_none());
        assert!(eng.match_subresource("https://allow.example/").is_none());
        assert!(eng.custom_domains() >= 4);
        assert!(COOKIE_BANNER_COSMETIC_JS.contains("__rc_cookie_css"));
        assert!(COOKIE_BANNER_COSMETIC_JS.contains("#onetrust-consent-sdk"));
    }
}
