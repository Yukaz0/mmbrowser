// 9.12 per-site zoom. Zoom is stored per host (store_zoom.rs). Ctrl+= / - / 0 set it for the
// active tab's host and every live tab on that host follows; a committed load applies the
// stored zoom (or 1.0) for the page's host. No app-state borrow is held across WebKit calls:
// views are cloned out first, then touched.
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use webkit2gtk::{LoadEvent, WebView, WebViewExt};

use crate::app::{BrowserApp, KeyAction};
use crate::keymap::{ZOOM_DEFAULT, ZOOM_STEPS};
use crate::store_zoom::host_of;

pub(crate) fn zoom_step(app: &BrowserApp, dir: i32) -> bool {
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
    set_zoom(app, &view, target);
    if !view.is_ephemeral() && !crate::private::is_private_id(id) {
        app.store.borrow_mut().set_zoom(id, target).ok();
    }
    true
}

pub(crate) fn zoom_for_url(app: &BrowserApp, url: &str) -> f64 {
    host_of(url).map_or(1.0, |h| app.store.borrow().site_zoom_get(&h).unwrap_or(1.0))
}

fn set_level(v: &WebView, z: f64) {
    if (v.zoom_level() - z).abs() > 1e-6 {
        v.set_zoom_level(z);
    }
}

/// Per-view wiring; called from `signals::configure_web_view`.
pub fn wire(app: &Rc<BrowserApp>, view: &WebView) {
    let me = Rc::clone(app);
    view.connect_load_changed(move |v, ev| {
        if ev == LoadEvent::Committed {
            if !v.is_ephemeral() {
                let z = v.uri().map_or(1.0, |u| zoom_for_url(&me, u.as_str()));
                set_level(v, z);
            }
            sync_indicator(&me);
        }
    });
}

/// Header button: shown only while the active view is not at 100%; click resets.
pub fn sync_indicator(app: &BrowserApp) {
    let z = crate::page_state::active_view(app).map_or(1.0, |v| v.zoom_level());
    let b = &app.extras.btn_zoom;
    if (z - 1.0).abs() < 0.005 {
        b.hide();
    } else {
        b.set_label(&format!("{}%", (z * 100.0).round()));
        b.show();
    }
}

pub fn wire_indicator(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    app.extras.btn_zoom.connect_clicked(move |_| {
        me.handle_key_action(KeyAction::Zoom(0));
    });
}

fn apply_host(app: &BrowserApp, host: &str, z: f64) {
    let views: Vec<WebView> = app
        .tabs
        .borrow()
        .values()
        .filter_map(|t| t.view.clone())
        .collect();
    for v in views {
        if v.uri().and_then(|u| host_of(u.as_str())).as_deref() == Some(host) {
            set_level(&v, z);
        }
    }
}

/// Set `target` for `view`'s host (1.0 deletes the row). Pages without a host (about:,
/// data:, view source) only change this view and are not persisted.
pub fn set_zoom(app: &BrowserApp, view: &WebView, target: f64) {
    if view.is_ephemeral() {
        view.set_zoom_level(target);
        sync_indicator(app);
        return;
    }
    match view.uri().and_then(|u| host_of(u.as_str())) {
        Some(host) => {
            {
                let mut s = app.store.borrow_mut();
                if (target - 1.0).abs() < 1e-6 {
                    s.site_zoom_remove(&host).ok();
                } else {
                    s.site_zoom_set(&host, target).ok();
                }
            }
            apply_host(app, &host, target);
        }
        None => view.set_zoom_level(target),
    }
    sync_indicator(app);
}

pub fn remove_host(app: &BrowserApp, host: &str) {
    app.store.borrow_mut().site_zoom_remove(host).ok();
    apply_host(app, host, 1.0);
    sync_indicator(app);
}

type Slot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// "Zoom levels" page: list hosts with a stored zoom, Remove resets them to 100%.
pub(crate) fn build(app: &Rc<BrowserApp>, area: &gtk::Box) {
    let (scroll, list) = crate::dialogs::make_list();
    area.pack_start(&scroll, true, true, 0);
    let slot: Slot = Rc::default();
    let (a, sl) = (Rc::clone(app), Rc::clone(&slot));
    *slot.borrow_mut() = Some(Rc::new(move || {
        for c in list.children() {
            list.remove(&c);
        }
        let rows = a.store.borrow().site_zoom_list().unwrap_or_default();
        if rows.is_empty() {
            crate::panel::empty_note(
                &list,
                "Every site is at 100%. Zoom a page with Ctrl++ and it appears here.",
            );
        }
        for (host, zoom) in rows {
            let hb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let lbl = gtk::Label::new(Some(&format!("{host}: {}%", (zoom * 100.0).round())));
            lbl.set_xalign(0.0);
            let del = gtk::Button::with_label("Remove");
            let (a2, sl2) = (Rc::clone(&a), Rc::clone(&sl));
            del.connect_clicked(move |_| {
                remove_host(&a2, &host);
                let f = sl2.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            });
            hb.pack_start(&lbl, true, true, 0);
            hb.pack_end(&del, false, false, 0);
            let lr = gtk::ListBoxRow::new();
            lr.add(&hb);
            list.add(&lr);
        }
        list.show_all();
    }));
    let f = slot.borrow().clone();
    if let Some(f) = f {
        f();
    }
}
