// 10.12 page-initiated scheme guard and 10.13 mailto/tel handoff gate.
// Pages may only open http/https/about:blank in new tabs; typed URLs (URL bar, bookmarks,
// session restore) may still be file:/data:. Handoffs need a user gesture and are rate limited.
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
#[cfg(feature = "labs")]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use webkit2gtk::{WebView, WebViewExt};

use crate::app::BrowserApp;

#[cfg(feature = "labs")]
pub(crate) static BLOCKED: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "labs")]
pub(crate) static HANDOFFS: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "labs")]
pub(crate) static IGNORED: AtomicUsize = AtomicUsize::new(0);

/// Minimum gap between two OS handoffs from one view.
const HANDOFF_GAP: Duration = Duration::from_secs(3);

/// Lowercased scheme the way the URL parser sees it: leading C0/space stripped, tab/newline removed.
fn scheme_of(url: &str) -> Option<String> {
    let s: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .take(32)
        .collect();
    let (scheme, _) = s.split_once(':')?;
    let ok = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    ok.then(|| scheme.to_ascii_lowercase())
}

/// Allowlist for a URL a web page asked us to open in a new tab.
pub(crate) fn page_may_load(url: &str) -> bool {
    matches!(scheme_of(url).as_deref(), Some("http" | "https")) || url == "about:blank"
}

/// Schemes a web page may never navigate its own top level to.
pub(crate) fn blocked_toplevel(url: &str) -> bool {
    matches!(
        scheme_of(url).as_deref(),
        Some("file" | "data" | "javascript")
    )
}

pub(crate) fn is_handoff(url: &str) -> bool {
    matches!(scheme_of(url).as_deref(), Some("mailto" | "tel"))
}

fn has_attach_param(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    l.contains("attach=") || l.contains("attachment=")
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Handoff {
    Launch,
    NoGesture,
    RateLimited,
    Rejected,
}

pub(crate) fn handoff_decision(
    url: &str,
    gesture: bool,
    last: Option<Instant>,
    now: Instant,
) -> Handoff {
    if !gesture {
        Handoff::NoGesture
    } else if has_attach_param(url) {
        Handoff::Rejected
    } else if last.is_some_and(|t| now.duration_since(t) < HANDOFF_GAP) {
        Handoff::RateLimited
    } else {
        Handoff::Launch
    }
}

/// Gate a mailto:/tel: request; `last` is the per-view time of the previous launch.
pub(crate) fn handoff(last: &Cell<Option<Instant>>, gesture: bool, url: &str) {
    let now = Instant::now();
    let d = handoff_decision(url, gesture, last.get(), now);
    eprintln!("[scheme-guard] handoff {d:?} gesture={gesture}: {url}");
    if d != Handoff::Launch {
        #[cfg(feature = "labs")]
        IGNORED.fetch_add(1, Ordering::Relaxed);
        return;
    }
    last.set(Some(now));
    #[cfg(feature = "labs")]
    HANDOFFS.fetch_add(1, Ordering::Relaxed);
    #[cfg(feature = "labs")]
    let skip_launch = crate::util::flag("--lab-scheme-guard");
    #[cfg(not(feature = "labs"))]
    let skip_launch = false;
    if !skip_launch {
        gio::AppInfo::launch_default_for_uri(url, None::<&gio::AppLaunchContext>).ok();
    }
}

/// Open a URL a page asked for (window.open, target=_blank, ctrl/middle click) in a new tab.
#[cfg(feature = "labs")]
pub(crate) fn open_from_page(app: &Rc<BrowserApp>, uri: &str) {
    open_from_page_ex(app, uri, false);
}

pub(crate) fn open_from_page_ex(app: &Rc<BrowserApp>, uri: &str, private: bool) {
    let target = crate::sanitize::resolve_intent_url(uri).unwrap_or_else(|| uri.to_string());
    if page_may_load(&target) {
        crate::navigation::open_tab_ex(app, &target, private);
    } else {
        #[cfg(feature = "labs")]
        BLOCKED.fetch_add(1, Ordering::Relaxed);
        eprintln!("[scheme-guard] blocked page-initiated open of {target}");
    }
}

thread_local! {
    // shortcut: app-initiated file:/data: loads waiting for their Started event; a load that
    // never starts leaves its entry behind, which at worst lets one identical page load through.
    static APP_NAV: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// Called by app-initiated loads (URL bar, restore) so the main-frame check lets them through.
pub(crate) fn mark_app_nav(url: &str) {
    if blocked_toplevel(url) {
        APP_NAV.with(|a| a.borrow_mut().insert(url.to_string()));
    }
}

/// Stops a main-frame load of file:/data:/javascript: that a web page started itself.
pub(crate) fn wire(view: &WebView) {
    let prev = Rc::new(RefCell::new(String::new()));
    view.connect_load_changed(move |v, ev| {
        use webkit2gtk::LoadEvent::{Committed, Redirected, Started};
        let uri = v.uri().map(|u| u.to_string()).unwrap_or_default();
        match ev {
            Started | Redirected if blocked_toplevel(&uri) => {
                let from_web =
                    scheme_of(&prev.borrow()).is_some_and(|s| s == "http" || s == "https");
                let typed = ev == Started && APP_NAV.with(|a| a.borrow_mut().remove(&uri));
                if from_web && !typed {
                    #[cfg(feature = "labs")]
                    BLOCKED.fetch_add(1, Ordering::Relaxed);
                    eprintln!("[scheme-guard] blocked page navigation to {uri}");
                    v.stop_loading();
                }
            }
            Committed => *prev.borrow_mut() = uri,
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_allowlist() {
        for ok in ["http://a.test/", "HTTPS://a.test", "about:blank"] {
            assert!(page_may_load(ok), "{ok}");
        }
        for bad in [
            "file:///etc/passwd",
            "FILE:///x",
            " \tfile:///x",
            "fi\nle:///x",
            "data:text/html,x",
            "javascript:alert(1)",
            "view-source:http://a.test/",
            "about:home",
            "about:blank#x",
            "mailto:a@b.c",
            "intent://x#Intent;end",
            "no scheme",
            "",
        ] {
            assert!(!page_may_load(bad), "{bad}");
        }
        assert!(blocked_toplevel("DATA:text/html,x") && blocked_toplevel("java\tscript:1"));
        assert!(!blocked_toplevel("https://a.test/") && !blocked_toplevel("view-source:x"));
    }

    #[test]
    fn handoff_rules() {
        assert!(is_handoff("mailto:a@b.c") && is_handoff("TEL:+1") && !is_handoff("sms:1"));
        let t0 = Instant::now();
        let d = |u: &str, g, last, dt| handoff_decision(u, g, last, t0 + Duration::from_secs(dt));
        assert_eq!(d("mailto:a@b.c", false, None, 0), Handoff::NoGesture);
        assert_eq!(d("mailto:a@b.c", true, None, 0), Handoff::Launch);
        assert_eq!(
            d("mailto:a@b.c?ATTACH=/etc/passwd", true, None, 0),
            Handoff::Rejected
        );
        assert_eq!(d("tel:1", true, Some(t0), 1), Handoff::RateLimited);
        assert_eq!(d("tel:1", true, Some(t0), 3), Handoff::Launch);
        assert_eq!(d("tel:1", false, Some(t0), 9), Handoff::NoGesture);
    }
}
