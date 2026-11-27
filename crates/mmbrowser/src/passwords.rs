use gtk::prelude::*;
use javascriptcore::ValueExt;
use std::cell::RefCell;
use std::rc::Rc;
use webkit2gtk::{
    glib, LoadEvent, UserContentInjectedFrames, UserContentManagerExt, UserScript,
    UserScriptInjectionTime, WebViewExt,
};

use crate::app::BrowserApp;
pub use crate::passwords_keyring::{keyring_delete, keyring_lookup, keyring_store};
use crate::passwords_keyring::{js_string_escape, parse_auth_json};
use crate::store_passwords::extract_origin;
use crate::ui::now_ms;

const AUTH_CAPTURE_JS: &str = r#"(function(){
if(window.__mmbAuthWired)return;window.__mmbAuthWired=true;
document.addEventListener('submit',function(ev){
var f=ev.target;if(!f||!f.querySelector)return;
var pw=f.querySelector('input[type="password"]');if(!pw||!pw.value)return;
var u=f.querySelector('input[autocomplete="username"],input[type="email"]');
if(!u){var all=f.querySelectorAll('input');for(var i=0;i<all.length;i++){
if(all[i]===pw)break;var t=(all[i].type||'text').toLowerCase();
if((t==='text'||t==='email'||t==='tel')&&all[i].offsetParent!==null)u=all[i];}}
try{window.webkit.messageHandlers.mmbAuth.postMessage(JSON.stringify({u:u?(u.value||''):'',p:pw.value}));}catch(e){}
},true);})();"#;

enum BarMode {
    Save {
        origin: String,
        username: String,
        password: String,
    },
    Autofill {
        origin: String,
        username: String,
    },
}

pub struct PasswordBar {
    pub root: gtk::Box,
    label: gtk::Label,
    btn_primary: gtk::Button,
    btn_dismiss: gtk::Button,
    mode: RefCell<Option<BarMode>>,
}

impl PasswordBar {
    pub fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.style_context().add_class("pw-bar");
        root.set_halign(gtk::Align::End);
        root.set_valign(gtk::Align::Start);
        root.set_margin_top(10);
        root.set_margin_end(12);
        let label = gtk::Label::new(None);
        label.set_xalign(0.0);
        let btn_primary = gtk::Button::with_label("Save");
        btn_primary.set_focus_on_click(false);
        let btn_dismiss = gtk::Button::with_label("Dismiss");
        btn_dismiss.set_focus_on_click(false);
        root.pack_start(&label, false, false, 0);
        root.pack_start(&btn_primary, false, false, 0);
        root.pack_start(&btn_dismiss, false, false, 0);
        root.show_all();
        root.hide();
        root.set_no_show_all(true);
        Self {
            root,
            label,
            btn_primary,
            btn_dismiss,
            mode: RefCell::new(None),
        }
    }

    pub fn show_save(&self, origin: String, username: String, password: String) {
        let user_disp = if username.is_empty() { "(no user)" } else { &username };
        self.label
            .set_text(&format!("Save password for {user_disp} on {origin}?"));
        self.btn_primary.set_label("Save");
        *self.mode.borrow_mut() = Some(BarMode::Save {
            origin,
            username,
            password,
        });
        self.root.show();
    }

    pub fn show_autofill(&self, origin: String, username: String) {
        let user_disp = if username.is_empty() { "(saved)" } else { &username };
        self.label
            .set_text(&format!("Fill saved login ({user_disp})?"));
        self.btn_primary.set_label("Fill");
        *self.mode.borrow_mut() = Some(BarMode::Autofill { origin, username });
        self.root.show();
    }

    pub fn hide(&self) {
        *self.mode.borrow_mut() = None;
        self.root.hide();
    }

    pub fn is_open(&self) -> bool {
        gtk::prelude::WidgetExt::is_visible(&self.root)
    }
}

pub fn wire_bar(app: &Rc<BrowserApp>) {
    let bar = &app.extras.pw_bar;
    let me = Rc::clone(app);
    bar.btn_primary.connect_clicked(move |_| {
        let mode = me.extras.pw_bar.mode.borrow_mut().take();
        match mode {
            Some(BarMode::Save {
                origin,
                username,
                password,
            }) => match keyring_store(&origin, &username, &password) {
                Ok(()) => {
                    me.store
                        .borrow_mut()
                        .cred_upsert(&origin, &username, now_ms())
                        .ok();
                    me.extras.pw_bar.hide();
                }
                Err(e) => me
                    .extras
                    .pw_bar
                    .label
                    .set_text(&format!("Keyring error: {e}")),
            },
            Some(BarMode::Autofill { origin, username }) => {
                if let Err(e) = fill_active_tab(&me, &origin, &username) {
                    me.extras
                        .pw_bar
                        .label
                        .set_text(&format!("Autofill error: {e}"));
                } else {
                    me.extras.pw_bar.hide();
                }
            }
            None => me.extras.pw_bar.hide(),
        }
    });
    let me = Rc::clone(app);
    bar.btn_dismiss
        .connect_clicked(move |_| me.extras.pw_bar.hide());
}

pub fn fill_active_tab(app: &BrowserApp, origin: &str, username: &str) -> Result<(), String> {
    let id = crate::split::target(app).ok_or("No active tab")?;
    let view = app
        .tabs
        .borrow()
        .get(&id)
        .and_then(|t| t.view.clone())
        .ok_or("Active tab is not live")?;
    let cur = view
        .uri()
        .and_then(|u| extract_origin(u.as_str()))
        .ok_or("Active page is not HTTP/HTTPS")?;
    if cur != origin {
        return Err("Active page origin does not match credential".to_string());
    }
    let pw = keyring_lookup(origin, username)?.ok_or("Password not found in OS keyring")?;
    let (u_js, p_js) = (js_string_escape(username), js_string_escape(&pw));
    let js = format!(
        "(function(){{\
         var sv=function(el,val){{if(!el)return;\
           var d=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value');\
           if(d&&d.set)d.set.call(el,val);else el.value=val;\
           el.dispatchEvent(new Event('input',{{bubbles:true}}));\
           el.dispatchEvent(new Event('change',{{bubbles:true}}));}};\
         var pw=document.querySelector('input[type=\"password\"]');if(!pw)return;\
         var sc=pw.form||document;\
         var u=sc.querySelector('input[autocomplete=\"username\"],input[type=\"email\"]');\
         if(!u){{var a=sc.querySelectorAll('input');for(var i=0;i<a.length;i++){{\
           if(a[i]===pw)break;var t=(a[i].type||'text').toLowerCase();\
           if((t==='text'||t==='email'||t==='tel')&&a[i].offsetParent!==null)u=a[i];}}}}\
         if(u)sv(u,\"{u_js}\");sv(pw,\"{p_js}\");}})();"
    );
    glib::MainContext::default().spawn_local(async move {
        let _ = view.evaluate_javascript_future(&js, None, None).await;
    });
    Ok(())
}

pub fn wire_password_capture(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    if let Some(mgr) = view.user_content_manager() {
        let _ = mgr.register_script_message_handler("mmbAuth");
        let script = UserScript::new(
            AUTH_CAPTURE_JS,
            UserContentInjectedFrames::TopFrame,
            UserScriptInjectionTime::End,
            &[],
            &[],
        );
        mgr.add_script(&script);
        let me = Rc::clone(app);
        let v = view.clone();
        mgr.connect_script_message_received(Some("mmbAuth"), move |_, res| {
            let Some(raw) = res.js_value().map(|val| val.to_str().to_string()) else {
                return;
            };
            let Some(origin) = v.uri().and_then(|u| extract_origin(u.as_str())) else {
                return;
            };
            if let Some((u, p)) = parse_auth_json(&raw) {
                if !p.is_empty() {
                    me.extras.pw_bar.show_save(origin, u, p);
                }
            }
        });
    }
    let me = Rc::clone(app);
    view.connect_load_changed(move |v, ev| {
        if ev != LoadEvent::Finished {
            return;
        }
        let Some(origin) = v.uri().and_then(|u| extract_origin(u.as_str())) else {
            return;
        };
        let Ok(creds) = me.store.borrow().cred_for_origin(&origin) else {
            return;
        };
        let Some(first) = creds.into_iter().next() else {
            return;
        };
        let (me2, v2) = (Rc::clone(&me), v.clone());
        glib::MainContext::default().spawn_local(async move {
            let fut = v2.evaluate_javascript_future(
                "Boolean(document.querySelector('input[type=\"password\"]'))",
                None,
                None,
            );
            if let Ok(val) = fut.await {
                if val.to_boolean()
                    && v2.uri().and_then(|u| extract_origin(u.as_str())).as_deref()
                        == Some(origin.as_str())
                {
                    me2.extras.pw_bar.show_autofill(origin, first.username);
                }
            }
        });
    });
}
