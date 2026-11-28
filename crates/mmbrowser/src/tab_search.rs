// 9.10 tab search (Ctrl+Shift+A): a dialog listing every open tab across workspaces,
// filtered live by case-insensitive substring on title or URL. Activating a row goes
// through focus_tab(), whose switch-page handler also follows the tab's workspace.
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::app::BrowserApp;

pub(crate) struct Item {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) suspended: bool,
}

pub(crate) fn filter<'a>(items: &'a [Item], query: &str) -> Vec<&'a Item> {
    let q = query.trim().to_lowercase();
    items
        .iter()
        .filter(|i| {
            q.is_empty() || i.title.to_lowercase().contains(&q) || i.url.to_lowercase().contains(&q)
        })
        .collect()
}

/// Every open tab in stored (sidebar) order.
pub(crate) fn items(app: &BrowserApp) -> Vec<Item> {
    let rows = app.store.borrow().all().unwrap_or_default();
    let tabs = app.tabs.borrow();
    rows.into_iter()
        .filter_map(|r| {
            let t = tabs.get(&r.id)?;
            Some(Item {
                id: r.id,
                title: t.label.text().to_string(),
                url: r.url,
                suspended: t.view.is_none(),
            })
        })
        .collect()
}

/// Focus tab `id`, switching workspace if needed (the split tab is un-split first).
pub(crate) fn activate(app: &Rc<BrowserApp>, id: i64) {
    if *app.split.id.borrow() == Some(id) {
        crate::split::exit(app);
    }
    app.focus_tab(id);
}

fn row_widget(it: &Item) -> gtk::Widget {
    let vb = gtk::Box::new(gtk::Orientation::Vertical, 2);
    let sub = if it.suspended {
        format!("{}  ·  suspended", it.url)
    } else {
        it.url.clone()
    };
    for (n, txt) in [&it.title, &sub].into_iter().enumerate() {
        let l = gtk::Label::new(Some(txt));
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        if n == 1 {
            l.style_context().add_class("dim-label");
        }
        vb.pack_start(&l, false, false, 0);
    }
    vb.upcast()
}

pub(crate) fn show(app: &Rc<BrowserApp>) {
    let (dialog, area) = crate::dialogs::make_dialog(&app.window, "Search tabs", 520, 420);
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Search open tabs..."));
    area.pack_start(&entry, false, false, 0);
    let (scroll, list) = crate::dialogs::make_list();
    list.set_selection_mode(gtk::SelectionMode::Single);
    area.pack_start(&scroll, true, true, 0);

    let all = Rc::new(items(app));
    let shown: Rc<RefCell<Vec<i64>>> = Rc::default();
    let pick: Rc<Cell<Option<i64>>> = Rc::default();
    let choose = {
        let (pick, dialog) = (Rc::clone(&pick), dialog.clone());
        Rc::new(move |id: i64| {
            pick.set(Some(id));
            dialog.response(gtk::ResponseType::Close);
        })
    };
    let refresh = {
        let (l, s, a, e) = (
            list.clone(),
            Rc::clone(&shown),
            Rc::clone(&all),
            entry.clone(),
        );
        move || {
            for c in l.children() {
                l.remove(&c);
            }
            let hits = filter(&a, e.text().as_str());
            *s.borrow_mut() = hits.iter().map(|i| i.id).collect();
            for it in hits {
                let row = gtk::ListBoxRow::new();
                row.add(&row_widget(it));
                l.add(&row);
            }
            l.show_all();
            if let Some(r) = l.row_at_index(0) {
                l.select_row(Some(&r));
            }
        }
    };
    refresh();
    entry.connect_changed(move |_| refresh());

    let (s, c) = (Rc::clone(&shown), Rc::clone(&choose));
    list.connect_row_activated(move |_, r| {
        let id = s.borrow().get(r.index() as usize).copied();
        if let Some(id) = id {
            c(id);
        }
    });
    let (s, c, l) = (Rc::clone(&shown), Rc::clone(&choose), list.clone());
    entry.connect_activate(move |_| {
        let at = l.selected_row().map_or(0, |r| r.index()) as usize;
        let id = s.borrow().get(at).copied();
        if let Some(id) = id {
            c(id);
        }
    });
    // Up/Down move the selection without leaving the entry.
    let (s, l) = (Rc::clone(&shown), list.clone());
    entry.connect_key_press_event(move |_, ev| {
        let step: i32 = match ev.keyval() {
            k if k == gtk::gdk::keys::constants::Down => 1,
            k if k == gtk::gdk::keys::constants::Up => -1,
            _ => return webkit2gtk::glib::Propagation::Proceed,
        };
        let n = s.borrow().len() as i32;
        let at = l.selected_row().map_or(0, |r| r.index());
        if let Some(r) = l.row_at_index((at + step).clamp(0, (n - 1).max(0))) {
            l.select_row(Some(&r));
        }
        webkit2gtk::glib::Propagation::Stop
    });

    entry.grab_focus();
    crate::dialogs::run_dialog(&dialog);
    if let Some(id) = pick.get() {
        activate(app, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(id: i64, title: &str, url: &str) -> Item {
        Item {
            id,
            title: title.into(),
            url: url.into(),
            suspended: false,
        }
    }

    #[test]
    fn filter_is_case_insensitive_on_title_or_url() {
        let v = [
            it(1, "Rust Book", "https://doc.rust-lang.org"),
            it(2, "News", "https://EXAMPLE.test"),
        ];
        let ids = |q| filter(&v, q).iter().map(|i| i.id).collect::<Vec<_>>();
        assert_eq!(ids("rust"), [1]);
        assert_eq!(ids("example"), [2]);
        assert_eq!(ids("  "), [1, 2]);
        assert_eq!(ids("zzz"), Vec::<i64>::new());
    }
}
