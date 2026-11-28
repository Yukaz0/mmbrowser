// Phase 9.6 crash auto-reload and 9.7 certificate error page.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use webkit2gtk::{WebContextExt, WebProcessTerminationReason as Reason, WebView, WebViewExt};

use crate::sanitize::{error_page_html, escape_html, is_internal_page_uri, load_base_uri};

/// A second crash inside this window after an auto-reload stops the retries.
const LOOP_WINDOW: Duration = Duration::from_secs(10);
/// Counters for the labs (nothing else reads them).
pub(crate) static AUTO_RELOADS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static CRASH_LOOPS: AtomicUsize = AtomicUsize::new(0);

/// Only real crashes and memory kills reload; TerminatedByApi is intentional.
fn should_auto_reload(
    auto_reason: bool,
    uri: &str,
    last_reload: Option<Instant>,
    now: Instant,
) -> bool {
    auto_reason
        && !uri.is_empty()
        && !is_internal_page_uri(uri)
        && last_reload.is_none_or(|t| now.duration_since(t) > LOOP_WINDOW)
}

pub(crate) fn on_terminated(
    v: &WebView,
    reason: Reason,
    fallback_url: &str,
    last_reload: &std::cell::Cell<Option<Instant>>,
) {
    // The view's own URI is the current page; fallback_url is only the creation URL.
    let uri = v.uri().map(|u| u.to_string()).unwrap_or_default();
    let uri = if uri.is_empty() { fallback_url } else { &uri };
    let auto = matches!(reason, Reason::Crashed | Reason::ExceededMemoryLimit);
    let now = Instant::now();
    if should_auto_reload(auto, uri, last_reload.get(), now) {
        last_reload.set(Some(now));
        AUTO_RELOADS.fetch_add(1, Ordering::Relaxed);
        eprintln!("[crash] web process terminated (reason {reason:?}), auto-reloading {uri}");
        v.load_uri(uri);
        return;
    }
    if auto && last_reload.get().is_some() {
        CRASH_LOOPS.fetch_add(1, Ordering::Relaxed);
    }
    eprintln!("[crash] web process terminated (reason {reason:?}) for {uri}, not reloading");
    let page = error_page_html("Tab crash — the page process died", uri);
    v.load_html(&page, Some(load_base_uri(uri)));
}

const SCHEME_PREFIX: &str = "mmbrowser-tls://proceed/";

struct Pending {
    host: String,
    uri: String,
    /// Some: 9.7 certificate exception. None: 9.9 allow plain http for the host.
    cert: Option<gio::TlsCertificate>,
}

thread_local! {
    // token -> failed load. Tokens are 128 random bits embedded only in the error
    // page HTML; other page content cannot read that DOM, so it cannot guess one.
    static PENDING: RefCell<HashMap<String, Pending>> = RefCell::new(HashMap::new());
}

fn random_token() -> Option<String> {
    use std::io::Read;
    let mut b = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .ok()?;
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

pub(crate) fn host_of(uri: &str) -> Option<String> {
    let u = gio::glib::Uri::parse(uri, gio::glib::UriFlags::NONE).ok()?;
    u.host()
        .map(|h| h.to_ascii_lowercase())
        .filter(|h| !h.is_empty())
}

/// Stores a single-use token for `host` and returns the `mmbrowser-tls://proceed/...` link.
/// None when no random token could be made (no link is offered then).
pub(crate) fn register_proceed(
    host: &str,
    uri: &str,
    cert: Option<gio::TlsCertificate>,
) -> Option<String> {
    let t = random_token()?;
    let link = format!("{SCHEME_PREFIX}{t}/{host}");
    let (host, uri) = (host.to_string(), uri.to_string());
    PENDING.with(|p| p.borrow_mut().insert(t, Pending { host, uri, cert }));
    Some(link)
}

fn parse_proceed(uri: &str) -> Option<(&str, String)> {
    let (token, host) = uri.strip_prefix(SCHEME_PREFIX)?.split_once('/')?;
    (!token.is_empty() && !host.is_empty()).then(|| (token, host.to_ascii_lowercase()))
}

fn flag_texts(f: gio::TlsCertificateFlags) -> Vec<&'static str> {
    use gio::TlsCertificateFlags as F;
    let all = [
        (F::UNKNOWN_CA, "The certificate authority is not trusted"),
        (
            F::BAD_IDENTITY,
            "The certificate does not match the host name",
        ),
        (F::NOT_ACTIVATED, "The certificate is not valid yet"),
        (F::EXPIRED, "The certificate has expired"),
        (F::REVOKED, "The certificate has been revoked"),
        (F::INSECURE, "The certificate uses a weak algorithm"),
        (F::GENERIC_ERROR, "Another certificate error occurred"),
    ];
    let v: Vec<_> = all
        .iter()
        .filter(|(b, _)| f.contains(*b))
        .map(|x| x.1)
        .collect();
    if v.is_empty() {
        vec!["Unknown certificate error"]
    } else {
        v
    }
}

fn tls_page_html(host: &str, reasons: &[&str], proceed: Option<&str>) -> String {
    let items: String = reasons
        .iter()
        .map(|r| format!("<li>{}</li>", escape_html(r)))
        .collect();
    let link = proceed.map_or(String::new(), |p| {
        format!(
            "<p><a id=\"proceed\" href=\"{}\" style=\"color:#777;font-size:12px\">\
Proceed anyway (unsafe)</a></p>",
            escape_html(p)
        )
    });
    format!(
        "<!doctype html><meta charset=utf-8><title>mmb-tls-error</title>\
<body style=\"background:#1e1e1e;color:#ddd;font-family:system-ui;\
display:grid;place-items:center;height:100vh;margin:0\">\
<div style=\"text-align:center\">\
<p style=\"font-size:15px\">Your connection to {} is not private</p>\
<ul style=\"list-style:none;padding:0;color:#e0af68;font-size:13px\">{items}</ul>\
{link}</div></body>",
        escape_html(host)
    )
}

pub(crate) fn attach_tls(view: &WebView, alive: &Rc<std::cell::Cell<bool>>) {
    let alive = Rc::clone(alive);
    view.connect_load_failed_with_tls_errors(move |v, uri, cert, flags| {
        if !alive.get() {
            return false;
        }
        let Some(host) = host_of(uri) else {
            return false;
        };
        // 9.9: a failed https-only upgrade gets its own interstitial, not the cert page.
        if crate::https_only::on_failed(v, uri) {
            return true;
        }
        eprintln!("[tls] certificate error for {host}: {flags:?}");
        let proceed = register_proceed(&host, uri, Some(cert.clone()));
        let page = tls_page_html(&host, &flag_texts(flags), proceed.as_deref());
        v.load_html(&page, Some(uri));
        true
    });
}

/// Called from the navigation policy handler. True when `uri` is a proceed URL:
/// the navigation must be ignored either way. The exception is granted only for
/// a live token whose host matches, and is kept in memory by WebKit (not persisted).
pub(crate) fn try_proceed(v: &WebView, uri: &str) -> bool {
    if !uri.starts_with(SCHEME_PREFIX) {
        return false;
    }
    let Some((token, host)) = parse_proceed(uri) else {
        return true;
    };
    let hit = PENDING.with(|p| {
        let mut p = p.borrow_mut();
        if p.get(token).is_some_and(|e| e.host == host) {
            p.remove(token)
        } else {
            None
        }
    });
    match hit {
        Some(Pending {
            cert: Some(cert),
            host,
            uri,
        }) => match v.web_context() {
            Some(ctx) => {
                eprintln!("[tls] proceeding anyway for {host}");
                ctx.allow_tls_certificate_for_host(&cert, &host);
                v.load_uri(&uri);
            }
            None => eprintln!("[tls] ignored proceed request for {host}"),
        },
        Some(Pending {
            cert: None,
            host,
            uri,
        }) => {
            eprintln!("[https-only] allowing http for {host} this session");
            crate::https_only::allow_host(&host);
            v.load_uri(&uri);
        }
        None => eprintln!("[tls] ignored proceed request for {host}"),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loop_guard() {
        let t0 = Instant::now();
        let u = "https://a.test/x";
        assert!(should_auto_reload(true, u, None, t0));
        assert!(!should_auto_reload(false, u, None, t0));
        assert!(!should_auto_reload(true, "about:blank", None, t0));
        assert!(!should_auto_reload(
            true,
            u,
            Some(t0),
            t0 + Duration::from_secs(3)
        ));
        assert!(should_auto_reload(
            true,
            u,
            Some(t0),
            t0 + Duration::from_secs(11)
        ));
    }

    #[test]
    fn proceed_url_parsing_and_escaping() {
        assert_eq!(
            parse_proceed("mmbrowser-tls://proceed/ab12/Example.COM"),
            Some(("ab12", "example.com".into()))
        );
        assert_eq!(parse_proceed("mmbrowser-tls://proceed/ab12"), None);
        assert_eq!(parse_proceed("https://proceed/ab/h"), None);
        assert_eq!(
            host_of("https://User@Foo.test:8443/p"),
            Some("foo.test".into())
        );
        let html = tls_page_html("<b>h</b>", &["x<y"], Some("mmbrowser-tls://proceed/t/\"h"));
        assert!(!html.contains("<b>h") && html.contains("&lt;b&gt;h") && html.contains("x&lt;y"));
        assert!(html.contains("&quot;h"));
        assert!(flag_texts(gio::TlsCertificateFlags::EXPIRED)[0].contains("expired"));
    }
}
