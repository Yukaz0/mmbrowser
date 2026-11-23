use javascriptcore::ValueExt;
use std::time::Duration;
use webkit2gtk::{glib, WebViewExt};

/// Race `fut` against a timeout timer; whichever wins. `None` on timeout.
pub(crate) async fn with_timeout<F: std::future::Future + Unpin>(
    fut: F,
    dur: Duration,
) -> Option<F::Output> {
    use futures_util::future::{select, Either};
    let timer = glib::timeout_future(dur);
    match select(fut, timer).await {
        Either::Left((out, _)) => Some(out),
        Either::Right(_) => None,
    }
}

/// Evaluate `window.scrollY` + title, 2s timeout. None on timeout/error — we
/// settle for losing scroll rather than leaking a process (§3).
pub(crate) async fn capture_scroll(view: &webkit2gtk::WebView) -> Option<(i64, String)> {
    let js = "JSON.stringify({y: window.scrollY, t: document.title})";
    let fut = view.evaluate_javascript_future(js, None, None);
    let res = with_timeout(fut, Duration::from_secs(2)).await;
    let val = res?.ok()?;
    let s = val.to_str().to_string();
    Some((parse_scroll(&s), parse_title(&s)))
}

pub(crate) fn parse_scroll(s: &str) -> i64 {
    let y = s
        .split("\"y\":")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    y as i64
}

pub(crate) fn parse_title(s: &str) -> String {
    if let Some(rest) = s.split("\"t\":\"").nth(1) {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    String::new()
}

/// Script evaluated in DOM to detect playing video or audio elements.
pub(crate) const MEDIA_PROBE_JS: &str = "(() => { \
    const els = document.querySelectorAll('video, audio'); \
    for (const el of els) { \
        if (!el.paused && !el.ended && el.readyState > 2 && !el.muted && el.volume > 0) return true; \
    } \
    return false; \
})()";

/// Probe whether active audio or video element is playing in the view.
/// First checks native WebKit `is_playing_audio()`; if false, evaluates DOM JS probe.
pub(crate) async fn probe_media_playing(view: &webkit2gtk::WebView) -> bool {
    if view.is_playing_audio() {
        return true;
    }
    let fut = view.evaluate_javascript_future(MEDIA_PROBE_JS, None, None);
    let res = with_timeout(fut, Duration::from_millis(500)).await;
    match res {
        Some(Ok(val)) => val.to_boolean(),
        _ => false,
    }
}

/// Wire GObject property notification for WebKit is-playing-audio.
pub(crate) fn wire_media_signals(
    app: &std::rc::Rc<crate::app::BrowserApp>,
    view: &webkit2gtk::WebView,
) {
    let me = std::rc::Rc::clone(app);
    view.connect_is_playing_audio_notify(move |v| {
        let playing = v.is_playing_audio();
        let tabs = me.tabs.borrow();
        for tab in tabs.values() {
            if tab.view.as_ref() == Some(v) {
                tab.media_playing.set(playing);
                break;
            }
        }
    });
}

/// Script evaluated in DOM to capture non-sensitive form input values.
/// SECURITY INVARIANT: input[type="password"], input[type="hidden"],
/// credit card, and password autocomplete fields are NEVER captured.
pub(crate) const FORM_CAPTURE_JS: &str = "(() => { \
    const out = []; \
    const els = document.querySelectorAll('input:not([type=\"password\"]):not([type=\"hidden\"]):not([type=\"file\"]):not([type=\"submit\"]):not([type=\"button\"]):not([type=\"reset\"]), textarea'); \
    for (const el of els) { \
        const ac = (el.getAttribute('autocomplete') || '').toLowerCase(); \
        if (ac === 'off' || ac.includes('password') || ac.includes('cc-') || ac.includes('credit-card') || ac.includes('one-time-code')) continue; \
        const id = el.id || ''; \
        const n = el.name || ''; \
        if (!id && !n) continue; \
        if (/pass|pwd|pw|card|cvv|cvc|secret|token|otp|ssn|cc_?(num|exp|name)|pin_?(code|num)|(^|[^a-z])(cc|pin)([^a-z]|$)/i.test(id + ' ' + n)) continue; \
        if (el.type === 'checkbox' || el.type === 'radio') { \
            out.push({ id, n, v: el.checked ? 'true' : 'false', t: el.type }); \
        } else if (el.value) { \
            const v = el.value.slice(0, 10240); \
            out.push({ id, n, v, t: el.tagName.toLowerCase() }); \
        } \
    } \
    return JSON.stringify(out); \
})()";

/// Build JavaScript to restore form values from saved JSON data.
/// Strictly re-checks that targets are never password or hidden inputs.
pub(crate) fn form_restore_script(json: &str) -> String {
    format!(
        "((data) => {{ \
            try {{ \
                for (const item of data) {{ \
                    try {{ \
                        let el = item.id ? document.getElementById(item.id) : null; \
                        if (!el && item.n) el = document.querySelector('[name=\"' + CSS.escape(item.n) + '\"]'); \
                        if (!el || ['password', 'hidden', 'file'].includes(el.type)) continue; \
                        if (item.t === 'checkbox' || item.t === 'radio') {{ \
                            el.checked = item.v === 'true'; \
                        }} else {{ \
                            el.value = item.v; \
                        }} \
                        el.dispatchEvent(new Event('input', {{ bubbles: true }})); \
                        el.dispatchEvent(new Event('change', {{ bubbles: true }})); \
                    }} catch (_) {{}} \
                }} \
            }} catch (_) {{}} \
        }})({})",
        json
    )
}

/// scheme://authority of an http(s) URL, or None for anything else.
fn origin_of(u: &str) -> Option<&str> {
    let (scheme, rest) = u.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(&u[..scheme.len() + 3 + end])
}

/// True when both URLs are http(s) with the same scheme, host and port.
pub(crate) fn same_origin(a: Option<&str>, b: Option<&str>) -> bool {
    match (a.and_then(origin_of), b.and_then(origin_of)) {
        (Some(x), Some(y)) => x.eq_ignore_ascii_case(y),
        _ => false,
    }
}

/// Capture non-sensitive form fields from a WebView, with 1s timeout.
pub(crate) async fn capture_form_fields(view: &webkit2gtk::WebView) -> Option<String> {
    let fut = view.evaluate_javascript_future(FORM_CAPTURE_JS, None, None);
    let res = with_timeout(fut, Duration::from_secs(1)).await;
    let val = res?.ok()?;
    let s = val.to_str().to_string();
    if s == "[]" || s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Restore form fields in a WebView.
pub(crate) fn restore_form_fields(view: &webkit2gtk::WebView, json: &str) {
    if json.is_empty() || json == "[]" {
        return;
    }
    let script = form_restore_script(json);
    view.evaluate_javascript(
        &script,
        None,
        None,
        webkit2gtk::gio::Cancellable::NONE,
        |_| {},
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_scroll_extracts_number() {
        assert_eq!(parse_scroll("{\"y\":150,\"t\":\"Test\"}"), 150);
        assert_eq!(parse_scroll("{\"y\":0.0,\"t\":\"Zero\"}"), 0);
        assert_eq!(parse_scroll("invalid"), 0);
    }

    #[test]
    fn parse_title_extracts_string() {
        assert_eq!(parse_title("{\"y\":100,\"t\":\"My Title\"}"), "My Title");
        assert_eq!(parse_title("{\"y\":100}"), "");
    }

    #[test]
    fn media_probe_script_syntax_valid() {
        assert!(MEDIA_PROBE_JS.contains("querySelectorAll"));
        assert!(MEDIA_PROBE_JS.contains("!el.paused"));
    }

    #[test]
    fn form_capture_js_security_invariants() {
        assert!(FORM_CAPTURE_JS.contains(":not([type=\"password\"])"));
        assert!(FORM_CAPTURE_JS.contains(":not([type=\"hidden\"])"));
        assert!(FORM_CAPTURE_JS.contains("ac.includes('password')"));
        assert!(FORM_CAPTURE_JS.contains("ac.includes('cc-')"));
    }

    #[test]
    fn form_restore_script_security_and_syntax() {
        let script =
            form_restore_script("[{\"id\":\"q\",\"n\":\"q\",\"v\":\"hello\",\"t\":\"input\"}]");
        assert!(script.contains("['password', 'hidden', 'file'].includes(el.type)"));
        assert!(script.contains("CSS.escape(item.n)"));
        assert!(script.contains("dispatchEvent"));
    }

    #[test]
    fn same_origin_rules() {
        assert!(same_origin(
            Some("https://a.com/x?q=1"),
            Some("https://a.com/y#z")
        ));
        assert!(same_origin(Some("https://A.com"), Some("https://a.com/")));
        assert!(!same_origin(Some("https://a.com/"), Some("https://b.com/")));
        assert!(!same_origin(Some("https://a.com/"), Some("http://a.com/")));
        assert!(!same_origin(
            Some("https://a.com:8443/"),
            Some("https://a.com/")
        ));
        assert!(!same_origin(Some("https://a.com/"), None));
        assert!(!same_origin(Some("about:home"), Some("about:home")));
    }

    #[test]
    fn form_capture_script_skips_sensitive_fields() {
        assert!(FORM_CAPTURE_JS.contains("ac === 'off'"));
        assert!(FORM_CAPTURE_JS.contains("one-time-code"));
        assert!(FORM_CAPTURE_JS.contains("cvv"));
    }
}
