// --lab-clear-data (9.8) and --lab-https-only (9.9). Each spawns scripts/fixture_server.py
// (plain http) and drives the first live view. Run with temp XDG_* dirs, never the real profile.
use std::rc::Rc;

use gtk::prelude::*;
use webkit2gtk::{glib, SettingsExt, WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::clear_data::{self, Range};
use crate::labs_crash::{js, ms, report, spawn_fixture, wait};

fn title_is(v: &WebView, t: &str) -> bool {
    v.title().is_some_and(|x| x == t)
}

fn uri(v: &WebView) -> String {
    v.uri().map(|u| u.to_string()).unwrap_or_default()
}

async fn has_site(host: &str) -> bool {
    clear_data::list_sites()
        .await
        .iter()
        .any(|d| d.name().is_some_and(|n| n.contains(host)))
}

async fn clear_data(app: Rc<BrowserApp>, v: WebView) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-clear-data", &[("fixture-server", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    c.push((
        "real-persistent-manager",
        clear_data::manager().is_some_and(|m| !webkit2gtk::WebsiteDataManagerExt::is_ephemeral(&m)),
    ));
    v.load_uri(&format!("http://127.0.0.1:{}/data.html", srv.1));
    c.push(("page-loaded", wait(|| title_is(&v, "data")).await));
    let ls = || js(&v, "localStorage.getItem('mmb') + '|' + document.cookie");
    c.push(("cookie+storage-set", ls().await == "1|mmb=1"));
    let mut listed = false;
    for _ in 0..50 {
        listed = has_site("127.0.0.1").await;
        if listed {
            break;
        }
        ms(100).await;
    }
    c.push(("fetch-lists-origin", listed));

    let now = crate::ui::now_ms();
    {
        let mut s = app.store.borrow_mut();
        s.bookmark_add("http://keep.test/", "keep", now).ok();
        s.perm_set("http://keep.test", "camera", true).ok();
        s.record_history("http://old.test/", Some("old"), now - 2 * 86_400_000)
            .ok();
        s.record_history("http://new.test/", Some("new"), now).ok();
    }

    c.push((
        "clear-cookies-ok",
        clear_data::clear_web(webkit2gtk::WebsiteDataTypes::COOKIES, Range::All)
            .await
            .is_ok(),
    ));
    let mut gone = false;
    for _ in 0..30 {
        gone = ls().await == "1|";
        if gone {
            break;
        }
        ms(100).await;
    }
    c.push(("cookie-gone-storage-kept", gone));
    c.push((
        "bookmark-and-permission-kept",
        app.store.borrow().bookmark_exists("http://keep.test/")
            && app.store.borrow().perm_get("http://keep.test", "camera") == Some(true),
    ));

    // History range: "last 24 h" drops the new row only.
    let hist = |s: &BrowserApp| {
        let rows = s.store.borrow().recent_history(50).unwrap_or_default();
        (
            rows.iter().any(|r| r.0 == "http://old.test/"),
            rows.iter().any(|r| r.0 == "http://new.test/"),
        )
    };
    c.push((
        "history-last-24h",
        clear_data::clear_picked(&app, false, false, true, Range::Day)
            .await
            .is_ok()
            && hist(&app) == (true, false),
    ));

    let target = clear_data::list_sites()
        .await
        .into_iter()
        .find(|d| d.name().is_some_and(|n| n.contains("127.0.0.1")));
    c.push(("site-still-listed", target.is_some()));
    if let Some(d) = target {
        c.push(("remove-site-ok", clear_data::remove_site(&d).await.is_ok()));
    }
    let mut removed = false;
    for _ in 0..30 {
        removed = !has_site("127.0.0.1").await;
        if removed {
            break;
        }
        ms(100).await;
    }
    c.push(("site-removed", removed));
    c.push((
        "still-kept-after-remove",
        app.store.borrow().bookmark_exists("http://keep.test/")
            && app.store.borrow().perm_get("http://keep.test", "camera") == Some(true),
    ));

    // 10.7b: per-site JS toggle off -> reload /data.html writes no storage/cookie -> toggle back on.
    let js_off = crate::site_js::toggle_site(&app);
    c.push(("js-toggle-off", js_off == Some(("127.0.0.1".into(), false))));
    c.push((
        "js-setting-disabled",
        WebViewExt::settings(&v).is_some_and(|s| !s.enables_javascript())
            && crate::site_js::active_state_label(&app) == "Off",
    ));
    ms(1200).await;
    c.push(("js-blocked-no-site-data", !has_site("127.0.0.1").await));

    let js_on = crate::site_js::toggle_site(&app);
    c.push(("js-toggle-on", js_on == Some(("127.0.0.1".into(), true))));
    let mut restored = false;
    for _ in 0..50 {
        restored = has_site("127.0.0.1").await;
        if restored {
            break;
        }
        ms(100).await;
    }
    c.push(("js-reenabled-sets-data", restored));

    // 10.7a: clear on exit wipes history and web site data synchronously.
    use crate::clear_on_exit as coe;
    coe::set_flag(&app, coe::KEY_SITE, true);
    coe::set_flag(&app, coe::KEY_HISTORY, true);
    coe::run(&app);
    c.push((
        "exit-clear-history",
        app.store
            .borrow()
            .recent_history(50)
            .unwrap_or_default()
            .is_empty(),
    ));
    c.push(("exit-clear-site", !has_site("127.0.0.1").await));
    coe::set_flag(&app, coe::KEY_SITE, false);
    coe::set_flag(&app, coe::KEY_HISTORY, false);
    report("lab-clear-data", &c);
}

async fn https_only(app: Rc<BrowserApp>, v: WebView) {
    crate::https_only::lab_loopback_is_remote();
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-https-only", &[("fixture-server", false)]);
    };
    let base = format!("http://127.0.0.1:{}", srv.1);
    let go = |p: &str| {
        app.url_entry.set_text(&format!("{base}{p}"));
        app.commit_header_url();
    };
    let mut c: Vec<(&str, bool)> = Vec::new();

    crate::https_only::set_enabled(&app, false);
    go("/");
    c.push((
        "off-http-loads-directly",
        wait(|| title_is(&v, "Root")).await && uri(&v).starts_with("http://"),
    ));

    crate::https_only::set_enabled(&app, true);
    // Link/redirect path: a raw load bypasses the entry-point rewrite, so the
    // load-changed backstop must catch it.
    v.load_uri(&format!("{base}/long.html"));
    c.push((
        "backstop-interstitial",
        wait(|| title_is(&v, "mmb-https-only")).await,
    ));
    v.load_uri("about:blank");
    ms(500).await;
    go("/long.html");
    c.push((
        "interstitial-shown",
        wait(|| title_is(&v, "mmb-https-only")).await,
    ));
    let body = js(&v, "document.body.innerText").await;
    eprintln!("[lab-https-only] page text: {}", body.replace('\n', " | "));
    c.push((
        "says-no-secure-connection",
        body.contains("This site doesn't support a secure connection"),
    ));
    c.push(("continue-label", body.contains("Continue to HTTP site")));
    let href = js(&v, "document.getElementById('proceed').href").await;
    c.push((
        "has-token-link",
        href.starts_with("mmbrowser-tls://proceed/"),
    ));
    // 10.14: opaque base URI, not the failing origin.
    c.push((
        "opaque-base-uri",
        uri(&v) == crate::sanitize::INTERSTITIAL_BASE_URI
            && !js(&v, "location.origin").await.contains("127.0.0.1"),
    ));
    v.load_uri("mmbrowser-tls://proceed/00000000000000000000000000000000/127.0.0.1");
    ms(1000).await;
    c.push(("forged-token-ignored", title_is(&v, "mmb-https-only")));
    c.push(("content-not-loaded", !body.contains("Section 1")));
    // 10.14: bound to the view that showed it; expires; a new interstitial gets a new token.
    let other = crate::web_ctx::new_view();
    let refused = crate::crash_tls::try_proceed(&other, &href);
    ms(500).await;
    c.push(("wrong-view-ignored", refused && other.uri().is_none()));
    crate::crash_tls::lab_age_tokens();
    v.load_uri(&href);
    ms(1000).await;
    c.push(("expired-token-ignored", title_is(&v, "mmb-https-only")));
    v.load_uri("about:blank");
    ms(300).await;
    go("/long.html");
    c.push((
        "fresh-interstitial",
        wait(|| {
            title_is(&v, "mmb-https-only") && uri(&v) == crate::sanitize::INTERSTITIAL_BASE_URI
        })
        .await,
    ));
    ms(500).await;
    let old = href;
    let href = js(&v, "document.getElementById('proceed').href").await;
    c.push(("fresh-token-differs", href != old && !href.is_empty()));
    v.load_uri(&href);
    c.push((
        "continue-loads-http",
        wait(|| title_is(&v, "Long Test Page")).await && uri(&v).starts_with("http://"),
    ));
    c.push(("token-single-use", {
        v.load_uri("about:blank");
        ms(300).await;
        v.load_uri(&href);
        ms(800).await;
        !title_is(&v, "Long Test Page")
    }));

    go("/t1.html");
    c.push((
        "second-nav-straight-through",
        wait(|| title_is(&v, "lab one")).await && uri(&v).starts_with("http://"),
    ));

    crate::https_only::set_enabled(&app, false);
    go("/t2.html");
    c.push((
        "off-again-direct",
        wait(|| title_is(&v, "lab two")).await && uri(&v).starts_with("http://"),
    ));
    report("lab-https-only", &c);
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(2500).await;
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        match view {
            Some(v) if crate::util::flag("--lab-clear-data") => clear_data(app, v).await,
            Some(v) => https_only(app, v).await,
            None => report("lab-privacy", &[("live-view", false)]),
        }
    });
}
