use super::*;
use crate::store::PinnedSite;

fn site(id: i64, url: &str, label: &str) -> PinnedSite {
    PinnedSite {
        id,
        url: url.to_string(),
        label: label.to_string(),
        sort_order: 0,
    }
}

#[test]
fn render_produces_valid_html_skeleton() {
    let pinned = vec![site(1, "https://github.com", "GitHub")];
    let html = render(
        &pinned,
        2,
        4,
        230,
        310,
        "Google",
        "https://www.google.com/search?q=%s",
    );
    assert!(html.contains("<!doctype html>"));
    assert!(html.contains("action=\"https://www.google.com/search\""));
    assert!(html.contains("placeholder=\"Search Google...\""));
    assert!(html.contains("GitHub"));
    assert!(html.contains("2 active"));
    assert!(html.contains("4 suspended"));
    assert!(html.contains("230 MB PSS / 310 MB RSS"));
}

#[test]
fn render_uses_configured_search_engine() {
    let ddg = render(
        &[],
        0,
        0,
        0,
        0,
        "DuckDuckGo",
        "https://duckduckgo.com/?q=%s",
    );
    assert!(ddg.contains("action=\"https://duckduckgo.com/\""));
    assert!(ddg.contains("name=\"q\""));
    assert!(ddg.contains("placeholder=\"Search DuckDuckGo...\""));
    let custom = render(
        &[],
        0,
        0,
        0,
        0,
        "example.com",
        "https://example.com/s?src=mmb&term=%s",
    );
    assert!(custom.contains("action=\"https://example.com/s\""));
    assert!(custom.contains("<input type=hidden name=\"src\" value=\"mmb\">"));
    assert!(custom.contains("name=\"term\""));
    assert!(custom.contains("placeholder=\"Search example.com...\""));
    let path_tmpl = render(&[], 0, 0, 0, 0, "kagi.com", "https://kagi.com/search/%s");
    assert!(path_tmpl.contains("data-tmpl=\"https://kagi.com/search/%s\""));
}

#[test]
fn render_empty_pinned_omits_dial() {
    let html = render(
        &[],
        0,
        0,
        0,
        0,
        "Google",
        "https://www.google.com/search?q=%s",
    );
    assert!(!html.contains("<div class=dial>"));
}

#[test]
fn domain_color_is_deterministic() {
    assert_eq!(
        domain_color("https://github.com"),
        domain_color("https://github.com")
    );
    assert_ne!(
        domain_color("https://github.com"),
        domain_color("https://youtube.com")
    );
}

#[test]
fn domain_initials_strips_www() {
    assert_eq!(domain_initials("https://www.github.com"), "GI");
    assert_eq!(domain_initials("https://docs.rs"), "DO");
}

#[test]
fn escape_attr_prevents_injection() {
    let s = escape_attr(r#""><script>alert(1)</script>"#);
    assert!(!s.contains('"'));
    assert!(!s.contains('<'));
}
