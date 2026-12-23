use gtk::prelude::*;
use std::rc::Rc;
use webkit2gtk::{LoadEvent, WebViewExt, glib};

use crate::app::BrowserApp;
use crate::sanitize::{attach_error_handlers, normalize_url_input};
use crate::scheduler;
use crate::suspend::suspend;
use crate::tabs::Tab;
use crate::ui::{now_ms, wire_history};

pub fn open_tab(app: &Rc<BrowserApp>, raw_url: &str) -> i64 {
    open_tab_ex(app, raw_url, false)
}

pub fn open_tab_ex(app: &Rc<BrowserApp>, raw_url: &str, private: bool) -> i64 {
    open_tab_from(app, raw_url, private, None)
}

/// With an `opener` the view is related to that tab's, and WebKit loads the address (popup.rs).
pub(crate) fn open_tab_from(
    app: &Rc<BrowserApp>,
    raw_url: &str,
    private: bool,
    opener: Option<i64>,
) -> i64 {
    let normalized = normalize_url_input(raw_url, &crate::search::current_template(app));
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
    let started_ms = now;
    let id = if private {
        crate::private::next_id()
    } else {
        let ws = app.sidebar.ws.state.current.get();
        let mut s = app.store.borrow_mut();
        match s.insert(url, now) {
            Ok(id) => {
                s.set_tab_workspace(id, ws).ok();
                id
            }
            Err(e) => {
                eprintln!("[nav] could not persist new tab: {e}");
                return -1;
            }
        }
    };

    let from = opener.and_then(|o| app.tabs.borrow().get(&o)?.view.clone());
    let view = if let Some(from) = &from {
        crate::popup::related_view(from)
    } else if private {
        crate::private::new_view(app)
    } else {
        crate::web_ctx::new_view()
    };
    if let Some(mgr) = view.user_content_manager() {
        app.adblock.attach(&mgr);
    }
    crate::signals::configure_web_view(app, &view);
    crate::page_state::wire_view_chrome(app, &view, id);
    if from.is_some() {
        // WebKit starts the load once it has the view.
    } else if url == "about:home" {
        crate::homepage::load_homepage(app, &view);
    } else {
        crate::https_only::load(app, &view, url);
    }
    let label = crate::tabs::tab_label(if private { "[P] loading" } else { "loading" });
    if private {
        label.style_context().add_class("private-tab");
    }
    let icon = crate::favicon::tab_icon();
    let mute_btn = crate::tab_mute::mute_button(&app.sidebar.on_mute, id);
    crate::favicon::wire_tab(&view, &icon);
    crate::tab_mute::wire_view(&view, &mute_btn);
    let alive = Rc::new(std::cell::Cell::new(true));
    attach_error_handlers(&view, url, &alive);
    wire_history(&view, Rc::clone(&app.store), app, id);

    {
        let app_rc = Rc::clone(app);
        view.connect_load_changed(move |_, ev| {
            if ev == LoadEvent::Committed || ev == LoadEvent::Finished {
                if let Some(t) = app_rc.tabs.borrow_mut().get_mut(&id) {
                    t.state = scheduler::TabState::Live;
                }
                if ev == LoadEvent::Finished {
                    crate::ui::log_load_ms("open", id, started_ms);
                }
            }
        });
    }

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    stack.add_named(&view, "live");
    crate::privacy::fingerprint::wire_letterbox(&stack, &view);

    {
        let lbl = label.clone();
        view.connect_notify_local(Some("title"), move |view2, _| {
            if let Some(t) = view2.title() {
                if private {
                    lbl.set_text(&crate::private::format_title(t.as_ref()));
                } else {
                    lbl.set_text(t.as_ref());
                }
            }
        });
    }

    let page_num = crate::sidebar::append_tab(app, &stack, &label, &icon, &mute_btn, id);
    stack.show_all();
    label.show();
    app.tabs.borrow_mut().insert(
        id,
        Tab {
            url: url.to_string(),
            stack,
            view: Some(view),
            label,
            icon,
            mute_btn,
            state: scheduler::TabState::Loading,
            alive,
            pending_scroll: Rc::new(std::cell::Cell::new(0)),
            media_playing: Rc::new(std::cell::Cell::new(false)),
            muted: std::cell::Cell::new(false),
            opener,
        },
    );
    app.notebook.set_current_page(Some(page_num));
    app.sidebar.select(page_num);
    *app.focused.borrow_mut() = Some(id);
    if !private {
        app.store.borrow_mut().touch_focus(id, now).ok();
    }
    let is_pinned = !private
        && app
            .store
            .borrow()
            .get(id)
            .map(|r| r.keep_alive)
            .unwrap_or(false);
    app.btn_pin.set_active(is_pinned);
    crate::page_state::sync_active_chrome(app);
    id
}

pub fn close_tab(app: &Rc<BrowserApp>, id: i64) {
    app.in_flight.borrow_mut().cancel_suspend(id);
    let Some(tab) = app.tabs.borrow_mut().remove(&id) else {
        return;
    };
    let is_priv = crate::private::is_private_id(id);
    if !is_priv {
        crate::page_state::record_closed_tab(app, &tab);
    }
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

    if is_priv {
        crate::private::maybe_wipe(app);
    } else {
        crate::tabs::close_store_tab(app, id);
    }

    let was_focused = *app.focused.borrow() == Some(id);
    if was_focused {
        let next_focused = app
            .notebook
            .current_page()
            .and_then(|p| app.page_to_id.borrow().get(&p).copied());
        *app.focused.borrow_mut() = next_focused;
        if let Some(f_id) = next_focused {
            crate::tabs::sync_focus_bar(app, f_id);
        } else {
            app.btn_pin.set_active(false);
            app.url_entry.set_text("");
        }
    }
    if let Some(opener) = tab.opener.filter(|_| was_focused) {
        focus_tab(app, opener);
    }
    crate::split::promote_if_alone(app);
    crate::page_state::sync_active_chrome(app);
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
    // 7.7: lives in reload.rs so this file stays inside the D7 budget.
    crate::reload::reload_tab(app, id);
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
