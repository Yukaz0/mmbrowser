// Phase 5.0 about:home homepage renderer.
//
// Produces a self-contained HTML string (inline CSS, zero external resources)
// displayed via WebView::load_html(). No JS fetch, no network calls.
//
// Style constraints (AGENTS.md): dark theme, system-ui, max 4px radius,
// no gradients, no glassmorphism.

use crate::store::PinnedSite;

/// Colours (hex inline, intentionally minimal palette).
const BG: &str = "#1a1a1a";
const FG: &str = "#e0e0e0";
const MUTED: &str = "#888";
const ACCENT: &str = "#7aa2f7";
const CARD_BG: &str = "#242424";
const BORDER: &str = "#333";

/// Render the full homepage HTML.
///
/// # Parameters
/// - `pinned`: speed dial entries from `store.pinned_list()`
/// - `live_count`: number of live (active) tabs
/// - `sus_count`: number of suspended tabs
/// - `pss_mb`: total resident MB with shared pages counted once (web PSS + UI RSS)
/// - `rss_mb`: total resident MB counting every mapped page (web RSS + UI RSS)
pub(crate) fn render(
    pinned: &[PinnedSite],
    live_count: usize,
    sus_count: usize,
    pss_mb: u64,
    rss_mb: u64,
) -> String {
    let greeting = greeting_text();
    let dial_html = render_dial(pinned);
    let stats_html = render_stats(live_count, sus_count, pss_mb, rss_mb);

    format!(
        r#"<!doctype html><meta charset=utf-8>
<title>New Tab</title>
<style>
*{{box-sizing:border-box;margin:0;padding:0}}
body{{background:{BG};color:{FG};font-family:system-ui,sans-serif;
  display:flex;flex-direction:column;align-items:center;
  min-height:100vh;padding:0 16px 40px}}
header{{width:100%;max-width:640px;padding:48px 0 32px;text-align:center}}
h1{{font-size:20px;font-weight:500;color:{MUTED};letter-spacing:0.04em}}
.search-wrap{{width:100%;max-width:640px;margin-bottom:40px}}
.search-wrap form{{display:flex;gap:8px}}
.search-wrap input{{
  flex:1;padding:10px 14px;font-size:15px;font-family:inherit;
  background:{CARD_BG};color:{FG};border:1px solid {BORDER};
  border-radius:4px;outline:none}}
.search-wrap input:focus{{border-color:{ACCENT}}}
.search-wrap button{{
  padding:10px 16px;background:{ACCENT};color:#1a1a1a;
  border:none;border-radius:4px;font-size:15px;cursor:pointer;
  font-family:inherit;font-weight:600}}
.search-wrap button:hover{{opacity:0.85}}
.hint{{font-size:11px;color:{MUTED};margin-top:6px;padding-left:2px}}
.dial{{width:100%;max-width:640px;margin-bottom:32px}}
.dial-title{{font-size:11px;color:{MUTED};text-transform:uppercase;
  letter-spacing:0.08em;margin-bottom:10px}}
.dial-grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(100px,1fr));gap:10px}}
.dial-item{{
  display:flex;flex-direction:column;align-items:center;gap:6px;
  padding:14px 8px;background:{CARD_BG};border:1px solid {BORDER};
  border-radius:4px;text-decoration:none;color:{FG};
  transition:border-color 0.15s}}
.dial-item:hover{{border-color:{ACCENT};color:{ACCENT}}}
.dial-icon{{
  width:36px;height:36px;border-radius:4px;
  display:flex;align-items:center;justify-content:center;
  font-size:13px;font-weight:700;color:#1a1a1a;
  text-transform:uppercase;letter-spacing:0.02em}}
.dial-label{{font-size:12px;text-align:center;max-width:90px;
  overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
.stats{{
  width:100%;max-width:640px;padding:10px 14px;
  background:{CARD_BG};border:1px solid {BORDER};border-radius:4px;
  font-size:12px;color:{MUTED};display:flex;gap:16px;align-items:center}}
</style>
<header><h1>{greeting}</h1></header>
<div class=search-wrap>
  <form action="https://duckduckgo.com/" method=GET>
    <input name=q placeholder="Search DuckDuckGo or !yt !gh !wiki..." autofocus autocomplete=off>
    <button type=submit>&#x2192;</button>
  </form>
  <p class=hint>Omnibox: @ddg &nbsp;@yt &nbsp;@gh &nbsp;@wiki &nbsp;+ DDG Bangs (!yt !gh !wiki)</p>
</div>
{dial_html}
{stats_html}
"#
    )
}

fn greeting_text() -> String {
    if let Ok(dt) = webkit2gtk::glib::DateTime::now_local() {
        let hour = dt.hour();
        let time_label = match hour {
            5..=11 => "Good morning",
            12..=17 => "Good afternoon",
            18..=21 => "Good evening",
            _ => "Good night",
        };
        let h = dt.hour();
        let m = dt.minute();
        format!("{time_label}, {:02}:{:02}", h, m)
    } else {
        let hour = unix_hour();
        let time_label = match hour {
            5..=11 => "Good morning",
            12..=17 => "Good afternoon",
            18..=21 => "Good evening",
            _ => "Good night",
        };
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let total_mins = (secs / 60) % (24 * 60);
        let h = total_mins / 60;
        let m = total_mins % 60;
        format!("{time_label}, {:02}:{:02}", h, m)
    }
}

fn unix_hour() -> u8 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ((secs / 3600) % 24) as u8
}

fn render_dial(pinned: &[PinnedSite]) -> String {
    if pinned.is_empty() {
        return String::new();
    }
    let mut items = String::new();
    for site in pinned {
        let color = domain_color(&site.url);
        let initials = domain_initials(&site.url);
        let esc_url = escape_attr(&site.url);
        let esc_label = escape_html_inline(&site.label);
        items.push_str(&format!(
            r#"<a href="{esc_url}" class=dial-item>
  <span class=dial-icon style="background:{color}">{initials}</span>
  <span class=dial-label>{esc_label}</span>
</a>"#
        ));
    }
    format!(
        r#"<div class=dial>
<div class=dial-title>Pinned</div>
<div class=dial-grid>{items}</div>
</div>"#
    )
}

fn render_stats(live: usize, sus: usize, pss_mb: u64, rss_mb: u64) -> String {
    format!(
        r#"<section class=stats>
  <span>🌐 {live} active</span>
  <span>💤 {sus} suspended</span>
  <span>RAM ~{pss_mb} MB PSS / {rss_mb} MB RSS</span>
</section>"#
    )
}

/// Deterministic color from domain string (simple hash into a hand-tuned palette).
fn domain_color(url: &str) -> String {
    let domain = extract_domain(url);
    let hash: u32 = domain
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    let palette = [
        "#5c8a6e", "#7a6fbf", "#bf7a52", "#5a8abf", "#bf5a7a", "#7abf5a", "#bf9e5a", "#5abfbf",
        "#bf5a5a", "#8abf5a",
    ];
    palette[(hash as usize) % palette.len()].to_string()
}

fn domain_initials(url: &str) -> String {
    let d = extract_domain(url);
    let base = d.trim_start_matches("www.");
    let chars: Vec<char> = base.chars().take(2).collect();
    chars.iter().collect::<String>().to_uppercase()
}

pub(crate) fn extract_domain(url: &str) -> &str {
    let s = url
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    s.split('/').next().unwrap_or(s)
}

fn escape_html_inline(s: &str) -> String {
    crate::sanitize::escape_html(s)
}

fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod homepage_tests {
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
        let html = render(&pinned, 2, 4, 230, 310);
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("duckduckgo.com"));
        assert!(html.contains("GitHub"));
        assert!(html.contains("🌐 2 active"));
        assert!(html.contains("💤 4 suspended"));
        assert!(html.contains("230 MB PSS / 310 MB RSS"));
    }

    #[test]
    fn render_empty_pinned_omits_dial() {
        let html = render(&[], 0, 0, 0, 0);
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
}
