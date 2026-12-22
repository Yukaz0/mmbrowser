// --lab-pages (10.27): every browser page opens inside the window and is destroyed on close, the
// ways out of a page work, the wheel does not edit settings, and one click selects the whole URL.
// The clicks are GDK events sent through GTK's own dispatcher. Run with temp XDG_* dirs.
use std::rc::Rc;

use gtk::glib::translate::{ToGlibPtr, ToGlibPtrMut};
use gtk::prelude::*;
use gtk::{gdk, glib};

use crate::app::{BrowserApp, KeyAction};
use crate::labs_crash::{ms, report, wait};
use crate::panel::{self, Page, PAGES};

/// The GDK window that belongs to the entry itself (its text area).
fn text_window(entry: &gtk::Entry) -> Option<gdk::Window> {
    let me: *mut gtk::ffi::GtkEntry = entry.to_glib_none().0;
    entry.window()?.children().into_iter().find(|w| {
        let mut owner = std::ptr::null_mut();
        unsafe { gdk::ffi::gdk_window_get_user_data(w.to_glib_none().0, &mut owner) };
        owner as *mut gtk::ffi::GtkEntry == me && w.is_visible()
    })
}

fn button(win: &gdk::Window, kind: gdk::EventType, x: f64) {
    let pointer = win.display().default_seat().and_then(|s| s.pointer());
    let mut ev = gdk::Event::new(kind);
    unsafe {
        let raw: *mut gdk::ffi::GdkEvent = ev.to_glib_none_mut().0;
        (*raw).button.window = win.to_glib_full();
        (*raw).button.button = 1;
        (*raw).button.x = x;
        (*raw).button.y = 8.0;
        gdk::ffi::gdk_event_set_device(raw, pointer.to_glib_none().0);
    }
    gtk::main_do_event(&mut ev);
}

async fn click(win: &gdk::Window, x: f64) {
    button(win, gdk::EventType::ButtonPress, x);
    ms(30).await;
    button(win, gdk::EventType::ButtonRelease, x);
}

fn find<T: IsA<gtk::Widget>>(w: &gtk::Widget) -> Option<T> {
    if let Some(t) = w.downcast_ref::<T>() {
        return Some(t.clone());
    }
    let children = w.downcast_ref::<gtk::Container>()?.children();
    children.iter().find_map(find)
}

fn scroll_over(combo: &gtk::ComboBoxText) {
    let Some(win) = combo.window() else { return };
    let mut ev = gdk::Event::new(gdk::EventType::Scroll);
    unsafe {
        let raw: *mut gdk::ffi::GdkEvent = ev.to_glib_none_mut().0;
        (*raw).scroll.window = win.to_glib_full();
        (*raw).scroll.direction = gdk::ffi::GDK_SCROLL_DOWN;
    }
    combo.event(&ev);
}

async fn pages(app: Rc<BrowserApp>) {
    let mut c: Vec<(&str, bool)> = Vec::new();
    let p = &app.extras.panel;
    let web_visible = || p.stack.visible_child_name().as_deref() == Some("web");
    c.push(("starts-on-web", web_visible()));
    for (page, name) in PAGES {
        panel::open(&app, page);
        let body = p.slot.children().first().map(|w| w.downgrade());
        ms(60).await;
        let shown = p.current() == Some(page) && !web_visible() && p.slot.children().len() == 1;
        app.handle_key_action(KeyAction::HideUrlBar);
        ms(60).await;
        let closed = p.current().is_none() && web_visible();
        // Downloads and Task Manager hold it for one timer tick at most.
        let gone = wait(|| body.as_ref().is_some_and(|b| b.upgrade().is_none())).await;
        if !(shown && closed && gone) {
            eprintln!("[lab-pages] {name}: shown={shown} closed={closed} gone={gone}");
        }
        c.push((name, shown && closed && gone));
    }

    let first = app.tab_ids()[0];
    panel::open(&app, Page::History);
    app.handle_key_action(KeyAction::CloseTab);
    c.push((
        "ctrl-w-leaves-page-not-tab",
        web_visible() && app.tab_ids() == [first],
    ));
    panel::open(&app, Page::Settings);
    app.open_tab("about:blank");
    c.push(("new-tab-leaves-page", web_visible()));
    panel::open(&app, Page::Settings);
    app.focus_tab(first);
    c.push(("tab-switch-leaves-page", web_visible()));
    panel::open(&app, Page::Settings);
    crate::urlbar::navigate_focused(&app, "about:home");
    c.push(("navigate-leaves-page", web_visible()));

    panel::open(&app, Page::Settings);
    ms(300).await;
    let combo = find::<gtk::ComboBoxText>(p.slot.upcast_ref());
    let engine = || app.store.borrow().kv_get(crate::search::KEY_ENGINE);
    let before = (combo.as_ref().and_then(|c| c.active()), engine());
    if let Some(c) = &combo {
        scroll_over(c);
    }
    let after = (combo.as_ref().and_then(|c| c.active()), engine());
    c.push(("wheel-keeps-setting", combo.is_some() && before == after));
    // Control: the same event does change an unguarded combo box.
    let free = gtk::ComboBoxText::new();
    free.append_text("a");
    free.append_text("b");
    free.set_active(Some(0));
    p.slot.pack_start(&free, false, false, 0);
    free.show();
    ms(100).await;
    scroll_over(&free);
    c.push(("wheel-control-changes", free.active() == Some(1)));
    panel::close(&app);

    let e = &app.url_entry;
    e.set_text("https://example.test/some/path");
    let all = Some((0, e.text_length() as i32));
    if let Some(v) = crate::page_state::active_view(&app) {
        v.grab_focus();
    }
    c.push(("url-not-focused-before", !e.has_focus()));
    match text_window(e) {
        Some(w) => {
            click(&w, 40.0).await;
            // Read before GTK handles the next event: in a window without keyboard focus the
            // compositor refuses the PRIMARY selection and GTK then deselects.
            c.push(("first-click-selects-all", e.selection_bounds() == all));
            ms(700).await; // longer than the double-click time
            if e.has_focus() {
                click(&w, 40.0).await;
                c.push(("second-click-places-cursor", e.selection_bounds().is_none()));
            } else {
                eprintln!("[lab-pages] second-click: SKIPPED, the window has no keyboard focus");
            }
        }
        None => c.push(("url-text-window", false)),
    }
    report("lab-pages", &c);
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(2000).await;
        pages(app).await;
    });
}
