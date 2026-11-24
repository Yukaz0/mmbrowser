// --lab-close-suspend (7.6): close a tab while its suspend is awaiting capture.
//
// The page is `busy.html`: its main thread spins for 8 s, so capture_scroll()
// cannot resolve until the 2 s timeout. The scheduler tick starts the suspend at
// t+5 s; the lab waits for the tab to enter Suspending, then closes it.
// Before the 7.6 fix the future later called tabs.get(&id).unwrap() (panic) and
// destroyed the already-destroyed view.
use std::rc::Rc;
use std::time::Duration;

use webkit2gtk::glib;

use crate::app::BrowserApp;
use crate::scheduler::TabState;

pub fn run(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        // Tab 2 (about:home) becomes focused, so the busy tab is background.
        glib::timeout_future(Duration::from_millis(1500)).await;
        let ids = app2.tab_ids();
        if ids.len() < 2 {
            println!("[lab-close-suspend] need 2 tabs SUMMARY: FAIL");
            gtk::main_quit();
            return;
        }
        let victim = ids[0];
        app2.focus_tab(ids[1]);

        // Wait for the tick to actually begin suspending the busy tab.
        let mut suspending = false;
        for _ in 0..80 {
            if app2
                .tabs
                .borrow()
                .get(&victim)
                .is_some_and(|t| t.state == TabState::Suspending)
            {
                suspending = true;
                break;
            }
            glib::timeout_future(Duration::from_millis(100)).await;
        }
        if !suspending {
            println!("[lab-close-suspend] tab {victim} never entered Suspending SUMMARY: FAIL");
            gtk::main_quit();
            return;
        }

        app2.close_tab(victim);
        // The capture has a 2 s timeout; give the stale future time to wake up
        // and abort against a tab that no longer exists.
        glib::timeout_future(Duration::from_secs(4)).await;

        let tab_gone = !app2.tabs.borrow().contains_key(&victim);
        let rows: Vec<i64> = app2
            .store
            .borrow()
            .all()
            .map(|r| r.into_iter().map(|x| x.id).collect())
            .unwrap_or_default();
        let row_gone = !rows.contains(&victim);
        let page_gone = !app2.page_to_id.borrow().values().any(|id| *id == victim);
        let snap_gone = !app2.snap_dir.join(format!("{victim}.png")).exists();
        let in_flight_clear = app2.in_flight.borrow().is_empty();
        let ok = tab_gone && row_gone && page_gone && snap_gone && in_flight_clear;
        println!(
            "[lab-close-suspend] victim={victim} tab_gone={tab_gone} row_gone={row_gone} \
             page_gone={page_gone} snap_gone={snap_gone} in_flight_clear={in_flight_clear} \
             SUMMARY: {}",
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}
