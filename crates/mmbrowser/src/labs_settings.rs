// --lab-settings: set the search engine through the same setter the Settings dialog
// uses, commit text through the header URL entry, and check the produced URL, the
// custom template, rejection of invalid templates, and kv persistence (read back via
// a second Store connection to the same db file).
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::{WebContextExt, WebViewExt, glib};

use crate::app::BrowserApp;
use crate::search;

fn commit(app: &Rc<BrowserApp>, text: &str) -> String {
    app.url_entry.set_text(text);
    app.commit_header_url();
    app.url_entry.text().to_string()
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        glib::timeout_future(Duration::from_secs(2)).await;
        let mut checks: Vec<(&str, bool)> = Vec::new();

        checks.push((
            "default-google",
            search::current_template(&app) == search::ENGINES[0].1,
        ));
        checks.push(("set-google", search::set_engine(&app, "Google", "").is_ok()));
        let got = commit(&app, "hello world");
        eprintln!("[lab-settings] google -> {got}");
        checks.push((
            "google-url",
            got == "https://www.google.com/search?q=hello+world",
        ));

        glib::timeout_future(Duration::from_millis(500)).await;
        let live = app
            .tabs
            .borrow()
            .values()
            .find_map(|t| t.view.as_ref().and_then(|v| v.uri()))
            .map(|u| u.to_string())
            .unwrap_or_default();
        eprintln!("[lab-settings] view uri {live}");
        checks.push((
            "view-requested",
            live.contains("google.com/search?q=hello+world"),
        ));

        let bad = search::set_engine(&app, search::CUSTOM, "https://x.test/?q=");
        checks.push(("reject-no-%s", bad.is_err()));
        checks.push((
            "reject-scheme",
            search::set_engine(&app, search::CUSTOM, "ftp://x/%s").is_err(),
        ));
        checks.push((
            "still-google",
            commit(&app, "a b").contains("google.com/search?q=a+b"),
        ));

        checks.push((
            "set-custom",
            search::set_engine(
                &app,
                search::CUSTOM,
                "https://example.test/find?term=%s&x=1",
            )
            .is_ok(),
        ));
        let got = commit(&app, "rust & more");
        eprintln!("[lab-settings] custom -> {got}");
        checks.push((
            "custom-url",
            got == "https://example.test/find?term=rust+%26+more&x=1",
        ));

        let db = crate::app::resolve_data_dir().join("state.db");
        let fresh = crate::store::Store::open(&db).ok();
        let (e, c) = fresh
            .map(|s| (s.kv_get(search::KEY_ENGINE), s.kv_get(search::KEY_CUSTOM)))
            .unwrap_or((None, None));
        checks.push((
            "persisted",
            e.as_deref() == Some(search::CUSTOM)
                && c.as_deref() == Some("https://example.test/find?term=%s&x=1"),
        ));

        // 10.6 spellcheck toggle + language list + persistence.
        let ctx = crate::web_ctx::get();
        checks.push(("spell-default-on", ctx.is_spell_checking_enabled()));
        crate::web_ctx::set_spellcheck(&app, false);
        checks.push(("spell-off-live", !ctx.is_spell_checking_enabled()));
        let spell_kv = crate::store::Store::open(&db)
            .ok()
            .and_then(|s| s.kv_get(crate::web_ctx::KEY_SPELL));
        checks.push(("spell-persisted-off", spell_kv.as_deref() == Some("0")));
        crate::web_ctx::set_spellcheck(&app, true);
        checks.push(("spell-on-live", ctx.is_spell_checking_enabled()));

        // 10.5 tab mute toggle + button visibility.
        if let Some((id, view, btn)) = app
            .tabs
            .borrow()
            .iter()
            .find_map(|(&id, t)| Some((id, t.view.clone()?, t.mute_btn.clone())))
        {
            checks.push(("mute-initial-off", !view.is_muted() && !btn.is_visible()));
            checks.push((
                "mute-toggle-on",
                crate::tab_mute::toggle(&app, id) == Some(true),
            ));
            checks.push(("mute-shows-btn", view.is_muted() && btn.is_visible()));
            checks.push((
                "mute-toggle-off",
                crate::tab_mute::toggle(&app, id) == Some(false),
            ));
            checks.push(("mute-hides-btn", !view.is_muted() && !btn.is_visible()));
        } else {
            checks.push(("mute-has-live-tab", false));
        }

        let ok = checks.iter().all(|(_, p)| *p);
        for (n, p) in &checks {
            eprintln!("[lab-settings] {n}: {}", if *p { "ok" } else { "FAIL" });
        }
        println!(
            "[lab-settings] checks={} SUMMARY: {}",
            checks.len(),
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}
