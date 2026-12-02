use gtk::prelude::*;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use webkit2gtk::{gio, glib, LoadEvent, WebViewExt};

use crate::app::BrowserApp;
use crate::procstat;
use crate::scheduler;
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
                crate::suspend::suspend(&me, id).await;
            });
        }
    }
    sched_cfg.aggressive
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
                crate::suspend::suspend(&me, evict_id).await;
            });
        }
    }

    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
        t.state = scheduler::TabState::Loading;
    }

    let (stack, label, icon, mute_btn, pending, fallback_url, muted) = {
        let tabs = app.tabs.borrow();
        let t = tabs.get(&id).unwrap();
        (
            t.stack.clone(),
            t.label.clone(),
            t.icon.clone(),
            t.mute_btn.clone(),
            Rc::clone(&t.pending_scroll),
            t.url.clone(),
            t.muted.get(),
        )
    };
    crate::tabs::mark_suspended(&label, false);
    let row = app.store.borrow().get(id).ok();
    // take()n on the first Finished so values never replay on later navigations.
    let saved_form = std::cell::RefCell::new(row.as_ref().and_then(|r| r.form_data.clone()));
    let (raw_url, scroll_y) = row
        .map(|r| (r.url, r.scroll_y))
        .unwrap_or((fallback_url, 0));
    let url = crate::sanitize::normalize_url_input(&raw_url, &crate::search::current_template(app));

    let view = crate::web_ctx::new_view();
    let started_ms = now_ms();
    if let Some(mgr) = view.user_content_manager() {
        app.adblock.attach(&mgr);
    }
    crate::signals::configure_web_view(app, &view);
    crate::page_state::wire_view_chrome(app, &view, id);
    crate::favicon::wire_tab(&view, &icon);
    if muted {
        view.set_is_muted(true);
    }
    crate::tab_mute::wire_view(&view, &mute_btn);
    view.set_zoom_level(crate::site_zoom::zoom_for_url(app, &raw_url));
    let alive = Rc::new(std::cell::Cell::new(true));
    wire_history(&view, Rc::clone(&app.store), app, id);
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
            }
            let y = pending.get();
            if ev == LoadEvent::Finished {
                crate::ui::log_load_ms("resume", id, started_ms);
                if let Some(data) = saved_form.borrow_mut().take() {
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
    crate::privacy::fingerprint::wire_letterbox(&stack, &view);
    stack.set_visible_child_name("live");
    view.show();
    if let Some(sus) = stack.child_by_name("sus") {
        stack.remove(&sus);
    }
    if url != "about:home" {
        crate::sanitize::attach_error_handlers(&view, &url, &alive);
        crate::https_only::load(app, &view, &url);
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
    crate::page_state::sync_active_chrome(app);
    label.set_text("loading");
    eprintln!("[resume] tab {id} resumed (scroll_y={scroll_y}, fragment={has_fragment})");
}
