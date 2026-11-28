use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::menu_icons::{icon_widget, Icon};

fn make_dialog(parent: &gtk::Window, title: &str, w: i32, h: i32) -> (gtk::Dialog, gtk::Box) {
    let flags = gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT;
    let d = gtk::Dialog::with_buttons(
        Some(title),
        Some(parent),
        flags,
        &[("Close", gtk::ResponseType::Close)],
    );
    d.set_default_size(w, h);
    let area = d.content_area();
    area.set_spacing(8);
    area.set_margin_top(10);
    area.set_margin_bottom(10);
    area.set_margin_start(12);
    area.set_margin_end(12);
    (d, area)
}

fn make_list() -> (gtk::ScrolledWindow, gtk::ListBox) {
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

fn run_dialog(d: &gtk::Dialog) {
    d.show_all();
    d.run();
    d.close();
}

pub fn show_cheatsheet(parent: &gtk::Window) {
    let (dialog, area) = make_dialog(parent, "Keyboard Shortcuts", 440, -1);
    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(24);
    let shortcuts: &[(&str, &str)] = &[
        ("Ctrl+T", "New tab"),
        ("Ctrl+W", "Close tab"),
        ("Ctrl+Shift+T", "Reopen closed tab"),
        ("Ctrl+L", "Focus URL bar"),
        ("Ctrl+F", "Find in page"),
        ("Ctrl+D", "Toggle bookmark"),
        ("Ctrl+H", "History"),
        ("Ctrl+J", "Downloads"),
        ("Alt+K", "Passwords"),
        ("Ctrl+B / Alt+B", "Toggle sidebar"),
        ("Alt+S", "Toggle split view"),
        ("Ctrl+Tab / Shift+Tab", "Next / previous tab"),
        ("Alt+1..9", "Jump to tab N"),
        ("Ctrl+R / F5", "Reload / Stop"),
        ("Alt+Left / Right", "Back / Forward"),
        ("Ctrl++ / - / 0", "Zoom in / out / reset"),
        ("Alt+P", "Pin tab (keep alive)"),
        ("F11", "Toggle fullscreen"),
        ("F12 / Ctrl+Shift+I", "Developer Tools"),
        ("Alt+M", "Menu"),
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
    run_dialog(&dialog);
}

type RefreshCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub fn show_bookmarks(app: &Rc<BrowserApp>) {
    let (dialog, area) = make_dialog(&app.window, "Bookmarks", 560, 400);
    let search = gtk::Entry::new();
    search.set_placeholder_text(Some("Search bookmarks..."));
    area.pack_start(&search, false, false, 0);
    let (scroll, list) = make_list();
    area.pack_start(&scroll, true, true, 0);

    let slot: RefreshCb = Rc::default();
    let (a, lc, sc, dc, sl) = (
        Rc::clone(app),
        list,
        search.clone(),
        dialog.clone(),
        Rc::clone(&slot),
    );
    *slot.borrow_mut() = Some(Rc::new(move || {
        for c in lc.children() {
            lc.remove(&c);
        }
        let q = sc.text().trim().to_ascii_lowercase();
        for row in a.store.borrow().bookmark_list().unwrap_or_default() {
            if !q.is_empty()
                && !row.title.to_ascii_lowercase().contains(&q)
                && !row.url.to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            let hb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let open = two_line_btn(&row.title, &row.url);
            let (a2, u, d2) = (Rc::clone(&a), row.url.clone(), dc.clone());
            open.connect_clicked(move |_| {
                a2.open_tab(&u);
                d2.response(gtk::ResponseType::Close);
            });
            let del = gtk::Button::new();
            del.set_image(Some(&icon_widget(Icon::Close)));
            del.set_relief(gtk::ReliefStyle::None);
            let (a2, u, sl2) = (Rc::clone(&a), row.url, Rc::clone(&sl));
            del.connect_clicked(move |_| {
                a2.store.borrow_mut().bookmark_remove(&u).ok();
                crate::page_state::sync_bookmark_btn(&a2);
                if let Some(f) = sl2.borrow().clone() {
                    f();
                }
            });
            hb.pack_start(&open, true, true, 0);
            hb.pack_end(&del, false, false, 0);
            let lr = gtk::ListBoxRow::new();
            lr.add(&hb);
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
    if let Some(f) = slot.borrow().clone() {
        f();
    }
    run_dialog(&dialog);
}

pub fn show_history(app: &Rc<BrowserApp>) {
    let (dialog, area) = make_dialog(&app.window, "History", 600, 420);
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
    let (a, lc, sc, dc) = (Rc::clone(app), list, search.clone(), dialog.clone());
    *slot.borrow_mut() = Some(Rc::new(move || {
        for c in lc.children() {
            lc.remove(&c);
        }
        let q = sc.text().to_string();
        for (url, title, _) in a.store.borrow().search_history(&q, 100).unwrap_or_default() {
            let shown = title
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| url.clone());
            let open = two_line_btn(&shown, &url);
            let (a2, u, d2) = (Rc::clone(&a), url, dc.clone());
            open.connect_clicked(move |_| {
                a2.open_tab(&u);
                d2.response(gtk::ResponseType::Close);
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
        if let Some(f) = sl.borrow().clone() {
            f();
        }
    });
    if let Some(f) = slot.borrow().clone() {
        f();
    }
    run_dialog(&dialog);
}

pub fn show_downloads(app: &Rc<BrowserApp>) {
    let (dialog, area) = make_dialog(&app.window, "Downloads", 560, 360);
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
    let items = app.extras.downloads.borrow();
    if items.is_empty() {
        let empty = gtk::Label::new(Some("No downloads in this session."));
        empty.style_context().add_class("dim-label");
        let lr = gtk::ListBoxRow::new();
        lr.add(&empty);
        list.add(&lr);
    } else {
        for item in items.iter().rev() {
            let hb = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let name = gtk::Label::new(Some(&item.filename));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let st_txt = if item.failed {
                "Failed".to_string()
            } else if item.done {
                "Done".to_string()
            } else {
                format!("{}%", (item.progress * 100.0) as i32)
            };
            let st = gtk::Label::new(Some(&st_txt));
            st.style_context().add_class("dim-label");
            let open = gtk::Button::with_label("Open");
            open.set_sensitive(item.done && !item.failed);
            let uri = format!("file://{}", item.path.display());
            open.connect_clicked(move |_| {
                gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>).ok();
            });
            hb.pack_start(&name, true, true, 0);
            hb.pack_start(&st, false, false, 6);
            hb.pack_end(&open, false, false, 0);
            let lr = gtk::ListBoxRow::new();
            lr.add(&hb);
            list.add(&lr);
        }
    }
    drop(items); // download callbacks borrow_mut() while the nested loop runs
    area.pack_start(&scroll, true, true, 0);
    run_dialog(&dialog);
}

pub fn show_permissions(app: &Rc<BrowserApp>) {
    let (dialog, area) = make_dialog(&app.window, "Site permissions", 560, 400);
    let (scroll, list) = make_list();
    area.pack_start(&scroll, true, true, 0);
    let slot: RefreshCb = Rc::default();
    let (a, sl) = (Rc::clone(app), Rc::clone(&slot));
    *slot.borrow_mut() = Some(Rc::new(move || {
        for c in list.children() {
            list.remove(&c);
        }
        let rows = a.store.borrow().perm_list().unwrap_or_default();
        for (origin, kind, allow) in rows {
            let state = if allow { "Allowed" } else { "Blocked" };
            let hb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let lbl = gtk::Label::new(Some(&format!("{origin} \u{2014} {kind} \u{2014} {state}")));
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
    run_dialog(&dialog);
}
