// 7.7 — startup admission policy (ROADMAP 7.7).
//
// Measured cause of the 2 GB startup peak: main.rs used to call open_tab() for
// every seeded tab before the GTK loop even started, so N WebKitWebViews (and N
// web processes) were admitted in the same tick; the idle scheduler could not
// act until they were already resident. Six seeded tabs measured ~1.9 GB RSS
// (0.86 GB PSS) at t+8 s on this machine.
//
// Policy: a startup seed admits exactly STARTUP_LIVE_TABS tab(s) live — the one
// the user is looking at — and creates the rest as zero-RAM placeholders: a DB
// row (live=0), a sidebar row, and a "click to open" pane. A click resumes them
// through the normal §3 path. This is the same model the session restore has
// used since 3.1; 7.7 extends it to CLI seeding / first-run profiles.
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::BrowserApp;
use crate::scheduler::TabState;
use crate::tabs::{Tab, row_url_display, tab_label};

/// Tabs loaded immediately when a startup seed opens several at once. One is
/// enough to paint the window; everything else waits for a click (I2/I3-safe).
pub(crate) const STARTUP_LIVE_TABS: usize = 1;

/// Create a tab that is present but NOT loaded: no WebView, no web process, no
/// network request. Returns its id.
pub(crate) fn open_lazy_tab(app: &Rc<BrowserApp>, raw_url: &str) -> i64 {
    let normalized =
        crate::sanitize::normalize_url_input(raw_url, &crate::search::current_template(app));
    let url = if normalized.is_empty() {
        "about:home".to_string()
    } else {
        normalized
    };
    let now = crate::ui::now_ms();
    let inserted = app.store.borrow_mut().insert(&url, now);
    let id = match inserted {
        Ok(id) => id,
        Err(e) => {
            eprintln!("[startup] could not persist lazy tab: {e}");
            return -1; // no tab opened; seed() ignores the id
        }
    };
    // insert() writes live=1 because the tab is created in the UI; flip it back
    // to the persisted state BEFORE any view exists (I4: view XOR snapshot row).
    if let Err(e) = app
        .store
        .borrow_mut()
        .mark_suspended(id, 0, None, now, None)
    {
        eprintln!("[startup] lazy tab {id} could not be persisted as suspended: {e}");
    }
    let ws = app.sidebar.ws.state.current.get();
    app.store.borrow_mut().set_tab_workspace(id, ws).ok();

    let label = tab_label(&row_url_display(&url));
    let icon = crate::favicon::tab_icon();
    let mute_btn = crate::tab_mute::mute_button(&app.sidebar.on_mute, id);
    crate::tabs::mark_suspended(&label, true);
    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    // Empty path => snapshot_pane paints the "not loaded yet" hint, no image.
    stack.add_named(&crate::snapshot::snapshot_pane(Path::new("")), "sus");
    stack.set_visible_child_name("sus");
    crate::sidebar::append_tab(app, &stack, &label, &icon, &mute_btn, id);
    app.tabs.borrow_mut().insert(
        id,
        Tab {
            url,
            stack,
            view: None,
            label,
            icon,
            mute_btn,
            state: TabState::Sus,
            alive: Rc::new(Cell::new(false)),
            pending_scroll: Rc::new(Cell::new(0)),
            media_playing: Rc::new(Cell::new(false)),
            muted: Cell::new(false),
            opener: None,
        },
    );
    id
}

/// Seed startup tabs: the first STARTUP_LIVE_TABS load now, the rest wait for a
/// click. Returns ids in seeding order.
pub(crate) fn seed(app: &Rc<BrowserApp>, urls: &[String]) -> Vec<i64> {
    urls.iter()
        .enumerate()
        .map(|(i, url)| {
            if i < STARTUP_LIVE_TABS {
                app.open_tab(url)
            } else {
                open_lazy_tab(app, url)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::STARTUP_LIVE_TABS;

    /// The policy is intentionally 1: admitting a whole seed is what produced
    /// the measured 2 GB peak. Changing this constant needs a new soak table.
    #[test]
    fn startup_budget_is_one_tab() {
        assert_eq!(STARTUP_LIVE_TABS, 1);
    }
}
