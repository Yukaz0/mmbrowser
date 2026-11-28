// --lab-split: toggle split view repeatedly over live, loaded heavy pages,
// moving focus into the split pane (fires window set-focus) between toggles.
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::glib;

use crate::app::BrowserApp;

const ROUNDS: usize = 10;

pub fn run(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        let urls = [
            "https://www.youtube.com",
            "https://github.com/login",
            "https://www.google.com",
        ];
        for u in urls {
            app2.open_tab(u);
        }
        glib::timeout_future(Duration::from_secs(8)).await;
        app2.focus_tab(app2.tab_ids()[0]);
        let ms = |n| glib::timeout_future(Duration::from_millis(n));
        for _ in 0..ROUNDS {
            crate::split::toggle(&app2);
            ms(1500).await;
            let sid = *app2.split.id.borrow();
            let view = sid.and_then(|id| app2.tabs.borrow().get(&id).and_then(|t| t.view.clone()));
            if let Some(v) = view {
                v.grab_focus();
            }
            ms(1500).await;
            crate::split::toggle(&app2);
            ms(500).await;
        }
        // Close the split tab, then switch workspace once.
        crate::split::toggle(&app2);
        ms(1500).await;
        let sid = *app2.split.id.borrow();
        if let Some(id) = sid {
            app2.close_tab(id);
        }
        ms(1500).await;
        let cur = app2.sidebar.ws.state.current.get();
        let other = app2.store.borrow_mut().workspace_add("Lab").unwrap_or(1);
        crate::sidebar::switch_workspace(&app2, if cur == other { 1 } else { other });
        ms(1500).await;
        println!(
            "[lab-split] rounds={ROUNDS} tabs={} SUMMARY: PASS",
            app2.tabs.borrow().len()
        );
        gtk::main_quit();
    });
}
