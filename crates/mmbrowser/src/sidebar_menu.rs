// 7.3 context menus: right-click a workspace button (rename / delete) or a tab row
// (move to workspace). Menus are built on demand; nothing is kept alive.
use gtk::prelude::*;
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::store_workspace::DEFAULT_WORKSPACE;

fn item(menu: &gtk::Menu, label: &str, f: impl Fn() + 'static) {
    let mi = gtk::MenuItem::with_label(label);
    mi.connect_activate(move |_| f());
    menu.append(&mi);
}

fn show(menu: &gtk::Menu, at: &gtk::Widget) {
    menu.show_all();
    menu.popup_at_widget(
        at,
        gtk::gdk::Gravity::NorthWest,
        gtk::gdk::Gravity::SouthWest,
        None,
    );
}

pub fn wire(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    *app.sidebar.ws.on_menu.borrow_mut() = Some(Rc::new(move |(id, w)| ws_menu(&me, id, &w)));
    let me = Rc::clone(app);
    *app.sidebar.on_row_menu.borrow_mut() = Some(Rc::new(move |(page, w)| row_menu(&me, page, &w)));
}

fn ws_menu(app: &Rc<BrowserApp>, id: i64, at: &gtk::Widget) {
    let menu = gtk::Menu::new();
    let me = Rc::clone(app);
    item(&menu, "Rename…", move || rename_dialog(&me, id));
    if id != DEFAULT_WORKSPACE {
        let me = Rc::clone(app);
        item(&menu, "Delete (tabs move to the first space)", move || {
            delete_ws(&me, id)
        });
    }
    show(&menu, at);
}

fn rename_dialog(app: &Rc<BrowserApp>, id: i64) {
    let dlg = gtk::Dialog::with_buttons(
        Some("Rename workspace"),
        Some(&app.window),
        gtk::DialogFlags::MODAL,
        &[("Rename", gtk::ResponseType::Accept)],
    );
    let entry = gtk::Entry::new();
    entry.set_activates_default(true);
    dlg.set_default_response(gtk::ResponseType::Accept);
    dlg.content_area().add(&entry);
    dlg.show_all();
    let me = Rc::clone(app);
    dlg.connect_response(move |d, resp| {
        let name = entry.text().trim().to_string();
        if resp == gtk::ResponseType::Accept && !name.is_empty() {
            let done = me.store.borrow_mut().workspace_rename(id, &name);
            if done.is_ok() {
                crate::sidebar::refresh_workspaces(&me);
            }
        }
        d.close();
    });
}

fn delete_ws(app: &Rc<BrowserApp>, id: i64) {
    crate::split::exit(app);
    let done = app.store.borrow_mut().workspace_delete(id);
    if done.is_err() {
        return;
    }
    for w in app.sidebar.ws.state.row_ws.borrow_mut().iter_mut() {
        if *w == id {
            *w = DEFAULT_WORKSPACE;
        }
    }
    crate::sidebar::refresh_workspaces(app);
    if app.sidebar.ws.state.current.get() == id {
        crate::sidebar::switch_workspace(app, DEFAULT_WORKSPACE);
    } else {
        app.sidebar.list.invalidate_filter();
    }
}

fn row_menu(app: &Rc<BrowserApp>, page: u32, at: &gtk::Widget) {
    let cur = app.sidebar.ws.state.current.get();
    let menu = gtk::Menu::new();
    for (ws, name) in app.store.borrow().workspace_list().unwrap_or_default() {
        if ws != cur {
            let me = Rc::clone(app);
            item(&menu, &format!("Move to {name}"), move || {
                move_tab(&me, page, ws)
            });
        }
    }
    show(&menu, at);
}

pub(crate) fn move_tab(app: &Rc<BrowserApp>, page: u32, ws: i64) {
    let Some(id) = app.page_to_id.borrow().get(&page).copied() else {
        return;
    };
    crate::split::exit(app); // page indices shift when the split tab re-enters
    let page = app
        .page_to_id
        .borrow()
        .iter()
        .find(|(_, v)| **v == id)
        .map_or(page, |(p, _)| *p);
    if app.store.borrow_mut().set_tab_workspace(id, ws).is_err() {
        return;
    }
    if let Some(w) = app
        .sidebar
        .ws
        .state
        .row_ws
        .borrow_mut()
        .get_mut(page as usize)
    {
        *w = ws;
    }
    app.notebook.set_current_page(Some(page));
    app.sidebar.follow(page); // switch to the destination workspace with the tab
    app.sidebar.select(page);
}
