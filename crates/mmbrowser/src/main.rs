// webkit2gtk 2.0 has no `prelude` module; traits re-export at crate root
// (verified against vendored source, lib.rs:39).
use std::path::PathBuf;
use std::rc::Rc;

use webkit2gtk::{glib, WebViewExt};

pub mod adblock;
pub mod app;
pub mod bookmarks_io;
pub mod builder;
pub mod burger;
pub mod cache_cap;
pub mod capture;
pub mod clear_data;
pub mod config;
pub mod crash_tls;
pub mod dark_mode;
pub mod dialogs;
pub mod download;
pub mod findbar;
pub mod gesture;
pub mod homepage;
pub mod https_only;
pub mod keymap;
pub mod labs;
pub mod labs_bookmarks;
pub mod labs_cap;
pub mod labs_crash;
pub mod labs_downloads;
pub mod labs_hygiene;
pub mod labs_idle;
pub mod labs_perms;
pub mod labs_print;
pub mod labs_privacy;
pub mod labs_race;
pub mod labs_sandbox;
pub mod labs_scheme;
pub mod labs_settings;
pub mod labs_single;
pub mod labs_site;
pub mod labs_split;
pub mod labs_stress;
pub mod labs_tabs;
pub mod lifecycle;
pub mod menu_icons;
pub mod navigation;
pub mod page_state;
pub mod passwords;
pub mod passwords_keyring;
pub mod passwords_ui;
pub mod permissions;
pub mod printing;
pub mod procstat;
pub mod reader;
pub mod reload;
pub mod sanitize;
pub mod scheduler;
pub mod scheme_guard;
pub mod search;
pub mod settings_ui;
pub mod sidebar;
pub mod sidebar_menu;
pub mod sidebar_ws;
pub mod signals;
pub mod single_instance;
pub mod site_zoom;
pub mod snapshot;
pub mod split;
pub mod startup;
pub mod store;
pub mod store_bookmarks;
pub mod store_dark;
pub mod store_history;
pub mod store_passwords;
pub mod store_permissions;
pub mod store_pinned;
pub mod store_workspace;
pub mod store_zoom;
pub mod suspend;
pub mod tab_order;
pub mod tab_search;
pub mod tabs;
pub mod task_manager;
pub mod ui;
pub mod urlbar;
pub mod view_source;
pub mod web_ctx;

pub(crate) mod util {
    /// Read a CLI arg that has a value (`--key value`), or a default.
    pub fn arg(flag: &str, default: &str) -> String {
        let a: Vec<String> = std::env::args().collect();
        a.iter()
            .position(|x| x == flag)
            .and_then(|i| a.get(i + 1))
            .cloned()
            .unwrap_or(default.into())
    }

    /// Check if a boolean flag is present (or explicitly passed with value != 0/false).
    pub fn flag(flag: &str) -> bool {
        let a: Vec<String> = std::env::args().collect();
        if let Some(pos) = a.iter().position(|x| x == flag) {
            if let Some(next) = a.get(pos + 1) {
                if next == "0" || next == "false" {
                    return false;
                }
            }
            return true;
        }
        false
    }
}

fn print_help() {
    println!(
        "mmbrowser 0.1.0 - minimal-memory web browser for Linux

Usage: mmbrowser [OPTIONS]

Options:
  --url <URL>           Initial URL for first tab (default: about:blank)
  --url2 <URL>          Initial URL for secondary tab
  --url3 <URL>          Initial URL for tertiary tabs
  --tabs <N>            Number of tabs to open initially
  --max-live <N>        Maximum live tabs in memory
  --suspend-after <SEC> Seconds of idle before tab suspension
  --run-for <SEC>       Run browser for N seconds then quit
  --tab-list            Print open tabs as JSON and exit
  --verify              Run verification self-checks and exit
  --lab-resume          Run tab resume acceptance test
  --lab-adblock         Run adblock filtering acceptance test
  --lab-urlbar          Run URL bar navigation acceptance test
  --lab-keys            Run keyboard shortcuts acceptance test
  --lab-zoom            Run tab zoom acceptance test
  --lab-10tab           Run 10-tab admission and eviction acceptance test
  --lab-close-middle    Run middle-tab closure and index remapping test
  --lab-idle            Run idle-scheduler test with a self-reloading background tab
  --lab-close-suspend   Close a tab while its suspend is awaiting capture
  --lab-stress          Run 200 random lifecycle ops over the tab strip
  --lab-split           Toggle split view over live heavy pages, repeatedly
  --lab-tabs            Run tab search + drag-reorder acceptance test (spawns itself)
  --lab-downloads       Run download cancel/retry/collision test (needs fixture server, --url)
  --lab-print           Print a page to PDF via PrintOperation (no dialog) and check the file
  --lab-settings        Run search-engine setting acceptance test
  --lab-single-instance Run second-launch URL forwarding test (spawns itself)
  --lab-crash           Kill the web process; check auto-reload of the current URL and loop guard
  --lab-tls             Run certificate error page + proceed-token test (spawns openssl and the fixture server)
  --lab-clear-data      Run clear-site-data acceptance test (spawns the fixture server)
  --lab-https-only      Run HTTPS-only upgrade + interstitial test (spawns the fixture server)
  --lab-scheme-guard    Run page-initiated file:/data: block + mailto/tel handoff gate test (spawns the fixture server)
  --lab-site-zoom       Run per-site zoom acceptance test (spawns the fixture server)
  --lab-view-source     Run view-source acceptance test (spawns the fixture server)
  --lab-reader          Run reader-mode acceptance test (spawns the fixture server)
  --lab-dark            Run page dark-mode acceptance test (spawns the fixture server)
  --lab-bookmarks       Run bookmark import/export acceptance test (use temp XDG_* dirs)
  --lab-perms           Run site-permission prompt acceptance test (needs MMB_MOCK_CAPTURE=1)
  --lab-sandbox         Run web-process sandbox, process-swap and secure-defaults test (spawns the fixture server)
  --lab-memlimit        Run per-web-process memory kill test (128 MB limit; spawns the fixture server)
  --lab-cache-cap       Run the disk cache cap test (pre-filled cache, 1 MB lab limit; spawns the fixture server)
  --lab-procnames       Run the web process naming + Task Manager data test (spawns the fixture server)
  -V, --version         Print version and exit
  -h, --help            Print this help message and exit"
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("mmbrowser 0.1.0");
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }

    if args.iter().any(|a| a == "--verify") {
        gtk::init().expect("gtk init");
        let v = crate::web_ctx::new_view();
        let _ = v.uri();
        println!(
            "link-ok: gtk {}.{}.{} / webkit2gtk-4.1",
            gtk::major_version(),
            gtk::minor_version(),
            gtk::micro_version()
        );
        let temp_db = std::env::temp_dir().join(format!("mmb-verify-{}.db", std::process::id()));
        let _store = store::Store::open(&temp_db).expect("store verification");
        let _ = std::fs::remove_file(&temp_db);
        println!("verify: ok");
        return;
    }

    // 9.5: a later normal launch hands its URL to the running primary and exits.
    if let Some(u) = single_instance::normal_launch_url(&args) {
        if single_instance::forward(&u) {
            return;
        }
    }

    // WebKit's file chooser is a GtkFileChooserNative; GTK3 only routes it through
    // xdg-desktop-portal when this is set. Respect an explicit user override.
    if std::env::var_os("GTK_USE_PORTAL").is_none() {
        std::env::set_var("GTK_USE_PORTAL", "1");
    }
    gtk::init().expect("gtk init");
    web_ctx::boot();
    {
        let v = crate::web_ctx::new_view();
        let _ = v.uri();
        eprintln!(
            "link-ok: gtk {}.{}.{} / webkit2gtk-4.1",
            gtk::major_version(),
            gtk::minor_version(),
            gtk::micro_version()
        );
    }

    let cfg_path = dirs::config_dir().map(|d| d.join("mmbrowser/config.toml"));
    let file_cfg = config::Config::load();
    let (cfg, cli_warns) = config::apply_cli_overrides(&file_cfg, &args);
    for w in &cli_warns {
        eprintln!("[config] {w}");
    }

    let snap_dir = app::BrowserApp::default_snap_dir();
    let extra_filters: Vec<(&'static str, PathBuf)> = if util::flag("--lab-adblock") {
        let lab = std::env::temp_dir().join("mmb-lab-filter.json");
        let target = if std::env::var("MM_LAB_BLOCK").as_deref() == Ok("none") {
            r"never-requested\.js"
        } else {
            r"blocked\.js"
        };
        let pattern = format!(r".*://127\.0\.0\.1:[0-9]+/{target}");
        let json = adblock::make_block_filter_json(&pattern);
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

    let app =
        app::BrowserApp::new(cfg, snap_dir, Rc::clone(&adblock), &file_cfg).expect("open store");

    permissions::wire_context(&app);
    let positional_url = args.iter().skip(1).find(|a| !a.starts_with('-')).cloned();
    let has_explicit_url = positional_url.is_some() || args.iter().any(|a| a == "--url");
    let default_url = positional_url.unwrap_or_else(|| "about:home".to_string());
    let tabs: usize = util::arg("--tabs", "0").parse().unwrap_or(0);
    let url = util::arg("--url", &default_url);
    let url2 = util::arg("--url2", &url);
    let url3 = util::arg("--url3", &url2);
    if tabs > 0 || has_explicit_url || !app.has_tabs() {
        // 7.7: one seeded tab loads immediately; the rest are zero-RAM
        // placeholders until clicked (cuts the measured startup peak).
        let n = tabs.max(1);
        let urls: Vec<String> = (0..n)
            .map(|i| match i {
                0 => url.clone(),
                1 => url2.clone(),
                _ => url3.clone(),
            })
            .collect();
        startup::seed(&app, &urls);
    }

    let run_for: u64 = util::arg("--run-for", "0").parse().unwrap_or(0);
    if run_for > 0 {
        gtk::glib::timeout_add_local(std::time::Duration::from_secs(run_for), || {
            gtk::main_quit();
            glib::ControlFlow::Break
        });
    }

    if util::flag("--tab-list") {
        print!("{}", app.tab_list_json());
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
        return;
    }

    let owns_socket = single_instance::listen(&app);
    labs::run_if_requested(&app, &adblock);
    if util::flag("--lab-idle") {
        labs_idle::run(&app);
    }
    if util::flag("--lab-close-suspend") {
        labs_race::run(&app);
    }
    if util::flag("--lab-stress") {
        labs_stress::run(&app);
    }
    if util::flag("--lab-split") {
        labs_split::run(&app);
    }
    if util::flag("--lab-tabs") {
        labs_tabs::run(&app);
    }
    if util::flag("--lab-downloads") {
        labs_downloads::run(&app);
    }
    if util::flag("--lab-print") {
        labs_print::run(&app);
    }
    if util::flag("--lab-settings") {
        labs_settings::run(&app);
    }
    if util::flag("--lab-perms") {
        labs_perms::run(&app);
    }
    if util::flag("--lab-crash") || util::flag("--lab-tls") {
        labs_crash::run(&app);
    }
    if util::flag("--lab-clear-data") || util::flag("--lab-https-only") {
        labs_privacy::run(&app);
    }
    if util::flag("--lab-site-zoom")
        || util::flag("--lab-view-source")
        || util::flag("--lab-reader")
        || util::flag("--lab-dark")
    {
        labs_site::run(&app);
    }
    if util::flag("--lab-scheme-guard") {
        labs_scheme::run(&app);
    }
    if util::flag("--lab-sandbox") || util::flag("--lab-memlimit") {
        labs_sandbox::run(&app);
    }
    if util::flag("--lab-cache-cap") || util::flag("--lab-procnames") {
        labs_hygiene::run(&app);
    }
    if util::flag("--lab-bookmarks") {
        labs_bookmarks::run(&app);
    }
    if util::flag("--lab-single-instance") {
        labs_single::run(&app);
    }

    eprintln!(
        "[app] started: config={} suspend_after_ms={} max_live={}",
        cfg_path
            .as_deref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(no config dir)".into()),
        cfg.suspend_after_ms,
        cfg.max_live,
    );
    // 10.20: trim an over-limit disk cache once the main loop runs.
    glib::MainContext::default().spawn_local(async {
        cache_cap::prune_at_startup().await;
    });
    app.run();
    if owns_socket {
        single_instance::cleanup();
    }
}
