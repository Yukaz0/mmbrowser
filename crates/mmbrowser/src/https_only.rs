// 9.9 HTTPS-only mode. Top-level http:// loads are rewritten to https://. App-initiated loads
// (URL bar, new tab, resume) are rewritten before the request is made via `load`; links and
// redirects are caught on load-changed Started/Redirected (WebKit has no main-frame flag on
// navigation actions, and load-changed is main-frame only), which can leak the first request.
// A failed upgraded load (connection/TLS error or 10 s without a commit) shows an interstitial
// whose "Continue to HTTP site" link reuses the 9.7 token mechanism (`crash_tls::register_proceed`).
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::rc::Rc;
#[cfg(feature = "labs")]
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use webkit2gtk::glib::{self, ObjectExt};
use webkit2gtk::{LoadEvent, WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::sanitize::escape_html;

pub(crate) const KEY: &str = "https_only";
const TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(feature = "labs")]
static LAB_LOOPBACK_REMOTE: AtomicBool = AtomicBool::new(false);

thread_local! {
    // Hosts the user chose to load over http; session only, never persisted.
    static ALLOWED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    // upgraded https uri -> original http uri, until the load commits or fails.
    static UPGRADED: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

#[cfg(feature = "labs")]
pub(crate) fn lab_loopback_is_remote() {
    if crate::util::flag("--lab-https-only") {
        LAB_LOOPBACK_REMOTE.store(true, Ordering::Relaxed);
    }
}

pub(crate) fn enabled(app: &BrowserApp) -> bool {
    app.store.borrow().kv_get(KEY).as_deref() == Some("1")
}

pub(crate) fn set_enabled(app: &BrowserApp, on: bool) {
    app.store
        .borrow_mut()
        .kv_set(KEY, if on { "1" } else { "0" })
        .ok();
}

pub(crate) fn allow_host(host: &str) {
    ALLOWED.with(|a| a.borrow_mut().insert(host.to_string()));
}

fn is_local(host: &str, lab: bool) -> bool {
    if host == "localhost" || host.ends_with(".localhost") || host.ends_with(".local") {
        return true;
    }
    // IpAddr::is_loopback covers 127.0.0.0/8 and ::1.
    !lab && host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

fn upgrade_target(url: &str, allowed: &HashSet<String>, lab: bool) -> Option<String> {
    let rest = url
        .get(..7)
        .filter(|s| s.eq_ignore_ascii_case("http://"))
        .and(url.get(7..))?;
    let host = crate::crash_tls::host_of(url)?;
    (!is_local(&host, lab) && !allowed.contains(&host)).then(|| format!("https://{rest}"))
}

/// The https URL to load instead of `url`, or None. Registers the upgrade and arms the timeout.
fn upgrade(app: &BrowserApp, view: &WebView, url: &str) -> Option<String> {
    if !enabled(app) {
        return None;
    }
    #[cfg(feature = "labs")]
    let lab = LAB_LOOPBACK_REMOTE.load(Ordering::Relaxed);
    #[cfg(not(feature = "labs"))]
    let lab = false;
    let target = ALLOWED.with(|a| upgrade_target(url, &a.borrow(), lab))?;
    UPGRADED.with(|u| u.borrow_mut().insert(target.clone(), url.to_string()));
    let (weak, t) = (view.downgrade(), target.clone());
    glib::timeout_add_local_once(TIMEOUT, move || {
        let Some(v) = weak.upgrade() else { return };
        let pending = UPGRADED.with(|u| u.borrow().contains_key(&t));
        if pending && v.is_loading() && v.uri().is_some_and(|u| u == t) {
            eprintln!("[https-only] timeout for {t}");
            v.stop_loading();
            on_failed(&v, &t);
        }
    });
    eprintln!("[https-only] upgrading {url} -> {target}");
    Some(target)
}

/// `view.load_uri` with the upgrade applied.
pub(crate) fn load(app: &BrowserApp, view: &WebView, url: &str) {
    crate::scheme_guard::mark_app_nav(url);
    let target = upgrade(app, view, url).unwrap_or_else(|| url.to_string());
    crate::site_js::apply_for_url(app, view, &target);
    view.load_uri(&target);
}

pub(crate) fn wire(app: &Rc<BrowserApp>, view: &WebView) {
    let app = Rc::clone(app);
    view.connect_load_changed(move |v, ev| match ev {
        LoadEvent::Started | LoadEvent::Redirected => {
            let uri = v.uri().map(|u| u.to_string()).unwrap_or_default();
            if let Some(t) = upgrade(&app, v, &uri) {
                v.stop_loading();
                v.load_uri(&t);
            }
        }
        LoadEvent::Committed => {
            if let Some(u) = v.uri() {
                UPGRADED.with(|m| m.borrow_mut().remove(u.as_str()));
            }
        }
        _ => {}
    });
}

/// Called by the load-failed and TLS-error handlers. True when `failing_uri` was an upgrade and
/// the interstitial replaced the page.
pub(crate) fn on_failed(v: &WebView, failing_uri: &str) -> bool {
    let Some(http) = UPGRADED.with(|m| m.borrow_mut().remove(failing_uri)) else {
        return false;
    };
    let host = crate::crash_tls::host_of(&http).unwrap_or_default();
    let link = crate::crash_tls::register_proceed(v, &host, &http, None);
    eprintln!("[https-only] no secure connection to {host}");
    crate::crash_tls::show_interstitial(v, &page_html(&host, link.as_deref()), failing_uri);
    true
}

fn page_html(host: &str, proceed: Option<&str>) -> String {
    let link = proceed.map_or(String::new(), |p| {
        format!(
            "<p><a id=\"proceed\" href=\"{}\" style=\"color:#a89f97;font-size:12px\">\
Continue to HTTP site</a></p>",
            escape_html(p)
        )
    });
    format!(
        "<!doctype html><meta charset=utf-8><title>mmb-https-only</title>\
<body style=\"background:#1a1816;color:#ece8e4;font-family:system-ui;\
display:grid;place-items:center;height:100vh;margin:0\">\
<div style=\"text-align:center\">\
<p style=\"font-size:15px\">This site doesn't support a secure connection</p>\
<p style=\"color:#a89f97;font-size:12px\">{}</p>{link}</div></body>",
        escape_html(host)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_only_remote_http() {
        let none = HashSet::new();
        let up = |u: &str| upgrade_target(u, &none, false);
        assert_eq!(
            up("http://example.com:8080/a?b#c"),
            Some("https://example.com:8080/a?b#c".into())
        );
        assert_eq!(
            up("HTTP://Example.com/"),
            Some("https://Example.com/".into())
        );
        for local in [
            "http://localhost/",
            "http://a.localhost:3000/",
            "http://printer.local/",
            "http://127.0.0.1/",
            "http://127.9.9.9:80/",
            "http://[::1]:8000/",
        ] {
            assert_eq!(up(local), None, "{local}");
        }
        for other in [
            "https://example.com/",
            "about:blank",
            "file:///x",
            "ftp://a/",
        ] {
            assert_eq!(up(other), None, "{other}");
        }
        // lab override makes loopback IPs remote but never localhost names
        assert!(upgrade_target("http://127.0.0.1:1/", &none, true).is_some());
        assert_eq!(upgrade_target("http://localhost/", &none, true), None);
        let allowed: HashSet<String> = ["example.com".to_string()].into();
        assert_eq!(upgrade_target("http://example.com/", &allowed, false), None);
    }

    #[test]
    fn page_escapes_host() {
        let h = page_html("<b>", Some("mmbrowser-tls://proceed/t/\"h"));
        assert!(!h.contains("<b>") && h.contains("&lt;b&gt;") && h.contains("&quot;h"));
        assert!(h.contains("doesn't support a secure connection"));
    }
}
