// 7.7 regression lab: a background tab that keeps reloading must still be
// suspended by the idle scheduler.
//
// The bug (fixed in 7.7): every load-changed Committed/Finished called
// touch_focus(), so a background page that navigated/reloaded on its own kept
// pushing its idle deadline forward and never suspended — the "shared browser
// keeps growing while idle" failure mode.
//
// Run: scripts/lab_idle.sh (serves a page that reloads every 1.5 s).
use std::rc::Rc;
use std::time::Duration;

use webkit2gtk::glib;

use crate::app::BrowserApp;
use crate::scheduler::TabState;

pub fn run(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        // Let the first tab finish its initial load and the resume gate arm.
        glib::timeout_future(Duration::from_secs(3)).await;
        let ids = app2.tab_ids();
        if ids.len() < 2 {
            println!("[lab-idle] need 2 tabs SUMMARY: FAIL");
            gtk::main_quit();
            return;
        }
        let watched = ids[0];
        // Focusing tab 2 is exactly what a click does: switch_page -> resume.
        app2.focus_tab(ids[1]);
        glib::timeout_future(Duration::from_secs(20)).await;
        let state = app2.tabs.borrow().get(&watched).map(|t| t.state);
        let ok = state == Some(TabState::Sus);
        println!(
            "[lab-idle] background auto-reload tab {watched} state={state:?} SUMMARY: {}",
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}
