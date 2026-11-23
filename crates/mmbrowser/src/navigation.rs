use gtk::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;
use webkit2gtk::{glib, LoadEvent, WebViewExt};

use crate::app::BrowserApp;
use crate::keymap::{ZOOM_DEFAULT, ZOOM_STEPS};
use crate::lifecycle::suspend;
use crate::sanitize::{attach_error_handlers, normalize_url_input};
use crate::scheduler;
use crate::snapshot::is_safe_snapshot_path;
use crate::tabs::Tab;
use crate::ui::{now_ms, wire_history};

pub fn open_tab(app: &Rc<BrowserApp>, raw_url: &str) -> i64 {
    let normalized = normalize_url_input(raw_url);
    let url = if normalized.is_empty() {
        "about:home"
    } else {
        &normalized
    };

    let metas = app.collect_tab_metas();
    let evictions = scheduler::decide_admission(&metas, None, &app.sched_cfg_now());
    for cmd in evictions {
        if let scheduler::Cmd::Suspend(evict_id) = cmd {
            let me = Rc::clone(app);
            glib::MainContext::default().spawn_local(async move {
                suspend(&me, evict_id).await;
            });
        }
    }

    let now = now_ms();
    let id = app.store.borrow_mut().insert(url, now).expect("insert tab");
    let ws = app.sidebar.ws.state.current.get();
    app.store.borrow_mut().set_tab_workspace(id, ws).ok();

    let view = webkit2gtk::WebView::new();
    if let Some(mgr) = view.user_content_manager() {
        app.adblock.attach(&mgr);
    }
    crate::signals::configure_web_view(app, &view);
    if url == "about:home" {
        load_homepage(app, &view);
    } else {
        view.load_uri(url);
    }
    let label = crate::tabs::tab_label("loading");
    let alive = Rc::new(std::cell::Cell::new(true));
    attach_error_handlers(&view, url, &alive);
    wire_history(&view, Rc::clone(&app.store), &app.url_entry, id);

    {
        let app_rc = Rc::clone(app);
        view.connect_load_changed(move |_, ev| {
            if ev == LoadEvent::Committed || ev == LoadEvent::Finished {
                let now = now_ms();
                app_rc.store.borrow_mut().touch_focus(id, now).ok();
                if let Some(t) = app_rc.tabs.borrow_mut().get_mut(&id) {
                    t.state = scheduler::TabState::Live;
                }
            }
        });
    }

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    stack.add_named(&view, "live");

    {
        let lbl = label.clone();
        view.connect_notify_local(Some("title"), move |view2, _| {
            if let Some(t) = view2.title() {
                lbl.set_text(t.as_ref());
            }
        });
    }

    let page_num = crate::sidebar::append_tab(app, &stack, &label, id);
    stack.show_all();
    label.show();
    app.tabs.borrow_mut().insert(
        id,
        Tab {
            url: url.to_string(),
            stack,
            view: Some(view),
            label,
            state: scheduler::TabState::Loading,
            alive,
            pending_scroll: Rc::new(std::cell::Cell::new(0)),
            media_playing: Rc::new(std::cell::Cell::new(false)),
        },
    );
    app.notebook.set_current_page(Some(page_num));
    app.sidebar.select(page_num);
    *app.focused.borrow_mut() = Some(id);
    app.store.borrow_mut().touch_focus(id, now).ok();
    let is_pinned = app
        .store
        .borrow()
        .get(id)
        .map(|r| r.keep_alive)
        .unwrap_or(false);
    app.btn_pin.set_active(is_pinned);
    id
}

pub fn close_tab(app: &Rc<BrowserApp>, id: i64) {
    app.in_flight.borrow_mut().finish_suspend(id);
    let Some(tab) = app.tabs.borrow_mut().remove(&id) else {
        return;
    };
    let page = app
        .page_to_id
        .borrow()
        .iter()
        .find(|(_, v)| **v == id)
        .map(|(p, _)| *p);
    crate::split::on_close(app, id, &tab.stack);
    if let Some(page) = page {
        crate::sidebar::remove_tab(app, &tab.stack, page);
    }
    if let Some(view) = &tab.view {
        tab.alive.set(false);
        if let Some(mgr) = view.user_content_manager() {
            app.adblock.detach(&mgr);
        }
        unsafe { view.destroy() };
    }

    match app.store.borrow_mut().close(id) {
        Ok(Some(snap_str)) => {
            let snap_path = PathBuf::from(&snap_str);
            if is_safe_snapshot_path(&app.snap_dir, id, &snap_path) {
                if let Err(e) = std::fs::remove_file(&snap_path) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        eprintln!(
                            "[close] failed to unlink snapshot {}: {e}",
                            snap_path.display()
                        );
                    }
                }
            } else {
                eprintln!("[close] rejecting unsafe snapshot path '{snap_str}' for tab {id}");
            }
        }
        Ok(None) => {}
        Err(e) => {
            eprintln!("[close] store close failed for tab {id}: {e}");
        }
    }

    let was_focused = *app.focused.borrow() == Some(id);
    if was_focused {
        let next_focused = app
            .notebook
            .current_page()
            .and_then(|p| app.page_to_id.borrow().get(&p).copied());
        *app.focused.borrow_mut() = next_focused;
        if let Some(f_id) = next_focused {
            let now = now_ms();
            app.store.borrow_mut().touch_focus(f_id, now).ok();
            let is_pinned = app
                .store
                .borrow()
                .get(f_id)
                .map(|r| r.keep_alive)
                .unwrap_or(false);
            app.btn_pin.set_active(is_pinned);
            if let Ok(row) = app.store.borrow().get(f_id) {
                app.url_entry.set_text(&row.url);
            }
        } else {
            app.btn_pin.set_active(false);
            app.url_entry.set_text("");
        }
    }
    crate::split::promote_if_alone(app);
}

pub fn focus_tab(app: &BrowserApp, id: i64) {
    let page = app
        .page_to_id
        .borrow()
        .iter()
        .find(|(_, v)| **v == id)
        .map(|(p, _)| *p);
    if let Some(p) = page {
        app.notebook.set_current_page(Some(p));
    }
}

pub fn reload_tab(app: &Rc<BrowserApp>, id: i64) {
    let view = app.tabs.borrow().get(&id).and_then(|t| t.view.clone());
    let stored = app.tabs.borrow().get(&id).map(|t| t.url.clone());
    let Some(view) = view else {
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
        load_homepage(app, &view);
    } else if !current.is_empty() {
        view.load_uri(&current);
    }
}

pub fn cycle_tab(app: &BrowserApp, dir: i32) {
    let n = app.notebook.n_pages();
    if n < 2 {
        return;
    }
    let cur = app.notebook.current_page().unwrap_or(0);
    let next = (cur as i32 + dir).rem_euclid(n as i32) as u32;
    app.notebook.set_current_page(Some(next));
}

pub fn jump_tab(app: &BrowserApp, n: u32) {
    if n == 0 || n > app.notebook.n_pages() {
        return;
    }
    app.notebook.set_current_page(Some(n - 1));
}

pub fn zoom_step(app: &BrowserApp, dir: i32) -> bool {
    let id = match crate::split::target(app) {
        Some(id) => id,
        None => return false,
    };
    let view = match app.tabs.borrow().get(&id).and_then(|t| t.view.clone()) {
        Some(v) => v,
        None => return false,
    };
    let current = view.zoom_level();
    let target = if dir == 0 {
        ZOOM_STEPS[ZOOM_DEFAULT]
    } else {
        let pos = ZOOM_STEPS
            .iter()
            .position(|&z| z >= current)
            .unwrap_or(ZOOM_DEFAULT);
        let next = (pos as i32 + dir).clamp(0, ZOOM_STEPS.len() as i32 - 1) as usize;
        ZOOM_STEPS[next]
    };
    view.set_zoom_level(target);
    app.store.borrow_mut().set_zoom(id, target).ok();
    true
}

/// Render and load the about:home page into a WebView.
///
/// Collects live/suspended counts from the tab map and memory figures from
/// /proc, then calls homepage::render() and loads the result via load_html().
///
/// Web processes are read both ways: PSS counts shared pages once (honest
/// marginal cost, see VERIFIED-API.md) while RSS counts every mapped page.
/// The UI process has no cheap PSS read, so its RSS is added to both figures.
pub(crate) fn load_homepage(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    let tabs = app.tabs.borrow();
    let live_count = tabs.values().filter(|t| t.view.is_some()).count();
    let sus_count = tabs.values().filter(|t| t.view.is_none()).count();
    drop(tabs);

    let (_, web_rss_kb, web_pss_kb) = crate::procstat::web_processes();
    let ui_rss_kb = crate::procstat::rss_kb_self();
    let pss_mb = (web_pss_kb + ui_rss_kb) / 1024;
    let rss_mb = (web_rss_kb + ui_rss_kb) / 1024;

    let pinned = app.store.borrow().pinned_list().unwrap_or_default();

    let html = crate::homepage::render(&pinned, live_count, sus_count, pss_mb, rss_mb);
    view.load_html(&html, Some(crate::sanitize::HOME_BASE_URI));
}
