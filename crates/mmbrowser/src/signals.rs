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
        let me = Rc::clone(app);
        app.btn_new.clone().connect_clicked(move |_| {
            me.handle_key_action(KeyAction::NewTab);
        });
    }
}

pub fn setup_web_view_settings(view: &webkit2gtk::WebView) {
    use webkit2gtk::SettingsExt;
    if let Some(s) = webkit2gtk::WebViewExt::settings(view) {
        s.set_enable_mediasource(true);
        s.set_enable_webaudio(true);
        s.set_enable_media_stream(true);
        // Test-only fake camera/mic/screen devices; never on by default.
        if std::env::var("MMB_MOCK_CAPTURE").as_deref() == Ok("1") {
            s.set_enable_mock_capture_devices(true);
        }
        s.set_enable_developer_extras(crate::web_ctx::dev_tools());
        // WebKitGTK 2.54 ignores this setter (deprecated since 2.50, the ping still goes out),
        // so a capture-phase script also drops `ping` from the clicked link.
        s.set_enable_hyperlink_auditing(false);
        if let Some(mgr) = webkit2gtk::WebViewExt::user_content_manager(view) {
            webkit2gtk::UserContentManagerExt::add_script(&mgr, &webkit2gtk::UserScript::new(
                "document.addEventListener('click',function(e){var a=e.target&&e.target.closest&&e.target.closest('a[ping],area[ping]');if(a)a.removeAttribute('ping');},true);",
                webkit2gtk::UserContentInjectedFrames::AllFrames,
                webkit2gtk::UserScriptInjectionTime::Start,
                &[],
                &[],
            ));
        }
        s.set_enable_dns_prefetching(false);
        s.set_enable_webrtc(false);
        s.set_javascript_can_access_clipboard(false);
        s.set_hardware_acceleration_policy(webkit2gtk::HardwareAccelerationPolicy::OnDemand);
        s.set_user_agent(Some(
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15",
        ));
    }
}

pub fn wire_policy_decision(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    use gtk::glib::Cast;
    use webkit2gtk::{NavigationPolicyDecisionExt, PolicyDecisionExt, URIRequestExt, WebViewExt};

    let app_rc = Rc::clone(app);
    let v_clone = view.clone();
    // Time of this view's last mailto:/tel: launch (10.13 rate limit).
    let last_handoff = Rc::new(std::cell::Cell::new(None));
    crate::scheme_guard::wire(view);
    let last = Rc::clone(&last_handoff);
    view.connect_decide_policy(move |_, decision, decision_type| match decision_type {
        webkit2gtk::PolicyDecisionType::NewWindowAction => {
            if let Some(nd) = decision.downcast_ref::<webkit2gtk::NavigationPolicyDecision>() {
                if let Some(action) = nd.navigation_action() {
                    let uri = action.request().and_then(|r| r.uri());
                    if let Some(uri) = uri {
                        if crate::scheme_guard::is_handoff(uri.as_str()) {
                            crate::scheme_guard::handoff(
                                &last,
                                action.is_user_gesture(),
                                uri.as_str(),
                            );
                        } else {
                            crate::scheme_guard::open_from_page(&app_rc, uri.as_str());
                        }
                    }
                }
            }
            decision.ignore();
            true
        }
        webkit2gtk::PolicyDecisionType::NavigationAction => {
            if let Some(nd) = decision.downcast_ref::<webkit2gtk::NavigationPolicyDecision>() {
                if let Some(action) = nd.navigation_action() {
                    if let Some(req) = action.request() {
                        if let Some(uri) = req.uri() {
                            let uri_str = uri.as_str();
                            if crate::crash_tls::try_proceed(&v_clone, uri_str) {
                                decision.ignore();
                                return true;
                            }
                            let is_middle = action.mouse_button() == 2;
                            let is_ctrl = (action.modifiers()
                                & gtk::gdk::ModifierType::CONTROL_MASK.bits())
                                != 0;
                            if (is_middle || is_ctrl) && !crate::scheme_guard::is_handoff(uri_str) {
                                crate::scheme_guard::open_from_page(&app_rc, uri_str);
                                decision.ignore();
                                return true;
                            }
                            if let Some(target) = crate::sanitize::resolve_intent_url(uri_str) {
                                v_clone.load_uri(&target);
                                decision.ignore();
                                return true;
                            }
                            if crate::scheme_guard::is_handoff(uri_str) {
                                crate::scheme_guard::handoff(
                                    &last,
                                    action.is_user_gesture(),
                                    uri_str,
                                );
                                decision.ignore();
                                return true;
                            }
                        }
                    }
                }
            }
            false
        }
        _ => false,
    });

    let app_rc2 = Rc::clone(app);
    view.connect_create(move |_, nav_action| {
        if let Some(req) = nav_action.request() {
            if let Some(uri) = req.uri() {
                if crate::scheme_guard::is_handoff(uri.as_str()) {
                    crate::scheme_guard::handoff(
                        &last_handoff,
                        nav_action.is_user_gesture(),
                        uri.as_str(),
                    );
                } else {
                    crate::scheme_guard::open_from_page(&app_rc2, uri.as_str());
                }
            }
        }
        None
    });
}

pub fn configure_web_view(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    setup_web_view_settings(view);
    if app.data_saver.get() {
        use webkit2gtk::SettingsExt;
        if let Some(s) = webkit2gtk::WebViewExt::settings(view) {
            s.set_auto_load_images(false);
        }
    }
    wire_policy_decision(app, view);
    crate::gesture::wire_swipe(app, view);
    crate::capture::wire_media_signals(app, view);
    crate::passwords::wire_password_capture(app, view);
    crate::permissions::wire(app, view);
    crate::https_only::wire(app, view);
    crate::site_zoom::wire(app, view);
    crate::dark_mode::wire(app, view);
}
