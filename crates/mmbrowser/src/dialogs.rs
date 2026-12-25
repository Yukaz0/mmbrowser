use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::app::BrowserApp;

pub(crate) fn make_list() -> (gtk::ScrolledWindow, gtk::ListBox) {
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.style_context().add_class("dialog-list");
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.add(&list);
    (scroll, list)
}

fn two_line_btn(title: &str, sub: &str) -> gtk::Button {
    let btn = gtk::Button::new();
    btn.set_relief(gtk::ReliefStyle::None);
    let vb = gtk::Box::new(gtk::Orientation::Vertical, 2);
    for (idx, txt) in [title, sub].iter().enumerate() {
        let l = gtk::Label::new(Some(txt));
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if idx == 1 {
            l.style_context().add_class("dim-label");
        }
        vb.pack_start(&l, false, false, 0);
    }
    btn.add(&vb);
    btn
}

pub(crate) fn build_shortcuts(area: &gtk::Box) {
    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(24);
    let shortcuts: &[(&str, &str)] = &[
        ("Ctrl+T", "New tab"),
        ("Ctrl+W", "Close tab"),
        ("Ctrl+Shift+T", "Reopen closed tab"),
        ("Ctrl+Shift+A", "Search tabs"),
        ("Ctrl+L", "Focus URL bar"),
        ("Ctrl+F", "Find in page"),
        ("Ctrl+D", "Toggle bookmark"),
        ("Ctrl+P", "Print / Save as PDF"),
        ("Ctrl+U", "View page source"),
        ("Ctrl+Alt+R", "Reader mode (again to restore)"),
        ("Ctrl+,", "Settings"),
        ("Ctrl+H", "History"),
        ("Ctrl+J", "Downloads"),
        ("Alt+K", "Passwords"),
        ("Ctrl+B / Alt+B", "Toggle sidebar"),
        ("Alt+S", "Toggle split view"),
        ("Ctrl+Tab / Ctrl+Shift+Tab", "Next / previous tab"),
        ("Alt+1..9", "Jump to tab N"),
        ("Ctrl+R / F5", "Reload / Stop"),
        ("Alt+Left / Right", "Back / Forward"),
        ("Ctrl++ / - / 0", "Zoom in / out / reset"),
        ("Alt+P", "Pin tab (keep alive)"),
        ("F11", "Toggle fullscreen"),
        ("F12 / Ctrl+Shift+I", "Developer Tools"),
        ("Shift+Esc", "Task Manager"),
        ("Alt+M", "Menu"),
        ("Esc", "Leave a browser page such as Settings"),
    ];
    for (i, (key, action)) in shortcuts.iter().enumerate() {
        let k = gtk::Label::new(None);
        k.set_xalign(1.0);
        k.set_markup(&format!("<tt>{key}</tt>"));
        let a = gtk::Label::new(Some(action));
        a.set_xalign(0.0);
        grid.attach(&k, 0, i as i32, 1, 1);
        grid.attach(&a, 1, i as i32, 1, 1);
    }
    area.pack_start(&grid, true, true, 0);
}

type RefreshCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

#[path = "bookmarks_tree.rs"]
mod bookmarks_tree;

pub(crate) fn build_bookmarks(app: &Rc<BrowserApp>, area: &gtk::Box) {
    bookmarks_tree::build(app, area);
}

pub(crate) fn build_history(app: &Rc<BrowserApp>, area: &gtk::Box) {
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let search = gtk::Entry::new();
    search.set_placeholder_text(Some("Search history..."));
    let btn_clear = gtk::Button::with_label("Clear History");
    top.pack_start(&search, true, true, 0);
    top.pack_end(&btn_clear, false, false, 0);
    area.pack_start(&top, false, false, 0);
    let (scroll, list) = make_list();
    area.pack_start(&scroll, true, true, 0);

    let slot: RefreshCb = Rc::default();
    let (a, lc, sc) = (Rc::clone(app), list, search.clone());
    *slot.borrow_mut() = Some(Rc::new(move || {
        for c in lc.children() {
            lc.remove(&c);
        }
        let q = sc.text().to_string();
        let rows = a.store.borrow().search_history(&q, 100).unwrap_or_default();
        if rows.is_empty() {
            let text = if q.trim().is_empty() {
                "No history yet. Pages you visit appear here."
            } else {
                "No page matches this search."
            };
            crate::panel::empty_note(&lc, text);
        }
        for (url, title, _) in rows {
            let shown = title
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| url.clone());
            let open = two_line_btn(&shown, &url);
            let (a2, u) = (Rc::clone(&a), url);
            open.connect_clicked(move |_| {
                a2.open_tab(&u);
            });
            let lr = gtk::ListBoxRow::new();
            lr.add(&open);
            lc.add(&lr);
        }
        lc.show_all();
    }));
    let sl = Rc::clone(&slot);
    search.connect_changed(move |_| {
        if let Some(f) = sl.borrow().clone() {
            f();
        }
    });
    let (a, sl) = (Rc::clone(app), Rc::clone(&slot));
    btn_clear.connect_clicked(move |_| {
        a.store.borrow_mut().clear_history().ok();
        crate::clear_data::clear_favicon_db();
        if let Some(f) = sl.borrow().clone() {
            f();
        }
    });
    let f = slot.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

pub(crate) fn build_downloads(app: &Rc<BrowserApp>, area: &gtk::Box) {
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let dir_lbl = gtk::Label::new(Some(&app.download_dir.to_string_lossy()));
    dir_lbl.set_xalign(0.0);
    dir_lbl.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    dir_lbl.style_context().add_class("dim-label");
    let btn_dir = gtk::Button::with_label("Open Folder");
    let dir_uri = format!("file://{}", app.download_dir.display());
    btn_dir.connect_clicked(move |_| {
        gio::AppInfo::launch_default_for_uri(&dir_uri, None::<&gio::AppLaunchContext>).ok();
    });
    top.pack_start(&dir_lbl, true, true, 0);
    top.pack_end(&btn_dir, false, false, 0);
    area.pack_start(&top, false, false, 0);

    let (scroll, list) = make_list();
    crate::download::populate_downloads(app, &list);
    area.pack_start(&scroll, true, true, 0);
}

pub(crate) fn build_permissions(app: &Rc<BrowserApp>, area: &gtk::Box) {
    let (scroll, list) = make_list();
    area.pack_start(&scroll, true, true, 0);
    let slot: RefreshCb = Rc::default();
    let (a, sl) = (Rc::clone(app), Rc::clone(&slot));
    *slot.borrow_mut() = Some(Rc::new(move || {
        for c in list.children() {
            list.remove(&c);
        }
        let rows = a.store.borrow().perm_list().unwrap_or_default();
        if rows.is_empty() {
            crate::panel::empty_note(
                &list,
                "No saved permissions. A site you allow or block appears here.",
            );
        }
        for (origin, kind, allow) in rows {
            let state = if allow { "Allowed" } else { "Blocked" };
            let hb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let lbl = gtk::Label::new(Some(&format!("{origin}: {kind}, {state}")));
            lbl.set_xalign(0.0);
            let del = gtk::Button::with_label("Remove");
            let (a2, sl2) = (Rc::clone(&a), Rc::clone(&sl));
            del.connect_clicked(move |_| {
                a2.store.borrow_mut().perm_remove(&origin, &kind).ok();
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
