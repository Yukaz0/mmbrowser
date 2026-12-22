// about:home (10.26): a search field, what the browser is using now, the sleeping tabs to go back
// to, and the pinned sites when the sidebar is not already showing them.
//
// Produces a self-contained HTML string (inline CSS, no script, no external resources) displayed
// via WebView::load_html(). Style constraints (AGENTS.md): dark theme, system font, max 4px
// radius, no gradients, no glassmorphism. The accent marks focus only.

use std::rc::Rc;
use webkit2gtk::WebViewExt;

use crate::app::BrowserApp;
use crate::store::{PinnedSite, TabRow};

const BG: &str = "#1b1b20";
const FG: &str = "#e6e6ea";
const MUTED: &str = "#9c9ca9";
const SURFACE: &str = "#23232a";
const BORDER: &str = "#74747f";
pub(crate) const ACCENT: &str = "#d98e5f";

/// Links of this scheme focus an open tab; only honoured on the homepage (web_policy.rs).
const TAB_SCHEME: &str = "mmb-tab:";
const MAX_SLEEPING: usize = 8;

pub(crate) struct Home<'a> {
    pub pinned: &'a [PinnedSite],
    /// Every sleeping tab, any order.
    pub sleeping: &'a [TabRow],
    pub awake: usize,
    pub ram_mb: u64,
    pub now_ms: i64,
    /// Local time "HH:MM": the page is a snapshot, so its figures carry their time.
    pub clock: &'a str,
    pub suspend_after_secs: i64,
    pub engine_name: &'a str,
    pub engine_template: &'a str,
}

pub(crate) fn load_homepage(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    let (sleeping_ids, awake) = {
        let tabs = app.tabs.borrow();
        let ids: Vec<i64> = tabs
            .iter()
            .filter(|(_, t)| t.view.is_none())
            .map(|(id, _)| *id)
            .collect();
        // A tab that is being opened or resumed is not in the map with its view yet.
        let known = tabs.values().any(|t| t.view.as_ref() == Some(view));
        let awake = tabs.len() - ids.len() + usize::from(!known);
        (ids, awake)
    };
    let store = app.store.borrow();
    let mut sleeping = store.all().unwrap_or_default();
    sleeping.retain(|r| sleeping_ids.contains(&r.id) && !crate::sanitize::is_home_uri(&r.url));
    // The sidebar already lists the first pinned sites.
    let in_sidebar = match store.kv_get("sidebar_visible").as_deref() {
        Some("0") => 0,
        _ => crate::sidebar::MAX_ESSENTIALS,
    };
    let pinned: Vec<_> = store
        .pinned_list()
        .unwrap_or_default()
        .into_iter()
        .skip(in_sidebar)
        .collect();
    drop(store);
    let (engine_name, engine_template) = crate::search::current_engine(app);
    let clock = webkit2gtk::glib::DateTime::now_local().and_then(|d| d.format("%H:%M"));
    let html = render(&Home {
        pinned: &pinned,
        sleeping: &sleeping,
        awake,
        ram_mb: crate::procstat::task_rows()
            .iter()
            .map(|r| r.pss_kb)
            .sum::<u64>()
            / 1024,
        now_ms: crate::ui::now_ms(),
        clock: clock.as_deref().unwrap_or("--:--"),
        suspend_after_secs: app.config.suspend_after_secs,
        engine_name: &engine_name,
        engine_template: &engine_template,
    });
    view.load_html(&html, Some(crate::sanitize::HOME_BASE_URI));
}

pub(crate) fn render(h: &Home) -> String {
    let form_html = render_search_form(h.engine_name, h.engine_template);
    let sleeping_html = render_sleeping(h);
    let pinned_html = render_pinned(h.pinned);
    let (ram, awake, asleep, clock) = (h.ram_mb, h.awake, h.sleeping.len(), h.clock);
    format!(
        r#"<!doctype html><html lang=en><meta charset=utf-8>
<title>New Tab</title>
<style>
*{{box-sizing:border-box;margin:0;padding:0}}
body{{background:{BG};color:{FG};font:15px/1.4 system-ui,sans-serif;
  padding:11vh 24px 48px clamp(24px,9vw,140px)}}
main{{max-width:680px}}
h1{{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}}
a{{color:inherit;text-decoration:none;cursor:pointer}}
input{{width:100%;height:48px;padding:0 14px;font:inherit;font-size:17px;
  background:{SURFACE};color:{FG};border:0;border-bottom:2px solid {BORDER};
  border-radius:4px 4px 0 0;outline:0}}
input:focus{{border-bottom-color:{ACCENT}}}
input::placeholder{{color:{MUTED};opacity:1}}
.now{{display:flex;flex-wrap:wrap;align-items:baseline;gap:4px 14px;margin:44px 0 28px}}
.now strong{{font-size:34px;font-weight:600;line-height:1}}
.now span,.note{{color:{MUTED}}}
h2{{font-size:15px;font-weight:600;margin-bottom:6px}}
.tabs{{list-style:none;margin:0 -10px}}
.tabs a{{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,170px) 76px;gap:16px;
  align-items:center;min-height:44px;padding:0 10px;border-radius:4px}}
.tabs span{{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
.tabs span+span{{color:{MUTED};font-size:13px}}
.tabs span:last-child{{text-align:right}}
.pins{{display:flex;flex-wrap:wrap;gap:0 4px;margin:28px -10px 0}}
.pins a{{padding:0 10px;line-height:44px;border-radius:4px}}
a:hover{{background:{SURFACE}}}
a:active{{background:{BG}}}
a:focus-visible{{outline:2px solid {ACCENT};outline-offset:-2px}}
@media(max-width:520px){{.tabs a{{grid-template-columns:minmax(0,1fr) 76px}}.tabs span:nth-child(2){{display:none}}}}
</style>
<main>
<h1>New Tab</h1>
{form_html}
<p class=now><strong>{ram} MB</strong><span>{awake} awake, {asleep} asleep at {clock}</span></p>
{sleeping_html}
{pinned_html}
</main>
"#
    )
}

fn render_sleeping(h: &Home) -> String {
    if h.sleeping.is_empty() {
        let after = duration(h.suspend_after_secs * 1000);
        return format!(
            "<p class=note>No sleeping tabs. A tab you leave for {after} goes to sleep and gives its memory back.</p>"
        );
    }
    let mut rows: Vec<&TabRow> = h.sleeping.iter().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.last_focus_ms));
    let mut items = String::new();
    for r in rows.into_iter().take(MAX_SLEEPING) {
        let host = crate::store_zoom::host_of(&r.url).unwrap_or_default();
        let title = r.title.as_deref().filter(|t| !t.is_empty());
        let ago = match r.last_focus_ms {
            0 => String::new(),
            t => format!("{} ago", duration(h.now_ms - t)),
        };
        items.push_str(&format!(
            "<li><a href=\"{TAB_SCHEME}{}\"><span>{}</span><span>{}</span><span>{ago}</span></a></li>",
            r.id,
            escape_html_inline(title.unwrap_or(&r.url)),
            escape_html_inline(host.trim_start_matches("www.")),
        ));
    }
    format!("<h2>Sleeping tabs</h2><ul class=tabs>{items}</ul>")
}

/// Coarse length of time: "40 s", "12 min", "3 h", "2 d".
fn duration(ms: i64) -> String {
    match ms.max(0) / 1000 {
        s @ 0..=119 => format!("{s} s"),
        s @ 120..=7199 => format!("{} min", s / 60),
        s @ 7200..=172_799 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86_400),
    }
}

/// Tab id of a homepage tab link.
pub(crate) fn tab_link_id(uri: &str) -> Option<i64> {
    uri.strip_prefix(TAB_SCHEME)?.parse().ok()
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
    let placeholder = escape_attr(&format!("Search {engine_name}"));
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
                r#"<form action="{}" method=GET>{hidden}<input name="{}" placeholder="{placeholder}" aria-label="{placeholder}" autofocus autocomplete=off></form>"#,
                escape_attr(action),
                escape_attr(&percent_decode(p))
            );
        }
    }
    let esc_tmpl = escape_attr(tmpl);
    format!(
        r#"<form onsubmit="event.preventDefault();var q=encodeURIComponent(this.q.value);window.location.href=this.dataset.tmpl.replace(/%s/g,q)" data-tmpl="{esc_tmpl}"><input name=q placeholder="{placeholder}" aria-label="{placeholder}" autofocus autocomplete=off></form>"#
    )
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

fn render_pinned(pinned: &[PinnedSite]) -> String {
    let items: String = pinned
        .iter()
        .filter(|s| is_allowed_pin_url(&s.url))
        .map(|s| {
            let (url, label) = (escape_attr(&s.url), escape_html_inline(&s.label));
            format!("<a href=\"{url}\">{label}</a>")
        })
        .collect();
    if items.is_empty() {
        return String::new();
    }
    format!("<nav class=pins aria-label=\"Pinned sites\">{items}</nav>")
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
