use std::rc::Rc;
use webkit2gtk::{
    glib, HardwareAccelerationPolicy, NavigationPolicyDecision, NavigationPolicyDecisionExt,
    PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt,
    SettingsExt, URIRequestExt, UserContentInjectedFrames, UserContentManagerExt, UserScript,
    UserScriptInjectionTime, WebView, WebViewExt,
};

use crate::app::BrowserApp;
use crate::sanitize::HOME_BASE_URI;

pub fn setup_web_view_settings(view: &WebView) {
    if let Some(s) = WebViewExt::settings(view) {
        s.set_enable_mediasource(true);
        s.set_enable_webaudio(true);
        s.set_enable_media_stream(true);
        #[cfg(feature = "labs")]
        if std::env::var("MMB_MOCK_CAPTURE").as_deref() == Ok("1") {
            s.set_enable_mock_capture_devices(true);
        }
        s.set_enable_developer_extras(crate::web_ctx::dev_tools());
        s.set_enable_hyperlink_auditing(false);
        if let Some(mgr) = WebViewExt::user_content_manager(view) {
            UserContentManagerExt::add_script(
                &mgr,
                &UserScript::new(
                    "document.addEventListener('click',function(e){var a=e.target&&e.target.closest&&e.target.closest('a[ping],area[ping]');if(a)a.removeAttribute('ping');},true);",
                    UserContentInjectedFrames::AllFrames,
                    UserScriptInjectionTime::Start,
                    &[],
                    &[],
                ),
            );
        }
        s.set_enable_dns_prefetching(false);
        s.set_enable_webrtc(false);
        s.set_javascript_can_access_clipboard(false);
        s.set_hardware_acceleration_policy(HardwareAccelerationPolicy::OnDemand);
        s.set_user_agent(Some(crate::privacy::fingerprint::BASE_UA));
    }
}

pub fn wire_policy_decision(app: &Rc<BrowserApp>, view: &WebView) {
    use gtk::glib::Cast;

    let app_rc = Rc::clone(app);
    let v_clone = view.clone();
    let last_handoff = Rc::new(std::cell::Cell::new(None));
    crate::scheme_guard::wire(view);
    let last = Rc::clone(&last_handoff);
    view.connect_decide_policy(move |_, decision, decision_type| match decision_type {
        PolicyDecisionType::NewWindowAction => {
            if let Some(nd) = decision.downcast_ref::<NavigationPolicyDecision>() {
                if let Some(action) = nd.navigation_action() {
                    if let Some(uri) = action.request().and_then(|r| r.uri()) {
                        if crate::scheme_guard::is_handoff(uri.as_str()) {
                            crate::scheme_guard::handoff(
                                &last,
                                action.is_user_gesture(),
                                uri.as_str(),
                            );
                        } else {
                            crate::scheme_guard::open_from_page_ex(
                                &app_rc,
                                uri.as_str(),
                                v_clone.is_ephemeral(),
                            );
                        }
                    }
                }
            }
            decision.ignore();
            true
        }
        PolicyDecisionType::NavigationAction => {
            if let Some(nd) = decision.downcast_ref::<NavigationPolicyDecision>() {
                if let Some(action) = nd.navigation_action() {
                    if let Some(req) = action.request() {
                        if let Some(uri) = req.uri() {
                            let uri_str = uri.as_str();
                            if crate::crash_tls::try_proceed(&v_clone, uri_str) {
                                decision.ignore();
                                return true;
                            }
                            if let Some(id) = crate::homepage::tab_link_id(uri_str) {
                                let home = v_clone.uri().is_some_and(|u| u == HOME_BASE_URI);
                                if home && action.is_user_gesture() {
                                    let me = Rc::clone(&app_rc);
                                    // Deferred: focusing resumes a tab, not from inside a signal.
                                    glib::idle_add_local_once(move || me.focus_tab(id));
                                }
                                decision.ignore();
                                return true;
                            }
                            let is_middle = action.mouse_button() == 2;
                            let is_ctrl = (action.modifiers()
                                & gtk::gdk::ModifierType::CONTROL_MASK.bits())
                                != 0;
                            if (is_middle || is_ctrl) && !crate::scheme_guard::is_handoff(uri_str) {
                                crate::scheme_guard::open_from_page_ex(
                                    &app_rc,
                                    uri_str,
                                    v_clone.is_ephemeral(),
                                );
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
        PolicyDecisionType::Response => {
            if let Some(rd) = decision.downcast_ref::<ResponsePolicyDecision>() {
                if rd.is_main_frame_main_resource() {
                    if let Some(uri) = rd.request().and_then(|r| r.uri()) {
                        crate::site_js::apply_for_url(&app_rc, &v_clone, uri.as_str());
                    }
                }
            }
            false
        }
        _ => false,
    });

    let app_rc2 = Rc::clone(app);
    view.connect_create(move |v, nav_action| {
        if let Some(req) = nav_action.request() {
            if let Some(uri) = req.uri() {
                if crate::scheme_guard::is_handoff(uri.as_str()) {
                    crate::scheme_guard::handoff(
                        &last_handoff,
                        nav_action.is_user_gesture(),
                        uri.as_str(),
                    );
                } else {
                    crate::scheme_guard::open_from_page_ex(
                        &app_rc2,
                        uri.as_str(),
                        v.is_ephemeral(),
                    );
                }
            }
        }
        None
    });
}

pub fn configure_web_view(app: &Rc<BrowserApp>, view: &WebView) {
    setup_web_view_settings(view);
    if app.data_saver.get() {
        if let Some(s) = WebViewExt::settings(view) {
            s.set_auto_load_images(false);
        }
    }
    wire_policy_decision(app, view);
    crate::gesture::wire_swipe(app, view);
    crate::capture::wire_media_signals(app, view);
    if !view.is_ephemeral() {
        crate::passwords::wire_password_capture(app, view);
    }
    crate::permissions::wire(app, view);
    crate::https_only::wire(app, view);
    crate::site_zoom::wire(app, view);
    crate::proc_release::wire(view);
    crate::site_js::wire(app, view);
    crate::dark_mode::wire(app, view);
    crate::privacy::fingerprint::apply_to_view(view);
    crate::privacy::security_level::apply_to_view(app, view, None);
}
