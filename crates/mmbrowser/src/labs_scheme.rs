// --lab-scheme-guard (10.12 + 10.13). Drives the first live view against scripts/fixture_server.py.
// mailto/tel launches are stubbed in lab mode (scheme_guard::handoff), nothing real opens.
// Run with temp XDG_* dirs, never the real profile.
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;

use gtk::prelude::EntryExt;
use webkit2gtk::{WebView, WebViewExt, glib};

use crate::app::BrowserApp;
use crate::labs_crash::{js, ms, report, spawn_fixture, wait};
use crate::scheme_guard::{BLOCKED, HANDOFFS, IGNORED};

fn uri(v: &WebView) -> String {
    v.uri().map(|u| u.to_string()).unwrap_or_default()
}

/// 10.38: a sign-in window on another site answers the page that opened it, then closes itself.
async fn popups(app: &Rc<BrowserApp>, v: &WebView, c: &mut Vec<(&str, bool)>) {
    let (tabs, focused) = (app.tab_ids().len(), *app.focused.borrow());
    for (blank, names) in [
        (
            false,
            ["popup-opens", "popup-answers", "popup-closes-itself"],
        ),
        (
            true,
            ["blank-opens", "blank-answers", "blank-closes-itself"],
        ),
    ] {
        js(v, &format!("got = []; login({blank})")).await;
        c.push((names[0], wait(|| app.tab_ids().len() == tabs + 1).await));
        ms(1000).await;
        if !blank {
            let kept = app
                .collect_tab_metas()
                .iter()
                .filter(|m| m.keep_alive)
                .count();
            c.push(("popup-and-opener-stay-awake", kept == 2));
            let own = app
                .tabs
                .borrow()
                .values()
                .filter_map(|t| t.view.clone())
                .all(|w| &w == v || w.user_content_manager() != v.user_content_manager());
            c.push(("popup-has-own-scripts", own));
        }
        ms(1500).await;
        let from = js(v, "got.join()").await;
        c.push((names[1], from.starts_with("http://localhost:")));
        c.push((
            names[2],
            wait(|| app.tab_ids().len() == tabs && *app.focused.borrow() == focused).await,
        ));
    }
    let kept = app.collect_tab_metas().iter().any(|m| m.keep_alive);
    c.push(("sleep-allowed-again", !kept));
}

async fn scheme(app: Rc<BrowserApp>, v: WebView) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-scheme-guard", &[("fixture-server", false)]);
    };
    let base = format!("http://127.0.0.1:{}", srv.1);
    let mut c: Vec<(&str, bool)> = Vec::new();
    v.load_uri(&format!("{base}/scheme.html"));
    c.push((
        "page-loaded",
        wait(|| v.title().is_some_and(|t| t == "scheme")).await,
    ));
    let page = uri(&v);
    let tabs = app.tab_ids().len();

    // 10.12: a page cannot open file:/data:/intent-to-file in a new tab ...
    let b0 = BLOCKED.load(Relaxed);
    crate::scheme_guard::open_from_page(&app, "file:///etc/passwd");
    crate::scheme_guard::open_from_page(&app, "data:text/html,<title>pwned</title>");
    crate::scheme_guard::open_from_page(&app, "javascript:alert(1)");
    crate::scheme_guard::open_from_page(&app, "view-source:http://example.test/");
    c.push((
        "new-tab-file-data-js-blocked",
        BLOCKED.load(Relaxed) == b0 + 4 && app.tab_ids().len() == tabs,
    ));
    let intent = crate::sanitize::resolve_intent_url("intent://etc/passwd#Intent;scheme=file;end");
    c.push((
        "intent-scheme-file-not-file",
        intent.is_some_and(|u| !u.starts_with("file:")),
    ));
    // ... and the real page-driven paths end up with no extra tab and no file: view.
    js(&v, "openFile()").await;
    js(&v, "document.getElementById('a_file').click()").await;
    ms(1000).await;
    c.push((
        "page-window-open-and-blank-link-no-tab",
        app.tab_ids().len() == tabs
            && app
                .tabs
                .borrow()
                .values()
                .all(|t| t.view.as_ref().is_none_or(|w| !uri(w).starts_with("file:"))),
    ));
    // Positive control: an http page-initiated open still works.
    crate::scheme_guard::open_from_page(&app, &format!("{base}/"));
    c.push(("new-tab-http-allowed", app.tab_ids().len() == tabs + 1));
    if let Some(id) = app.tab_ids().last().copied() {
        app.close_tab(id);
    }

    popups(&app, &v, &mut c).await;

    // 10.12: top-level navigation of the page to data: is stopped.
    js(&v, "gotoData()").await;
    ms(1200).await;
    c.push((
        "toplevel-data-nav-blocked",
        uri(&v) == page && v.title().is_some_and(|t| t == "scheme"),
    ));

    js(&v, "gotoFile()").await;
    ms(1200).await;
    c.push(("toplevel-file-nav-blocked", uri(&v) == page));

    // 10.13: script-driven mailto: (no gesture) must not hand off.
    let (h0, i0) = (HANDOFFS.load(Relaxed), IGNORED.load(Relaxed));
    js(&v, "mailLater(1500)").await;
    ms(2800).await;
    c.push((
        "mailto-no-gesture-ignored",
        HANDOFFS.load(Relaxed) == h0 && IGNORED.load(Relaxed) > i0,
    ));

    // 10.13: a gesture-driven click reaches the handoff (stubbed), a second one is rate limited.
    let g0 = HANDOFFS.load(Relaxed);
    js(&v, "document.getElementById('a_mail').click()").await;
    ms(500).await;
    c.push((
        "mailto-gesture-handed-off",
        HANDOFFS.load(Relaxed) == g0 + 1,
    ));
    js(&v, "document.getElementById('a_tel').click()").await;
    ms(500).await;
    c.push((
        "second-handoff-rate-limited",
        HANDOFFS.load(Relaxed) == g0 + 1,
    ));
    ms(3200).await;
    js(&v, "document.getElementById('a_attach').click()").await;
    ms(500).await;
    c.push(("attach-param-rejected", HANDOFFS.load(Relaxed) == g0 + 1));
    js(&v, "document.getElementById('a_tel').click()").await;
    ms(500).await;
    c.push(("tel-uppercase-after-gap", HANDOFFS.load(Relaxed) == g0 + 2));

    // The user typing file:// in the URL bar still works from an http page.
    let dir = std::env::temp_dir().join(format!("mmb-scheme-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let f = dir.join("local.html");
    let wrote = std::fs::write(&f, "<title>local file</title><p>hi</p>").is_ok();
    app.url_entry.set_text(&format!("file://{}", f.display()));
    app.commit_header_url();
    c.push((
        "urlbar-file-loads",
        wrote && wait(|| v.title().is_some_and(|t| t == "local file")).await,
    ));
    c.push(("urlbar-file-uri", uri(&v).starts_with("file://")));
    let _ = std::fs::remove_dir_all(&dir);
    report("lab-scheme-guard", &c);
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(2500).await;
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        match view {
            Some(v) => scheme(app, v).await,
            None => report("lab-scheme-guard", &[("live-view", false)]),
        }
    });
}
