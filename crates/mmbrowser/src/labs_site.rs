// --lab-site-zoom (9.12) and --lab-view-source (9.13). Each spawns scripts/fixture_server.py
// and opens its own tabs. Run with temp XDG_* dirs and `--url about:blank`, never the real
// profile. 127.0.0.1 and localhost are two different hosts for the zoom store.
use std::rc::Rc;

use gtk::prelude::*;
use webkit2gtk::{WebView, WebViewExt, glib};

use crate::app::{BrowserApp, KeyAction};
use crate::labs_crash::{js, ms, report, spawn_fixture, wait};

fn view_of(app: &BrowserApp, id: i64) -> Option<WebView> {
    app.tabs.borrow().get(&id).and_then(|t| t.view.clone())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn title_is(v: &WebView, t: &str) -> bool {
    v.title().is_some_and(|x| x == t) && !v.is_loading()
}

fn site_zoom_row(host: &str) -> Option<f64> {
    // A separate connection, as a restarted process would see the profile.
    let db = crate::app::resolve_data_dir().join("state.db");
    crate::store::Store::open(&db).ok()?.site_zoom_get(host)
}

async fn site_zoom(app: Rc<BrowserApp>) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-site-zoom", &[("fixture-server", false)]);
    };
    let (a, b) = (
        format!("http://127.0.0.1:{}", srv.1),
        format!("http://localhost:{}", srv.1),
    );
    let ids = [
        app.open_tab(&format!("{a}/t1.html")),
        app.open_tab(&format!("{a}/t2.html")),
        app.open_tab(&format!("{b}/t1.html")),
    ];
    let vs: Vec<WebView> = ids.iter().filter_map(|i| view_of(&app, *i)).collect();
    if vs.len() != 3 {
        return report("lab-site-zoom", &[("three-views", false)]);
    }
    let mut c: Vec<(&str, bool)> = Vec::new();
    c.push((
        "pages-loaded",
        wait(|| {
            title_is(&vs[0], "lab one")
                && title_is(&vs[1], "lab two")
                && title_is(&vs[2], "lab one")
        })
        .await,
    ));
    let btn = &app.extras.btn_zoom;
    c.push(("indicator-hidden-at-100", !btn.is_visible()));

    app.focus_tab(ids[0]);
    ms(300).await;
    app.handle_key_action(KeyAction::Zoom(1));
    c.push(("zoomed-tab", near(vs[0].zoom_level(), 1.1)));
    c.push(("same-host-sibling-follows", near(vs[1].zoom_level(), 1.1)));
    c.push(("other-host-stays-100", near(vs[2].zoom_level(), 1.0)));
    c.push((
        "row-persisted-in-db",
        site_zoom_row("127.0.0.1").is_some_and(|z| near(z, 1.1))
            && site_zoom_row("localhost").is_none(),
    ));
    c.push((
        "indicator-shows-110",
        btn.is_visible() && btn.label().is_some_and(|l| l == "110%"),
    ));

    // A tab opened later on the host gets the stored zoom on load-committed.
    let id4 = app.open_tab(&format!("{a}/long.html"));
    let v4 = view_of(&app, id4);
    c.push((
        "new-tab-applies-stored",
        match &v4 {
            Some(v) => wait(|| title_is(v, "Long Test Page") && near(v.zoom_level(), 1.1)).await,
            None => false,
        },
    ));
    // Navigating a tab across hosts swaps the zoom with the host.
    vs[2].load_uri(&format!("{a}/t2.html"));
    c.push((
        "navigate-to-zoomed-host",
        wait(|| title_is(&vs[2], "lab two") && near(vs[2].zoom_level(), 1.1)).await,
    ));
    vs[2].load_uri(&format!("{b}/t1.html"));
    c.push((
        "navigate-to-plain-host",
        wait(|| title_is(&vs[2], "lab one") && near(vs[2].zoom_level(), 1.0)).await,
    ));

    // Indicator click resets this host and deletes the row.
    app.focus_tab(ids[0]);
    ms(300).await;
    btn.clicked();
    c.push((
        "click-resets-all-tabs",
        near(vs[0].zoom_level(), 1.0)
            && near(vs[1].zoom_level(), 1.0)
            && v4.as_ref().is_some_and(|v| near(v.zoom_level(), 1.0)),
    ));
    c.push(("click-removes-row", site_zoom_row("127.0.0.1").is_none()));
    c.push(("indicator-hidden-after-reset", !btn.is_visible()));

    // Ctrl+0 path and the Settings "Zoom levels" remove path.
    app.handle_key_action(KeyAction::Zoom(1));
    app.handle_key_action(KeyAction::Zoom(1));
    c.push((
        "zoom-in-twice-125",
        near(vs[1].zoom_level(), 1.25) && site_zoom_row("127.0.0.1").is_some_and(|z| near(z, 1.25)),
    ));
    app.handle_key_action(KeyAction::Zoom(0));
    c.push((
        "ctrl0-removes-row",
        near(vs[1].zoom_level(), 1.0) && site_zoom_row("127.0.0.1").is_none(),
    ));
    app.handle_key_action(KeyAction::Zoom(-1));
    c.push((
        "zoom-out-persists",
        site_zoom_row("127.0.0.1").is_some_and(|z| near(z, 0.75)),
    ));
    crate::site_zoom::remove_host(&app, "127.0.0.1");
    c.push((
        "dialog-remove-resets",
        near(vs[0].zoom_level(), 1.0) && site_zoom_row("127.0.0.1").is_none(),
    ));
    report("lab-site-zoom", &c);
}

async fn view_source(app: Rc<BrowserApp>) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-view-source", &[("fixture-server", false)]);
    };
    let url = format!("http://127.0.0.1:{}/source.html", srv.1);
    let Some(page) = view_of(&app, app.open_tab(&url)) else {
        return report("lab-view-source", &[("page-view", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    // The page's own script runs in its tab (control for the assertions below).
    c.push(("page-script-runs", wait(|| title_is(&page, "pwned")).await));

    let before = app.tab_ids();
    app.handle_key_action(KeyAction::ViewSource);
    let new_id = {
        let mut found = None;
        for _ in 0..100 {
            found = app.tab_ids().into_iter().find(|i| !before.contains(i));
            if found.is_some() {
                break;
            }
            ms(100).await;
        }
        found
    };
    let Some(sv) = new_id.and_then(|i| view_of(&app, i)) else {
        c.push(("source-tab-opened", false));
        return report("lab-view-source", &c);
    };
    c.push(("source-tab-opened", true));
    let want = format!("Source of {url}");
    c.push((
        "title-is-source-of-url",
        wait(|| title_is(&sv, &want)).await,
    ));
    let text = js(&sv, "document.body.innerText").await;
    c.push(("has-marker", text.contains("MMB-SRC-MARKER-7f3a91")));
    c.push((
        "has-literal-script-tag",
        text.contains("<script>document.title='pwned'</script>"),
    ));
    ms(800).await;
    c.push((
        "script-did-not-run",
        sv.title().is_some_and(|t| t == want) && js(&sv, "document.scripts.length").await == "0",
    ));

    // Typed `view-source:<url>`: WebKit does not render it natively, so the URL bar routes it
    // to the same source tab as Ctrl+U.
    let known = app.tab_ids();
    crate::urlbar::navigate_focused(&app, &format!("view-source:{url}"));
    let mut typed = None;
    for _ in 0..100 {
        typed = app.tab_ids().into_iter().find(|i| !known.contains(i));
        if typed.is_some() {
            break;
        }
        ms(100).await;
    }
    let tv = typed.and_then(|i| view_of(&app, i));
    c.push(("typed-opens-tab", tv.is_some()));
    if let Some(tv) = tv {
        c.push(("typed-title", wait(|| title_is(&tv, &want)).await));
        let t = js(&tv, "document.body.innerText").await;
        c.push(("typed-shows-marker", t.contains("MMB-SRC-MARKER-7f3a91")));
        ms(500).await;
        c.push((
            "typed-script-did-not-run",
            tv.title().is_some_and(|t| t == want),
        ));
    }
    report("lab-view-source", &c);
}

async fn reader(app: Rc<BrowserApp>) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-reader", &[("fixture-server", false)]);
    };
    let base = format!("http://127.0.0.1:{}", srv.1);
    let url = format!("{base}/reader.html");
    let Some(page) = view_of(&app, app.open_tab(&url)) else {
        return report("lab-reader", &[("page-view", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    c.push(("page-script-runs", wait(|| title_is(&page, "pwned")).await));
    c.push((
        "key-maps-to-reader",
        crate::keymap::map_key(
            *gtk::gdk::keys::constants::r,
            (gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::MOD1_MASK).bits(),
        ) == Some(KeyAction::Reader),
    ));
    app.handle_key_action(KeyAction::Reader);
    c.push((
        "reader-page-shown",
        wait(|| title_is(&page, "Reader Fixture Article")).await,
    ));
    let html = js(&page, "document.documentElement.outerHTML").await;
    c.push(("has-marker", html.contains("MMB-READER-MARKER-5c1d04")));
    c.push(("no-nav-text", !html.contains("MMB-NAV-JUNK-22b8")));
    c.push((
        "title-not-pwned",
        page.title().is_some_and(|t| t != "pwned"),
    ));
    c.push(("no-onerror", !html.contains("onerror")));
    c.push((
        "no-script",
        !html.contains("<script") && js(&page, "document.scripts.length").await == "0",
    ));
    c.push((
        "image-kept",
        html.contains("<img src=\"http://127.0.0.1:1/x.png\""),
    ));
    app.handle_key_action(KeyAction::Reader);
    c.push((
        "toggle-restores-original",
        wait(|| title_is(&page, "pwned") && page.uri().is_some_and(|u| u == url)).await,
    ));

    let url2 = format!("{base}/noarticle.html");
    let Some(plain) = view_of(&app, app.open_tab(&url2)) else {
        c.push(("noarticle-view", false));
        return report("lab-reader", &c);
    };
    c.push((
        "noarticle-loaded",
        wait(|| title_is(&plain, "no article")).await,
    ));
    app.handle_key_action(KeyAction::Reader);
    c.push((
        "noarticle-notice",
        wait(|| {
            app.url_entry
                .tooltip_text()
                .is_some_and(|t| t.contains("No readable article"))
        })
        .await,
    ));
    ms(500).await;
    c.push((
        "noarticle-page-untouched",
        plain.uri().is_some_and(|u| u == url2) && title_is(&plain, "no article"),
    ));
    report("lab-reader", &c);
}

/// Poll until `html`'s computed filter is (not) "none"; `""` (eval failed) never counts.
async fn dark_is(v: &WebView, on: bool) -> bool {
    for _ in 0..50 {
        let f = js(v, "getComputedStyle(document.documentElement).filter").await;
        if !f.is_empty() && (f != "none") == on {
            return true;
        }
        ms(100).await;
    }
    false
}

async fn dark(app: Rc<BrowserApp>) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-dark", &[("fixture-server", false)]);
    };
    let (a, b) = (
        format!("http://127.0.0.1:{}/light.html", srv.1),
        format!("http://localhost:{}/light.html", srv.1),
    );
    let ids = [
        app.open_tab(&a),
        app.open_tab(&b),
        app.open_tab("about:home"),
    ];
    let vs: Vec<WebView> = ids.iter().filter_map(|i| view_of(&app, *i)).collect();
    if vs.len() != 3 {
        return report("lab-dark", &[("three-views", false)]);
    }
    let mut c: Vec<(&str, bool)> = Vec::new();
    c.push((
        "pages-loaded",
        wait(|| title_is(&vs[0], "light page") && title_is(&vs[1], "light page")).await,
    ));
    ms(500).await;
    c.push(("off-by-default", !crate::dark_mode::enabled(&app)));
    c.push(("off-no-filter", dark_is(&vs[0], false).await));
    js(&vs[0], "window.__mmbKeep=1").await;

    crate::dark_mode::set_enabled(&app, true);
    c.push(("on-applies-live", dark_is(&vs[0], true).await));
    c.push((
        "on-no-reload",
        js(&vs[0], "String(window.__mmbKeep)").await == "1",
    ));
    c.push(("other-host-too", dark_is(&vs[1], true).await));
    c.push(("home-untouched", dark_is(&vs[2], false).await));
    c.push((
        "img-reinverted",
        js(
            &vs[0],
            "document.head.insertAdjacentHTML('beforeend','<img id=i>');\
             getComputedStyle(document.getElementById('i')).filter",
        )
        .await
            != "none",
    ));

    // A navigation after enabling is darkened at load-committed.
    vs[0].load_uri(&format!("http://127.0.0.1:{}/t1.html", srv.1));
    c.push((
        "navigation-darkened",
        wait(|| title_is(&vs[0], "lab one")).await && dark_is(&vs[0], true).await,
    ));

    // Host exception via the burger action: only that host is cleared.
    app.focus_tab(ids[1]);
    ms(300).await;
    crate::dark_mode::toggle_site(&app);
    c.push(("exception-clears-host", dark_is(&vs[1], false).await));
    c.push(("exception-keeps-other-host", dark_is(&vs[0], true).await));
    c.push((
        "exception-persisted",
        crate::store::Store::open(&crate::app::resolve_data_dir().join("state.db"))
            .is_ok_and(|s| s.dark_excepted("localhost") && !s.dark_excepted("127.0.0.1")),
    ));

    crate::dark_mode::set_enabled(&app, false);
    c.push(("off-clears-live", dark_is(&vs[0], false).await));
    c.push((
        "off-no-reload",
        js(&vs[1], "String(document.title)").await == "light page",
    ));
    // Removing the exception while off must not darken anything.
    crate::dark_mode::toggle_site(&app);
    ms(500).await;
    c.push(("off-stays-clear", dark_is(&vs[1], false).await));
    report("lab-dark", &c);
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(2500).await;
        if crate::util::flag("--lab-site-zoom") {
            site_zoom(app).await;
        } else if crate::util::flag("--lab-reader") {
            reader(app).await;
        } else if crate::util::flag("--lab-dark") {
            dark(app).await;
        } else {
            view_source(app).await;
        }
    });
}
