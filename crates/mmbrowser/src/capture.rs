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
}
