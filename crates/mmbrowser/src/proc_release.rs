// 10.25: after a cross-site navigation WebKit keeps the previous page's web process alive for a
// fast Back (150-270 MB each, seen for minutes), and a destroyed view can leave one too. There is
// no API to end a process, but clearing MEMORY_CACHE on the data manager drops every retained
// page together with its process. Back to an earlier site then reloads instead of being instant.
use std::cell::RefCell;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::{
    LoadEvent, WebView, WebViewExt, WebsiteDataManager, WebsiteDataManagerExtManual,
    WebsiteDataTypes, glib,
};

use crate::store_zoom::host_of;

/// Time for an accidental click to be undone with an instant Back.
pub(crate) const DELAY: Duration = Duration::from_secs(5);

thread_local! {
    static ARMED: RefCell<Vec<glib::WeakRef<WebsiteDataManager>>> =
        const { RefCell::new(Vec::new()) };
}

/// Per-view wiring; called from `web_policy::configure_web_view`.
pub(crate) fn wire(view: &WebView) {
    let last: RefCell<Option<String>> = RefCell::new(None);
    view.connect_load_changed(move |v, ev| {
        if ev == LoadEvent::Committed {
            let host = v.uri().and_then(|u| host_of(u.as_str()));
            let prev = last.replace(host.clone());
            if prev.is_some() && prev != host {
                schedule(v.website_data_manager());
            }
        }
    });
    // Closing and suspending a tab both destroy its view.
    let mgr = view.website_data_manager().map(|m| m.downgrade());
    view.connect_destroy(move |_| schedule(mgr.as_ref().and_then(|m| m.upgrade())));
}

/// One pending release per manager. The timer holds it weakly, so a private session still ends
/// when its last tab closes.
fn schedule(mgr: Option<WebsiteDataManager>) {
    let Some(mgr) = mgr else { return };
    let armed = ARMED.with_borrow_mut(|a| {
        a.retain(|w| w.upgrade().is_some());
        let known = a.iter().any(|w| w.upgrade().as_ref() == Some(&mgr));
        if !known {
            a.push(mgr.downgrade());
        }
        known
    });
    if armed {
        return;
    }
    let weak = mgr.downgrade();
    glib::timeout_add_local_once(DELAY, move || {
        let Some(mgr) = weak.upgrade() else { return };
        ARMED.with_borrow_mut(|a| a.retain(|w| w.upgrade().as_ref() != Some(&mgr)));
        mgr.clear(
            WebsiteDataTypes::MEMORY_CACHE,
            glib::TimeSpan(0),
            gtk::gio::Cancellable::NONE,
            |r| {
                if let Err(e) = r {
                    eprintln!("[proc-release] clear failed: {e}");
                }
            },
        );
    });
}
