// 9.11 drag to reorder tabs. The notebook's `page-reordered` signal is the single sync
// point: whether GTK reorders a page itself (set_tab_reorderable drag) or reorder_tab()
// does it for a sidebar drop, on_reordered() then moves the sidebar row, the row_ws entry
// and page_to_id, and persists `tabs.sort_order`. Scope: within one workspace.
use gtk::prelude::*;
use std::rc::Rc;

use crate::app::BrowserApp;

/// Move `v[from]` so it ends up at index `to` (Vec::remove + insert, same as GTK's reorder).
pub(crate) fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Tab ids in notebook page order.
pub(crate) fn page_order(app: &BrowserApp) -> Vec<i64> {
    let mut pages: Vec<(u32, i64)> = app
        .page_to_id
        .borrow()
        .iter()
        .map(|(p, i)| (*p, *i))
        .collect();
    pages.sort_unstable();
    pages.into_iter().map(|(_, id)| id).collect()
}

fn on_reordered(app: &BrowserApp, child: &gtk::Widget, to: u32) {
    let id = app
        .tabs
        .borrow()
        .iter()
        .find(|(_, t)| t.stack.upcast_ref::<gtk::Widget>() == child)
        .map(|(id, _)| *id);
    let mut order = page_order(app);
    let Some(from) = id.and_then(|id| order.iter().position(|x| *x == id)) else {
        return;
    };
    let to = to as usize;
    if from == to || to >= order.len() {
        return;
    }
    move_item(&mut order, from, to);
    *app.page_to_id.borrow_mut() = order
        .iter()
        .enumerate()
        .map(|(i, id)| (i as u32, *id))
        .collect();
    move_item(&mut app.sidebar.ws.state.row_ws.borrow_mut(), from, to);
    app.sidebar.move_row(from as u32, to as u32);
    if let Some(p) = app.notebook.current_page() {
        app.sidebar.select(p);
    }
    let persisted: Vec<i64> = order
        .into_iter()
        .filter(|id| !crate::private::is_private_id(*id))
        .collect();
    app.store.borrow_mut().set_tab_order(&persisted).ok();
}

/// Put tab `id` at the position of tab `target` (same workspace only).
/// Called by the sidebar drop handler; returns false when nothing moved.
pub(crate) fn reorder_tab(app: &Rc<BrowserApp>, id: i64, target: i64) -> bool {
    crate::split::exit(app); // the split tab re-enters at the end and shifts pages
    let (from, to) = {
        let m = app.page_to_id.borrow();
        let page = |t: i64| m.iter().find(|(_, v)| **v == t).map(|(p, _)| *p);
        (page(id), page(target))
    };
    let (Some(from), Some(to)) = (from, to) else {
        return false;
    };
    let same_ws = {
        let w = app.sidebar.ws.state.row_ws.borrow();
        w.get(from as usize) == w.get(to as usize)
    };
    let stack = app.tabs.borrow().get(&id).map(|t| t.stack.clone());
    match stack {
        Some(stack) if from != to && same_ws => {
            app.notebook.reorder_child(&stack, Some(to));
            true
        }
        _ => false,
    }
}

pub(crate) fn wire_row(
    row: &gtk::ListBoxRow,
    id: i64,
    on_reorder: &crate::sidebar::Cb<(i64, i64)>,
) {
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
    let reorder = on_reorder.clone();
    row.connect_drag_data_received(move |_, _, _, _, sel, _, _| {
        let src = String::from_utf8(sel.data())
            .ok()
            .and_then(|t| t.parse::<i64>().ok());
        if let Some(src) = src.filter(|s| *s != id) {
            crate::sidebar::fire(&reorder, (src, id));
        }
    });
}

pub(crate) fn wire(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    app.notebook
        .connect_page_reordered(move |_, child, to| on_reordered(&me, child, to));
    let me = Rc::clone(app);
    *app.sidebar.on_reorder.borrow_mut() = Some(Rc::new(move |(src, dst)| {
        let me = Rc::clone(&me);
        // Deferred: the drop handler is still inside the drag-and-drop machinery.
        webkit2gtk::glib::idle_add_local_once(move || {
            reorder_tab(&me, src, dst);
        });
    }));
}

#[cfg(test)]
mod tests {
    use super::move_item;

    #[test]
    fn move_item_matches_gtk_reorder_semantics() {
        let mut v = vec!['a', 'b', 'c', 'd'];
        move_item(&mut v, 0, 2);
        assert_eq!(v, ['b', 'c', 'a', 'd']);
        move_item(&mut v, 3, 0);
        assert_eq!(v, ['d', 'b', 'c', 'a']);
        move_item(&mut v, 1, 9); // out of range is a no-op
        assert_eq!(v, ['d', 'b', 'c', 'a']);
    }
}
