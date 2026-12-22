#[cfg(target_os = "linux")]
use std::rc::Rc;
#[cfg(target_os = "linux")]
use webkit2gtk::WebViewExt;

/// Pure HTML entity escaping for user-controlled or external strings.
pub(crate) fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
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

/// Pure percent-encoder for search queries.
pub(crate) fn url_encode_query(s: &str) -> String {
    let mut encoded = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match *b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*b as char);
            }
            b' ' => encoded.push('+'),
            b => {
                use std::fmt::Write;
                let _ = write!(encoded, "%{:02X}", b);
            }
        }
    }
    encoded
}

pub(crate) fn url_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(val) =
                u8::from_str_radix(std::str::from_utf8(&b[i + 1..=i + 2]).unwrap_or(""), 16)
            {
                out.push(val);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Resolves Android intent: or custom app scheme (vnd.youtube:) into standard web URL.
pub(crate) fn resolve_intent_url(url: &str) -> Option<String> {
    if let Some(rest) = url.strip_prefix("vnd.youtube:") {
        let t = rest.trim_start_matches('/');
        if t.starts_with("watch?") || t.contains('/') {
            return Some(format!("https://www.youtube.com/{t}"));
        } else if !t.is_empty() {
            return Some(format!("https://www.youtube.com/watch?v={t}"));
        }
    }
    if let Some(rest) = url.strip_prefix("intent://") {
        let (hp, fragment) = rest
            .split_once('#')
            .map(|(h, f)| (h, Some(f)))
            .unwrap_or((rest, None));
        if let Some(frag) = fragment {
            for part in frag.split(';').map(str::trim) {
                let fb = part
                    .strip_prefix("S.browser_fallback_url=")
                    .or_else(|| part.strip_prefix("browser_fallback_url="));
                if let Some(enc) = fb {
                    let dec = url_decode(enc);
                    if dec.starts_with("http://") || dec.starts_with("https://") {
                        return Some(dec);
                    }
                }
            }
            for part in frag.split(';').map(str::trim) {
                if let Some(scheme) = part.strip_prefix("scheme=") {
                    if matches!(scheme, "http" | "https") && !hp.is_empty() {
                        return Some(format!("{scheme}://{hp}"));
                    }
                }
            }
        }
        if !hp.is_empty() {
            return Some(format!("https://{hp}"));
        }
    }
    None
}

/// Normalizes user-entered URL input. Preserves explicit schemes (`http://`,
/// `https://`, `about:*`, `file://`, `data:`). Supports omnibox bangs
/// (`@ddg`, `@yt`, `@gh`, `@wiki`). Domain-like strings get `https://`,
/// free text becomes a search query via `search_tmpl` (a `%s` template, see search.rs).
pub(crate) fn normalize_url_input(text: &str, search_tmpl: &str) -> String {
    let mut t = text.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Some((_, u)) = t.rsplit_once(" — ") {
        t = u.trim();
    }
    // Omnibox bangs — resolved before domain/search detection
    if let Some(rest) = t.strip_prefix("@ddg ").or_else(|| t.strip_prefix("@duck ")) {
        return format!("https://duckduckgo.com/?q={}", url_encode_query(rest));
    }
    if let Some(rest) = t.strip_prefix("@yt ") {
        return format!(
            "https://www.youtube.com/results?search_query={}",
            url_encode_query(rest)
        );
    }
    if let Some(rest) = t.strip_prefix("@gh ") {
        return format!("https://github.com/search?q={}", url_encode_query(rest));
    }
    if let Some(rest) = t.strip_prefix("@wiki ") {
        return format!(
            "https://en.wikipedia.org/w/index.php?search={}",
            url_encode_query(rest)
        );
    }
    if t.starts_with("about:")
        || t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("file://")
        || t.starts_with("data:")
        || t.starts_with("view-source:")
    {
        return t.to_string();
    }
    if let Some((scheme, _)) = t.split_once("://") {
        if !scheme.is_empty()
            && !scheme.contains(' ')
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
        {
            return t.to_string();
        }
    }
    if t.contains('.') && !t.contains(' ') {
        return format!("https://{t}");
    }
    crate::search::search_url(search_tmpl, &url_encode_query(t))
}

/// Phase 4.3: dark error page for crashes and load failures. Inline styles (no CSS file),
/// flat colors, system-ui — per AGENTS.md UI constraints.
pub(crate) fn error_page_html(reason: &str, url: &str) -> String {
    let escaped_reason = escape_html(reason);
    let escaped_url = escape_html(url);
    format!(
        "<!doctype html><meta charset=utf-8>\
<body style=\"background:#1a1816;color:#ece8e4;font-family:system-ui;\
display:grid;place-items:center;height:100vh;margin:0\">\
<div style=\"text-align:center\">\
<p style=\"font-size:15px\">{escaped_reason}</p>\
<p style=\"color:#a89f97;font-size:12px\">{escaped_url}</p>\
<a href=\"{escaped_url}\" style=\"color:#d98e5f\">Reload</a>\
</div></body>"
    )
}

/// Base URI for synthetic internal pages rendered with `load_html()`.
///
/// `about:home` is not a registered WebKit URI, so using it as the base makes
/// WebKit reject the load with `CannotShowUri` ("The URL can't be shown").
/// `about:blank` is accepted; the fragment gives the page a recognizable
/// identity distinct from a user-navigated about:blank.
pub(crate) const HOME_BASE_URI: &str = "about:blank#mmbrowser-home";

/// Opaque (non-web) base for the TLS / HTTPS-only interstitials (10.14): no site's origin,
/// so page script of the failing site cannot reach the proceed token in the DOM.
pub(crate) const INTERSTITIAL_BASE_URI: &str = "about:blank#mmbrowser-interstitial";

/// True for the logical homepage identity (stored URL / omnibox input) and for
/// the base URI actually handed to WebKit.
pub(crate) fn is_home_uri(uri: &str) -> bool {
    uri == "about:home" || uri == HOME_BASE_URI
}

/// True for URIs backing in-app synthetic pages, which are never failed
/// network resources and must not be painted as errors.
pub(crate) fn is_internal_page_uri(uri: &str) -> bool {
    is_home_uri(uri) || uri == "about:blank" || uri == INTERSTITIAL_BASE_URI
}

/// Pick a `load_html()` base URI that WebKit will accept for `url`.
pub(crate) fn load_base_uri(url: &str) -> &str {
    if is_internal_page_uri(url) {
        HOME_BASE_URI
    } else {
        url
    }
}

/// Outcome of a WebKit `load-failed` signal, decided without touching WebKit.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LoadFailureAction {
    /// Let WebKit run its default handling (cancelled / policy-change).
    Unhandled,
    /// Swallow: the failing URI backs an in-app synthetic page.
    IgnoreInternal,
    /// Navigate to the URL recovered from an unusable intent:// URI.
    RecoverIntent(String),
    /// Paint the dark error page for a genuine network failure.
    ShowErrorPage,
}

pub(crate) fn classify_load_failure(
    failing_uri: &str,
    cancelled: bool,
    policy_change: bool,
    cannot_show_uri: bool,
) -> LoadFailureAction {
    if cancelled || policy_change {
        return LoadFailureAction::Unhandled;
    }
    if cannot_show_uri {
        if let Some(target) = resolve_intent_url(failing_uri) {
            return LoadFailureAction::RecoverIntent(target);
        }
    }
    if is_internal_page_uri(failing_uri) {
        return LoadFailureAction::IgnoreInternal;
    }
    LoadFailureAction::ShowErrorPage
}

/// Attaches both process termination (crash isolation) and load-failure handlers.
#[cfg(target_os = "linux")]
pub(crate) fn attach_error_handlers(
    view: &webkit2gtk::WebView,
    url: &str,
    alive: &Rc<std::cell::Cell<bool>>,
) {
    let crash_url = url.to_string();
    let alive_clone = Rc::clone(alive);
    let last_reload = std::cell::Cell::new(None);
    view.connect_web_process_terminated(move |v, reason| {
        if alive_clone.get() {
            crate::crash_tls::on_terminated(v, reason, &crash_url, &last_reload);
        }
    });
    crate::crash_tls::attach_tls(view, alive);

    view.connect_load_failed(move |v, _ev, failing_uri, err| {
        if !err.matches(webkit2gtk::NetworkError::Cancelled)
            && crate::https_only::on_failed(v, failing_uri)
        {
            return true;
        }
        match classify_load_failure(
            failing_uri,
            err.matches(webkit2gtk::NetworkError::Cancelled),
            err.matches(webkit2gtk::PolicyError::FrameLoadInterruptedByPolicyChange),
            err.matches(webkit2gtk::PolicyError::CannotShowUri),
        ) {
            LoadFailureAction::Unhandled => false,
            LoadFailureAction::IgnoreInternal => true,
            LoadFailureAction::RecoverIntent(target) => {
                eprintln!("[load] recovered intent uri {failing_uri} -> {target}");
                v.load_uri(&target);
                true
            }
            LoadFailureAction::ShowErrorPage => {
                let err_msg = err.message();
                eprintln!("[load] failed for {failing_uri}: {err_msg}");
                let page = error_page_html(err_msg, failing_uri);
                v.load_html(&page, Some(failing_uri));
                true
            }
        }
    });
}

#[cfg(test)]
mod sanitization_tests {
    use super::*;

    #[test]
    fn escape_html_sanitizes_xss() {
        let raw = "<script>alert('xss') & \"evil\"</script>";
        let safe = escape_html(raw);
        assert_eq!(
            safe,
            "&lt;script&gt;alert(&#39;xss&#39;) &amp; &quot;evil&quot;&lt;/script&gt;"
        );
    }

    #[test]
    fn url_normalization_rules() {
        assert_eq!(normalize_url_input("", crate::search::ENGINES[2].1), "");
        assert_eq!(normalize_url_input("   ", crate::search::ENGINES[2].1), "");
        assert_eq!(
            normalize_url_input("about:blank", crate::search::ENGINES[2].1),
            "about:blank"
        );
        assert_eq!(
            normalize_url_input("about:home", crate::search::ENGINES[2].1),
            "about:home"
        );
        assert_eq!(
            normalize_url_input("http://example.com", crate::search::ENGINES[2].1),
            "http://example.com"
        );
        assert_eq!(
            normalize_url_input("example.com", crate::search::ENGINES[2].1),
            "https://example.com"
        );
        assert_eq!(
            normalize_url_input("rust lang webkit", crate::search::ENGINES[2].1),
            "https://www.bing.com/search?q=rust+lang+webkit"
        );
    }

    #[test]
    fn omnibox_bangs_expand_correctly() {
        assert_eq!(
            normalize_url_input("@ddg rust async", crate::search::ENGINES[2].1),
            "https://duckduckgo.com/?q=rust+async"
        );
        assert_eq!(
            normalize_url_input("@duck hello world", crate::search::ENGINES[2].1),
            "https://duckduckgo.com/?q=hello+world"
        );
        assert_eq!(
            normalize_url_input("@yt lo-fi chill", crate::search::ENGINES[2].1),
            "https://www.youtube.com/results?search_query=lo-fi+chill"
        );
        assert_eq!(
            normalize_url_input("@gh tokio", crate::search::ENGINES[2].1),
            "https://github.com/search?q=tokio"
        );
        assert_eq!(
            normalize_url_input("@wiki Rust language", crate::search::ENGINES[2].1),
            "https://en.wikipedia.org/w/index.php?search=Rust+language"
        );
        // Unknown bang-like text remains a regular search query.
        assert_eq!(
            normalize_url_input("@noexist test", crate::search::ENGINES[2].1),
            "https://www.bing.com/search?q=%40noexist+test"
        );
    }

    #[test]
    fn resolve_intent_and_custom_urls() {
        let yt = "https://www.youtube.com/watch?v=dQw4w9WgXcQ".to_string();
        let it1 = "intent://www.youtube.com/watch?v=dQw4w9WgXcQ#Intent;scheme=https;package=com.google.android.youtube;end";
        let it2 = "intent://details?id=app#Intent;package=com.example;S.browser_fallback_url=https%3A%2F%2Fexample.com%2Fstore;end";
        assert_eq!(resolve_intent_url(it1), Some(yt.clone()));
        assert_eq!(
            resolve_intent_url(it2),
            Some("https://example.com/store".to_string())
        );
        assert_eq!(resolve_intent_url("vnd.youtube:dQw4w9WgXcQ"), Some(yt));
        assert_eq!(
            resolve_intent_url("vnd.youtube://channel/UC12345"),
            Some("https://www.youtube.com/channel/UC12345".to_string())
        );
        assert_eq!(resolve_intent_url("https://www.youtube.com/"), None);
        assert_eq!(resolve_intent_url("about:blank"), None);
        assert_eq!(
            normalize_url_input(
                "YouTube — https://www.youtube.com/",
                crate::search::ENGINES[2].1
            ),
            "https://www.youtube.com/"
        );
        assert_eq!(
            normalize_url_input(
                "Google — https://www.google.com/search?q=test",
                crate::search::ENGINES[2].1
            ),
            "https://www.google.com/search?q=test"
        );
    }

    #[test]
    fn error_page_html_escapes_xss_in_reason_and_url() {
        let html = error_page_html("<script>alert(1)</script>", "http://x.com?q=<bad>");
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!html.contains("q=<bad>"));
        assert!(html.contains("q=&lt;bad&gt;"));
    }

    #[test]
    fn internal_page_uris_are_recognized() {
        assert!(is_home_uri("about:home"));
        assert!(is_home_uri(HOME_BASE_URI));
        // The accepted load_html base must NOT be the rejected about:home.
        assert_ne!(HOME_BASE_URI, "about:home");
        assert!(is_internal_page_uri("about:home"));
        assert!(is_internal_page_uri(HOME_BASE_URI));
        assert!(is_internal_page_uri("about:blank"));
        assert!(!is_internal_page_uri("https://example.com"));
        assert!(!is_internal_page_uri("about:config"));
    }

    #[test]
    fn load_base_uri_swaps_rejected_about_home_for_accepted_base() {
        assert_eq!(load_base_uri("about:home"), HOME_BASE_URI);
        assert_eq!(load_base_uri("about:blank"), HOME_BASE_URI);
        assert_eq!(load_base_uri(HOME_BASE_URI), HOME_BASE_URI);
        assert_eq!(load_base_uri("https://example.com"), "https://example.com");
    }

    #[test]
    fn synthetic_page_load_failure_is_ignored_not_an_error_page() {
        // Phase 5.0 regression: load_html(content, base=about:home) makes WebKit
        // emit CannotShowUri ("The URL can't be shown"). Rendering the dark error
        // page via load_html with that same rejected base recursed forever.
        // Synthetic internal pages must be swallowed, never painted as errors.
        assert!(matches!(
            classify_load_failure("about:home", false, false, true),
            LoadFailureAction::IgnoreInternal
        ));
        assert!(matches!(
            classify_load_failure(HOME_BASE_URI, false, false, true),
            LoadFailureAction::IgnoreInternal
        ));
        assert!(matches!(
            classify_load_failure("about:blank", false, false, false),
            LoadFailureAction::IgnoreInternal
        ));
    }

    #[test]
    fn real_network_failure_still_shows_error_page() {
        assert!(matches!(
            classify_load_failure("https://nope.invalid/", false, false, false),
            LoadFailureAction::ShowErrorPage
        ));
        // CannotShowUri on a real (non-intent) URI is still a genuine failure.
        assert!(matches!(
            classify_load_failure("https://nope.invalid/", false, false, true),
            LoadFailureAction::ShowErrorPage
        ));
    }

    #[test]
    fn cancelled_and_policy_change_failures_stay_unhandled() {
        assert!(matches!(
            classify_load_failure("https://x.test/", true, false, false),
            LoadFailureAction::Unhandled
        ));
        assert!(matches!(
            classify_load_failure("https://x.test/", false, true, false),
            LoadFailureAction::Unhandled
        ));
    }

    #[test]
    fn cannot_show_uri_intent_recovery_is_preserved() {
        let it = "intent://www.youtube.com/watch?v=abc#Intent;scheme=https;end";
        match classify_load_failure(it, false, false, true) {
            LoadFailureAction::RecoverIntent(t) => {
                assert_eq!(t, "https://www.youtube.com/watch?v=abc");
            }
            other => panic!("expected RecoverIntent, got {other:?}"),
        }
    }
}
