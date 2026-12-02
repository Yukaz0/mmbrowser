use std::collections::BTreeMap;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::BrowserApp;
use crate::dialogs::{make_dialog, run_dialog};
use crate::store_bookmarks::{clean_folder, BookmarkRow};

type RefreshCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
use std::cell::RefCell;

const COL_TITLE: u32 = 0;
const COL_URL: u32 = 1;
const COL_FOLDER: u32 = 2;
const COL_IS_FOLDER: u32 = 3;

fn ensure_folder_iter(
    model: &gtk::TreeStore,
    cache: &mut BTreeMap<String, gtk::TreeIter>,
    path: &str,
) -> Option<gtk::TreeIter> {
    let clean = clean_folder(path);
    if clean.is_empty() {
        return None;
    }
    if let Some(it) = cache.get(&clean) {
        return Some(*it);
    }
    let mut cur = String::new();
    let mut parent: Option<gtk::TreeIter> = None;
    for part in clean.split('/') {
        if !cur.is_empty() {
            cur.push('/');
        }
        cur.push_str(part);
        if let Some(it) = cache.get(&cur) {
            parent = Some(*it);
        } else {
            let it = model.insert_with_values(
                parent.as_ref(),
                None,
                &[
                    (COL_TITLE, &part),
                    (COL_URL, &""),
                    (COL_FOLDER, &cur),
                    (COL_IS_FOLDER, &true),
                ],
            );
            cache.insert(cur.clone(), it);
            parent = Some(it);
        }
    }
    parent
}

fn fill_tree(model: &gtk::TreeStore, rows: &[BookmarkRow], query: &str) {
    model.clear();
    let q = query.trim().to_ascii_lowercase();
    let mut folders: BTreeMap<String, gtk::TreeIter> = BTreeMap::new();
    for row in rows {
        if !q.is_empty()
            && !row.title.to_ascii_lowercase().contains(&q)
            && !row.url.to_ascii_lowercase().contains(&q)
            && !row.folder.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        let parent = ensure_folder_iter(model, &mut folders, &row.folder);
        model.insert_with_values(
            parent.as_ref(),
            None,
            &[
                (COL_TITLE, &row.title),
                (COL_URL, &row.url),
                (COL_FOLDER, &row.folder),
                (COL_IS_FOLDER, &false),
            ],
        );
    }
}

fn selected_bookmark(view: &gtk::TreeView) -> Option<(String, String)> {
    let (model, iter) = view.selection().selected()?;
    let is_folder = model
        .value(&iter, COL_IS_FOLDER as i32)
        .get::<bool>()
        .ok()?;
    if is_folder {
        return None;
    }
    let url = model.value(&iter, COL_URL as i32).get::<String>().ok()?;
    let folder = model.value(&iter, COL_FOLDER as i32).get::<String>().ok()?;
    Some((url, folder))
}

fn prompt_folder(parent: &gtk::Dialog, current: &str) -> Option<String> {
    let dlg = gtk::Dialog::with_buttons(
        Some("Move to folder"),
        Some(parent),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Save", gtk::ResponseType::Accept),
        ],
    );
    let area = dlg.content_area();
    area.set_spacing(6);
    area.set_margin_start(12);
    area.set_margin_end(12);
    area.set_margin_top(10);
    area.set_margin_bottom(10);
    let lbl = gtk::Label::new(Some("Folder path (e.g. Work/Rust, empty for root):"));
    lbl.set_xalign(0.0);
    let entry = gtk::Entry::new();
    entry.set_text(current);
    entry.set_activates_default(true);
    dlg.set_default_response(gtk::ResponseType::Accept);
    area.pack_start(&lbl, false, false, 0);
    area.pack_start(&entry, false, false, 0);
    dlg.show_all();
    let res = (dlg.run() == gtk::ResponseType::Accept).then(|| entry.text().to_string());
    dlg.close();
    res
}

pub fn show_bookmarks(app: &Rc<BrowserApp>) {
    let (dialog, area) = make_dialog(&app.window, "Bookmarks", 640, 440);
    let search = gtk::Entry::new();
    search.set_placeholder_text(Some("Search bookmarks or folders..."));
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let (btn_imp, btn_exp) = (
        gtk::Button::with_label("Import..."),
        gtk::Button::with_label("Export..."),
    );
    top.pack_start(&search, true, true, 0);
    top.pack_end(&btn_exp, false, false, 0);
    top.pack_end(&btn_imp, false, false, 0);
    area.pack_start(&top, false, false, 0);

    let model = gtk::TreeStore::new(&[
        String::static_type(),
        String::static_type(),
        String::static_type(),
        bool::static_type(),
    ]);
    let tree = gtk::TreeView::with_model(&model);
    for (title, col_id, expand) in [("Title / Folder", COL_TITLE, true), ("URL", COL_URL, false)] {
        let col = gtk::TreeViewColumn::new();
        col.set_title(title);
        col.set_resizable(true);
        col.set_expand(expand);
        let cell = gtk::CellRendererText::new();
        cell.set_property("ellipsize", gtk::pango::EllipsizeMode::End);
        gtk::prelude::CellLayoutExt::pack_start(&col, &cell, true);
        gtk::prelude::CellLayoutExt::add_attribute(&col, &cell, "text", col_id as i32);
        tree.append_column(&col);
    }
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_vexpand(true);
    scroll.add(&tree);
    area.pack_start(&scroll, true, true, 0);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let btn_open = gtk::Button::with_label("Open");
    let btn_move = gtk::Button::with_label("Move to Folder...");
    let btn_del = gtk::Button::with_label("Delete");
    bar.pack_start(&btn_open, false, false, 0);
    bar.pack_start(&btn_move, false, false, 0);
    bar.pack_end(&btn_del, false, false, 0);
    area.pack_start(&bar, false, false, 0);

    let slot: RefreshCb = Rc::default();
    let (a, mc, tc, sc) = (Rc::clone(app), model, tree.clone(), search.clone());
    *slot.borrow_mut() = Some(Rc::new(move || {
        let rows = a.store.borrow().bookmark_list().unwrap_or_default();
        fill_tree(&mc, &rows, &sc.text());
        tc.expand_all();
    }));

    let sl = Rc::clone(&slot);
    search.connect_changed(move |_| {
        if let Some(f) = sl.borrow().clone() {
            f();
        }
    });
    let (a, d2) = (Rc::clone(app), dialog.clone());
    tree.connect_row_activated(move |tv, path, _| {
        if let Some((u, _)) = selected_bookmark(tv) {
            a.open_tab(&u);
            d2.response(gtk::ResponseType::Close);
        } else if tv.row_expanded(path) {
            tv.collapse_row(path);
        } else {
            tv.expand_row(path, false);
        }
    });
    let (a, tv, d2) = (Rc::clone(app), tree.clone(), dialog.clone());
    btn_open.connect_clicked(move |_| {
        if let Some((u, _)) = selected_bookmark(&tv) {
            a.open_tab(&u);
            d2.response(gtk::ResponseType::Close);
        }
    });
    let (a, tv, d2, sl) = (
        Rc::clone(app),
        tree.clone(),
        dialog.clone(),
        Rc::clone(&slot),
    );
    btn_move.connect_clicked(move |_| {
        if let Some((u, cur)) = selected_bookmark(&tv) {
            if let Some(next) = prompt_folder(&d2, &cur) {
                a.store.borrow_mut().bookmark_set_folder(&u, &next).ok();
                if let Some(f) = sl.borrow().clone() {
                    f();
                }
            }
        }
    });
    let (a, tv, sl) = (Rc::clone(app), tree.clone(), Rc::clone(&slot));
    btn_del.connect_clicked(move |_| {
        if let Some((u, _)) = selected_bookmark(&tv) {
            a.store.borrow_mut().bookmark_remove(&u).ok();
            crate::page_state::sync_bookmark_btn(&a);
            if let Some(f) = sl.borrow().clone() {
                f();
            }
        }
    });
    let (a, sl) = (Rc::clone(app), Rc::clone(&slot));
    btn_imp.connect_clicked(move |_| {
        if crate::bookmarks_io::import_dialog(&a) {
            crate::page_state::sync_bookmark_btn(&a);
            if let Some(f) = sl.borrow().clone() {
                f();
            }
        }
    });
    let a = Rc::clone(app);
    btn_exp.connect_clicked(move |_| crate::bookmarks_io::export_dialog(&a));
    if let Some(f) = slot.borrow().clone() {
        f();
    }
    run_dialog(&dialog);
}
