use gtk::gdk::keys::constants as kc;
use gtk::gdk::ModifierType as MT;
use gtk::prelude::*;
use std::rc::Rc;
use webkit2gtk::glib::translate::IntoGlib;
use webkit2gtk::{glib, FindControllerExt, FindOptions, WebViewExt};

use crate::app::BrowserApp;
use crate::menu_icons::{icon_widget, Icon};

pub struct FindBar {
    pub root: gtk::Box,
    entry: gtk::Entry,
    status: gtk::Label,
    btn_prev: gtk::Button,
    btn_next: gtk::Button,
    btn_close: gtk::Button,
}

impl FindBar {
    pub fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        root.style_context().add_class("find-bar");
        root.set_halign(gtk::Align::End);
        root.set_valign(gtk::Align::End);
        root.set_margin_end(12);
        root.set_margin_bottom(12);

        let entry = gtk::Entry::new();
        entry.set_width_chars(24);
        entry.set_placeholder_text(Some("Find in page..."));

        let status = gtk::Label::new(None);
        status.style_context().add_class("find-status");
        status.set_width_chars(10);
        status.set_xalign(1.0);

        let btn_prev = gtk::Button::new();
        btn_prev.set_image(Some(&icon_widget(Icon::Back)));
        btn_prev.set_tooltip_text(Some("Previous (Shift+Enter)"));
        btn_prev.set_focus_on_click(false);

        let btn_next = gtk::Button::new();
        btn_next.set_image(Some(&icon_widget(Icon::Forward)));
        btn_next.set_tooltip_text(Some("Next (Enter)"));
        btn_next.set_focus_on_click(false);

        let btn_close = gtk::Button::new();
        btn_close.set_image(Some(&icon_widget(Icon::Close)));
        btn_close.set_tooltip_text(Some("Close (Esc)"));
        btn_close.set_focus_on_click(false);

        root.pack_start(&entry, false, false, 0);
        root.pack_start(&status, false, false, 4);
        root.pack_start(&btn_prev, false, false, 0);
        root.pack_start(&btn_next, false, false, 0);
        root.pack_start(&btn_close, false, false, 0);
        root.show_all();
        root.hide();
        root.set_no_show_all(true);

        Self {
            root,
            entry,
            status,
            btn_prev,
            btn_next,
            btn_close,
        }
    }
}

fn active_controller(app: &BrowserApp) -> Option<webkit2gtk::FindController> {
    let id = crate::split::target(app)?;
    let view = app.tabs.borrow().get(&id).and_then(|t| t.view.clone())?;
    view.find_controller()
}

fn run_search(app: &BrowserApp) {
    let text = app.extras.find_bar.entry.text().to_string();
    let Some(fc) = active_controller(app) else {
        app.extras.find_bar.status.set_text("");
        return;
    };
    if text.is_empty() {
        fc.search_finish();
        app.extras.find_bar.status.set_text("");
        return;
    }
    let opts = (FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND).into_glib();
    fc.search(&text, opts, 1000);
}

pub fn wire(app: &Rc<BrowserApp>) {
    let fb = &app.extras.find_bar;
    {
        let me = Rc::clone(app);
        fb.entry.connect_changed(move |_| run_search(&me));
    }
    {
        let me = Rc::clone(app);
        fb.entry.connect_key_press_event(move |_, ev| {
            let kv = *ev.keyval();
            if kv == *kc::Escape {
                close(&me);
                return glib::Propagation::Stop;
            }
            if kv == *kc::Return || kv == *kc::KP_Enter {
                if let Some(fc) = active_controller(&me) {
                    if ev.state().contains(MT::SHIFT_MASK) {
                        fc.search_previous();
                    } else {
                        fc.search_next();
                    }
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
    }
    {
        let me = Rc::clone(app);
        fb.btn_prev.connect_clicked(move |_| {
            if let Some(fc) = active_controller(&me) {
                fc.search_previous();
            }
        });
    }
    {
        let me = Rc::clone(app);
        fb.btn_next.connect_clicked(move |_| {
            if let Some(fc) = active_controller(&me) {
                fc.search_next();
            }
        });
    }
    {
        let me = Rc::clone(app);
        fb.btn_close.connect_clicked(move |_| close(&me));
    }
}

pub fn wire_controller(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView, tab_id: i64) {
    let Some(fc) = view.find_controller() else {
        return;
    };
    {
        let me = Rc::clone(app);
        fc.connect_found_text(move |_, count| {
            if crate::split::target(&me) == Some(tab_id) {
                let txt = if count == 1 {
                    "1 match".to_string()
                } else {
                    format!("{count} matches")
                };
                me.extras.find_bar.status.set_text(&txt);
            }
        });
    }
    {
        let me = Rc::clone(app);
        fc.connect_failed_to_find_text(move |_| {
            if crate::split::target(&me) == Some(tab_id) {
                me.extras.find_bar.status.set_text("0 matches");
            }
        });
    }
}

pub fn is_open(app: &BrowserApp) -> bool {
    gtk::prelude::WidgetExt::is_visible(&app.extras.find_bar.root)
}

pub fn open(app: &BrowserApp) {
    let fb = &app.extras.find_bar;
    fb.root.show();
    fb.entry.grab_focus();
    fb.entry.select_region(0, -1);
    if !fb.entry.text().is_empty() {
        run_search(app);
    }
}

pub fn close(app: &BrowserApp) {
    if let Some(fc) = active_controller(app) {
        fc.search_finish();
    }
    app.extras.find_bar.status.set_text("");
    app.extras.find_bar.root.hide();
}
