use std::path::PathBuf;

pub(crate) fn print_help() {
    println!(
        "mmbrowser {} - minimal-memory web browser for Linux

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
  --verify              Run verification self-checks and exit",
        env!("CARGO_PKG_VERSION")
    );
    #[cfg(feature = "labs")]
    println!(
        "  --lab-resume          Run tab resume acceptance test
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
  --lab-private         Run private-tab ephemeral isolation and wipe test (spawns the fixture server)
  --lab-tor             Run SOCKS5 remote-DNS proxy, security levels, and fingerprint reduction test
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
  --lab-procrelease     Run the old-page web process release test (spawns the fixture server)
  --lab-pages           Run the in-window pages and URL bar click test"
    );
    println!(
        "  -V, --version         Print version and exit
  -h, --help            Print this help message and exit"
    );
}

#[cfg(feature = "labs")]
pub(crate) fn extra_lab_filters() -> Vec<(&'static str, PathBuf)> {
    if !crate::util::flag("--lab-adblock") {
        return Vec::new();
    }
    let lab = std::env::temp_dir().join("mmb-lab-filter.json");
    let target = if std::env::var("MM_LAB_BLOCK").as_deref() == Ok("none") {
        r"never-requested\.js"
    } else {
        r"blocked\.js"
    };
    let pattern = format!(r".*://127\.0\.0\.1:[0-9]+/{target}");
    let json = crate::adblock::make_block_filter_json(&pattern);
    std::fs::write(&lab, json).expect("write lab filter json");
    vec![("labtest", lab)]
}

#[cfg(not(feature = "labs"))]
pub(crate) fn extra_lab_filters() -> Vec<(&'static str, PathBuf)> {
    Vec::new()
}

#[cfg(feature = "labs")]
pub(crate) fn run_labs(
    app: &std::rc::Rc<crate::app::BrowserApp>,
    adblock: &std::rc::Rc<crate::adblock::Adblock>,
) {
    use crate::util;
    crate::labs::run_if_requested(app, adblock);
    if util::flag("--lab-idle") {
        crate::labs_idle::run(app);
    }
    if util::flag("--lab-close-suspend") {
        crate::labs_race::run(app);
    }
    if util::flag("--lab-stress") {
        crate::labs_stress::run(app);
    }
    if util::flag("--lab-split") {
        crate::labs_split::run(app);
    }
    if util::flag("--lab-tabs") {
        crate::labs_tabs::run(app);
    }
    if util::flag("--lab-downloads") {
        crate::labs_downloads::run(app);
    }
    if util::flag("--lab-print") {
        crate::labs_print::run(app);
    }
    if util::flag("--lab-settings") {
        crate::labs_settings::run(app);
    }
    if util::flag("--lab-perms") {
        crate::labs_perms::run(app);
    }
    if util::flag("--lab-crash") || util::flag("--lab-tls") {
        crate::labs_crash::run(app);
    }
    if util::flag("--lab-clear-data") || util::flag("--lab-https-only") {
        crate::labs_privacy::run(app);
    }
    if util::flag("--lab-private") {
        crate::labs_private::run(app);
    }
    if util::flag("--lab-tor") {
        crate::privacy::labs::run(app);
    }
    if util::flag("--lab-site-zoom")
        || util::flag("--lab-view-source")
        || util::flag("--lab-reader")
        || util::flag("--lab-dark")
    {
        crate::labs_site::run(app);
    }
    if util::flag("--lab-scheme-guard") {
        crate::labs_scheme::run(app);
    }
    if util::flag("--lab-sandbox") || util::flag("--lab-memlimit") {
        crate::labs_sandbox::run(app);
    }
    if util::flag("--lab-cache-cap")
        || util::flag("--lab-procnames")
        || util::flag("--lab-procrelease")
    {
        crate::labs_hygiene::run(app);
    }
    if util::flag("--lab-pages") {
        crate::labs_pages::run(app);
    }
    if util::flag("--lab-bookmarks") {
        crate::labs_bookmarks::run(app);
    }
    if util::flag("--lab-single-instance") {
        crate::labs_single::run(app);
    }
}
