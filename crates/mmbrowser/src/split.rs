// 6.3 split view: a second live tab shown to the right of the notebook.
// The split tab is detached from the notebook + sidebar (so page indices stay
// 1:1 with rows) and parked in `pane`; exit() re-appends it at the end.
// I3: both panes count as focused, so the scheduler never suspends either.
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::scheduler::TabState;

pub struct SplitView {
    pub pane: gtk::Box,
    pub id: RefCell<Option<i64>>,
    /// True while keyboard focus sits in the split pane (7.1).
    pub active: Cell<bool>,
    /// Header-bar toggle (same action as Alt+S).
    pub btn: gtk::Button,
    /// Holds notebook (child1) and `pane` (child2); the handle is draggable.
    pub paned: gtk::Paned,
}

impl SplitView {
    pub fn build() -> Self {
        let pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pane.set_no_show_all(true);
        pane.set_size_request(240, -1);
        pane.style_context().add_class("split-pane");
        let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
        paned.set_wide_handle(true); // 1px default handle is near impossible to grab between two WebViews
        Self {
            pane,
            id: RefCell::new(None),
            active: Cell::new(false),
            paned,
            btn: {
                let b = gtk::Button::new();
                b.set_image(Some(&crate::menu_icons::icon_widget(
                    crate::menu_icons::Icon::Split,
                )));
                b.set_tooltip_text(Some("Split view (Alt+S)"));
                b.set_focus_on_click(false);
                b
            },
        }
    }
}

/// Tab that toolbar actions (URL bar, Ctrl+W, reload, zoom, pin) apply to.
pub(crate) fn pick_target(focused: Option<i64>, split: Option<i64>, active: bool) -> Option<i64> {
    if active {
        split.or(focused)
    } else {
        focused
    }
}

pub(crate) fn target(app: &BrowserApp) -> Option<i64> {
    pick_target(
        *app.focused.borrow(),
        *app.split.id.borrow(),
        app.split.active.get(),
    )
}

/// Refresh URL bar + pin button for the tab that now owns the toolbar.
fn sync_toolbar(app: &BrowserApp) {
    let Some(id) = target(app) else { return };
    let row = app.store.borrow().get(id);
    if let Ok(row) = row {
        app.btn_pin.set_active(row.keep_alive);
        app.url_entry.set_text(&row.url);
    }
    crate::page_state::sync_active_chrome(app);
}

/// Track which pane has keyboard focus (window `set-focus`).
pub(crate) fn wire(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    app.split.btn.connect_clicked(move |_| toggle(&me));
    let me = Rc::clone(app);
    app.window.connect_set_focus(move |_, w| {
        let Some(w) = w else { return };
        let now = me.split.id.borrow().is_some() && w.is_ancestor(&me.split.pane);
        if now != me.split.active.replace(now) {
            sync_toolbar(&me);
        }
    });
}

/// Scheduler focus flag: the focused tab and the split tab are both protected (I3).
pub(crate) fn is_focused(focused: Option<i64>, split: Option<i64>, id: i64) -> bool {
    Some(id) == focused || Some(id) == split
}

/// Tab to split next to the current one: nearest other tab in the same workspace.
pub(crate) fn pick_partner(app: &BrowserApp) -> Option<i64> {
    let cur = app.notebook.current_page()? as usize;
    let next = crate::sidebar_ws::next_in_ws(&app.sidebar.ws.state.row_ws.borrow(), cur)?;
    app.page_to_id.borrow().get(&(next as u32)).copied()
}

pub(crate) fn toggle(app: &Rc<BrowserApp>) {
    if app.split.id.borrow().is_some() {
        exit(app);
    } else if let Some(id) = pick_partner(app) {
        enter(app, id);
    } else {
        eprintln!("[split] needs a second tab in this workspace");
    }
}

pub(crate) fn enter(app: &Rc<BrowserApp>, id: i64) {
    if *app.focused.borrow() == Some(id) {
        return;
    }
    exit(app);
    let (stack, sus) = match app.tabs.borrow().get(&id) {
        // Suspending/Loading partners would never be resumed from the pane.
        Some(t) if matches!(t.state, TabState::Live | TabState::Sus) => {
            (t.stack.clone(), t.state == TabState::Sus)
        }
        _ => return,
    };
    let page = app
        .page_to_id
        .borrow()
        .iter()
        .find(|(_, v)| **v == id)
        .map(|(p, _)| *p);
    let Some(page) = page else { return };
    crate::sidebar::remove_tab(app, &stack, page);
    app.split.pane.pack_start(&stack, true, true, 0);
    app.split.pane.show();
    let w = app.split.paned.allocated_width();
    app.split.paned.set_position(w / 2); // otherwise the left pane collapses to 0
    *app.split.id.borrow_mut() = Some(id);
    app.store
        .borrow_mut()
        .kv_set("split_tab", &id.to_string())
        .ok();
    if sus {
        let me = Rc::clone(app);
        webkit2gtk::glib::MainContext::default().spawn_local(async move {
            crate::lifecycle::resume(&me, id).await;
        });
    }
}

pub(crate) fn exit(app: &Rc<BrowserApp>) {
    let Some(id) = app.split.id.borrow_mut().take() else {
        return;
    };
    app.split.active.set(false);
    forget(app);
    app.split.pane.hide();
    app.store
        .borrow_mut()
        .touch_focus(id, crate::ui::now_ms())
        .ok();
    let tab = app.tabs.borrow().get(&id).map(|t| {
        (
            t.stack.clone(),
            t.label.clone(),
            t.icon.clone(),
            t.mute_btn.clone(),
        )
    });
    if let Some((stack, label, icon, mute_btn)) = tab {
        app.split.pane.remove(&stack);
        crate::sidebar::append_tab(app, &stack, &label, &icon, &mute_btn, id);
    }
}

/// True when no notebook row is left in the split tab's workspace.
pub(crate) fn orphaned(row_ws: &[i64], split_ws: i64) -> bool {
    !row_ws.contains(&split_ws)
}

/// Split tab lost its last neighbour (closed, or workspace emptied): move it back
/// into the notebook and make it the focused tab, refreshing the toolbar state.
pub(crate) fn promote_if_alone(app: &Rc<BrowserApp>) {
    let Some(sid) = *app.split.id.borrow() else {
        return;
    };
    let ws = app.store.borrow().tab_workspace(sid);
    if !orphaned(&app.sidebar.ws.state.row_ws.borrow(), ws) {
        return;
    }
    exit(app);
    let Some(p) = app.notebook.n_pages().checked_sub(1) else {
        return;
    };
    app.notebook.set_current_page(Some(p)); // no-op if GTK already selected it
    let Some(id) = app.page_to_id.borrow().get(&p).copied() else {
        return;
    };
    *app.focused.borrow_mut() = Some(id);
    app.sidebar.follow(p);
    app.sidebar.select(p);
    let row = app.store.borrow().get(id);
    if let Ok(row) = row {
        app.btn_pin.set_active(row.keep_alive);
        app.url_entry.set_text(&row.url);
    }
}

fn forget(app: &BrowserApp) {
    app.store.borrow_mut().kv_set("split_tab", "").ok();
}

/// Reopen the split pair saved by the previous run (startup, after tabs are restored).
pub(crate) fn restore(app: &Rc<BrowserApp>) {
    let id = app
        .store
        .borrow()
        .kv_get("split_tab")
        .and_then(|v| v.parse::<i64>().ok());
    let in_ws =
        |id: i64| app.store.borrow().tab_workspace(id) == app.sidebar.ws.state.current.get();
    if let Some(id) = id.filter(|id| in_ws(*id)) {
        enter(app, id);
    }
}

/// close_tab hook: a split tab has no notebook page, only the pane to clear.
pub(crate) fn on_close(app: &BrowserApp, id: i64, stack: &gtk::Stack) {
    if *app.split.id.borrow() == Some(id) {
        app.split.id.borrow_mut().take();
        app.split.active.set(false);
        forget(app);
        app.split.pane.remove(stack);
        app.split.pane.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orphaned_when_workspace_has_no_rows() {
        assert!(orphaned(&[], 1));
        assert!(orphaned(&[2, 2], 1));
        assert!(!orphaned(&[2, 1], 1));
    }

    #[test]
    fn toolbar_target_follows_active_pane() {
        assert_eq!(pick_target(Some(1), Some(2), false), Some(1));
        assert_eq!(pick_target(Some(1), Some(2), true), Some(2));
        assert_eq!(pick_target(Some(1), None, true), Some(1));
        assert_eq!(pick_target(None, None, false), None);
    }

    #[test]
    fn both_panes_count_as_focused() {
        assert!(is_focused(Some(1), Some(2), 1));
        assert!(is_focused(Some(1), Some(2), 2));
        assert!(!is_focused(Some(1), Some(2), 3));
        assert!(!is_focused(None, None, 1));
    }
}
