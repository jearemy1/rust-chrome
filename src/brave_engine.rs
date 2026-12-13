//! Thin wrapper around Brave's `adblock` engine (adblock-rust).

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::Resource;

/// What to do with a request.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Block,
    /// Serve this instead of the real response (a `$redirect=` rule), so a page that expects
    /// the script or image keeps working.
    Replace { mime: String, body: Vec<u8> },
}

/// Splits the `data:<mime>;base64,<payload>` string the engine returns for a redirect.
fn decode_data_url(data_url: &str) -> Option<(String, Vec<u8>)> {
    use base64::Engine as _;
    let rest = data_url.strip_prefix("data:")?;
    let (mime, payload) = rest.split_once(";base64,")?;
    let body = base64::engine::general_purpose::STANDARD.decode(payload).ok()?;
    Some((mime.to_string(), body))
}

pub struct BraveEngine {
    engine: Engine,
}

impl std::fmt::Debug for BraveEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BraveEngine")
    }
}

impl BraveEngine {
    /// Build from filter list texts (EasyList / Adblock Plus / uBlock Origin syntax).
    pub fn from_lists(lists: &[String]) -> Self {
        let mut set = FilterSet::new(false);
        for text in lists {
            set.add_filter_list(text.clone(), ParseOptions::default());
        }
        Self {
            engine: Engine::new_with_filter_set(set),
        }
    }

    /// Load scriptlet resources (`json-prune`, `set-constant`, ...) from a JSON array in the
    /// format of Brave's `brave-resources.json`. Without them `##+js(...)` rules do nothing.
    /// Returns how many resources were loaded; invalid JSON loads none.
    pub fn use_resources_json(&mut self, json: &str) -> usize {
        match serde_json::from_str::<Vec<Resource>>(json) {
            Ok(resources) => {
                let count = resources.len();
                self.engine.use_resources(resources);
                count
            }
            Err(_) => 0,
        }
    }

    /// JavaScript the lists want run on this page (scriptlets), or an empty string.
    /// It must run before the page's own scripts to have any effect.
    pub fn injected_script(&self, url: &str) -> String {
        self.engine.url_cosmetic_resources(url).injected_script
    }

    /// Filters that need logic in the page (`:has-text()`, `:upward()`, `:remove()` ...), each a
    /// JSON object for `procedural.js`. Plain selectors come from `cosmetic_css` instead.
    pub fn procedural_filters(&self, url: &str) -> Vec<String> {
        let mut filters: Vec<String> = self
            .engine
            .url_cosmetic_resources(url)
            .procedural_actions
            .into_iter()
            .collect();
        filters.sort();
        filters
    }

    /// CSS hiding the elements the lists target on this page (site-specific and
    /// generic selectors that need no DOM scan).
    pub fn cosmetic_css(&self, url: &str) -> String {
        self.engine
            .url_cosmetic_resources(url)
            .hide_selectors
            .iter()
            // One rule per selector, so an invalid one cannot void the rest.
            .filter(|s| !s.contains(['{', '}']))
            .map(|s| format!("{s}{{display:none!important}}"))
            .collect()
    }

    /// `source_url` is the page making the request. `request_type` uses
    /// webRequest names such as "script", "image" or "xmlhttprequest".
    /// Anything that fails to parse is allowed through.
    pub fn check(&self, url: &str, source_url: &str, request_type: &str) -> Verdict {
        let Ok(request) = Request::new(url, source_url, request_type, "get") else {
            return Verdict::Allow;
        };
        let result = self.engine.check_network_request(&request);
        if !result.should_block() {
            return Verdict::Allow;
        }
        // A `redirect-rule` only produces a replacement when another rule blocked the request,
        // so the replacement is only looked at once we know it is blocked.
        match result.redirect.as_deref().and_then(decode_data_url) {
            Some((mime, body)) => Verdict::Replace { mime, body },
            None => Verdict::Block,
        }
    }

    #[cfg(test)]
    pub fn should_block(&self, url: &str, source_url: &str, request_type: &str) -> bool {
        !matches!(self.check(url, source_url, request_type), Verdict::Allow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://news.example.org/";

    fn engine(rules: &str) -> BraveEngine {
        BraveEngine::from_lists(&[rules.to_string()])
    }

    #[test]
    fn blocks_matching_rule_and_allows_others() {
        let e = engine("||ads.tracker.com^");
        assert!(e.should_block("https://ads.tracker.com/a.js", PAGE, "script"));
        assert!(!e.should_block("https://example.com/a.js", PAGE, "script"));
    }

    #[test]
    fn third_party_option_is_respected() {
        let e = engine("||cdn.com^$third-party");
        assert!(e.should_block("https://cdn.com/x.png", PAGE, "image"));
        assert!(!e.should_block("https://cdn.com/x.png", "https://cdn.com/", "image"));
    }

    #[test]
    fn exception_rule_wins() {
        let e = engine("||ads.tracker.com^\n@@||ads.tracker.com/ok.js");
        assert!(!e.should_block("https://ads.tracker.com/ok.js", PAGE, "script"));
    }

    #[test]
    fn site_specific_cosmetic_rule_produces_css() {
        let e = engine("news.example.org##.ad-box");
        assert!(e.cosmetic_css(PAGE).contains(".ad-box{display:none!important}"));
        assert!(!e.cosmetic_css("https://other.example.com/").contains(".ad-box"));
    }

    #[test]
    fn invalid_url_is_allowed() {
        let e = engine("||ads.tracker.com^");
        assert!(!e.should_block("not a url", PAGE, "script"));
    }

    // base64 of: window.noop=1;
    const NOOP_JS: &str = r#"[{"name":"noopjs","aliases":["noop.js"],"kind":{"mime":"application/javascript"},"content":"d2luZG93Lm5vb3A9MTs="}]"#;

    fn engine_with_noopjs(rules: &str) -> BraveEngine {
        let mut e = engine(rules);
        assert_eq!(e.use_resources_json(NOOP_JS), 1);
        e
    }

    #[test]
    fn redirect_rule_replaces_instead_of_blocking() {
        let e = engine_with_noopjs("||stats.example^$script,redirect=noopjs");
        assert_eq!(
            e.check("https://stats.example/a.js", PAGE, "script"),
            Verdict::Replace { mime: "application/javascript".into(), body: b"window.noop=1;".to_vec() }
        );
    }

    #[test]
    fn redirect_only_applies_to_the_request_types_the_rule_names() {
        let e = engine_with_noopjs("||stats.example^$script,redirect=noopjs");
        // An image from the same host does not match `$script`, so it is simply allowed.
        assert_eq!(e.check("https://stats.example/p.gif", PAGE, "image"), Verdict::Allow);
    }

    #[test]
    fn plain_block_rule_stays_a_block() {
        let e = engine_with_noopjs("||ads.tracker.com^");
        assert_eq!(e.check("https://ads.tracker.com/a.js", PAGE, "script"), Verdict::Block);
    }

    #[test]
    fn redirect_to_a_missing_resource_falls_back_to_block() {
        let e = engine("||stats.example^$script,redirect=noopjs");
        assert_eq!(e.check("https://stats.example/a.js", PAGE, "script"), Verdict::Block);
    }

    #[test]
    fn redirect_rule_option_needs_a_blocking_match() {
        let e = engine_with_noopjs("||stats.example^$script,redirect-rule=noopjs");
        // `redirect-rule` alone never blocks.
        assert_eq!(e.check("https://stats.example/a.js", PAGE, "script"), Verdict::Allow);
        let e = engine_with_noopjs("||stats.example^$script\n||stats.example^$script,redirect-rule=noopjs");
        assert!(matches!(e.check("https://stats.example/a.js", PAGE, "script"), Verdict::Replace { .. }));
    }

    #[test]
    fn data_url_decoding_rejects_garbage() {
        assert!(decode_data_url("data:text/plain;base64,aGk=").is_some());
        assert!(decode_data_url("not a data url").is_none());
        assert!(decode_data_url("data:text/plain;base64,@@@").is_none());
        assert!(decode_data_url("data:text/plain,hello").is_none());
    }

    #[test]
    fn procedural_rules_come_out_as_json_for_their_site_only() {
        let e = engine("news.example.org##div.card:has-text(Sponsored)\nnews.example.org##.promo:remove()");
        let f = e.procedural_filters("https://news.example.org/story");
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(f.iter().any(|j| j.contains("\"has-text\"") && j.contains("Sponsored")), "{f:?}");
        assert!(f.iter().any(|j| j.contains("\"remove\"")), "{f:?}");
        assert!(e.procedural_filters("https://other.example.com/").is_empty());
        // Plain selectors stay with the CSS path.
        let plain = engine("news.example.org##.ad-box");
        assert!(plain.procedural_filters("https://news.example.org/").is_empty());
    }
}
