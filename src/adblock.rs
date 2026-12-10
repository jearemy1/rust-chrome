use std::collections::HashSet;

use crate::security::parse_host;

const BLOCKED: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "ads.google.com",
    "googletagservices.com",
    "amazon-adsystem.com",
    "facebook.net",
    "scorecardresearch.com",
    "adnxs.com",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "rubiconproject.com",
    "pubmatic.com",
    "quantserve.com",
    "zedo.com",
    "moatads.com",
    "google-analytics.com",
    "googletagmanager.com",
    "hotjar.com",
    "ads-twitter.com",
    "adroll.com",
    "casalemedia.com",
    "openx.net",
    "advertising.com",
];

pub fn blocked(url: &str) -> bool {
    let Some(h) = parse_host(url) else {
        return false;
    };
    BLOCKED
        .iter()
        .any(|b| h == *b || h.ends_with(&format!(".{b}")))
}

pub fn host_is_whitelisted(host: &str, exceptions: &HashSet<String>) -> bool {
    let clean = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if clean.is_empty() {
        return false;
    }
    exceptions.iter().any(|ex| {
        let e = ex.trim().trim_end_matches('.').to_ascii_lowercase();
        !e.is_empty() && (clean == e || clean.ends_with(&format!(".{e}")))
    })
}

pub fn should_block_subresource(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    if !(low.starts_with("http://") || low.starts_with("https://")) {
        return false;
    }
    let Some(h) = parse_host(&low) else {
        return false;
    };
    if h == crate::pages::INTERNAL_HOST {
        return false;
    }
    blocked(&low)
}

pub const COSMETIC_JS: &str = r#"(function(){
  var SEL = [
    'ins.adsbygoogle','iframe[src*="doubleclick"]','iframe[src*="googlesyndication"]',
    'iframe[src*="amazon-adsystem"]','iframe[src*="taboola"]','iframe[src*="outbrain"]',
    '[id^="google_ads"]','[id^="div-gpt-ad"]','[id^="ad-slot"]','[class^="ad-slot"]',
    '[class*="advertisement"]','[data-ad-slot]','[data-google-query-id]',
    'div[id^="taboola"]','div[id^="outbrain"]','.OUTBRAIN','.trc_rbox'
  ];
  function scrub(root){
    for (var i=0;i<SEL.length;i++){
      var hits;
      try { hits = root.querySelectorAll(SEL[i]); } catch(e){ continue; }
      for (var j=0;j<hits.length;j++){ hits[j].remove(); }
    }
  }
  function start(){
    scrub(document);
    var mo = new MutationObserver(function(muts){
      for (var i=0;i<muts.length;i++){
        var added = muts[i].addedNodes;
        for (var j=0;j<added.length;j++){
          if (added[j].nodeType === 1) scrub(added[j]);
        }
      }
    });
    mo.observe(document.documentElement || document, {childList:true, subtree:true});
  }
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start, {once:true});
  } else { start(); }
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_exact_and_subdomain_with_ports() {
        assert!(blocked("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"));
        assert!(blocked("https://doubleclick.net:443/pixel"));
        assert!(blocked("https://www.googletagmanager.com/gtm.js?id=GTM-123"));
        assert!(!blocked("https://notdoubleclick.net/"));
        assert!(!blocked("https://example.com/"));
    }

    #[test]
    fn subresource_filter_skips_internal_and_non_http() {
        assert!(should_block_subresource("https://securepubads.g.doubleclick.net/gampad/ads"));
        assert!(!should_block_subresource("https://rustchrome.localhost/newtab"));
        assert!(!should_block_subresource("data:image/png;base64,AAA"));
        assert!(!should_block_subresource("blob:https://example.com/123"));

        let mut ex = HashSet::new();
        ex.insert("example.com".into());
        assert!(host_is_whitelisted("example.com", &ex));
        assert!(host_is_whitelisted("sub.example.com", &ex));
        assert!(!host_is_whitelisted("evil.com", &ex));
    }
}
