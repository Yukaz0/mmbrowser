// --lab-private (10.4): opens private tabs against scripts/fixture_server.py and verifies
// ephemeral context isolation, zero SQLite/history/zoom/persistent-cookie leaks, and full wipe
// when the last private tab closes.
use std::rc::Rc;

use webkit2gtk::{glib, SettingsExt, WebContextExt, WebView, WebViewExt, WebsiteDataManagerExt};

use crate::app::BrowserApp;
use crate::labs_crash::{js, ms, report, spawn_fixture, wait};
use crate::private;

fn title_is(v: &WebView, t: &str) -> bool {
    v.title().is_some_and(|x| x == t)
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(1000).await;
        let Some(srv) = spawn_fixture(None) else {
            return report("lab-private", &[("fixture-server", false)]);
        };
        let mut c: Vec<(&str, bool)> = Vec::new();
        let db_tabs_before = app.store.borrow().all().map(|r| r.len()).unwrap_or(0);
        c.push(("no-ctx-initially", !private::has_active_context()));

        let data_url = format!("http://127.0.0.1:{}/data.html", srv.1);
        let pid = private::open_private_tab(&app, &data_url);
        c.push(("private-id-negative", private::is_private_id(pid)));
        c.push(("ctx-created", private::has_active_context()));

        let Some(v) = app.tabs.borrow().get(&pid).and_then(|t| t.view.clone()) else {
            return report("lab-private", &[("private-view", false)]);
        };
        let is_eph = v.is_ephemeral()
            && v.context().is_some_and(|ctx| {
                ctx.is_ephemeral() && ctx.website_data_manager().is_some_and(|m| m.is_ephemeral())
            });
        c.push(("view-and-ctx-ephemeral", is_eph));
        c.push(("page-loaded", wait(|| title_is(&v, "data")).await));

        let ls = js(&v, "localStorage.getItem('mmb') + '|' + document.cookie").await;
        c.push(("private-sets-own-data", ls == "1|mmb=1"));

        let db_tabs_after = app.store.borrow().all().map(|r| r.len()).unwrap_or(0);
        c.push((
            "no-session-db-row",
            db_tabs_after == db_tabs_before && app.store.borrow().get(pid).is_err(),
        ));
        let hist_leak = app
            .store
            .borrow()
            .recent_history(50)
            .unwrap_or_default()
            .iter()
            .any(|(u, _)| u.contains("/data.html"));
        c.push(("no-history-written", !hist_leak));

        let persist_leak = crate::clear_data::list_sites()
            .await
            .iter()
            .any(|d| d.name().is_some_and(|n| n.contains("127.0.0.1")));
        c.push(("no-persistent-site-data", !persist_leak));

        crate::site_zoom::zoom_step(&app, 1);
        c.push((
            "zoom-in-mem-not-db",
            v.zoom_level() > 1.0 && app.store.borrow().site_zoom_get("127.0.0.1").is_none(),
        ));
        crate::site_js::toggle_site(&app);
        c.push((
            "js-toggle-in-mem-not-db",
            WebViewExt::settings(&v).is_some_and(|s| !s.enables_javascript())
                && !app.store.borrow().js_blocked("127.0.0.1"),
        ));

        let root_url = format!("http://127.0.0.1:{}/", srv.1);
        let pid2 = private::open_private_tab(&app, &root_url);
        app.close_tab(pid);
        c.push(("ctx-kept-while-one-open", private::has_active_context()));
        app.close_tab(pid2);
        c.push(("ctx-wiped-on-last-close", !private::has_active_context()));
        ms(300).await;

        let pid3 = private::open_private_tab(&app, &root_url);
        let v3 = app.tabs.borrow().get(&pid3).and_then(|t| t.view.clone());
        let (clean, js_reset) = if let Some(v3) = v3 {
            let _ = wait(|| v3.uri().is_some_and(|u| u.contains("127.0.0.1")) && !v3.is_loading())
                .await;
            ms(300).await;
            let data_ok = js(
                &v3,
                "String(localStorage.getItem('mmb')) + '|' + document.cookie",
            )
            .await
                == "null|";
            let js_ok = WebViewExt::settings(&v3).is_some_and(|s| s.enables_javascript());
            (data_ok, js_ok)
        } else {
            (false, false)
        };
        c.push(("new-private-session-clean", clean));
        c.push(("private-js-cleared-on-wipe", js_reset));
        app.close_tab(pid3);
        c.push(("final-ctx-wiped", !private::has_active_context()));

        report("lab-private", &c);
    });
}
