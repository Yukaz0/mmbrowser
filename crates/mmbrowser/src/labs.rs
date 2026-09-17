use gtk::prelude::*;
use std::rc::Rc;
use std::time::Duration;
use webkit2gtk::glib;

use crate::adblock::Adblock;
use crate::app::{self, BrowserApp, KeyAction};
use crate::util;

fn sleep(secs: u64) -> impl std::future::Future<Output = ()> {
    glib::timeout_future(Duration::from_secs(secs))
}

pub fn run_if_requested(app: &Rc<BrowserApp>, adblock: &Rc<Adblock>) -> bool {
    if util::flag("--lab-resume") {
        run_lab_resume(app);
    } else if util::flag("--lab-urlbar") {
        run_lab_urlbar(app);
    } else if util::flag("--lab-keys") {
        run_lab_keys(app);
    } else if util::flag("--lab-zoom") {
        run_lab_zoom(app);
    } else if util::flag("--lab-10tab") {
        run_lab_10tab(app);
    } else if util::flag("--lab-close-middle") {
        run_lab_close_middle(app);
    } else if util::flag("--lab-adblock") {
        run_lab_adblock(app, adblock);
    } else {
        return false;
    }
    true
}

fn run_lab_resume(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        let ids = app2.tab_ids();
        if ids.len() < 2 {
            println!("[lab-resume] need at least 2 tabs: FAIL");
            gtk::main_quit();
            return;
        }
        let (a, b) = (ids[0], ids[1]);
        sleep(6).await;
        app2.eval_probe(
            a,
            "window.scrollTo(0,1500); String(window.scrollY)",
            "A.set-scroll",
        )
        .await;
        app2.focus_tab(b);
        sleep(18).await;
        app2.eval_probe(a, "String(window.scrollY)", "A.suspended-check")
            .await;
        app2.focus_tab(a);
        sleep(10).await;
        let final_y = app2
            .eval_probe_value(a, "String(window.scrollY)")
            .await
            .unwrap_or_default();
        let ok = final_y.parse::<i32>().map(|y| y > 1000).unwrap_or(false);
        println!(
            "[lab-resume] scroll_y={final_y} SUMMARY: {}",
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}

fn run_lab_urlbar(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        sleep(4).await;
        let ids = app2.tab_ids();
        if ids.is_empty() {
            println!("[lab-urlbar] no tabs: FAIL");
            gtk::main_quit();
            return;
        }
        app2.url_bar.set_text("en.wikipedia.org/wiki/WebKit");
        app2.commit_url_bar();
        sleep(10).await;
        let uri = app2
            .eval_probe_value(ids[0], "window.location.href")
            .await
            .unwrap_or_default();
        let ok = uri.contains("wikipedia.org");
        println!(
            "[lab-urlbar] uri={uri} SUMMARY: {}",
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}

fn run_lab_keys(app: &Rc<BrowserApp>) {
    use gtk::gdk::keys::constants::{l, t, w, Escape, Tab, _3};
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        sleep(2).await;
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK.bits();
        let alt = gtk::gdk::ModifierType::MOD1_MASK.bits();
        let mut pass = true;
        let mut check = |n: &str, ok: bool| {
            println!("[lab-keys] {n}: {}", if ok { "PASS" } else { "FAIL" });
            if !ok {
                pass = false;
            }
        };
        let act = |k: u32, m: u32| {
            app2.handle_key_action(app::map_key(k, m).expect("key must map"));
        };
        let n0 = app2.tab_ids().len();
        act(*t, ctrl);
        sleep(1).await;
        act(*t, ctrl);
        sleep(1).await;
        check("ctrl+t x2 adds 2 tabs", app2.tab_ids().len() == n0 + 2);
        act(*Tab, ctrl);
        sleep(1).await;
        check(
            "ctrl+tab wraps to page 0",
            app2.current_page_num() == Some(0),
        );
        act(*_3, alt);
        sleep(1).await;
        check("alt+3 focuses page 2", app2.current_page_num() == Some(2));
        let n1 = app2.tab_ids().len();
        act(*w, ctrl);
        sleep(1).await;
        check("ctrl+w closes tab", app2.tab_ids().len() == n1 - 1);
        act(*l, ctrl);
        sleep(1).await;
        check(
            "ctrl+l shows url bar",
            gtk::prelude::WidgetExt::is_visible(&app2.url_bar),
        );
        act(*Escape, 0);
        sleep(1).await;
        check(
            "escape hides url bar",
            !gtk::prelude::WidgetExt::is_visible(&app2.url_bar),
        );
        println!("[lab-keys] SUMMARY: {}", if pass { "PASS" } else { "FAIL" });
        gtk::main_quit();
    });
}

fn run_lab_adblock(app: &Rc<BrowserApp>, adblock: &Rc<Adblock>) {
    let app2 = Rc::clone(app);
    let ab = Rc::clone(adblock);
    glib::MainContext::default().spawn_local(async move {
        for _ in 0..30 {
            if ab.is_ready() {
                break;
            }
            sleep(1).await;
        }
        if !ab.is_ready() {
            println!("[lab-adblock] filters never became ready: FAIL");
            gtk::main_quit();
            return;
        }
        sleep(2).await;
        let ids = app2.tab_ids();
        for id in ids.iter() {
            app2.reload_tab(*id);
        }
        sleep(4).await;
        let mut pass = true;
        for (i, id) in ids.iter().enumerate() {
            let p_ok = app2
                .eval_probe_value(*id, "String(window.__pageError || 'ok')")
                .await
                .unwrap_or_default();
            let b_ok = app2
                .eval_probe_value(*id, "String(window.__loaded || 'never')")
                .await
                .unwrap_or_default();
            let ok = b_ok == "never" && p_ok == "ok";
            println!(
                "[lab-adblock] tab{i}: page={p_ok} script={b_ok} {}",
                if ok { "PASS" } else { "FAIL" }
            );
            pass &= ok;
        }
        println!(
            "[lab-adblock] SUMMARY: {}",
            if pass { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}

fn run_lab_zoom(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        sleep(2).await;
        let ids = app2.tab_ids();
        if let Some(&id) = ids.first() {
            app2.focus_tab(id);
            sleep(1).await;
            app2.handle_key_action(KeyAction::Zoom(1));
            sleep(1).await;
            let z1 = app2.store.borrow().get(id).map(|r| r.zoom).unwrap_or(0.0);
            let pass = (z1 - 1.1).abs() < 0.05 || z1 > 1.0;
            println!(
                "[lab-zoom] zoom in: level={z1:.2} SUMMARY: {}",
                if pass { "PASS" } else { "FAIL" }
            );
        } else {
            println!("[lab-zoom] SUMMARY: FAIL");
        }
        gtk::main_quit();
    });
}

fn run_lab_10tab(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        sleep(6).await;
        let total = app2.tab_ids().len();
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

fn run_lab_close_middle(app: &Rc<BrowserApp>) {
    let app2 = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        sleep(3).await;
        let initial_ids = app2.tab_ids();
        if initial_ids.len() >= 3 {
            let mid_id = initial_ids[1];
            app2.close_tab(mid_id);
            sleep(2).await;
            let remaining = app2.tab_ids();
            let ok = remaining.len() == initial_ids.len() - 1 && !remaining.contains(&mid_id);
            println!(
                "[lab-close-middle] remaining={} SUMMARY: {}",
                remaining.len(),
                if ok { "PASS" } else { "FAIL" }
            );
        } else {
            println!("[lab-close-middle] need >=3 tabs SUMMARY: FAIL");
        }
        gtk::main_quit();
    });
}
