// webkit2gtk 2.0 has no `prelude` module; traits re-export at crate root
// (verified against vendored source, lib.rs:39).
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*; // EntryExt etc for the lab drivers
use webkit2gtk::{glib, WebViewExt};

pub mod adblock;
pub mod app;
pub mod config;
pub mod procstat;
pub mod scheduler;
pub mod store;

mod util {
    /// Read a CLI arg that has a value (`--key value`), or a default.
    pub fn arg(flag: &str, default: &str) -> String {
        let a: Vec<String> = std::env::args().collect();
        a.iter()
            .position(|x| x == flag)
            .and_then(|i| a.get(i + 1))
            .cloned()
            .unwrap_or(default.into())
    }
}

fn main() {
    // Keep the Phase 0 link-check line for the smoke test, then hand over to
    // the real app.
    gtk::init().expect("gtk init");
    {
        let v = webkit2gtk::WebView::new();
        let _ = v.uri();
        eprintln!(
            "link-ok: gtk {}.{}.{} / webkit2gtk-4.1",
            gtk::major_version(),
            gtk::minor_version(),
            gtk::micro_version()
        );
    }

    // Config layering (§6): file < CLI override (labs rely on --max-live /
    // --suspend-after beating config.toml). CLI still wins when present.
    let cfg_path = dirs::config_dir().map(|d| d.join("mmbrowser/config.toml"));
    let file_cfg = config::Config::load();
    let cli_suspend: i64 = util::arg("--suspend-after", "").parse().unwrap_or(0);
    let cli_max_live: usize = util::arg("--max-live", "").parse().unwrap_or(0);
    let suspend_after_ms: i64 = if cli_suspend > 0 {
        cli_suspend * 1000
    } else {
        file_cfg.suspend_after_secs * 1000
    };
    let max_live: usize = if cli_max_live > 0 {
        cli_max_live
    } else {
        file_cfg.max_live_tabs
    };
    let cfg = scheduler::SchedCfg { suspend_after_ms, max_live };

    let snap_dir = app::BrowserApp::default_snap_dir();

    // Task 4.2: compile/load content filters BEFORE any view exists, so
    // every manager attaches before its first load. config.adblock = false
    // runs the no-filter stub (managers still registered, no filters).
    let extra_filters: Vec<(&'static str, PathBuf)> =
        if util::arg("--lab-adblock", "") == "1" {
            let lab = std::env::temp_dir().join("mmb-lab-filter.json");
            // MM_LAB_BLOCK=blocked (default): rule targets the lab's test
            // asset exactly. MM_LAB_BLOCK=none: rule targets a path no page
            // requests — CONTROL run, the script must load normally. The
            // pair proves the block comes from the filter, not the server.
            let target = if std::env::var("MM_LAB_BLOCK").as_deref() == Ok("none") {
                r"never-requested\.js"
            } else {
                r"blocked\.js"
            };
            // Regex in Rust string form (single backslashes)...
            let pattern = format!(r".*://127\.0\.0\.1:[0-9]+/{target}");
            // ...then JSON-escape it (\ -> \\) so WebKit's parser decodes
            // back to the exact regex. (A raw-string with pre-escaped
            // backslashes plus format! double-escapes — seen as "Failed to
            // parse the JSON String" in the first lab run.)
            let json = format!(
                "[{{\"trigger\":{{\"url-filter\":\"{}\"}},\"action\":{{\"type\":\"block\"}}}}]",
                pattern.replace('\\', "\\\\")
            );
            std::fs::write(&lab, json).expect("write lab filter json");
            vec![("labtest", lab)]
        } else {
            Vec::new()
        };
    let adblock = if file_cfg.adblock || !extra_filters.is_empty() {
        adblock::start(extra_filters)
    } else {
        adblock::disabled()
    };

    let app = app::BrowserApp::new(cfg, snap_dir, Rc::clone(&adblock)).expect("open store");

    // Phase 3.1: BrowserApp::new already restored any tabs in the DB as
    // suspended snapshots. Seed from CLI only on a fresh profile (or when
    // --tabs is passed explicitly, which labs rely on). `--url2` is for
    // the 2.4 resume lab: tab A loads a long page, tab B stays blank.
    let tabs: usize = util::arg("--tabs", "0").parse().unwrap_or(0);
    let url = util::arg("--url", "about:blank");
    let url2 = util::arg("--url2", &url);
    if tabs > 0 || !app.has_tabs() {
        let n = tabs.max(1);
        for i in 0..n {
            app.open_tab(if i == 0 { &url } else { &url2 });
        }
    }

    // `--run-for SECS` quits deterministically (needed for automated mem test
    // without a loop waiting on a human to close the window).
    let run_for: u64 = util::arg("--run-for", "0").parse().unwrap_or(0);
    if run_for > 0 {
        gtk::glib::timeout_add_local(std::time::Duration::from_secs(run_for), || {
            gtk::main_quit();
            glib::ControlFlow::Break
        });
    }

    // `--lab-resume` — Phase 2.4 acceptance: scroll a long page to Y, let the
    // scheduler suspend it, resume via the normal switch_page path, read
    // scrollY back. Prints LAB-PASS/LAB-FAIL with the measured delta.
    if util::arg("--lab-resume", "") == "1" {
        let app2 = Rc::clone(&app);
        glib::MainContext::default().spawn_local(async move {
            let ids = app2.tab_ids(); // [A=long page, B=blank]
            let (a, _b) = (ids[0], ids[1]);
            let sleep = |d: u64| glib::timeout_future(std::time::Duration::from_secs(d));
            sleep(6).await; // let A finish loading
            app2.eval_probe(a, "window.scrollTo(0,1500); String(window.scrollY)", "A.set-scroll").await;
            app2.focus_tab(_b); // A goes idle -> scheduler will suspend it
            sleep(18).await; // suspend_after + tick margin
            app2.eval_probe(a, "String(window.scrollY)", "A.suspended-check").await;
            app2.focus_tab(a); // switch_page -> resume()
            sleep(10).await; // reload + COMMITTED + scrollTo
            app2.eval_probe(a, "String(window.scrollY)", "A.after-resume").await;
            gtk::main_quit();
            glib::ControlFlow::Break
        });
    }

    // `--lab-urlbar` — Phase 3.3 acceptance: navigate tab A via the url bar
    // commit path (typed domain -> https), then read back its URI. History
    // rows are asserted via sqlite3 around the run.
    if util::arg("--lab-urlbar", "") == "1" {
        let app2 = Rc::clone(&app);
        let ids = app2.tab_ids();
        glib::MainContext::default().spawn_local(async move {
            let sleep = |d: u64| glib::timeout_future(std::time::Duration::from_secs(d));
            sleep(4).await; // tab 0 live; first COMMITTED row in history
            app2.url_bar.set_text("en.wikipedia.org/wiki/WebKit");
            app2.commit_url_bar(); // fresh navigation on a live tab
            sleep(10).await; // load + COMMITTED + title
            app2.eval_probe(ids[0], "window.location.href", "B.uri-after-commit").await;
            gtk::main_quit();
        });
    }

    // Phase 4.1 --tab-list: print open tabs as JSON lines and exit before
    // the GTK main loop (rofi/jq quick-switcher integration). All app
    // diagnostics go to stderr, so stdout carries JSON data only.
    if util::arg("--tab-list", "") == "1" {
        print!("{}", app.tab_list_json());
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
        return;
    }

    // `--lab-keys` — Phase 4.1 acceptance: drive the SAME dispatch the
    // toplevel key handler uses (map_key -> handle_key_action) against a
    // live app and assert each action took effect. (gdk test_simulate_key is
    // XTest — it needs a focused X window and only works on the X11 backend,
    // so the lab drives the dispatch directly; the keymap itself is
    // unit-tested in app.rs keymap_tests.)
    if util::arg("--lab-keys", "") == "1" {
        use gtk::gdk::keys::constants::{_3, Escape, l, t, Tab, w};
        let app2 = Rc::clone(&app);
        glib::MainContext::default().spawn_local(async move {
            let sleep = |d: u64| glib::timeout_future(std::time::Duration::from_secs(d));
            sleep(2).await; // show_all + realize (run() already called)
            let ctrl = gtk::gdk::ModifierType::CONTROL_MASK.bits();
            let alt = gtk::gdk::ModifierType::MOD1_MASK.bits();
            let mut pass = true;
            let check = |name: &str, ok: bool, pass: &mut bool| {
                println!("[lab-keys] {name}: {}", if ok { "PASS" } else { "FAIL" });
                if !ok {
                    *pass = false;
                }
            };
            let act = |kv: u32, m: u32| {
                app2.handle_key_action(app::map_key(kv, m).expect("key must map"));
            };

            // Ctrl+T twice -> two new tabs.
            let n0 = app2.tab_ids().len();
            act(*t, ctrl);
            sleep(1).await;
            act(*t, ctrl);
            sleep(1).await;
            check(
                "ctrl+t x2 adds 2 tabs",
                app2.tab_ids().len() == n0 + 2,
                &mut pass,
            );

            // Ctrl+Tab from the last page wraps to page 0.
            act(*Tab, ctrl);
            sleep(1).await;
            check(
                "ctrl+tab wraps to page 0",
                app2.current_page_num() == Some(0),
                &mut pass,
            );

            // Alt+3 jumps to page 2 (1-based).
            act(*_3, alt);
            sleep(1).await;
            check(
                "alt+3 focuses page 2",
                app2.current_page_num() == Some(2),
                &mut pass,
            );

            // Ctrl+W closes the focused tab.
            let n1 = app2.tab_ids().len();
            act(*w, ctrl);
            sleep(1).await;
            check(
                "ctrl+w closes tab",
                app2.tab_ids().len() == n1 - 1,
                &mut pass,
            );

            // Ctrl+L shows the url bar; Escape hides it again.
            act(*l, ctrl);
            sleep(1).await;
            check(
                "ctrl+l shows url bar",
                gtk::prelude::WidgetExt::is_visible(&app2.url_bar),
                &mut pass,
            );
            act(*Escape, 0);
            sleep(1).await;
            check(
                "escape hides url bar",
                !gtk::prelude::WidgetExt::is_visible(&app2.url_bar),
                &mut pass,
            );

            println!("[lab-keys] SUMMARY: {}", if pass { "PASS" } else { "FAIL" });
            gtk::main_quit();
            glib::ControlFlow::Break
        });
    }

    // `--lab-adblock` — Phase 4.2 acceptance: with filters attached, a
    // locally-served blocked asset must never execute while the page itself
    // loads fine, on all three test tabs. Deterministic: the blocked rule
    // targets 127.0.0.1:<port>/blocked.js (no DNS). WebKit enforces the
    // block SILENTLY (no WebResource::failed signal — see VERIFIED-API.md);
    // the verdict reads page state via eval_probe_value instead.
    if util::arg("--lab-adblock", "") == "1" {
        let app2 = Rc::clone(&app);
        let ab = Rc::clone(&adblock);
        glib::MainContext::default().spawn_local(async move {
            let sleep = |d: u64| glib::timeout_future(std::time::Duration::from_secs(d));
            // Wait for every filter (easylist + labtest) to be ready.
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
            sleep(2).await; // let the tabs' first load settle
            let ids = app2.tab_ids();
            // First load raced filter compilation (view.load_uri fires at
            // open_tab, before save_from_file finishes) — reload so every
            // request happens with the filters active.
            for id in ids.iter() {
                app2.reload_tab(*id);
            }
            sleep(4).await; // reload + subresources + filter rejections
            let mut pass = true;
            for (i, id) in ids.iter().enumerate() {
                // onPageError -> the page must exist (server up, doc loaded);
                // blockedOk   -> the blocked script never ran its onload.
                let page_ok = app2
                    .eval_probe_value(
                        *id,
                        "String(window.__pageError || 'ok')",
                    )
                    .await
                    .unwrap_or_else(|| "no-view".into());
                let blocked_ok = app2
                    .eval_probe_value(*id, "String(window.__loaded || 'never')")
                    .await
                    .unwrap_or_else(|| "no-view".into());
                let ok = blocked_ok == "never" && page_ok == "ok";
                println!(
                    "[lab-adblock] tab{i}: page={page_ok} script={blocked_ok} {}",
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

    eprintln!(
        "[app] started: config={} suspend_after_ms={suspend_after_ms} max_live={max_live}",
        cfg_path
            .as_deref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(no config dir)".into())
    );
    app.run();
}
