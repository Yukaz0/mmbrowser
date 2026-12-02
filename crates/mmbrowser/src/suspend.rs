// Phase 7.6 — suspend path, extracted from lifecycle.rs to keep both files
// inside the D7 budget. The concurrency contract lives here:
//   - one RAII guard per attempt (tokenized in-flight entry);
//   - re-check presence after every await (the tab can be closed);
//   - re-check I2/I3/I4 at the commit point (the user can come back).
// See docs/RACE-AUDIT.md (F1-F4).
use gtk::prelude::*;
use std::rc::Rc;
use webkit2gtk::WebViewExt;

use crate::app::BrowserApp;
use crate::capture::capture_scroll;
use crate::procstat;
use crate::scheduler;
use crate::snapshot::{capture_snapshot, snapshot_pane, write_png};
use crate::tabs::row_url_display;
use crate::ui::now_ms;

/// RAII release of exactly one in-flight entry (7.6). Early returns and panics
/// must not leak the guard; the token makes a future that outlived its tab safe
/// even when SQLite reuses the id for a new row.
struct SuspendGuard<'a> {
    app: &'a BrowserApp,
    id: i64,
    token: scheduler::SuspendToken,
}

impl Drop for SuspendGuard<'_> {
    fn drop(&mut self) {
        self.app
            .in_flight
            .borrow_mut()
            .finish_suspend(self.id, self.token);
    }
}

fn is_focused(app: &BrowserApp, id: i64) -> bool {
    crate::split::is_focused(*app.focused.borrow(), *app.split.id.borrow(), id)
}

fn keep_alive(app: &BrowserApp, id: i64) -> bool {
    app.store
        .borrow()
        .get(id)
        .map(|r| r.keep_alive)
        .unwrap_or(false)
}

/// May this tab be suspended RIGHT NOW? The scheduler decides on a snapshot of
/// the tab list, but the command executes later: the user can focus, pin,
/// start media or close the tab in between. Re-check at execution time.
fn suspendable_view(
    app: &BrowserApp,
    id: i64,
) -> Option<(webkit2gtk::WebView, scheduler::TabState)> {
    let (view, state, media) = {
        let tabs = app.tabs.borrow();
        let t = tabs.get(&id)?;
        (t.view.clone()?, t.state, t.media_playing.get())
    };
    if !matches!(
        state,
        scheduler::TabState::Live | scheduler::TabState::Loading
    ) || media
        || keep_alive(app, id)
        || is_focused(app, id)
    {
        return None;
    }
    Some((view, state))
}

/// The tab must still exist with the SAME view (id reuse after close gives a
/// different view, so a stale future must not touch the new tab).
fn still_present(app: &BrowserApp, id: i64, view: &webkit2gtk::WebView) -> bool {
    app.tabs
        .borrow()
        .get(&id)
        .is_some_and(|t| t.view.as_ref() == Some(view))
}

/// Final check before the commit point (no awaits after this): I2/I3/I4 win.
/// The state must still be our transient `Suspending`; a load may have finished
/// (Live) or something else may have moved it while we were capturing.
fn suspend_still_wanted(app: &BrowserApp, id: i64) -> bool {
    let (state, media) = app
        .tabs
        .borrow()
        .get(&id)
        .map(|t| (t.state, t.media_playing.get()))
        .unwrap_or((scheduler::TabState::Sus, false));
    state == scheduler::TabState::Suspending
        && !media
        && !keep_alive(app, id)
        && !is_focused(app, id)
}

pub async fn suspend(app: &Rc<BrowserApp>, id: i64) {
    let token = match app.in_flight.borrow_mut().try_start_suspend(id) {
        Ok(t) => t,
        Err(_) => {
            eprintln!("[suspend] tab {id} already in-flight suspending");
            return;
        }
    };
    let _guard = SuspendGuard {
        app: app.as_ref(),
        id,
        token,
    };

    let Some((view, prior_state)) = suspendable_view(app, id) else {
        // Decided earlier, but the tab is now focused/pinned/playing/closed.
        return;
    };
    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
        t.state = scheduler::TabState::Suspending;
    }

    let snap_path = app.snap_dir.join(format!("{id}.png"));

    // Each await yields to the main loop, where the tab can be closed or
    // focused; re-check after every one.
    let scroll_and_title = capture_scroll(&view).await;
    if !still_present(app, id, &view) {
        return;
    }
    let form_data = crate::capture::capture_form_fields(&view).await;
    if !still_present(app, id, &view) {
        return;
    }
    let png = capture_snapshot(&view).await;
    if !still_present(app, id, &view) {
        return;
    }
    if !suspend_still_wanted(app, id) {
        // The user came back (I3), pinned it (I2) or media started (I4):
        // undo the transient state and leave the view alone.
        if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
            // Another event (e.g. FINISHED -> Live) may have moved it already;
            // only undo our own transient state.
            if t.state == scheduler::TabState::Suspending {
                t.state = prior_state;
            }
        }
        return;
    }

    // Commit point: no awaits below, so the checks above stay valid.
    if let Some(png) = &png {
        write_png(&snap_path, png);
    }
    let (title, scroll_y) = match scroll_and_title {
        Some(t) => (Some(t.1), t.0),
        None => (None, 0),
    };
    let now = now_ms();
    let mut store = app.store.borrow_mut();
    if store
        .mark_suspended(id, scroll_y, title.as_deref(), now, form_data.as_deref())
        .is_err()
    {
        // Row vanished between the check and the write; drop the orphan PNG.
        drop(store);
        let _ = std::fs::remove_file(&snap_path);
        return;
    }
    store.set_snapshot(id, &snap_path.to_string_lossy()).ok();
    drop(store);

    let Some((stack, label, fallback_disp, alive)) = ({
        let tabs = app.tabs.borrow();
        tabs.get(&id).map(|t| {
            (
                t.stack.clone(),
                t.label.clone(),
                t.url_display(),
                t.alive.clone(),
            )
        })
    }) else {
        return;
    };
    let url_disp = app
        .store
        .borrow()
        .get(id)
        .map(|r| row_url_display(&r.url))
        .unwrap_or(fallback_disp);
    label.set_text(&url_disp);
    crate::tabs::mark_suspended(&label, true);

    let sus = snapshot_pane(&snap_path);
    stack.add_named(&sus, "sus");
    stack.set_visible_child_name("sus");

    let was_muted = view.is_muted();
    alive.set(false);
    if let Some(mgr) = view.user_content_manager() {
        app.adblock.detach(&mgr);
    }
    unsafe { view.destroy() };
    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
        t.view = None;
        t.state = scheduler::TabState::Sus;
        t.muted.set(was_muted);
        crate::tab_mute::clear(&t.mute_btn);
    }

    let (n, web_rss, web_pss) = procstat::web_processes();
    eprintln!(
        "[suspend] tab {id} suspended. web_processes={n} web_rss={}MB web_pss={}MB",
        web_rss / 1024,
        web_pss / 1024
    );
}
