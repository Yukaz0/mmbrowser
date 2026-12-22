// 9.4 search engine choice: pure template logic + kv persistence.
//
// A template is an http(s) URL containing `%s`, replaced by the percent-encoded query.
// The choice lives in the `kv` table (like sidebar_visible): it changes at runtime from
// the Settings dialog and applies to the next navigation with no restart.
#[cfg(target_os = "linux")]
use crate::app::BrowserApp;

pub(crate) const KEY_ENGINE: &str = "search_engine";
pub(crate) const KEY_CUSTOM: &str = "search_custom";
pub(crate) const CUSTOM: &str = "Custom";
// Google, not DuckDuckGo: some ISP DNS (e.g. Indonesia) redirects duckduckgo.com to a block page.
pub(crate) const DEFAULT_ENGINE: &str = "Google";

pub(crate) const ENGINES: [(&str, &str); 6] = [
    ("Google", "https://www.google.com/search?q=%s"),
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("Brave", "https://search.brave.com/search?q=%s"),
    ("Startpage", "https://www.startpage.com/do/search?q=%s"),
    ("Ecosia", "https://www.ecosia.org/search?q=%s"),
];

pub(crate) fn valid_custom(t: &str) -> bool {
    (t.starts_with("http://") || t.starts_with("https://")) && t.contains("%s")
}

/// Template for a stored choice; anything unknown or invalid falls back to Google.
pub(crate) fn template(engine: Option<&str>, custom: Option<&str>) -> String {
    match (engine, custom) {
        (Some(CUSTOM), Some(c)) if valid_custom(c) => c.to_string(),
        (Some(e), _) => ENGINES
            .iter()
            .find(|(n, _)| *n == e)
            .map_or(ENGINES[0].1, |x| x.1)
            .to_string(),
        _ => ENGINES[0].1.to_string(),
    }
}

/// `encoded_query` must already be percent-encoded.
pub(crate) fn search_url(tmpl: &str, encoded_query: &str) -> String {
    tmpl.replace("%s", encoded_query)
}

pub(crate) fn engine_name(engine: Option<&str>, custom: Option<&str>) -> String {
    match (engine, custom) {
        (Some(CUSTOM), Some(c)) if valid_custom(c) => c
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split(['/', '?', '#'])
            .next()
            .filter(|h| !h.is_empty())
            .unwrap_or(CUSTOM)
            .to_string(),
        (Some(e), _) if ENGINES.iter().any(|(n, _)| *n == e) => e.to_string(),
        _ => DEFAULT_ENGINE.to_string(),
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn current_template(app: &BrowserApp) -> String {
    current_engine(app).1
}

#[cfg(target_os = "linux")]
pub(crate) fn current_engine(app: &BrowserApp) -> (String, String) {
    let (e, c) = {
        let s = app.store.borrow();
        (s.kv_get(KEY_ENGINE), s.kv_get(KEY_CUSTOM))
    };
    (
        engine_name(e.as_deref(), c.as_deref()),
        template(e.as_deref(), c.as_deref()),
    )
}

/// Validates and persists the choice. `custom` is only stored when `engine` is Custom.
#[cfg(target_os = "linux")]
pub(crate) fn set_engine(app: &BrowserApp, engine: &str, custom: &str) -> Result<(), String> {
    if engine == CUSTOM {
        if !valid_custom(custom) {
            return Err("Custom URL must start with http(s):// and contain %s".into());
        }
    } else if !ENGINES.iter().any(|(n, _)| *n == engine) {
        return Err(format!("unknown search engine {engine}"));
    }
    let mut s = app.store.borrow_mut();
    if engine == CUSTOM {
        s.kv_set(KEY_CUSTOM, custom).map_err(|e| e.to_string())?;
    }
    s.kv_set(KEY_ENGINE, engine).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_resolve_and_fall_back() {
        assert_eq!(template(None, None), "https://www.google.com/search?q=%s");
        assert_eq!(
            template(Some("Google"), None),
            "https://www.google.com/search?q=%s"
        );
        assert_eq!(template(Some("Nope"), None), ENGINES[0].1);
        let c = "https://example.com/s?term=%s";
        assert_eq!(template(Some(CUSTOM), Some(c)), c);
        assert_eq!(template(Some(CUSTOM), Some("ftp://x/%s")), ENGINES[0].1);
        assert_eq!(template(Some(CUSTOM), None), ENGINES[0].1);
    }

    #[test]
    fn custom_template_validation() {
        assert!(valid_custom("https://a.b/?q=%s"));
        assert!(valid_custom("http://a.b/%s/x"));
        assert!(!valid_custom("https://a.b/?q="));
        assert!(!valid_custom("javascript:%s"));
        assert!(!valid_custom("a.b/?q=%s"));
        assert!(!valid_custom(""));
    }

    #[test]
    fn substitution_inserts_encoded_query() {
        assert_eq!(
            search_url("https://www.google.com/search?q=%s", "hello+world"),
            "https://www.google.com/search?q=hello+world"
        );
        assert_eq!(search_url("https://a/%s/%s", "x"), "https://a/x/x");
    }
}
