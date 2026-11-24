// --lab-10tab: the live-tab cap must hold when the user opens/returns to many
// tabs. Since 7.7 a seeded strip starts with one live tab and the rest lazy, so
// the lab drives the same admission path a user does: focus each tab in turn
// and let `resume()` -> `decide_admission()` evict the least-recently-used view.
//
// Kept out of labs.rs so that file stays inside the D7 budget.
use std::rc::Rc;
use std::time::Duration;

use webkit2gtk::glib;

use crate::app::BrowserApp;

pub fn run(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        let ids = app2.tab_ids();
        let total = ids.len();
        for id in ids.iter().skip(1) {
            app2.focus_tab(*id);
            glib::timeout_future(Duration::from_millis(800)).await;
        }
        // Let the last evictions/loads settle before counting.
        glib::timeout_future(Duration::from_secs(2)).await;
        let live_count = app2
            .tab_list_json()
            .lines()
            .filter(|l| l.contains(r#""live":1"#))
            .count();
        let ok = total == 10 && live_count <= 5;
        println!(
            "[lab-10tab] tabs={total} live={live_count} SUMMARY: {}",
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}
