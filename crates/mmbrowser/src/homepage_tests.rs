use super::*;

const GOOGLE: &str = "https://www.google.com/search?q=%s";

fn site(id: i64, url: &str, label: &str) -> PinnedSite {
    PinnedSite {
        id,
        url: url.to_string(),
        label: label.to_string(),
        sort_order: 0,
    }
}

fn sleeping(id: i64, url: &str, title: Option<&str>, last_focus_ms: i64) -> TabRow {
    TabRow {
        id,
        url: url.to_string(),
        title: title.map(str::to_string),
        scroll_y: 0,
        snapshot_path: None,
        keep_alive: false,
        last_focus_ms,
        created_ms: 0,
        suspended_ms: None,
        live: false,
        zoom: 1.0,
        form_data: None,
    }
}

fn home<'a>(
    pinned: &'a [PinnedSite],
    sleeping: &'a [TabRow],
    engine: (&'a str, &'a str),
) -> String {
    render(&Home {
        pinned,
        sites: &[],
        sleeping,
        awake: 2,
        ram_mb: 230,
        now_ms: 10_000_000,
        clock: "12:11",
        suspend_after_secs: 90,
        engine_name: engine.0,
        engine_template: engine.1,
    })
}

#[test]
fn render_shows_search_memory_and_pins() {
    let html = home(
        &[site(1, "https://github.com", "GitHub")],
        &[],
        ("Google", GOOGLE),
    );
    assert!(html.contains("<!doctype html>"));
    assert!(html.contains("action=\"https://www.google.com/search\""));
    assert!(html.contains("placeholder=\"Search Google\""));
    assert!(html.contains("<a href=\"https://github.com\">GitHub</a>"));
    assert!(html.contains("<strong>230 MB</strong>"));
    assert!(html.contains("2 awake, 0 asleep at 12:11"));
    assert!(html.contains("No sleeping tabs. A tab you leave for 90 s goes"));
}

#[test]
fn sleeping_tabs_are_listed_newest_first_and_escaped() {
    let rows = [
        sleeping(
            3,
            "https://www.docs.rs/a",
            Some("Older"),
            10_000_000 - 7_200_000,
        ),
        sleeping(4, "https://x.test/", Some("<b>New"), 10_000_000 - 720_000),
        sleeping(5, "https://never.test/p", None, 0),
    ];
    let html = home(&[], &rows, ("Google", GOOGLE));
    assert!(html.contains(
        "<a href=\"mmb-tab:4\"><span>&lt;b&gt;New</span><span>x.test</span><span>12 min ago"
    ));
    assert!(html.contains("<span>docs.rs</span><span>2 h ago"));
    assert!(html.contains("<span>https://never.test/p</span><span>never.test</span><span></span>"));
    assert!(html.find("mmb-tab:4") < html.find("mmb-tab:3"));
    assert!(!html.contains("No sleeping tabs"));
    let at = |s: &str| html.find(s).unwrap();
    assert!(at("<h3>Last hour</h3>") < at("mmb-tab:4"));
    assert!(at("mmb-tab:4") < at("<h3>Last 24 hours</h3>"));
    assert!(at("<h3>Last 24 hours</h3>") < at("mmb-tab:3"));
    assert_eq!(html.matches("<ul").count(), html.matches("</ul>").count());
    assert!(html.contains("style=\"flex:2\"></i><i style=\"flex:3\"></i>"));
}

#[test]
fn sites_are_escaped_and_only_web_addresses() {
    let own = |u: &str, l: &str| (u.to_string(), l.to_string());
    let html = render_sites(&[
        own("https://a.test/", "<a>"),
        own("javascript:alert(1)", "Evil"),
    ]);
    assert!(html.contains("<a href=\"https://a.test/\"><span>&lt;a&gt;</span></a>"));
    assert!(!html.contains("javascript"));
    assert!(render_sites(&[]).is_empty());
}

/// Writes the page to $MMB_DUMP_HOME for design checks in a browser.
#[test]
#[ignore = "writes a file; run by hand"]
fn dump_home() {
    let rows = [
        sleeping(
            4,
            "https://mobalytics.gg/poe-2",
            Some("PoE 2 Beginner Guide: classes, campaign and your first maps in one long title"),
            9_280_000,
        ),
        sleeping(
            3,
            "https://docs.rs/webkit2gtk",
            Some("WebView in webkit2gtk"),
            2_800_000,
        ),
    ];
    let pins = [site(1, "https://github.com", "GitHub")];
    let html = home(&pins, &rows, ("Google", GOOGLE));
    std::fs::write(std::env::var("MMB_DUMP_HOME").unwrap(), html).unwrap();
}

#[test]
fn tab_link_id_accepts_only_tab_links() {
    assert_eq!(tab_link_id("mmb-tab:12"), Some(12));
    assert_eq!(tab_link_id("mmb-tab:x"), None);
    assert_eq!(tab_link_id("https://a.test/mmb-tab:12"), None);
}

#[test]
fn render_uses_configured_search_engine() {
    let ddg = home(&[], &[], ("DuckDuckGo", "https://duckduckgo.com/?q=%s"));
    assert!(ddg.contains("action=\"https://duckduckgo.com/\""));
    assert!(ddg.contains("name=\"q\""));
    assert!(ddg.contains("placeholder=\"Search DuckDuckGo\""));
    let custom = home(
        &[],
        &[],
        ("example.com", "https://example.com/s?src=mmb&term=%s"),
    );
    assert!(custom.contains("action=\"https://example.com/s\""));
    assert!(custom.contains("<input type=hidden name=\"src\" value=\"mmb\">"));
    assert!(custom.contains("name=\"term\""));
    let path_tmpl = home(&[], &[], ("kagi.com", "https://kagi.com/search/%s"));
    assert!(path_tmpl.contains("data-tmpl=\"https://kagi.com/search/%s\""));
    let encoded = home(
        &[],
        &[],
        (
            "DuckDuckGo",
            "https://duckduckgo.com/?t=h%5F&ia=web+search&q=%s",
        ),
    );
    assert!(encoded.contains("<input type=hidden name=\"t\" value=\"h_\">"));
    assert!(encoded.contains("<input type=hidden name=\"ia\" value=\"web search\">"));
    assert!(!encoded.contains("h%5F"));
}

#[test]
fn render_empty_pinned_omits_nav() {
    assert!(!home(&[], &[], ("Google", GOOGLE)).contains("<nav"));
}

#[test]
fn escape_attr_prevents_injection() {
    let s = escape_attr(r#"'"><script>alert(1)</script>"#);
    assert!(!s.contains('\''));
    assert!(s.contains("&#39;"));
    assert!(!s.contains('"'));
    assert!(!s.contains('<'));
}

#[test]
fn pins_escape_and_block_unsafe_schemes() {
    let pinned = vec![
        site(1, "javascript:alert(1)", "Evil"),
        site(2, "data:text/html,hi", "Data"),
        site(3, "file:///etc/passwd", "File"),
        site(4, "https://x.test/", "<Escaped"),
    ];
    let html = home(&pinned, &[], ("Google", GOOGLE));
    assert!(!html.contains("javascript:"));
    assert!(!html.contains("data:text/html"));
    assert!(!html.contains("file:///etc/passwd"));
    assert!(html.contains("&lt;Escaped</a>"));
    assert!(is_allowed_pin_url("https://example.com"));
    assert!(is_allowed_pin_url("HTTP://example.com"));
    assert!(!is_allowed_pin_url("javascript:alert(1)"));
    assert!(!is_allowed_pin_url("https://a.test\n"));
}
