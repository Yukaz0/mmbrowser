// 10.10 Fingerprint reduction: fixed common User-Agent, 200x100 letterboxing,
// WebGL off, and UTC timezone override on WebContext (next start / Tor mode).
// Honest limit: WebKitGTK exposes no canvas/font/audio fingerprint controls.
use std::cell::Cell;

use gtk::prelude::*;
use webkit2gtk::{SettingsExt, WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::store::Store;

pub(crate) const KEY: &str = "fingerprint_reduce";
pub(crate) const BASE_UA: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";
pub(crate) const FIXED_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; rv:128.0) Gecko/20100101 Firefox/128.0";
const STEP_W: i32 = 200;
const STEP_H: i32 = 100;

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn enabled() -> bool {
    ENABLED.get()
}

/// Active when explicitly enabled in Settings OR when Tor proxy mode is selected.
pub(crate) fn active() -> bool {
    ENABLED.get() || super::proxy::is_tor_mode()
}

pub(crate) fn boot(s: &Store) {
    ENABLED.set(s.kv_get(KEY).as_deref() == Some("1"));
}

/// Computes (left, right, top, bottom) margins to round viewport down to 200x100 steps.
pub(crate) fn letterbox_margins(alloc_w: i32, alloc_h: i32) -> (i32, i32, i32, i32) {
    let rem_w = if alloc_w >= STEP_W {
        alloc_w % STEP_W
    } else {
        0
    };
    let rem_h = if alloc_h >= STEP_H {
        alloc_h % STEP_H
    } else {
        0
    };
    let left = rem_w / 2;
    let right = rem_w - left;
    let top = rem_h / 2;
    let bottom = rem_h - top;
    (left, right, top, bottom)
}

pub(crate) fn apply_margins(stack: &gtk::Stack, view: &WebView) {
    let (l, r, t, b) = if active() {
        let a = stack.allocation();
        letterbox_margins(a.width(), a.height())
    } else {
        (0, 0, 0, 0)
    };
    if view.margin_start() != l {
        view.set_margin_start(l);
    }
    if view.margin_end() != r {
        view.set_margin_end(r);
    }
    if view.margin_top() != t {
        view.set_margin_top(t);
    }
    if view.margin_bottom() != b {
        view.set_margin_bottom(b);
    }
}

pub(crate) fn apply_to_view(view: &WebView) {
    if let Some(s) = WebViewExt::settings(view) {
        if active() {
            s.set_user_agent(Some(FIXED_UA));
            s.set_enable_webgl(false);
        } else {
            s.set_user_agent(Some(BASE_UA));
        }
    }
}

pub(crate) fn wire_letterbox(stack: &gtk::Stack, view: &WebView) {
    apply_margins(stack, view);
    let v = view.downgrade();
    stack.connect_size_allocate(move |st, _| {
        if let Some(view) = v.upgrade() {
            apply_margins(st, &view);
        }
    });
}

pub(crate) fn apply_all(app: &BrowserApp) {
    let items: Vec<(gtk::Stack, WebView)> = app
        .tabs
        .borrow()
        .values()
        .filter_map(|t| Some((t.stack.clone(), t.view.clone()?)))
        .collect();
    for (st, v) in items {
        apply_to_view(&v);
        apply_margins(&st, &v);
    }
    super::security_level::apply_all(app);
}

pub(crate) fn set_enabled(app: &BrowserApp, on: bool) {
    ENABLED.set(on);
    app.store
        .borrow_mut()
        .kv_set(KEY, if on { "1" } else { "0" })
        .ok();
    apply_all(app);
}

#[cfg(test)]
mod tests {
    use super::letterbox_margins;

    #[test]
    fn letterbox_rounds_to_200x100_steps() {
        assert_ne!(super::BASE_UA, super::FIXED_UA);
        assert_eq!(letterbox_margins(1000, 700), (0, 0, 0, 0));
        assert_eq!(letterbox_margins(1135, 745), (67, 68, 22, 23));
        let (l, r, t, b) = letterbox_margins(1135, 745);
        assert_eq!((1135 - l - r) % 200, 0);
        assert_eq!((745 - t - b) % 100, 0);
        assert_eq!(letterbox_margins(150, 80), (0, 0, 0, 0));
    }
}
