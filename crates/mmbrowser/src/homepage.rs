// Phase 5.0 about:home homepage renderer.
//
// Produces a self-contained HTML string (inline CSS, zero external resources)
// displayed via WebView::load_html(). No JS fetch, no network calls.
//
// Style constraints (AGENTS.md): dark theme, system-ui, max 4px radius,
// no gradients, no glassmorphism.

use crate::store::PinnedSite;

/// Colours (hex inline, intentionally minimal palette).
const BG: &str = "#1b1b20";
const FG: &str = "#e6e6ea";
const MUTED: &str = "#8e8e9c";
const ACCENT: &str = "#7aa2f7";
const CARD_BG: &str = "#23232a";
const BORDER: &str = "#3c3c48";
const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="44" height="44" viewBox="0 0 128 128" aria-hidden="true"><rect x="2" y="2" width="124" height="124" rx="4" fill="#1b1b20" stroke="#3c3c48" stroke-width="2"/><rect x="10" y="10" width="108" height="108" rx="2" fill="none" stroke="#23232a" stroke-width="1"/><path d="M18 87 V29 H28 L39 48 L50 29 H60 V87 H50 V48 L39 66 L28 48 V87 Z" fill="#7aa2f7"/><path d="M68 87 V29 H78 L89 48 L100 29 H110 V87 H100 V48 L89 66 L78 48 V87 Z" fill="#e6e6ea"/><rect x="18" y="95" width="42" height="5" rx="1" fill="#7aa2f7"/><rect x="68" y="95" width="42" height="5" rx="1" fill="#3c3c48"/></svg>"##;

/// Render the full homepage HTML.
pub(crate) fn render(
    pinned: &[PinnedSite],
    live_count: usize,
    sus_count: usize,
    pss_mb: u64,
    rss_mb: u64,
    engine_name: &str,
    engine_template: &str,
) -> String {
    let greeting = greeting_text();
    let form_html = render_search_form(engine_name, engine_template);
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
header{{width:100%;max-width:640px;padding:44px 0 30px;text-align:center}}
.brand{{display:flex;justify-content:center;margin-bottom:14px}}
.brand svg{{width:44px;height:44px;display:block}}
h1{{font-size:20px;font-weight:500;color:{MUTED};letter-spacing:0.04em}}
.search-wrap{{width:100%;max-width:640px;margin-bottom:40px}}
.search-wrap form{{display:flex;gap:8px}}
.search-wrap input{{
  flex:1;padding:10px 14px;font-size:15px;font-family:inherit;
  background:{CARD_BG};color:{FG};border:1px solid {BORDER};
  border-radius:4px;outline:none}}
.search-wrap input:focus{{border-color:{ACCENT}}}
.search-wrap button{{
  padding:10px 16px;background:{ACCENT};color:{BG};
  border:none;border-radius:4px;font-size:15px;cursor:pointer;
  font-family:inherit;font-weight:600}}
.search-wrap button:hover{{opacity:0.85}}
.hint{{font-size:11px;color:{MUTED};margin-top:6px;padding-left:2px}}
.dial{{width:100%;max-width:640px;margin-bottom:32px}}
.dial-title{{font-size:14px;color:{MUTED};margin-bottom:10px}}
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
  font-size:13px;font-weight:700;color:{BG};
  text-transform:uppercase;letter-spacing:0.02em}}
.dial-label{{font-size:12px;text-align:center;max-width:90px;
  overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
.stats{{
  width:100%;max-width:640px;padding:10px 14px;
  background:{CARD_BG};border:1px solid {BORDER};border-radius:4px;
  font-size:12px;color:{MUTED};display:flex;gap:16px;align-items:center}}
</style>
<header><div class=brand>{LOGO_SVG}</div><h1>{greeting}</h1></header>
<div class=search-wrap>
  {form_html}
  <p class=hint>Omnibox: @ddg &nbsp;@yt &nbsp;@gh &nbsp;@wiki</p>
</div>
{dial_html}
{stats_html}
"#
    )
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(b) = hex {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn render_search_form(engine_name: &str, tmpl: &str) -> String {
    let placeholder = escape_attr(&format!("Search {engine_name}..."));
    if let Some((action, query)) = tmpl.split_once('?') {
        let mut param = None;
        let mut hidden = String::new();
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            if let Some((k, v)) = pair.split_once('=') {
                if v == "%s" && param.is_none() {
                    param = Some(k);
                } else if !v.contains("%s") {
                    hidden.push_str(&format!(
                        r#"<input type=hidden name="{}" value="{}">"#,
                        escape_attr(&percent_decode(k)),
                        escape_attr(&percent_decode(v))
                    ));
                }
            }
        }
        if let Some(p) = param {
            return format!(
                r#"<form action="{}" method=GET>{hidden}<input name="{}" placeholder="{placeholder}" autofocus autocomplete=off><button type=submit>&#x2192;</button></form>"#,
                escape_attr(action),
                escape_attr(&percent_decode(p))
            );
        }
    }
    let esc_tmpl = escape_attr(tmpl);
    format!(
        r#"<form onsubmit="event.preventDefault();var q=encodeURIComponent(this.q.value);window.location.href=this.dataset.tmpl.replace(/%s/g,q)" data-tmpl="{esc_tmpl}"><input name=q placeholder="{placeholder}" autofocus autocomplete=off><button type=submit>&#x2192;</button></form>"#
    )
}

fn time_label(hour: i32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        18..=21 => "Good evening",
        _ => "Good night",
    }
}

fn greeting_text() -> String {
    if let Ok(dt) = webkit2gtk::glib::DateTime::now_local() {
        let h = dt.hour();
        format!("{}, {:02}:{:02}", time_label(h), h, dt.minute())
    } else {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let total_mins = (secs / 60) % (24 * 60);
        let h = (total_mins / 60) as i32;
        format!("{}, {:02}:{:02}", time_label(h), h, total_mins % 60)
    }
}

pub(crate) fn is_allowed_pin_url(url: &str) -> bool {
    if url.chars().any(char::is_control) {
        return false;
    }
    let u = url.trim();
    if u.is_empty() {
        return false;
    }
    u.get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
        || u.get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
}

fn render_dial(pinned: &[PinnedSite]) -> String {
    let mut items = String::new();
    for site in pinned {
        if !is_allowed_pin_url(&site.url) {
            continue;
        }
        let color = domain_color(&site.url);
        let initials = escape_html_inline(&domain_initials(&site.url));
        let esc_url = escape_attr(&site.url);
        let esc_label = escape_html_inline(&site.label);
        items.push_str(&format!(
            r#"<a href="{esc_url}" class=dial-item>
  <span class=dial-icon style="background:{color}">{initials}</span>
  <span class=dial-label>{esc_label}</span>
</a>"#
        ));
    }
    if items.is_empty() {
        return String::new();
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
  <span>{live} active</span>
  <span>{sus} suspended</span>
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
        .replace('\'', "&#39;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[path = "homepage_tests.rs"]
#[cfg(test)]
mod homepage_tests;
