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

fn pass_str(ok: bool) -> &'static str {
    if ok {
        "PASS"
    } else {
        "FAIL"
    }
}

pub fn run_if_requested(app: &Rc<BrowserApp>, adblock: &Rc<Adblock>) -> bool {
    let flag = [
        ("--lab-resume", 1),
        ("--lab-urlbar", 2),
        ("--lab-keys", 3),
        ("--lab-zoom", 4),
        ("--lab-10tab", 5),
        ("--lab-close-middle", 6),
        ("--lab-adblock", 7),
    ]
    .into_iter()
    .find(|(f, _)| util::flag(f))
    .map(|(_, id)| id);

    match flag {
        Some(1) => run_lab_resume(app),
        Some(2) => run_lab_urlbar(app),
        Some(3) => run_lab_keys(app),
        Some(4) => run_lab_zoom(app),
        Some(5) => run_lab_10tab(app),
        Some(6) => run_lab_close_middle(app),
        Some(7) => run_lab_adblock(app, adblock),
        _ => return false,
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
        sleep(2).await;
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
        println!("[lab-resume] scroll_y={final_y} SUMMARY: {}", pass_str(ok));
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
        println!("[lab-urlbar] uri={uri} SUMMARY: {}", pass_str(ok));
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
        let act = |k: u32, m: u32| {
            app2.handle_key_action(app::map_key(k, m).expect("key must map"));
        };
        let n0 = app2.tab_ids().len();
        act(*t, ctrl);
        sleep(1).await;
        act(*t, ctrl);
        sleep(1).await;
        let ok1 = app2.tab_ids().len() == n0 + 2;
        println!("[lab-keys] ctrl+t x2: {}", pass_str(ok1));
        pass &= ok1;
        act(*Tab, ctrl);
        sleep(1).await;
        let ok2 = app2.current_page_num() == Some(0);
        println!("[lab-keys] ctrl+tab: {}", pass_str(ok2));
        pass &= ok2;
        act(*_3, alt);
        sleep(1).await;
        let ok3 = app2.current_page_num() == Some(2);
        println!("[lab-keys] alt+3: {}", pass_str(ok3));
        pass &= ok3;
        let n1 = app2.tab_ids().len();
        act(*w, ctrl);
        sleep(1).await;
        let ok4 = app2.tab_ids().len() == n1 - 1;
        println!("[lab-keys] ctrl+w: {}", pass_str(ok4));
        pass &= ok4;
        act(*l, ctrl);
        sleep(1).await;
        act(*Escape, 0);
        sleep(1).await;
        let ok5 = !gtk::prelude::WidgetExt::is_visible(&app2.url_bar);
        println!("[lab-keys] esc urlbar: {}", pass_str(ok5));
        pass &= ok5;
        println!("[lab-keys] SUMMARY: {}", pass_str(pass));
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
        let is_control = std::env::var("MM_LAB_BLOCK").as_deref() == Ok("none");
        let expected = if is_control { "loaded" } else { "never" };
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
            let ok = b_ok == expected && p_ok == "ok";
            println!(
                "[lab-adblock] tab{i}: page={p_ok} script={b_ok} expected={expected} {}",
                pass_str(ok)
            );
            pass &= ok;
        }
        println!("[lab-adblock] SUMMARY: {}", pass_str(pass));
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
                pass_str(pass)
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
            pass_str(ok)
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
                pass_str(ok)
            );
        } else {
            println!("[lab-close-middle] need >=3 tabs SUMMARY: FAIL");
        }
        gtk::main_quit();
    });
}
