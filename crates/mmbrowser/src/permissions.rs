//! Site permissions (Phase 9.1): camera / microphone / screen / geolocation /
//! notifications. One pending prompt at a time; every request handled here ends
//! in exactly one `allow()` or `deny()`.
use gtk::glib::translate::ToGlibPtr;
use gtk::glib::Cast;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use webkit2gtk::{
    glib, DeviceInfoPermissionRequest, GeolocationPermissionRequest, LoadEvent, NotificationExt,
    NotificationPermissionRequest, PermissionRequest, PermissionRequestExt,
    UserMediaPermissionRequest, UserMediaPermissionRequestExt, WebContextExt, WebView, WebViewExt,
};

use crate::app::BrowserApp;
use crate::store_passwords::extract_origin;

/// Screen share is never stored or auto-answered.
const SCREEN: &str = "screen";

struct Pending {
    req: PermissionRequest,
    view: glib::WeakRef<WebView>,
    origin: String,
    kinds: Vec<&'static str>,
}

pub struct PermBar {
    pub root: gtk::Box,
    pub(crate) label: gtk::Label,
    pub(crate) btn_allow: gtk::Button,
    pub(crate) btn_block: gtk::Button,
    pub(crate) remember: gtk::CheckButton,
    pending: RefCell<Option<Pending>>,
}

impl PermBar {
    pub fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.style_context().add_class("pw-bar");
        root.set_halign(gtk::Align::Start);
        root.set_valign(gtk::Align::Start);
        root.set_margin_top(10);
        root.set_margin_start(12);
        let label = gtk::Label::new(None);
        label.set_xalign(0.0);
        let btn_allow = gtk::Button::with_label("Allow");
        btn_allow.set_focus_on_click(false);
        let btn_block = gtk::Button::with_label("Block");
        btn_block.set_focus_on_click(false);
        let remember = gtk::CheckButton::with_label("Remember");
        remember.set_active(true);
        root.pack_start(&label, false, false, 0);
        root.pack_start(&remember, false, false, 0);
        root.pack_start(&btn_allow, false, false, 0);
        root.pack_start(&btn_block, false, false, 0);
        root.show_all();
        root.hide();
        root.set_no_show_all(true);
        Self {
            root,
            label,
            btn_allow,
            btn_block,
            remember,
            pending: RefCell::new(None),
        }
    }

    pub fn is_open(&self) -> bool {
        self.pending.borrow().is_some()
    }

    /// Take the pending request out first, then touch GTK / WebKit.
    fn take(&self) -> Option<Pending> {
        let p = self.pending.borrow_mut().take();
        self.root.hide();
        p
    }

    /// Esc / Dismiss / view gone: deny without remembering.
    pub fn dismiss(&self) {
        if let Some(p) = self.take() {
            p.req.deny();
        }
    }
}

fn phrase(kinds: &[&str]) -> &'static str {
    match kinds {
        ["camera", "microphone"] => "use your camera and microphone",
        ["camera"] => "use your camera",
        ["microphone"] => "use your microphone",
        ["geolocation"] => "know your location",
        ["notifications"] => "show notifications",
        _ => "share your screen",
    }
}

/// Returns (kinds, device_info). `None` = not ours, let WebKit's default apply.
fn classify(req: &PermissionRequest) -> Option<(Vec<&'static str>, bool)> {
    if let Some(um) = req.downcast_ref::<UserMediaPermissionRequest>() {
        // SAFETY: `um` is a live UserMediaPermissionRequest for the call.
        let display = unsafe {
            webkit2gtk::ffi::webkit_user_media_permission_is_for_display_device(um.to_glib_none().0)
                != 0
        };
        let mut k = Vec::new();
        if display {
            k.push(SCREEN);
        } else {
            if um.is_for_video_device() {
                k.push("camera");
            }
            if um.is_for_audio_device() {
                k.push("microphone");
            }
        }
        return Some((k, false));
    }
    if req.is::<GeolocationPermissionRequest>() {
        return Some((vec!["geolocation"], false));
    }
    if req.is::<NotificationPermissionRequest>() {
        return Some((vec!["notifications"], false));
    }
    req.is::<DeviceInfoPermissionRequest>()
        .then(|| (Vec::new(), true))
}

fn handle(app: &Rc<BrowserApp>, view: &WebView, req: &PermissionRequest) -> bool {
    let Some((kinds, device_info)) = classify(req) else {
        return false;
    };
    let Some(origin) = view.uri().and_then(|u| extract_origin(u.as_str())) else {
        req.deny();
        return true;
    };
    if device_info {
        let s = app.store.borrow();
        let ok = ["camera", "microphone"]
            .iter()
            .any(|k| s.perm_get(&origin, k) == Some(true));
        drop(s);
        if ok {
            req.allow()
        } else {
            req.deny()
        }
        return true;
    }
    if kinds.is_empty() {
        req.deny();
        return true;
    }
    if kinds[0] != SCREEN {
        let stored: Vec<Option<bool>> = {
            let s = app.store.borrow();
            kinds.iter().map(|k| s.perm_get(&origin, k)).collect()
        };
        if stored.contains(&Some(false)) {
            req.deny();
            return true;
        }
        if stored.iter().all(|v| *v == Some(true)) {
            req.allow();
            return true;
        }
    }
    let bar = &app.extras.perm_bar;
    let host = origin.strip_prefix("https://").unwrap_or(&origin);
    bar.label
        .set_text(&format!("{host} wants to {}", phrase(&kinds)));
    bar.remember.set_visible(kinds[0] != SCREEN);
    bar.remember.set_active(true);
    let old = bar.pending.replace(Some(Pending {
        req: req.clone(),
        view: view.downgrade(),
        origin,
        kinds,
    }));
    if let Some(o) = old {
        o.req.deny();
    }
    bar.root.show();
    true
}

fn answer(app: &BrowserApp, allow: bool) {
    let bar = &app.extras.perm_bar;
    let remember = bar.remember.is_active();
    let Some(p) = bar.take() else {
        return;
    };
    let same = p
        .view
        .upgrade()
        .and_then(|v| v.uri().and_then(|u| extract_origin(u.as_str())))
        .is_some_and(|o| o == p.origin);
    if !same {
        p.req.deny();
        return;
    }
    if remember && p.kinds[0] != SCREEN {
        let mut s = app.store.borrow_mut();
        for k in &p.kinds {
            s.perm_set(&p.origin, k, allow).ok();
        }
    }
    if allow {
        p.req.allow();
    } else {
        p.req.deny();
    }
}

/// Deny the pending prompt if it belongs to `view` (navigation started / view destroyed).
fn deny_if_view(app: &BrowserApp, view: &WebView) {
    let bar = &app.extras.perm_bar;
    let mine = bar
        .pending
        .borrow()
        .as_ref()
        .is_some_and(|p| p.view.upgrade().is_none_or(|v| v == *view));
    if mine {
        bar.dismiss();
    }
}

pub static NOTIFICATIONS_SHOWN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Per-view wiring; called from `signals::configure_web_view`.
pub fn wire(app: &Rc<BrowserApp>, view: &WebView) {
    let me = Rc::clone(app);
    view.connect_permission_request(move |v, req| handle(&me, v, req));
    let me = Rc::clone(app);
    view.connect_load_changed(move |v, ev| {
        if ev == LoadEvent::Started {
            deny_if_view(&me, v);
        }
    });
    let me = Rc::clone(app);
    view.connect_destroy(move |v| deny_if_view(&me, v));
    // No GApplication is registered, so show allowed notifications ourselves.
    view.connect_show_notification(|_, n| {
        let (title, body) = (
            n.title().map(|t| t.to_string()).unwrap_or_default(),
            n.body().map(|b| b.to_string()).unwrap_or_default(),
        );
        NOTIFICATIONS_SHOWN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::spawn(move || {
            let _ = std::process::Command::new("notify-send")
                .args(["-a", "mmbrowser", "--", &title, &body])
                .status();
        });
        true
    });
}

/// Button wiring; called once from `page_state::wire_extras`.
pub fn wire_bar(app: &Rc<BrowserApp>) {
    let bar = &app.extras.perm_bar;
    let me = Rc::clone(app);
    bar.btn_allow.connect_clicked(move |_| answer(&me, true));
    let me = Rc::clone(app);
    bar.btn_block.connect_clicked(move |_| answer(&me, false));
}

/// Feed stored notification decisions to WebKit whenever a web process starts.
pub fn wire_context(app: &Rc<BrowserApp>) {
    let Some(ctx) = webkit2gtk::WebContext::default() else {
        return;
    };
    let me = Rc::clone(app);
    ctx.connect_initialize_notification_permissions(move |ctx| {
        let rows = me.store.borrow().perm_list().unwrap_or_default();
        let (mut yes, mut no) = (Vec::new(), Vec::new());
        for (origin, kind, allow) in rows {
            if kind == "notifications" {
                let o = webkit2gtk::SecurityOrigin::for_uri(&origin);
                if allow { &mut yes } else { &mut no }.push(o);
            }
        }
        let (y, n): (Vec<_>, Vec<_>) = (yes.iter().collect(), no.iter().collect());
        ctx.initialize_notification_permissions(&y, &n);
    });
}
