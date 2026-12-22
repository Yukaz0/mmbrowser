// 10.27: browser pages (Settings, History, ...) shown inside the window, in place of the web view.
// They are GTK widgets, not tabs: opening one starts no web process, and the page is destroyed on
// close, so nothing of it stays in memory. The sidebar and the toolbar remain usable; switching
// tab or navigating closes the page.
use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use webkit2gtk::glib;

use crate::app::{BrowserApp, KeyAction};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Settings,
    Bookmarks,
    History,
    Downloads,
    Passwords,
    Permissions,
    SiteData,
    Zoom,
    Tabs,
    Tasks,
    Shortcuts,
}

pub(crate) const PAGES: [(Page, &str); 11] = [
    (Page::Settings, "Settings"),
    (Page::Bookmarks, "Bookmarks"),
    (Page::History, "History"),
    (Page::Downloads, "Downloads"),
    (Page::Passwords, "Passwords"),
    (Page::Permissions, "Site permissions"),
    (Page::SiteData, "Site data"),
    (Page::Zoom, "Zoom levels"),
    (Page::Tabs, "Search tabs"),
    (Page::Tasks, "Task Manager"),
    (Page::Shortcuts, "Keyboard shortcuts"),
];

const WEB: &str = "web";
const PAGE: &str = "page";

pub struct Panel {
    /// Holds the web area and the page area; exactly one is visible.
    pub(crate) stack: gtk::Stack,
    pub(crate) slot: gtk::Box,
    nav: gtk::ListBox,
    title: gtk::Label,
    btn_close: gtk::Button,
    current: Cell<Option<Page>>,
}

impl Panel {
    pub fn build(web: &impl IsA<gtk::Widget>) -> Self {
        let nav = gtk::ListBox::new();
        nav.set_selection_mode(gtk::SelectionMode::Single);
        for (_, name) in PAGES {
            let l = gtk::Label::new(Some(name));
            l.set_xalign(0.0);
            nav.add(&l);
        }
        let nav_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&nav)
            .build();
        nav_scroll.style_context().add_class("panel-nav");

        let title = gtk::Label::new(None);
        title.set_xalign(0.0);
        title.style_context().add_class("panel-title");
        let btn_close = gtk::Button::new();
        btn_close.set_image(Some(&crate::menu_icons::icon_widget(
            crate::menu_icons::Icon::Close,
        )));
        btn_close.set_relief(gtk::ReliefStyle::None);
        btn_close.set_valign(gtk::Align::Center);
        btn_close.set_tooltip_text(Some("Back to the web page (Esc)"));
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.pack_start(&title, true, true, 0);
        head.pack_end(&btn_close, false, false, 0);

        let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let main = gtk::Box::new(gtk::Orientation::Vertical, 14);
        main.style_context().add_class("panel");
        main.pack_start(&head, false, false, 0);
        main.pack_start(&slot, true, true, 0);
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.pack_start(&nav_scroll, false, false, 0);
        root.pack_start(&main, true, true, 0);
        root.show_all();

        let stack = gtk::Stack::new();
        stack.set_homogeneous(false);
        // A stack starts on its first *visible* child, so the web area must be shown already.
        web.show();
        stack.add_named(web, WEB);
        stack.add_named(&root, PAGE);
        stack.set_visible_child_name(WEB);
        Self {
            stack,
            slot,
            nav,
            title,
            btn_close,
            current: Cell::new(None),
        }
    }

    pub(crate) fn current(&self) -> Option<Page> {
        self.current.get()
    }

    /// Takes the old page out now and destroys it once its own signal handlers have returned.
    /// Destroying also breaks the reference cycles between its widgets and their handlers.
    fn clear(&self) {
        for w in self.slot.children() {
            self.slot.remove(&w);
            glib::idle_add_local_once(move || unsafe { w.destroy() });
        }
    }
}

pub(crate) fn wire(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    app.extras.panel.nav.connect_row_activated(move |_, r| {
        if let Some((page, _)) = PAGES.get(r.index() as usize) {
            open(&me, *page);
        }
    });
    let me = Rc::clone(app);
    app.extras
        .panel
        .btn_close
        .connect_clicked(move |_| close(&me));
    // Clicking the tab that is already current fires no switch-page.
    let me = Rc::clone(app);
    app.sidebar
        .list
        .connect_row_activated(move |_, _| close(&me));
}

pub(crate) fn open(app: &Rc<BrowserApp>, page: Page) {
    let p = &app.extras.panel;
    if crate::findbar::is_open(app) {
        crate::findbar::close(app);
    }
    p.clear();
    let area = gtk::Box::new(gtk::Orientation::Vertical, 10);
    match page {
        Page::Settings => crate::settings_ui::build(app, &area),
        Page::Bookmarks => crate::dialogs::build_bookmarks(app, &area),
        Page::History => crate::dialogs::build_history(app, &area),
        Page::Downloads => crate::dialogs::build_downloads(app, &area),
        Page::Passwords => crate::passwords_ui::build(app, &area),
        Page::Permissions => crate::dialogs::build_permissions(app, &area),
        Page::SiteData => crate::clear_data::build_sites(&area),
        Page::Zoom => crate::site_zoom::build(app, &area),
        Page::Tabs => crate::tab_search::build(app, &area),
        Page::Tasks => crate::task_manager::build(&area),
        Page::Shortcuts => crate::dialogs::build_shortcuts(&area),
    }
    if matches!(page, Page::Settings | Page::Shortcuts) {
        area.set_halign(gtk::Align::Start);
        keep_wheel_for_scrolling(area.upcast_ref());
        let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroll.add(&area);
        p.slot.pack_start(&scroll, true, true, 0);
    } else {
        p.slot.pack_start(&area, true, true, 0);
    }
    p.slot.show_all();
    let at = PAGES.iter().position(|(x, _)| *x == page).unwrap_or(0);
    p.title.set_text(PAGES[at].1);
    p.current.set(Some(page));
    p.stack.set_visible_child_name(PAGE);
    let row = p.nav.row_at_index(at as i32);
    p.nav.select_row(row.as_ref());
    // Pages that start with a search field are ready to type in.
    match first_entry(area.upcast_ref()).filter(|_| page != Page::Settings) {
        Some(e) => e.grab_focus(),
        None => {
            if let Some(r) = row {
                r.grab_focus();
            }
        }
    }
}

pub(crate) fn close(app: &BrowserApp) {
    let p = &app.extras.panel;
    if p.current.take().is_none() {
        return;
    }
    p.stack.set_visible_child_name(WEB);
    p.clear();
    if let Some(v) = crate::page_state::active_view(app) {
        v.grab_focus();
    }
}

/// An action on the web page while a browser page covers it: leave the browser page first.
/// True when leaving was all the action should do.
pub(crate) fn intercept(app: &BrowserApp, action: &KeyAction) -> bool {
    if app.extras.panel.current().is_none() {
        return false;
    }
    match action {
        KeyAction::CloseTab | KeyAction::Back => {
            close(app);
            true
        }
        KeyAction::Reload
        | KeyAction::Forward
        | KeyAction::Zoom(_)
        | KeyAction::FindInPage
        | KeyAction::Print
        | KeyAction::ViewSource
        | KeyAction::Reader
        | KeyAction::ToggleSplit
        | KeyAction::ToggleDevTools => {
            close(app);
            false
        }
        _ => false,
    }
}

fn first_entry(w: &gtk::Widget) -> Option<gtk::Entry> {
    if let Some(e) = w.downcast_ref::<gtk::Entry>() {
        return Some(e.clone());
    }
    let children = w.downcast_ref::<gtk::Container>()?.children();
    children.iter().find_map(first_entry)
}

/// GTK changes a combo box or number field when the wheel turns over it. On a page that scrolls,
/// that would silently edit settings, so the event goes on to the scrolled window instead.
pub(crate) fn keep_wheel_for_scrolling(w: &gtk::Widget) {
    if w.is::<gtk::ComboBox>() || w.is::<gtk::SpinButton>() {
        w.connect_scroll_event(|w, _| {
            w.stop_signal_emission_by_name("scroll-event");
            glib::Propagation::Proceed
        });
    } else if let Some(c) = w.downcast_ref::<gtk::Container>() {
        c.children().iter().for_each(keep_wheel_for_scrolling);
    }
}

/// Section heading on a page.
pub(crate) fn heading(area: &gtk::Box, text: &str) {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.style_context().add_class("panel-heading");
    if area.children().is_empty() {
        l.style_context().add_class("first");
    }
    area.pack_start(&l, false, false, 0);
}

/// Settings row: label on the left, control on the right edge.
pub(crate) fn row(area: &gtk::Box, text: &str, control: &impl IsA<gtk::Widget>) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    b.pack_start(&l, false, false, 0);
    control.set_valign(gtk::Align::Center);
    b.pack_end(control, false, false, 0);
    area.pack_start(&b, false, false, 0);
}

/// Message line under a control; takes no room while it is empty.
pub(crate) fn hint(area: &gtk::Box) -> gtk::Label {
    let l = gtk::Label::new(None);
    l.set_xalign(0.0);
    l.set_line_wrap(true);
    l.set_no_show_all(true);
    l.connect_label_notify(|l| l.set_visible(!l.text().is_empty()));
    area.pack_start(&l, false, false, 0);
    l
}

/// Dim line for a list with nothing in it.
pub(crate) fn empty_note(list: &gtk::ListBox, text: &str) {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.style_context().add_class("dim-label");
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_selectable(false);
    row.add(&l);
    list.add(&row);
}
