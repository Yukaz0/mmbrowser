// 9.13 view source (Ctrl+U): the current page's main resource, shown as an escaped <pre> in a
// new tab. Escaping plus a script-src 'none' CSP keep the page's own scripts from running.
use std::rc::Rc;
use webkit2gtk::{glib, SettingsExt, WebResourceExt, WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::sanitize::escape_html;

pub(crate) const MAX_BYTES: usize = 5 * 1024 * 1024;

pub(crate) fn render(url: &str, src: &[u8]) -> String {
    let text = String::from_utf8_lossy(&src[..src.len().min(MAX_BYTES)]);
    let notice = if src.len() > MAX_BYTES {
        "<p style=\"color:#e0af68\">Truncated: showing the first 5 MB.</p>"
    } else {
        ""
    };
    format!(
        "<!doctype html><meta charset=utf-8>\
<meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'none'\">\
<title>Source of {}</title>\
<body style=\"background:#1a1816;color:#ece8e4;margin:0;padding:12px\">{notice}\
<pre style=\"font-family:monospace;font-size:13px;margin:0;white-space:pre-wrap;\
overflow-wrap:anywhere\">{}</pre></body>",
        escape_html(url),
        escape_html(&text)
    )
}

/// Raw bytes of the main resource; falls back to the live DOM if it is unavailable.
async fn fetch(view: &WebView) -> Vec<u8> {
    if let Some(res) = view.main_resource() {
        if let Ok(b) = res.data_future().await {
            return b;
        }
    }
    use javascriptcore::ValueExt;
    match view
        .evaluate_javascript_future("document.documentElement.outerHTML", None, None)
        .await
    {
        Ok(v) => v.to_str().to_string().into_bytes(),
        Err(_) => Vec::new(),
    }
}

pub fn open(app: &Rc<BrowserApp>) {
    let Some(view) = crate::page_state::active_view(app) else {
        return;
    };
    let url = view.uri().map(|u| u.to_string()).unwrap_or_default();
    if url.is_empty() || crate::sanitize::is_internal_page_uri(&url) {
        return;
    }
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        show(&app, &url, &fetch(&view).await);
    });
}

fn show(app: &Rc<BrowserApp>, url: &str, src: &[u8]) {
    let html = render(url, src);
    let id = app.open_tab("about:blank");
    let v = app.tabs.borrow().get(&id).and_then(|t| t.view.clone());
    if let Some(v) = v {
        v.load_html(&html, Some(crate::sanitize::HOME_BASE_URI));
    }
}

/// Typed `view-source:<url>`: WebKitGTK does not render the scheme ("The URL can't be shown"),
/// so load the target in a throwaway view with JavaScript off, then `show` its main resource.
pub fn open_url(app: &Rc<BrowserApp>, url: &str) {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return;
    }
    let (app, url) = (Rc::clone(app), url.to_string());
    glib::MainContext::default().spawn_local(async move {
        let v = crate::web_ctx::new_view();
        if let Some(s) = WebViewExt::settings(&v) {
            s.set_enable_javascript(false);
        }
        let done = Rc::new(std::cell::Cell::new(false));
        let d = Rc::clone(&done);
        v.connect_load_changed(move |_, ev| {
            if ev == webkit2gtk::LoadEvent::Finished {
                d.set(true);
            }
        });
        let d = Rc::clone(&done);
        v.connect_load_failed(move |_, _, _, _| {
            d.set(true);
            false
        });
        v.load_uri(&url);
        for _ in 0..300 {
            if done.get() {
                break;
            }
            glib::timeout_future(std::time::Duration::from_millis(100)).await;
        }
        let src = fetch(&v).await;
        show(&app, &url, &src);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_escapes_and_truncates() {
        let h = render("http://a.test/?x=<b>", b"<script>alert(1)</script>");
        assert!(h.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(h.contains("<title>Source of http://a.test/?x=&lt;b&gt;</title>"));
        assert!(!h.contains("Truncated"));
        let big = vec![b'a'; MAX_BYTES + 1];
        assert!(render("u", &big).contains("Truncated"));
    }
}
