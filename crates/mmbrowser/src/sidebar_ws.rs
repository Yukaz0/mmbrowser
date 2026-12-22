// 6.2 workspaces: per-row workspace bookkeeping + the switcher footer.
// The live-tab cap stays global (scheduler sees every tab), so switching
// workspace only changes which rows are visible and which page is current.
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::sidebar::{Cb, fire};

pub struct WsState {
    pub current: Cell<i64>,
    /// Workspace id per sidebar row; index == notebook page index.
    pub row_ws: RefCell<Vec<i64>>,
}

pub struct WsBar {
    pub root: gtk::Box,
    pub state: Rc<WsState>,
    pub(crate) on_switch: Cb<i64>,
    pub(crate) on_add: Cb<()>,
    pub(crate) on_menu: Cb<(i64, gtk::Widget)>,
    buttons: RefCell<Vec<(i64, gtk::Button)>>,
}

pub(crate) fn row_visible(state: &WsState, index: i32) -> bool {
    state.row_ws.borrow().get(index as usize) == Some(&state.current.get())
}

pub(crate) fn first_page_in(row_ws: &[i64], ws: i64) -> Option<usize> {
    row_ws.iter().position(|w| *w == ws)
}

/// Page to focus when `removed` closes: nearest same-workspace page, following first.
pub(crate) fn next_in_ws(row_ws: &[i64], removed: usize) -> Option<usize> {
    let ws = *row_ws.get(removed)?;
    (removed + 1..row_ws.len())
        .chain((0..removed).rev())
        .find(|&i| row_ws[i] == ws)
}

pub(crate) fn next_space_name(existing: &[(i64, String)]) -> String {
    format!("Space {}", existing.len() + 1)
}

impl WsBar {
    pub fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        root.style_context().add_class("ws-bar");
        Self {
            root,
            state: Rc::new(WsState {
                current: Cell::new(crate::store_workspace::DEFAULT_WORKSPACE),
                row_ws: RefCell::new(Vec::new()),
            }),
            on_switch: Rc::default(),
            on_add: Rc::default(),
            on_menu: Rc::default(),
            buttons: RefCell::new(Vec::new()),
        }
    }

    pub fn refresh(&self, list: &[(i64, String)]) {
        for c in self.root.children() {
            self.root.remove(&c);
        }
        let mut btns = self.buttons.borrow_mut();
        btns.clear();
        for (id, name) in list {
            let b = gtk::Button::with_label(name);
            b.set_relief(gtk::ReliefStyle::None);
            b.set_focus_on_click(false);
            let (cb, id) = (self.on_switch.clone(), *id);
            b.connect_clicked(move |_| fire(&cb, id));
            let menu = self.on_menu.clone();
            b.connect_button_press_event(move |w, ev| {
                if ev.button() == 3 {
                    fire(&menu, (id, w.clone().upcast()));
                }
                webkit2gtk::glib::Propagation::from(ev.button() == 3)
            });
            self.root.pack_start(&b, false, false, 0);
            btns.push((id, b));
        }
        let add = gtk::Button::new();
        add.set_image(Some(&crate::menu_icons::icon_widget(
            crate::menu_icons::Icon::Plus,
        )));
        add.set_relief(gtk::ReliefStyle::None);
        add.set_focus_on_click(false);
        add.set_tooltip_text(Some("New workspace"));
        let cb = self.on_add.clone();
        add.connect_clicked(move |_| fire(&cb, ()));
        self.root.pack_end(&add, false, false, 0);
        drop(btns);
        self.root.show_all();
        self.mark(self.state.current.get());
    }

    pub fn mark(&self, ws: i64) {
        for (id, b) in self.buttons.borrow().iter() {
            let sc = b.style_context();
            if *id == ws {
                sc.add_class("ws-active");
            } else {
                sc.remove_class("ws-active");
            }
        }
    }
}

pub(crate) fn wire_workspaces(app: &Rc<BrowserApp>) {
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
        .and_then(|ws| first_page_in(&st.row_ws.borrow(), ws));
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
    let name = next_space_name(&list);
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
    let target = first_page_in(&st.row_ws.borrow(), ws);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_page_in_finds_first_match() {
        assert_eq!(first_page_in(&[1, 2, 2, 1], 2), Some(1));
        assert_eq!(first_page_in(&[1, 1], 2), None);
    }

    #[test]
    fn next_in_ws_stays_in_workspace() {
        // A=1 pages 0,3; B=2 pages 1,2: closing 0 must land on 3, not 1.
        assert_eq!(next_in_ws(&[1, 2, 2, 1], 0), Some(3));
        assert_eq!(next_in_ws(&[1, 2, 2, 1], 3), Some(0));
        assert_eq!(next_in_ws(&[1, 2, 2, 1], 1), Some(2));
        assert_eq!(next_in_ws(&[1, 2], 0), None);
        assert_eq!(next_in_ws(&[1], 5), None);
    }

    #[test]
    fn space_names_increment() {
        assert_eq!(next_space_name(&[(1, "Personal".into())]), "Space 2");
    }
}
