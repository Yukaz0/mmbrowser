use gtk::prelude::*;
use std::rc::Rc;
use std::time::Duration;
use webkit2gtk::glib;

use crate::app::{BrowserApp, KeyAction};
use crate::keymap::map_key;
use crate::scheduler;
use crate::ui::now_ms;

pub fn connect_signals(app: &Rc<BrowserApp>) {
    crate::sidebar::wire(app);
    crate::split::wire(app);
    crate::page_state::wire_extras(app);
    let nb = app.notebook.clone();
    let me = Rc::clone(app);
    nb.connect_switch_page(move |_, _, page_num| {
        let Some(&id) = me.page_to_id.borrow().get(&page_num) else {
            return;
        };
        me.sidebar.follow(page_num);
        crate::sidebar::remember_ws(&me);
        me.sidebar.select(page_num);
        *me.focused.borrow_mut() = Some(id);
        let now = now_ms();
        me.store.borrow_mut().touch_focus(id, now).ok();
        let row = me.store.borrow().get(id);
        if let Ok(row) = row {
            me.btn_pin.set_active(row.keep_alive);
            me.url_entry.set_text(&row.url);
        } else {
            me.btn_pin.set_active(false);
        }
        crate::page_state::sync_active_chrome(&me);
        if me.resume_armed.get()
            && me
                .tabs
                .borrow()
                .get(&id)
                .is_some_and(|t| t.state == scheduler::TabState::Sus)
        {
            let me2 = Rc::clone(&me);
            glib::MainContext::default().spawn_local(async move {
                crate::lifecycle::resume(&me2, id).await;
            });
        }
    });

    {
        let me = Rc::clone(app);
        app.btn_pin.connect_toggled(move |btn| {
            if let Some(focused_id) = crate::split::target(&me) {
                let active = btn.is_active();
                let current = me
                    .store
                    .borrow()
                    .get(focused_id)
                    .map(|r| r.keep_alive)
                    .unwrap_or(false);
                if active != current {
                    me.store
                        .borrow_mut()
                        .set_keep_alive(focused_id, active)
                        .ok();
                }
            }
        });
    }

    fn schedule_tick(app: &Rc<BrowserApp>, pressure: bool) {
        let me = Rc::clone(app);
        let interval = Duration::from_secs(if pressure { 2 } else { 5 });
        glib::timeout_add_local_once(interval, move || {
            let pressure = crate::lifecycle::tick(&me);
            schedule_tick(&me, pressure);
        });
    }
    schedule_tick(app, false);
    let me = Rc::clone(app);
    app.window.connect_key_press_event(move |_, ev| {
        let Some(action) = map_key(*ev.keyval(), ev.state().bits()) else {
            return glib::Propagation::Proceed;
        };
        if me.handle_key_action(action) {
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });

    {
        let me = Rc::clone(app);
        app.url_bar.connect_activate(move |_| {
            me.commit_url_bar();
        });
    }
    {
        let me = Rc::clone(app);
        let bar = app.url_bar.clone();
        app.url_bar
            .completion()
            .expect("url bar completion was set in refresh_url_completion")
            .connect_match_selected(move |_c, model, iter| {
                let val = model.value(iter, 0).get::<String>().unwrap_or_default();
                bar.set_text(&val);
                me.commit_url_bar();
                glib::Propagation::Stop
            });
    }

    if let Some(comp) = app.url_entry.completion() {
        let me = Rc::clone(app);
        let entry = app.url_entry.clone();
        comp.connect_match_selected(move |_c, model, iter| {
            let val = model.value(iter, 0).get::<String>().unwrap_or_default();
            let clean = crate::urlbar::url_from_row_text(&val);
            entry.set_text(&clean);
            me.commit_header_url();
            glib::Propagation::Stop
        });
    }

    {
        let me = Rc::clone(app);
        app.url_entry.connect_focus_in_event(move |_, _| {
            crate::urlbar::refresh_url_completion(&me);
            glib::Propagation::Proceed
        });
    }
    crate::url_emphasis::wire(&app.url_entry);

    {
        let me = Rc::clone(app);
        app.url_entry.connect_activate(move |_| {
            me.commit_header_url();
        });
        let me = Rc::clone(app);
        app.btn_back.clone().connect_clicked(move |_| {
            me.handle_key_action(KeyAction::Back);
        });
        let me = Rc::clone(app);
        app.btn_fwd.clone().connect_clicked(move |_| {
            me.handle_key_action(KeyAction::Forward);
        });
        let me = Rc::clone(app);
        app.btn_reload.clone().connect_clicked(move |_| {
            me.handle_key_action(KeyAction::Reload);
        });
    }
}

pub fn setup_web_view_settings(view: &webkit2gtk::WebView) {
    crate::web_policy::setup_web_view_settings(view);
}

pub fn wire_policy_decision(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    crate::web_policy::wire_policy_decision(app, view);
}

pub fn configure_web_view(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    crate::web_policy::configure_web_view(app, view);
}
