// 10.7 Clear data on exit (Settings: cookies/site data, cache, history).
// Runs in BrowserApp::run() right after gtk::main() returns and before WAL checkpoint.
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use webkit2gtk::{glib, WebsiteDataManagerExtManual, WebsiteDataTypes as T};

use crate::app::BrowserApp;
use crate::clear_data::{cache_types, manager, site_types};

pub(crate) const KEY_SITE: &str = "exit_clear_site";
pub(crate) const KEY_CACHE: &str = "exit_clear_cache";
pub(crate) const KEY_HISTORY: &str = "exit_clear_history";
const MAX_WAIT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ExitClear {
    pub site: bool,
    pub cache: bool,
    pub history: bool,
}

impl ExitClear {
    pub(crate) fn load(app: &BrowserApp) -> Self {
        let s = app.store.borrow();
        Self {
            site: s.kv_get(KEY_SITE).as_deref() == Some("1"),
            cache: s.kv_get(KEY_CACHE).as_deref() == Some("1"),
            history: s.kv_get(KEY_HISTORY).as_deref() == Some("1"),
        }
    }

    pub(crate) fn any(self) -> bool {
        self.site || self.cache || self.history
    }

    pub(crate) fn web_types(self) -> T {
        let mut t = T::empty();
        if self.site {
            t |= site_types();
        }
        if self.cache {
            t |= cache_types();
        }
        t
    }
}

pub(crate) fn set_flag(app: &BrowserApp, key: &str, on: bool) {
    app.store
        .borrow_mut()
        .kv_set(key, if on { "1" } else { "0" })
        .ok();
}

pub(crate) fn attach(app: &Rc<BrowserApp>, area: &gtk::Box) {
    let head = gtk::Label::new(Some("Clear on exit"));
    head.set_xalign(0.0);
    area.pack_start(&head, false, false, 0);
    let cfg = ExitClear::load(app);
    for (label, key, active) in [
        ("Cookies and site data on exit", KEY_SITE, cfg.site),
        ("Cached images and files on exit", KEY_CACHE, cfg.cache),
        ("Browsing history on exit", KEY_HISTORY, cfg.history),
    ] {
        let c = gtk::CheckButton::with_label(label);
        c.set_active(active);
        let a = Rc::clone(app);
        c.connect_toggled(move |b| set_flag(&a, key, b.is_active()));
        area.pack_start(&c, false, false, 0);
    }
}

/// Runs synchronously at shutdown; pumps MainContext briefly for async WebKit data clear.
pub(crate) fn run(app: &BrowserApp) {
    let cfg = ExitClear::load(app);
    if !cfg.any() {
        return;
    }
    if cfg.history {
        if let Err(e) = app.store.borrow_mut().clear_history() {
            eprintln!("[clear-on-exit] history clear failed: {e}");
        }
        crate::clear_data::clear_favicon_db();
    }
    let types = cfg.web_types();
    if !types.is_empty() {
        if let Some(mgr) = manager() {
            let done = Arc::new(AtomicBool::new(false));
            let d = Arc::clone(&done);
            mgr.clear(types, glib::TimeSpan(0), gio::Cancellable::NONE, move |r| {
                if let Err(e) = r {
                    eprintln!("[clear-on-exit] web clear failed: {e}");
                }
                d.store(true, Ordering::Release);
            });
            let ctx = glib::MainContext::default();
            let deadline = Instant::now() + MAX_WAIT;
            while !done.load(Ordering::Acquire) && Instant::now() < deadline {
                if !ctx.iteration(false) {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
    eprintln!(
        "[clear-on-exit] done site={} cache={} history={}",
        cfg.site, cfg.cache, cfg.history
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_types_combines_selected_flags() {
        let none = ExitClear {
            site: false,
            cache: false,
            history: true,
        };
        assert!(none.any());
        assert!(none.web_types().is_empty());

        let both = ExitClear {
            site: true,
            cache: true,
            history: false,
        };
        assert!(both.web_types().contains(T::COOKIES));
        assert!(both.web_types().contains(T::DISK_CACHE));
    }
}
