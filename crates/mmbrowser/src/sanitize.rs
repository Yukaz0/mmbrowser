use std::rc::Rc;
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

pub(crate) fn search_url_template() -> String {
    if let Ok(u) = std::env::var("MM_SEARCH_URL") {
        if !u.is_empty() {
            return u;
        }
    }
    "https://www.google.com/search?q={}".to_string()
}

/// Normalizes user-entered URL input. Preserves explicit schemes (`http://`,
/// `https://`, `about:blank`, `file://`, `data:`). Domain-like strings get `https://`,
/// free text becomes a search query (Google by default, overridable via MM_SEARCH_URL).
pub(crate) fn normalize_url_input(text: &str) -> String {
    let t = text.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with("about:")
        || t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("file://")
        || t.starts_with("data:")
        || t.contains("://")
    {
        return t.to_string();
    }
    if t.contains('.') && !t.contains(' ') {
        return format!("https://{t}");
    }
    let tmpl = search_url_template();
    let encoded = url_encode_query(t);
    if tmpl.contains("{}") {
        tmpl.replace("{}", &encoded)
    } else {
        format!("{tmpl}{encoded}")
    }
}

/// Phase 4.3: dark error page for crashes and load failures. Inline styles (no CSS file),
/// flat colors, system-ui, no emoji — per AGENTS.md.
pub(crate) fn error_page_html(reason: &str, url: &str) -> String {
    let escaped_reason = escape_html(reason);
    let escaped_url = escape_html(url);
    format!(
        "<!doctype html><meta charset=utf-8>\
<body style=\"background:#1e1e1e;color:#ddd;font-family:system-ui;\
display:grid;place-items:center;height:100vh;margin:0\">\
<div style=\"text-align:center\">\
<p style=\"font-size:15px\">{escaped_reason}</p>\
<p style=\"color:#777;font-size:12px\">{escaped_url}</p>\
<a href=\"#\" onclick=\"location.reload();return false\" style=\"color:#7aa2f7\">Reload</a>\
</div></body>"
    )
}

/// Attaches both process termination (crash isolation) and load-failure handlers.
pub(crate) fn attach_error_handlers(
    view: &webkit2gtk::WebView,
    url: &str,
    alive: &Rc<std::cell::Cell<bool>>,
) {
    let crash_url = url.to_string();
    let alive_clone = Rc::clone(alive);
    view.connect_web_process_terminated(move |v, reason| {
        if !alive_clone.get() {
            return;
        }
        let reason_str = format!("{reason:?}");
        eprintln!("[crash] web process terminated (reason {reason_str}) for {crash_url}");
        let page = error_page_html("Tab crash — the page process died", &crash_url);
        v.load_html(&page, Some(&crash_url));
    });

    view.connect_load_failed(move |v, _ev, failing_uri, err| {
        let err_msg = err.message();
        eprintln!("[load] failed for {failing_uri}: {err_msg}");
        let page = error_page_html(err_msg, failing_uri);
        v.load_html(&page, Some(failing_uri));
        true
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
        assert_eq!(normalize_url_input(""), "");
        assert_eq!(normalize_url_input("   "), "");
        assert_eq!(normalize_url_input("about:blank"), "about:blank");
        assert_eq!(
            normalize_url_input("http://example.com"),
            "http://example.com"
        );
        assert_eq!(normalize_url_input("example.com"), "https://example.com");
        assert_eq!(
            normalize_url_input("rust lang webkit"),
            "https://www.google.com/search?q=rust+lang+webkit"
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
}
