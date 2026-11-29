// Phase 4.6 / 7.7 — Reload for the active tab.
//
// 7.7: a tab may have no view because it is suspended OR because it is a lazy
// startup placeholder. Reload means "show me this page again", so for both we
// go through the §3 resume path instead of doing nothing (that also keeps the
// adblock acceptance lab working on lazily seeded tabs).
use std::rc::Rc;

use webkit2gtk::{glib, WebViewExt};

use crate::app::BrowserApp;
use crate::scheduler::TabState;

pub(crate) fn reload_tab(app: &Rc<BrowserApp>, id: i64) {
    let view = app.tabs.borrow().get(&id).and_then(|t| t.view.clone());
    let stored = app.tabs.borrow().get(&id).map(|t| t.url.clone());
    let Some(view) = view else {
        if app
            .tabs
            .borrow()
            .get(&id)
            .is_some_and(|t| t.state == TabState::Sus)
        {
            let me = Rc::clone(app);
            glib::MainContext::default().spawn_local(async move {
                crate::lifecycle::resume(&me, id).await;
            });
        }
        return;
    };
    // Prefer the view's live URI: after in-tab navigation (e.g. a click away
    // from about:home) the stored Tab.url is stale. The synthetic homepage is
    // painted via load_html() with HOME_BASE_URI, so it must be re-rendered
    // rather than navigated to.
    let current = view
        .uri()
        .map(|u| u.to_string())
        .or(stored)
        .unwrap_or_default();
    if crate::sanitize::is_home_uri(&current) {
        crate::navigation::load_homepage(app, &view);
    } else if let Some(failed) = crate::crash_tls::interstitial_target(&view) {
        crate::https_only::load(app, &view, &failed);
    } else if !current.is_empty() {
        view.load_uri(&current);
    }
}
