// 10.7 Per-site JavaScript on/off toggle.
// Hosts listed in `js_blocked` run with WebKitSettings::enable-javascript = false.
// Applied before navigation commits (decide-policy + load Started/Redirected) and on live toggle.
use std::rc::Rc;

use rusqlite::params;
use webkit2gtk::{LoadEvent, SettingsExt, WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::store::{Store, StoreError};
use crate::store_zoom::host_of;

pub(crate) const MIGRATIONS: &[(&str, &str)] = &[(
    "10.7 js_blocked",
    "CREATE TABLE IF NOT EXISTS js_blocked (host TEXT PRIMARY KEY)",
)];

impl Store {
    pub fn js_blocked(&self, host: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM js_blocked WHERE host=?1",
                params![host],
                |_| Ok(()),
            )
            .is_ok()
    }

    pub fn js_block_set(&mut self, host: &str, blocked: bool) -> Result<(), StoreError> {
        let sql = if blocked {
            "INSERT OR IGNORE INTO js_blocked(host) VALUES (?1)"
        } else {
            "DELETE FROM js_blocked WHERE host=?1"
        };
        self.conn.execute(sql, params![host])?;
        Ok(())
    }
}

/// Internal pages always keep JS enabled; http(s) hosts follow `js_blocked`.
pub(crate) fn allowed_for_url(app: &BrowserApp, url: &str) -> bool {
    host_of(url).is_none_or(|h| !app.store.borrow().js_blocked(&h))
}

pub(crate) fn apply_for_url(app: &BrowserApp, view: &WebView, url: &str) {
    let allow = allowed_for_url(app, url);
    if let Some(s) = WebViewExt::settings(view) {
        if s.enables_javascript() != allow {
            s.set_enable_javascript(allow);
        }
    }
}

/// Burger menu status text for the active view ("On", "Off", or "" on internal pages).
pub(crate) fn active_state_label(app: &BrowserApp) -> &'static str {
    let Some(host) = crate::page_state::active_view(app)
        .and_then(|v| v.uri())
        .and_then(|u| host_of(u.as_str()))
    else {
        return "";
    };
    if app.store.borrow().js_blocked(&host) {
        "Off"
    } else {
        "On"
    }
}

/// Flips JS enabled/disabled for the active host, updates matching live tabs, and reloads active.
pub(crate) fn toggle_site(app: &BrowserApp) -> Option<(String, bool)> {
    let active = crate::page_state::active_view(app)?;
    let host = active.uri().and_then(|u| host_of(u.as_str()))?;
    let now_blocked = {
        let mut s = app.store.borrow_mut();
        let next = !s.js_blocked(&host);
        s.js_block_set(&host, next).ok();
        next
    };
    let allow = !now_blocked;
    let views: Vec<WebView> = app
        .tabs
        .borrow()
        .values()
        .filter_map(|t| t.view.clone())
        .collect();
    for v in views {
        if v.uri().and_then(|u| host_of(u.as_str())).as_deref() == Some(host.as_str()) {
            if let Some(s) = WebViewExt::settings(&v) {
                s.set_enable_javascript(allow);
            }
        }
    }
    active.reload();
    Some((host, allow))
}

pub(crate) fn wire(app: &Rc<BrowserApp>, view: &WebView) {
    let me = Rc::clone(app);
    view.connect_load_changed(move |v, ev| {
        if matches!(ev, LoadEvent::Started | LoadEvent::Redirected) {
            if let Some(u) = v.uri() {
                apply_for_url(&me, v, u.as_str());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use crate::store::Store;

    #[test]
    fn js_blocked_crud() {
        let mut s = Store::open_in_memory().unwrap();
        assert!(!s.js_blocked("a.test"));
        s.js_block_set("a.test", true).unwrap();
        s.js_block_set("a.test", true).unwrap();
        assert!(s.js_blocked("a.test"));
        assert!(!s.js_blocked("b.test"));
        s.js_block_set("a.test", false).unwrap();
        assert!(!s.js_blocked("a.test"));
    }
}
