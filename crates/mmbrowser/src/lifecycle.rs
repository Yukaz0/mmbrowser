use gtk::prelude::*;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use webkit2gtk::{gio, glib, LoadEvent, WebViewExt};

use crate::app::BrowserApp;
use crate::capture::capture_scroll;
use crate::procstat;
use crate::scheduler;
use crate::snapshot::{capture_snapshot, snapshot_pane, write_png};
use crate::tabs::row_url_display;
use crate::ui::{now_ms, wire_history};

/// One scheduler pass. Returns true while under memory pressure (caller shortens the tick).
pub fn tick(app: &Rc<BrowserApp>) -> bool {
    // shortcut: the DOM media probe resolves after decide() below, so a tab that just
    // started playing is protected one tick late; is_playing_audio() covers most cases.
    for tab in app.tabs.borrow().values() {
        if let Some(view) = &tab.view {
            if view.is_playing_audio() {
                tab.media_playing.set(true);
            } else if tab.state.is_live() {
                let v = view.clone();
                let m = Rc::clone(&tab.media_playing);
                glib::MainContext::default().spawn_local(async move {
                    let playing = crate::capture::probe_media_playing(&v).await;
                    m.set(playing);
                });
            }
        }
    }

    let now = now_ms();
    let metas = app.collect_tab_metas();
    let avail_kb = procstat::mem_available_kb();
    let sched_cfg = app.sched_cfg(avail_kb);
    // Log only on entering/leaving pressure, not every 2s tick.
    static WAS_UNDER: AtomicBool = AtomicBool::new(false);
    if WAS_UNDER.swap(sched_cfg.aggressive, Ordering::Relaxed) != sched_cfg.aggressive {
        let thresh_mb = app.config.mem_backpressure_threshold_kb() / 1024;
        eprintln!(
            "[backpressure] {} (MemAvailable {} MB, threshold {thresh_mb} MB)",
            if sched_cfg.aggressive {
                "aggressive tick ON"
            } else {
                "aggressive tick OFF"
            },
            avail_kb / 1024
        );
    }
    let cmds = scheduler::decide(&metas, now, &sched_cfg);
    for cmd in cmds {
        if let scheduler::Cmd::Suspend(id) = cmd {
            let me = Rc::clone(app);
            glib::MainContext::default().spawn_local(async move {
                suspend(&me, id).await;
            });
        }
    }
    sched_cfg.aggressive
}

pub async fn suspend(app: &Rc<BrowserApp>, id: i64) {
    if app.in_flight.borrow_mut().try_start_suspend(id).is_err() {
        eprintln!("[suspend] tab {id} already in-flight suspending");
        return;
    }

    let Some(view) = app.tabs.borrow().get(&id).and_then(|t| t.view.clone()) else {
        app.in_flight.borrow_mut().finish_suspend(id);
        return;
    };

    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
        t.state = scheduler::TabState::Suspending;
    }

    let snap_path = app.snap_dir.join(format!("{id}.png"));

    let scroll_and_title = capture_scroll(&view).await;
    let form_data = crate::capture::capture_form_fields(&view).await;
    let png = capture_snapshot(&view).await;
    if let Some(png) = &png {
        write_png(&snap_path, png);
    }

    let (title, scroll_y) = match scroll_and_title {
        Some(t) => (Some(t.1), t.0),
        None => (None, 0),
    };
    let now = now_ms();
    let mut store = app.store.borrow_mut();
    store
        .mark_suspended(id, scroll_y, title.as_deref(), now, form_data.as_deref())
        .ok();
    store.set_snapshot(id, &snap_path.to_string_lossy()).ok();
    drop(store);

    let (stack, label, fallback_disp, alive) = {
        let tabs = app.tabs.borrow();
        let t = tabs.get(&id).unwrap();
        (
            t.stack.clone(),
            t.label.clone(),
            t.url_display(),
            t.alive.clone(),
        )
    };
    let url_disp = app
        .store
        .borrow()
        .get(id)
        .map(|r| row_url_display(&r.url))
        .unwrap_or(fallback_disp);
    label.set_text(&format!("~{url_disp}"));

    let sus = snapshot_pane(&snap_path);
    stack.add_named(&sus, "sus");
    stack.set_visible_child_name("sus");

    alive.set(false);
    if let Some(mgr) = view.user_content_manager() {
        app.adblock.detach(&mgr);
    }
    unsafe { view.destroy() };
    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
        t.view = None;
        t.state = scheduler::TabState::Sus;
    }
    app.in_flight.borrow_mut().finish_suspend(id);

    let (n, web_rss, web_pss) = procstat::web_processes();
    eprintln!(
        "[suspend] tab {id} suspended. web_processes={n} web_rss={}MB web_pss={}MB",
        web_rss / 1024,
        web_pss / 1024
    );
}

pub async fn resume(app: &Rc<BrowserApp>, id: i64) {
    {
        let tabs = app.tabs.borrow();
        match tabs.get(&id) {
            Some(t) if t.state == scheduler::TabState::Sus => {}
            _ => return,
        }
    }
    let metas = app.collect_tab_metas();
    let evictions = scheduler::decide_admission(&metas, Some(id), &app.sched_cfg_now());
    for cmd in evictions {
        if let scheduler::Cmd::Suspend(evict_id) = cmd {
            let me = Rc::clone(app);
            glib::MainContext::default().spawn_local(async move {
                suspend(&me, evict_id).await;
            });
        }
    }

    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
        t.state = scheduler::TabState::Loading;
    }

    let (stack, label, pending, fallback_url) = {
        let tabs = app.tabs.borrow();
        let t = tabs.get(&id).unwrap();
        (
            t.stack.clone(),
            t.label.clone(),
            Rc::clone(&t.pending_scroll),
            t.url.clone(),
        )
    };
    let row = app.store.borrow().get(id).ok();
    // take()n on the first Finished so values never replay on later navigations.
    let saved_form = std::cell::RefCell::new(row.as_ref().and_then(|r| r.form_data.clone()));
    let (raw_url, scroll_y, zoom) =
        row.map(|r| (r.url, r.scroll_y, r.zoom))
            .unwrap_or((fallback_url, 0, 1.0));
    let url = crate::sanitize::normalize_url_input(&raw_url);

    let view = webkit2gtk::WebView::new();
    let started_ms = now_ms();
    if let Some(mgr) = view.user_content_manager() {
        app.adblock.attach(&mgr);
    }
    crate::signals::configure_web_view(app, &view);
    view.set_zoom_level(zoom);
    let alive = Rc::new(std::cell::Cell::new(true));
    wire_history(&view, Rc::clone(&app.store), &app.url_entry, id);
    {
        let lbl = label.clone();
        view.connect_notify_local(Some("title"), move |v2, _| {
            if let Some(t) = v2.title() {
                lbl.set_text(t.as_ref());
            }
        });
    }
    let has_fragment = url.contains('#');
    pending.set(scroll_y);
    if url == "about:home" {
        crate::navigation::load_homepage(app, &view);
    }
    {
        let v = view.clone();
        let form_url = url.clone();
        let app_rc = Rc::clone(app);
        view.connect_load_changed(move |_, ev| {
            if ev == LoadEvent::Committed || ev == LoadEvent::Finished {
                if let Some(t) = app_rc.tabs.borrow_mut().get_mut(&id) {
                    t.state = scheduler::TabState::Live;
                }
                // 7.7: focus timestamp is owned by user actions only; a load
                // event must not keep a background tab alive (see scheduler.rs).
            }
            let y = pending.get();
            if ev == LoadEvent::Finished {
                crate::ui::log_load_ms("resume", id, started_ms);
                if let Some(data) = saved_form.borrow_mut().take() {
                    // Never replay values into a different origin (redirect, link click).
                    if crate::capture::same_origin(Some(&form_url), v.uri().as_deref()) {
                        crate::capture::restore_form_fields(&v, &data);
                    }
                    app_rc.store.borrow_mut().clear_form_data(id).ok();
                }
                if !has_fragment && y > 0 {
                    pending.set(0);
                    let js = format!("window.scrollTo(0, {y})");
                    v.evaluate_javascript(&js, None, None, gio::Cancellable::NONE, |_| {});
                }
            }
        });
    }
    stack.add_named(&view, "live");
    stack.set_visible_child_name("live");
    view.show();
    if let Some(sus) = stack.child_by_name("sus") {
        stack.remove(&sus);
    }
    if url != "about:home" {
        crate::sanitize::attach_error_handlers(&view, &url, &alive);
        view.load_uri(&url);
    }

    let now = now_ms();
    app.store.borrow_mut().mark_live(id, now).ok();
    {
        let mut tabs = app.tabs.borrow_mut();
        if let Some(t) = tabs.get_mut(&id) {
            t.view = Some(view);
            t.state = scheduler::TabState::Loading;
            t.alive = alive;
        }
    }
    label.set_text("loading");
    eprintln!("[resume] tab {id} resumed (scroll_y={scroll_y}, fragment={has_fragment})");
}
