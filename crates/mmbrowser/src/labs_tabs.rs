// --lab-tabs (9.10 + 9.11): opens four data: tabs, checks the tab-search filter and the
// activation path (incl. a workspace switch), reorders through reorder_tab (the function
// the sidebar drop handler calls; it triggers the notebook page-reordered handler), and
// asserts notebook order == sidebar order == page_to_id == persisted sort_order. A second
// `--tab-list` process on the same profile must then print the same order.
// Real mouse dragging is not simulated. Run with temp XDG_* dirs, never the real profile.
use std::process::{Command, Stdio};
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::BrowserApp;
use crate::labs_crash::{ms, report};
use crate::tab_order::{page_order, reorder_tab};
use crate::tab_search::{activate, filter, items};

fn page_of(app: &BrowserApp, id: i64) -> Option<u32> {
    app.page_to_id
        .borrow()
        .iter()
        .find(|(_, v)| **v == id)
        .map(|(p, _)| *p)
}

/// Notebook page, sidebar row index, page_to_id and row_ws must agree for every tab.
fn consistent(app: &BrowserApp) -> bool {
    let order = page_order(app);
    let tabs = app.tabs.borrow();
    let ws = app.sidebar.ws.state.row_ws.borrow();
    order.len() == app.notebook.n_pages() as usize
        && order.iter().enumerate().all(|(p, id)| {
            let Some(t) = tabs.get(id) else { return false };
            let row = t
                .label
                .ancestor(gtk::ListBoxRow::static_type())
                .and_then(|w| w.downcast::<gtk::ListBoxRow>().ok());
            app.notebook.page_num(&t.stack) == Some(p as u32)
                && row.is_some_and(|r| r.index() == p as i32)
                && ws.get(p) == Some(&app.store.borrow().tab_workspace(*id))
        })
}

fn stored_order() -> Vec<i64> {
    let db = crate::app::resolve_data_dir().join("state.db");
    crate::store::Store::open(&db)
        .and_then(|s| s.all())
        .map(|rows| rows.iter().map(|r| r.id).collect())
        .unwrap_or_default()
}

/// Order printed by a fresh process restoring the same profile.
fn restarted_order() -> Vec<i64> {
    let out = std::env::current_exe().ok().and_then(|exe| {
        Command::new(exe)
            .arg("--tab-list")
            .stderr(Stdio::null())
            .output()
            .ok()
    });
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    text.unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("{\"id\":")?.split(',').next()?.parse().ok())
        .collect()
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    gtk::glib::MainContext::default().spawn_local(async move {
        ms(2000).await;
        let ids: Vec<i64> = ["alpha", "beta", "gamma", "delta"]
            .iter()
            .map(|n| app.open_tab(&format!("data:text/html,<title>{n}</title>{n}-body")))
            .collect();
        ms(2500).await;
        let mut c: Vec<(&str, bool)> = Vec::new();
        let sb_alloc = app.sidebar.root.allocation();
        eprintln!(
            "[lab-tabs] sidebar alloc x={} width={}",
            sb_alloc.x(),
            sb_alloc.width()
        );
        c.push((
            "sidebar-width",
            sb_alloc.width() > 0 && sb_alloc.width() <= 300,
        ));

        // 9.10 filter (pure) over the real tab list.
        let all = items(&app);
        let hits = |q: &str| filter(&all, q).iter().map(|i| i.id).collect::<Vec<_>>();
        c.push((
            "filter-lists-all",
            ids.iter().all(|i| all.iter().any(|a| a.id == *i)),
        ));
        c.push(("filter-title-case-insens", hits("BETA") == [ids[1]]));
        c.push(("filter-url", hits("gamma-body") == [ids[2]]));
        c.push(("filter-none", hits("no-such-tab").is_empty()));
        c.push(("filter-empty-all", hits("  ").len() == all.len()));

        // Row activation path: focus, then across a workspace switch.
        activate(&app, ids[1]);
        c.push(("activate-focuses", *app.focused.borrow() == Some(ids[1])));
        let ws2 = app.store.borrow_mut().workspace_add("Lab2").unwrap_or(1);
        if let Some(p) = page_of(&app, ids[3]) {
            crate::sidebar_menu::move_tab(&app, p, ws2); // follows the tab into ws2
        }
        crate::sidebar::switch_workspace(&app, 1);
        c.push(("back-in-ws1", app.sidebar.ws.state.current.get() == 1));
        activate(&app, ids[3]);
        c.push((
            "activate-switches-workspace",
            *app.focused.borrow() == Some(ids[3]) && app.sidebar.ws.state.current.get() == ws2,
        ));
        crate::sidebar::switch_workspace(&app, 1);

        // 9.11 reorder (same function as the sidebar drop; fires page-reordered).
        c.push(("consistent-before", consistent(&app)));
        let before = page_order(&app);
        let p0 = page_of(&app, ids[0]);
        c.push(("reorder-moved", reorder_tab(&app, ids[2], ids[0])));
        let after = page_order(&app);
        c.push(("order-changed", before != after));
        c.push(("target-position", page_of(&app, ids[2]) == p0));
        c.push(("consistent-after-1", consistent(&app)));
        c.push(("reorder-down", reorder_tab(&app, ids[0], ids[1])));
        c.push(("consistent-after-2", consistent(&app)));
        c.push(("cross-ws-rejected", !reorder_tab(&app, ids[0], ids[3])));
        c.push(("consistent-after-reject", consistent(&app)));
        let want = page_order(&app);
        c.push(("sort-order-persisted", stored_order() == want));
        let cur = app
            .notebook
            .current_page()
            .and_then(|p| app.page_to_id.borrow().get(&p).copied());
        c.push(("selection-follows", cur == *app.focused.borrow()));
        eprintln!("[lab-tabs] order {want:?}");

        ms(300).await;
        let again = restarted_order();
        eprintln!("[lab-tabs] restarted order {again:?}");
        c.push(("restart-restores-order", again == want));
        report("lab-tabs", &c);
    });
}
