// 6.1 Zen-style sidebar: Essentials grid + vertical tab list + new-tab button.
// The Notebook stays as the hidden page container (tabs hidden), so page_to_id and
// every page-index consumer keep working. Rows are appended/removed in lockstep with
// notebook pages, so row index == page index.
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::app::BrowserApp;

pub(crate) type Cb<T> = Rc<RefCell<Option<Rc<dyn Fn(T)>>>>;

pub(crate) fn fire<T>(cb: &Cb<T>, v: T) {
    let f = cb.borrow().clone();
    if let Some(f) = f {
        f(v);
    }
}

pub struct Sidebar {
    pub root: gtk::Box,
    pub list: gtk::ListBox,
    essentials: gtk::FlowBox,
    pub ws: crate::sidebar_ws::WsBar,
    on_close: Cb<i64>,
    pub(crate) on_row_menu: Cb<(u32, gtk::Widget)>,
    on_open: Cb<String>,
    /// 9.11: (dragged tab id, drop-target tab id).
    pub(crate) on_reorder: Cb<(i64, i64)>,
}

impl Sidebar {
    pub fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.style_context().add_class("sidebar");
        root.set_size_request(230, -1);

        let essentials = gtk::FlowBox::new();
        essentials.set_max_children_per_line(3);
        essentials.set_homogeneous(true);
        essentials.style_context().add_class("essentials");
        essentials.set_selection_mode(gtk::SelectionMode::None);
        root.pack_start(&essentials, false, false, 6);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.add(&list);
        root.pack_start(&scroll, true, true, 0);

        let ws = crate::sidebar_ws::WsBar::build();
        root.pack_end(&ws.root, false, false, 4);
        let st = Rc::clone(&ws.state);
        list.set_filter_func(Some(Box::new(move |r| {
            crate::sidebar_ws::row_visible(&st, r.index())
        })));

        let on_open: Cb<String> = Rc::default();
        let new_btn = gtk::Button::new();
        let nb = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        nb.pack_start(
            &crate::menu_icons::icon_widget(crate::menu_icons::Icon::Plus),
            false,
            false,
            0,
        );
        nb.pack_start(&gtk::Label::new(Some("New Tab")), false, false, 0);
        nb.set_halign(gtk::Align::Start);
        new_btn.add(&nb);
        new_btn.set_relief(gtk::ReliefStyle::None);
        new_btn.set_focus_on_click(false);
        let cb = on_open.clone();
        new_btn.connect_clicked(move |_| fire(&cb, "about:home".to_string()));
        root.pack_end(&new_btn, false, false, 6);

        Self {
            root,
            list,
            essentials,
            ws,
            on_close: Rc::default(),
            on_row_menu: Rc::default(),
            on_open,
            on_reorder: Rc::default(),
        }
    }

    pub fn add_row(&self, id: i64, label: &gtk::Label, ws: i64) {
        self.ws.state.row_ws.borrow_mut().push(ws);
        let row = gtk::ListBoxRow::new();
        let hb = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        hb.pack_start(label, true, true, 0);
        let close = gtk::Button::new();
        close.set_image(Some(&crate::menu_icons::icon_widget(
            crate::menu_icons::Icon::Close,
        )));
        close.set_relief(gtk::ReliefStyle::None);
        close.set_focus_on_click(false);
        close.set_tooltip_text(Some("Close tab (Ctrl+W)"));
        let cb = self.on_close.clone();
        close.connect_clicked(move |_| fire(&cb, id));
        hb.pack_end(&close, false, false, 0);
        row.add(&hb);
        let menu = self.on_row_menu.clone();
        row.connect_button_press_event(move |r, ev| {
            if ev.button() == 3 {
                fire(&menu, (r.index() as u32, r.clone().upcast()));
            }
            webkit2gtk::glib::Propagation::from(ev.button() == 3)
        });
        let targets = [gtk::TargetEntry::new(
            "application/x-mmb-tab",
            gtk::TargetFlags::SAME_APP,
            0,
        )];
        row.drag_source_set(
            gtk::gdk::ModifierType::BUTTON1_MASK,
            &targets,
            gtk::gdk::DragAction::MOVE,
        );
        row.drag_dest_set(gtk::DestDefaults::ALL, &targets, gtk::gdk::DragAction::MOVE);
        row.connect_drag_data_get(move |_, _, sel, _, _| {
            sel.set(&sel.target(), 8, id.to_string().as_bytes());
        });
        let reorder = self.on_reorder.clone();
        row.connect_drag_data_received(move |_, _, _, _, sel, _, _| {
            let src = String::from_utf8(sel.data())
                .ok()
                .and_then(|t| t.parse::<i64>().ok());
            if let Some(src) = src.filter(|s| *s != id) {
                fire(&reorder, (src, id));
            }
        });
        row.show_all();
        self.list.add(&row);
    }

    /// 9.11: move the row at `from` to index `to` (keeps its widgets, unlike remove_row).
    pub fn move_row(&self, from: u32, to: u32) {
        if let Some(r) = self.list.row_at_index(from as i32) {
            self.list.remove(&r);
            self.list.insert(&r, to as i32);
        }
        self.list.invalidate_filter();
    }

    pub fn remove_row(&self, page: u32) {
        let mut v = self.ws.state.row_ws.borrow_mut();
        if (page as usize) < v.len() {
            v.remove(page as usize);
        }
        drop(v);
        if let Some(r) = self.list.row_at_index(page as i32) {
            // Keep the tab label alive (split view re-adds it later).
            if let Some(hb) = r.child().and_then(|c| c.downcast::<gtk::Box>().ok()) {
                for c in hb.children().into_iter().filter(|c| c.is::<gtk::Label>()) {
                    hb.remove(&c);
                }
            }
            self.list.remove(&r);
        }
    }

    /// Make the workspace of `page` current (Ctrl+Tab / close can land on another one).
    pub fn follow(&self, page: u32) {
        let ws = self.ws.state.row_ws.borrow().get(page as usize).copied();
        if let Some(ws) = ws.filter(|w| *w != self.ws.state.current.get()) {
            self.ws.state.current.set(ws);
            self.list.invalidate_filter();
            self.ws.mark(ws);
        }
    }

    pub fn select(&self, page: u32) {
        if let Some(r) = self.list.row_at_index(page as i32) {
            self.list.select_row(Some(&r));
        }
    }

    /// (label, url) pairs shown as the Essentials grid.
    pub fn set_essentials(&self, sites: &[(String, String)]) {
        for c in self.essentials.children() {
            self.essentials.remove(&c);
        }
        for (label, url) in sites {
            let b = gtk::Button::with_label(label);
            b.set_relief(gtk::ReliefStyle::None);
            b.set_focus_on_click(false);
            b.set_tooltip_text(Some(url));
            let (cb, url) = (self.on_open.clone(), url.clone());
            b.connect_clicked(move |_| fire(&cb, url.clone()));
            self.essentials.add(&b);
        }
        self.essentials.show_all();
    }
}

/// Append a page to the notebook + a sidebar row; returns the page index.
pub(crate) fn append_tab(app: &BrowserApp, stack: &gtk::Stack, label: &gtk::Label, id: i64) -> u32 {
    let page = app.notebook.append_page(stack, None::<&gtk::Widget>);
    app.notebook.set_tab_reorderable(stack, true);
    app.page_to_id.borrow_mut().insert(page, id);
    let ws = app.store.borrow().tab_workspace(id);
    app.sidebar.add_row(id, label, ws);
    page
}

/// Remove a tab's page + row. The row goes first so the notebook's follow-up
/// switch-page selects the right (already re-indexed) row.
pub(crate) fn remove_tab(app: &BrowserApp, stack: &gtk::Stack, page: u32) {
    let pos = app.notebook.page_num(stack).unwrap_or(page);
    if app.notebook.current_page() == Some(pos) {
        // GTK would pick the next page by index, possibly in another workspace.
        let next =
            crate::sidebar_ws::next_in_ws(&app.sidebar.ws.state.row_ws.borrow(), pos as usize);
        if let Some(n) = next {
            app.notebook.set_current_page(Some(n as u32));
        }
    }
    app.sidebar.remove_row(pos);
    app.notebook.remove_page(Some(pos));
    crate::tabs::reindex_page_to_id(&mut app.page_to_id.borrow_mut(), page);
}

/// Hook sidebar callbacks to the app. The closures hold an Rc<BrowserApp> for the
/// process lifetime (intentional cycle: the app lives until exit).
pub fn wire(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    *app.sidebar.on_close.borrow_mut() = Some(Rc::new(move |id| {
        let me = Rc::clone(&me);
        // Deferred: closing destroys the very button whose click we are inside.
        webkit2gtk::glib::idle_add_local_once(move || me.close_tab(id));
    }));
    let me = Rc::clone(app);
    *app.sidebar.on_open.borrow_mut() = Some(Rc::new(move |url: String| {
        me.open_tab(&url);
    }));
    let nb = app.notebook.clone();
    app.sidebar.list.connect_row_selected(move |_, row| {
        if let Some(r) = row {
            nb.set_current_page(Some(r.index() as u32));
        }
    });
    wire_workspaces(app);
    crate::sidebar_menu::wire(app);
    crate::tab_order::wire(app);
    let sites = app
        .store
        .borrow()
        .pinned_list()
        .unwrap_or_default()
        .into_iter()
        .take(6)
        .map(|p| (p.label, p.url))
        .collect::<Vec<_>>();
    app.sidebar.set_essentials(&sites);
}

pub fn set_sidebar_visible(app: &BrowserApp, visible: bool) {
    app.sidebar.root.set_visible(visible);
    app.extras.sidebar_syncing.set(true);
    app.extras.btn_sidebar.set_active(visible);
    app.extras.sidebar_syncing.set(false);
    let val = if visible { "1" } else { "0" };
    app.store.borrow_mut().kv_set("sidebar_visible", val).ok();
}

fn wire_workspaces(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    *app.sidebar.ws.on_switch.borrow_mut() = Some(Rc::new(move |ws| switch_workspace(&me, ws)));
    let me = Rc::clone(app);
    *app.sidebar.ws.on_add.borrow_mut() = Some(Rc::new(move |()| {
        let me = Rc::clone(&me);
        webkit2gtk::glib::idle_add_local_once(move || add_workspace(&me));
    }));
    refresh_workspaces(app);
    let last = app.store.borrow().kv_get("last_ws");
    let st = &app.sidebar.ws.state;
    let first = last
        .and_then(|v| v.parse::<i64>().ok())
        .and_then(|ws| crate::sidebar_ws::first_page_in(&st.row_ws.borrow(), ws));
    if let Some(p) = first {
        app.notebook.set_current_page(Some(p as u32));
    }
    if let Some(p) = app.notebook.current_page() {
        app.sidebar.follow(p);
        app.sidebar.select(p);
    }
}

fn add_workspace(me: &Rc<BrowserApp>) {
    let list = me.store.borrow().workspace_list().unwrap_or_default();
    let name = crate::sidebar_ws::next_space_name(&list);
    let added = me.store.borrow_mut().workspace_add(&name);
    if let Ok(id) = added {
        refresh_workspaces(me);
        switch_workspace(me, id);
    }
}

pub(crate) fn refresh_workspaces(app: &BrowserApp) {
    let list = app.store.borrow().workspace_list().unwrap_or_default();
    app.sidebar.ws.refresh(&list);
}

pub(crate) fn remember_ws(app: &BrowserApp) {
    let ws = app.sidebar.ws.state.current.get().to_string();
    app.store.borrow_mut().kv_set("last_ws", &ws).ok();
}

pub(crate) fn switch_workspace(app: &Rc<BrowserApp>, ws: i64) {
    crate::split::exit(app);
    let st = &app.sidebar.ws.state;
    let target = crate::sidebar_ws::first_page_in(&st.row_ws.borrow(), ws);
    st.current.set(ws);
    app.sidebar.list.invalidate_filter();
    app.sidebar.ws.mark(ws);
    remember_ws(app);
    match target {
        Some(p) => {
            app.notebook.set_current_page(Some(p as u32));
            app.sidebar.select(p as u32);
        }
        None => {
            app.open_tab("about:home");
        }
    }
}
