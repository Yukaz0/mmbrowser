// --lab-perms: drive the site-permission prompt against scripts/fixture_server.py
// (/perms.html). Run with MMB_MOCK_CAPTURE=1 and `--url http://127.0.0.1:PORT/perms.html`.
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::{glib, WebView, WebViewExt};

use crate::app::BrowserApp;

async fn ms(n: u64) {
    glib::timeout_future(Duration::from_millis(n)).await;
}

async fn wait(what: impl Fn() -> bool) -> bool {
    for _ in 0..80 {
        if what() {
            return true;
        }
        ms(100).await;
    }
    false
}

async fn title_is(v: &WebView, prefix: &str) -> bool {
    wait(|| v.title().is_some_and(|t| t.starts_with(prefix))).await
}

async fn logged(v: &WebView, entry: &str) -> bool {
    use javascriptcore::ValueExt;
    for _ in 0..80 {
        let code = format!("window.__log.includes('{entry}')");
        if let Ok(r) = v.evaluate_javascript_future(&code, None, None).await {
            if r.to_boolean() {
                return true;
            }
        }
        ms(100).await;
    }
    false
}

async fn js(v: &WebView, code: &str) {
    let _ = v.evaluate_javascript_future(code, None, None).await;
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(2500).await;
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        let Some(v) = view else {
            println!("[lab-perms] no live view SUMMARY: FAIL");
            gtk::main_quit();
            return;
        };
        let uri = v.uri().map(|u| u.to_string()).unwrap_or_default();
        let origin = crate::store_passwords::extract_origin(&uri).unwrap_or_default();
        let bar = &app.extras.perm_bar;
        let mut fails: Vec<String> = Vec::new();
        let mut check = |name: &str, ok: bool| {
            println!("[lab-perms] {} {name}", if ok { "ok  " } else { "FAIL" });
            if !ok {
                fails.push(name.to_string());
            }
        };
        let perm = |k: &str| app.store.borrow().perm_get(&origin, k);
        let label = || bar.label.text().to_string();

        check("page ready", title_is(&v, "ready").await);

        // 1. camera: prompt, Allow + remember -> ok, stored.
        js(&v, "runCam()").await;
        check("camera prompts", wait(|| bar.is_open()).await);
        check("camera label", label().contains("use your camera"));
        bar.btn_allow.clicked();
        check("camera allowed", title_is(&v, "cam:ok").await);
        check("camera stored", perm("camera") == Some(true));

        // 2. reload: remembered -> no prompt.
        v.reload();
        ms(800).await;
        check("reloaded", title_is(&v, "ready").await);
        js(&v, "runCam()").await;
        check(
            "camera auto-allow",
            title_is(&v, "cam:ok").await && !bar.is_open(),
        );

        // 3. screen share always prompts, never stored, even with camera remembered.
        for (i, allow) in [true, false].into_iter().enumerate() {
            js(&v, "runScreen()").await;
            check(
                &format!("screen prompts #{i}"),
                wait(|| bar.is_open()).await,
            );
            check("screen label", label().contains("share your screen"));
            check("screen no remember", !bar.remember.is_visible());
            if allow {
                bar.btn_allow.clicked();
            } else {
                bar.btn_block.clicked();
            }
            let want = if allow { "scr:ok" } else { "scr:err" };
            check(&format!("screen answer {want}"), title_is(&v, want).await);
        }
        check("screen not stored", perm("screen").is_none());

        // 4. audio+video: camera stored, mic not -> prompt, both stored.
        js(&v, "runAV()").await;
        check("av prompts", wait(|| bar.is_open()).await);
        check("av label", label().contains("camera and microphone"));
        bar.btn_allow.clicked();
        check("av allowed", title_is(&v, "av:ok").await);
        check("av stored", perm("microphone") == Some(true));

        // 5. a new request denies the pending one (screen then notifications).
        js(&v, "runScreen()").await;
        check("screen pending", wait(|| bar.is_open()).await);
        js(&v, "runNotif()").await;
        check(
            "old pending denied",
            logged(&v, "scr:err:NotAllowedError").await,
        );
        check(
            "notif label",
            wait(|| label().contains("notifications")).await,
        );
        bar.btn_allow.clicked();
        check("notif granted", title_is(&v, "notif:granted").await);
        check("notif stored", perm("notifications") == Some(true));
        js(&v, "showNotif()").await;
        ms(1000).await;
        let shown =
            crate::permissions::NOTIFICATIONS_SHOWN.load(std::sync::atomic::Ordering::SeqCst);
        println!("[lab-perms] show-notification fired {shown}x");
        check("show-notification fired", shown >= 1);

        // 6. geolocation: Block + remember -> error, then no prompt next time.
        js(&v, "runGeo()").await;
        check("geo prompts", wait(|| bar.is_open()).await);
        bar.btn_block.clicked();
        check("geo blocked", title_is(&v, "geo:err").await);
        check("geo stored deny", perm("geolocation") == Some(false));
        js(&v, "runGeo()").await;
        check(
            "geo auto-deny",
            title_is(&v, "geo:err").await && !bar.is_open(),
        );

        // 7. navigation away while pending -> prompt closes, nothing stored.
        js(&v, "runScreen()").await;
        check("screen pending 2", wait(|| bar.is_open()).await);
        v.load_uri(&format!("{origin}/"));
        check("prompt closes on navigation", wait(|| !bar.is_open()).await);

        // 8. Esc path: dismiss denies without storing.
        v.load_uri(&uri);
        ms(800).await;
        check("page ready 2", title_is(&v, "ready").await);
        js(&v, "runScreen()").await;
        check("screen pending 3", wait(|| bar.is_open()).await);
        app.handle_key_action(crate::app::KeyAction::HideUrlBar);
        check(
            "esc denies",
            title_is(&v, "scr:err").await && !bar.is_open(),
        );

        match v
            .evaluate_javascript_future(
                "window.__log.join(',')+' perm='+Notification.permission",
                None,
                None,
            )
            .await
        {
            Ok(r) => {
                use javascriptcore::ValueExt;
                println!("[lab-perms] page log: {}", r.to_str());
            }
            Err(e) => println!("[lab-perms] page log error: {e}"),
        }
        let rows = app.store.borrow().perm_list().unwrap_or_default();
        println!("[lab-perms] rows: {rows:?}");
        let verdict = if fails.is_empty() { "PASS" } else { "FAIL" };
        println!("[lab-perms] failed={fails:?} SUMMARY: {verdict}");
        gtk::main_quit();
    });
}
