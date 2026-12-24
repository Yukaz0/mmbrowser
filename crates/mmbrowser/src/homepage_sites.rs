// The pinned sites and the site grid of the new tab page.
use super::{escape_attr, escape_html_inline, is_allowed_pin_url};
use crate::store_pinned::PinnedSite;

pub(super) fn render_sites(sites: &[(String, String)]) -> String {
    let items: String = sites
        .iter()
        .filter(|(url, _)| is_allowed_pin_url(url))
        .map(|(url, label)| {
            let (url, label) = (escape_attr(url), escape_html_inline(label));
            format!("<a href=\"{url}\"><span>{label}</span></a>")
        })
        .collect();
    if items.is_empty() {
        return String::new();
    }
    format!("<nav class=sites aria-labelledby=sites><h2 id=sites>Your sites</h2>{items}</nav>\n")
}

pub(super) fn render_pinned(pinned: &[PinnedSite]) -> String {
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
    format!("<nav class=pins aria-label=\"Pinned sites\"><h2>Pinned</h2>{items}</nav>")
}
