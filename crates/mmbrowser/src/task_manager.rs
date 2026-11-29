// 10.22: Task Manager (Shift+Esc, burger menu). Lists the UI process, the WebKitNetworkProcess
// and every web process with RSS and PSS, and the total PSS. Refreshes every 2 s while open.
// There is no per-tab column: WebKitGTK 4.1 has no API that maps a WebView to a pid, and
// process-swap moves a tab between processes anyway.
use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::BrowserApp;
use crate::procstat::{task_rows, ProcRow};

/// kB as MB with one decimal, e.g. 153600 -> "150.0".
pub(crate) fn mb(kb: u64) -> String {
    format!("{:.1}", kb as f64 / 1024.0)
}

/// Sum of PSS in kB; PSS adds up without double-counting shared pages, RSS does not.
pub(crate) fn total_pss_kb(rows: &[ProcRow]) -> u64 {
    rows.iter().map(|r| r.pss_kb).sum()
}

fn fill(store: &gtk::ListStore, total: &gtk::Label) {
    let rows = task_rows();
    store.clear();
    for r in &rows {
        store.insert_with_values(
            None,
            &[
                (0, &r.pid),
                (1, &r.kind.label()),
                (2, &mb(r.pss_kb)),
                (3, &mb(r.rss_kb)),
            ],
        );
    }
    total.set_text(&format!(
        "Total PSS: {} MB across {} processes",
        mb(total_pss_kb(&rows)),
        rows.len()
    ));
}

pub(crate) fn show(app: &Rc<BrowserApp>) {
    let (dialog, area) = crate::dialogs::make_dialog(&app.window, "Task Manager", 520, 320);
    let store = gtk::ListStore::new(&[
        u32::static_type(),
        String::static_type(),
        String::static_type(),
        String::static_type(),
    ]);
    let tree = gtk::TreeView::with_model(&store);
    for (i, (title, right)) in [
        ("PID", true),
        ("Process", false),
        ("PSS (MB)", true),
        ("RSS (MB)", true),
    ]
    .iter()
    .enumerate()
    {
        let cell = gtk::CellRendererText::new();
        if *right {
            cell.set_xalign(1.0);
        }
        let col = gtk::TreeViewColumn::new();
        col.set_title(title);
        col.set_expand(i == 1);
        CellLayoutExt::pack_start(&col, &cell, true);
        CellLayoutExt::add_attribute(&col, &cell, "text", i as i32);
        tree.append_column(&col);
    }
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_vexpand(true);
    scroll.add(&tree);
    let total = gtk::Label::new(None);
    total.set_xalign(0.0);
    area.pack_start(&scroll, true, true, 0);
    area.pack_start(&total, false, false, 0);
    fill(&store, &total);

    let open = Rc::new(Cell::new(true));
    let o = Rc::clone(&open);
    gtk::glib::timeout_add_local(std::time::Duration::from_secs(2), move || {
        if !o.get() {
            return gtk::glib::ControlFlow::Break;
        }
        fill(&store, &total);
        gtk::glib::ControlFlow::Continue
    });
    crate::dialogs::run_dialog(&dialog);
    open.set(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procstat::Kind;

    #[test]
    fn mb_formats_one_decimal() {
        assert_eq!(mb(0), "0.0");
        assert_eq!(mb(1024), "1.0");
        assert_eq!(mb(153_600), "150.0");
        assert_eq!(mb(1536), "1.5");
    }

    #[test]
    fn total_pss_sums_rows() {
        let row = |pid, pss_kb| ProcRow {
            pid,
            kind: Kind::Web,
            rss_kb: 999,
            pss_kb,
        };
        assert_eq!(total_pss_kb(&[]), 0);
        assert_eq!(total_pss_kb(&[row(1, 100), row(2, 250)]), 350);
    }
}
