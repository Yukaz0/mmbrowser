// 10.7 Per-site JavaScript on/off toggle.
// Persistent tabs store blocked hosts in SQLite `js_blocked`; private/ephemeral tabs use an
// in-memory set (wiped when the last private tab closes) so private hosts never hit SQLite.
// Applied on main-frame LoadEvent::Started/Redirected and coordinated with SecurityLevel.
use std::cell::RefCell;
use std::collections::HashSet;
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

thread_local! {
    static PRIVATE_BLOCKED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

pub(crate) fn clear_private() {
    PRIVATE_BLOCKED.with(|s| s.borrow_mut().clear());
}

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

fn is_blocked_for_view(app: &BrowserApp, view: &WebView, host: &str) -> bool {
    if view.is_ephemeral() {
        PRIVATE_BLOCKED.with(|s| s.borrow().contains(host))
    } else {
        app.store.borrow().js_blocked(host)
    }
}

pub(crate) fn allowed_for_view_url(app: &BrowserApp, view: &WebView, url: &str) -> bool {
    host_of(url).is_none_or(|h| !is_blocked_for_view(app, view, &h))
}

pub(crate) fn apply_for_url(app: &BrowserApp, view: &WebView, url: &str) {
    crate::privacy::security_level::apply_to_view(app, view, Some(url));
}

pub(crate) fn active_state_label(app: &BrowserApp) -> &'static str {
    let Some(view) = crate::page_state::active_view(app) else {
        return "";
    };
    let Some(host) = view.uri().and_then(|u| host_of(u.as_str())) else {
        return "";
    };
    if !crate::privacy::security_level::current().allows_web_js() {
        return "Off (Safest)";
    }
    if is_blocked_for_view(app, &view, &host) {
        "Off"
    } else {
        "On"
    }
}

/// Flips JS enabled/disabled for the active host (in-memory for private tabs, SQLite for normal),
/// re-applies SecurityLevel across matching views, and reloads the active view.
pub(crate) fn toggle_site(app: &BrowserApp) -> Option<(String, bool)> {
    let active = crate::page_state::active_view(app)?;
    let host = active.uri().and_then(|u| host_of(u.as_str()))?;
    let is_eph = active.is_ephemeral();
    let now_blocked = if is_eph {
        PRIVATE_BLOCKED.with(|s| {
            let mut set = s.borrow_mut();
            if set.contains(&host) {
                set.remove(&host);
                false
            } else {
                set.insert(host.clone());
                true
            }
        })
    } else {
        let mut s = app.store.borrow_mut();
        let next = !s.js_blocked(&host);
        s.js_block_set(&host, next).ok();
        next
    };
    let views: Vec<WebView> = app
        .tabs
        .borrow()
        .values()
        .filter_map(|t| t.view.clone())
        .collect();
    for v in views {
        if v.is_ephemeral() == is_eph {
            if let Some(u) = v.uri() {
                if host_of(u.as_str()).as_deref() == Some(host.as_str()) {
                    crate::privacy::security_level::apply_to_view(app, &v, Some(u.as_str()));
                }
            }
        }
    }
    active.reload();
    let effective = !now_blocked && crate::privacy::security_level::current().allows_web_js();
    Some((host, effective))
}

pub(crate) fn wire(app: &Rc<BrowserApp>, view: &WebView) {
    let me = Rc::clone(app);
    view.connect_load_changed(move |v, ev| {
        if matches!(ev, LoadEvent::Started | LoadEvent::Redirected) {
            if let Some(u) = v.uri() {
                let was_js = WebViewExt::settings(v).is_some_and(|s| s.enables_javascript());
                apply_for_url(&me, v, u.as_str());
                let now_js = WebViewExt::settings(v).is_some_and(|s| s.enables_javascript());
                if was_js && !now_js && host_of(u.as_str()).is_some() {
                    v.stop_loading();
                    v.load_uri(u.as_str());
                }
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
