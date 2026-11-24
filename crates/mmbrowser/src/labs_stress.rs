// --lab-stress (7.6): 200 randomized lifecycle operations over a 30-tab strip,
// then structural consistency checks. Deterministic LCG so a failure is
// reproducible. This is the volume test for close-during-suspend/resume,
// split reparenting and workspace switches.
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::glib;

use crate::app::BrowserApp;

const OPS: usize = 200;

fn next(seed: &mut u64) -> u64 {
    // Numerical Recipes LCG; only reproducibility matters here.
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *seed >> 33
}

fn pick(ids: &[i64], seed: &mut u64) -> Option<i64> {
    if ids.is_empty() {
        return None;
    }
    Some(ids[(next(seed) as usize) % ids.len()])
}

fn pin_toggle(app: &Rc<BrowserApp>, id: i64) {
    let cur = app
        .store
        .borrow()
        .get(id)
        .map(|r| r.keep_alive)
        .unwrap_or(false);
    app.store.borrow_mut().set_keep_alive(id, !cur).ok();
}

pub fn run(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        let ws_list = app2.store.borrow().workspace_list().unwrap_or_default();
        let other_ws = match ws_list.iter().find(|(id, _)| *id != 1) {
            Some((id, _)) => *id,
            None => app2.store.borrow_mut().workspace_add("Stress").unwrap_or(1),
        };
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;

        for _ in 0..OPS {
            let ids = app2.tab_ids();
            match next(&mut seed) % 12 {
                0..=2 => {
                    app2.open_tab("about:home");
                }
                3..=5 => {
                    if let Some(id) = pick(&ids, &mut seed) {
                        app2.close_tab(id);
                    }
                }
                6 => crate::split::toggle(&app2),
                7 => {
                    if let Some(id) = pick(&ids, &mut seed) {
                        app2.focus_tab(id);
                    }
                }
                8 => {
                    if let Some(id) = pick(&ids, &mut seed) {
                        app2.reload_tab(id);
                    }
                }
                9 => {
                    if let Some(id) = pick(&ids, &mut seed) {
                        pin_toggle(&app2, id);
                    }
                }
                10 => {
                    let cur = app2.sidebar.ws.state.current.get();
                    let target = if cur == other_ws { 1 } else { other_ws };
                    crate::sidebar::switch_workspace(&app2, target);
                }
                _ => {
                    app2.open_tab("about:home");
                }
            }
            // Yield so spawned suspend/resume futures and the 5 s tick interleave.
            glib::timeout_future(Duration::from_millis(30)).await;
        }

        // Let the suspensions that started during the run settle (next tick is
        // at ~10 s, so this window is quiet).
        glib::timeout_future(Duration::from_secs(3)).await;

        let tabs = app2.tabs.borrow().len();
        let pages = app2.notebook.n_pages() as usize;
        let split = app2.split.id.borrow().is_some();
        let expected_pages = if split { tabs.saturating_sub(1) } else { tabs };
        let rows = app2
            .store
            .borrow()
            .all()
            .map(|r| r.len())
            .unwrap_or(usize::MAX);
        let map_len = app2.page_to_id.borrow().len();
        let map_ids_ok = {
            let tabs_borrow = app2.tabs.borrow();
            app2.page_to_id
                .borrow()
                .values()
                .all(|id| tabs_borrow.contains_key(id))
        };
        let in_flight = app2.in_flight.borrow().is_empty();
        let ok =
            pages == expected_pages && map_len == pages && rows == tabs && map_ids_ok && in_flight;
        println!(
            "[lab-stress] ops={OPS} tabs={tabs} pages={pages} split={split} rows={rows} \
             map={map_len} map_ids_ok={map_ids_ok} in_flight_clear={in_flight} SUMMARY: {}",
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}
