// 6.1 Zen-style sidebar: Essentials grid + vertical tab list + new-tab button.
// The Notebook stays as the hidden page container (tabs hidden), so page_to_id and
// every page-index consumer keep working. Rows are appended/removed in lockstep with
// notebook pages, so row index == page index.
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::app::BrowserApp;

type Cb<T> = Rc<RefCell<Option<Rc<dyn Fn(T)>>>>;

fn fire<T>(cb: &Cb<T>, v: T) {
    let f = cb.borrow().clone();
    if let Some(f) = f {
        f(v);
    }
}

pub struct Sidebar {
    pub root: gtk::Box,
    pub list: gtk::ListBox,
    essentials: gtk::FlowBox,
    on_close: Cb<i64>,
    on_open: Cb<String>,
}

impl Sidebar {
    pub fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.style_context().add_class("sidebar");
        root.set_size_request(230, -1);

        let essentials = gtk::FlowBox::new();
        essentials.set_max_children_per_line(3);
        essentials.set_homogeneous(true);
        essentials.set_selection_mode(gtk::SelectionMode::None);
        root.pack_start(&essentials, false, false, 6);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.add(&list);
        root.pack_start(&scroll, true, true, 0);

        let on_open: Cb<String> = Rc::default();
        let new_btn = gtk::Button::with_label("+  New Tab");
        new_btn.set_relief(gtk::ReliefStyle::None);
        new_btn.set_focus_on_click(false);
        let cb = on_open.clone();
        new_btn.connect_clicked(move |_| fire(&cb, "about:home".to_string()));
        root.pack_end(&new_btn, false, false, 6);

        Self {
            root,
            list,
            essentials,
            on_close: Rc::default(),
            on_open,
        }
    }

    pub fn add_row(&self, id: i64, label: &gtk::Label) {
        let row = gtk::ListBoxRow::new();
        let hb = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        hb.pack_start(label, true, true, 0);
        let close = gtk::Button::from_icon_name(Some("window-close-symbolic"), gtk::IconSize::Menu);
        close.set_relief(gtk::ReliefStyle::None);
        close.set_focus_on_click(false);
        close.set_tooltip_text(Some("Close tab (Ctrl+W)"));
        let cb = self.on_close.clone();
        close.connect_clicked(move |_| fire(&cb, id));
        hb.pack_end(&close, false, false, 0);
        row.add(&hb);
        row.show_all();
        self.list.add(&row);
    }

    pub fn remove_row(&self, page: u32) {
        if let Some(r) = self.list.row_at_index(page as i32) {
            self.list.remove(&r);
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
    app.page_to_id.borrow_mut().insert(page, id);
    app.sidebar.add_row(id, label);
    page
}

/// Remove a tab's page + row. The row goes first so the notebook's follow-up
/// switch-page selects the right (already re-indexed) row.
pub(crate) fn remove_tab(app: &BrowserApp, stack: &gtk::Stack, page: u32) {
    let pos = app.notebook.page_num(stack).unwrap_or(page);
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
