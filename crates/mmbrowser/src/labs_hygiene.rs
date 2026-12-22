// --lab-cache-cap (10.20), --lab-procnames (10.22), --lab-procrelease (10.25). Run with temp XDG_* dirs, never the real
// profile; both spawn scripts/fixture_server.py.
// cache-cap: a cache dir pre-filled over the limit (the lab forces a 1 MB limit) is given to a
// child launch through XDG_CACHE_HOME. The child must clear it at startup and still load a page.
// procnames: after loading two origins, every web process must be named `mmb-web` and the
// Task Manager data function must return a UI, a network and a web row with PSS > 0.
// procrelease: the web process of a page that was navigated away from, suspended or closed must
// exit after proc_release::DELAY, while the current page keeps running and Back still works.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;

use webkit2gtk::{WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::cache_cap::{dir_size, last_prune};
use crate::labs_crash::{js, ms, report, spawn_fixture, wait, web_pids};
use crate::procstat::{task_rows, Kind};
use crate::util;

const MB: usize = 1024 * 1024;

fn title_is(v: &WebView, t: &str) -> bool {
    v.title().is_some_and(|x| x == t)
}

/// `n` fake blobs of 512 KB named like WebKit's own (40 uppercase hex digits, `Version 17/Blobs`);
/// other names are deleted by WebKit itself at startup, which would hide the prune.
fn prefill(cache_dir: &Path, n: usize) -> bool {
    let blobs = cache_dir.join("Version 17").join("Blobs");
    if std::fs::create_dir_all(&blobs).is_err() {
        return false;
    }
    (0..n).all(|i| std::fs::write(blobs.join(format!("{i:040X}")), vec![0xA5u8; MB / 2]).is_ok())
}

/// One launch on the pre-filled cache; returns its stdout line.
fn child(cache_home: &Path, port: u16) -> String {
    let Ok(exe) = std::env::current_exe() else {
        return String::new();
    };
    let out = Command::new(exe)
        .args([
            "--url",
            "about:blank",
            "--lab-cache-cap",
            "--lab-child",
            "cache",
        ])
        .args(["--lab-port", &port.to_string()])
        .env("XDG_CACHE_HOME", cache_home)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

async fn run_child() {
    let port = util::arg("--lab-port", "0");
    let v = crate::web_ctx::new_view();
    wait(|| last_prune().is_some()).await;
    let (before, after) = last_prune().unwrap_or_default();
    v.load_uri(&format!("http://127.0.0.1:{port}/long.html"));
    let loaded = wait(|| title_is(&v, "Long Test Page")).await;
    println!(
        "child-cache before={before} after={after} loaded={}",
        u8::from(loaded)
    );
    gtk::main_quit();
}

fn field(line: &str, key: &str) -> Option<u64> {
    line.split_whitespace()
        .find_map(|w| w.strip_prefix(key)?.strip_prefix('=')?.parse().ok())
}

async fn cache_cap() {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-cache-cap", &[("fixture-server", false)]);
    };
    let home: PathBuf = std::env::temp_dir().join(format!("mmb-lab-cache-{}", std::process::id()));
    let dir = home.join("mmbrowser").join("WebKitCache");
    let _ = std::fs::remove_dir_all(&home);
    let filled = prefill(&dir, 6); // 3 MB, limit 1 MB
    let pre = dir_size(&dir);
    let line = child(&home, srv.1);
    let post = dir_size(&dir);
    eprintln!("[lab-cache-cap] prefilled={pre} bytes, child: {line:?}, dir after={post} bytes");
    let (b, a) = (field(&line, "before"), field(&line, "after"));
    let c = [
        ("prefill-over-limit", filled && pre > MB as u64),
        ("child-saw-the-prefilled-dir", b.is_some_and(|b| b >= pre)),
        ("cleared-under-limit", a.is_some_and(|a| a < MB as u64)),
        ("dir-on-disk-under-limit", post < MB as u64),
        ("page-still-loads", line.ends_with("loaded=1")),
    ];
    let _ = std::fs::remove_dir_all(&home);
    report("lab-cache-cap", &c);
}

async fn procnames(app: Rc<BrowserApp>, v: WebView) {
    let _ = &app;
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-procnames", &[("fixture-server", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    v.load_uri(&format!("http://127.0.0.1:{}/long.html", srv.1));
    c.push(("loaded-a", wait(|| title_is(&v, "Long Test Page")).await));
    v.load_uri(&format!("http://localhost:{}/long2.html", srv.1));
    c.push(("loaded-b", wait(|| title_is(&v, "Long Test Page 2")).await));
    ms(1500).await;
    let rows = task_rows();
    let comm = |pid: u32| {
        std::fs::read_to_string(format!("/proc/{pid}/comm"))
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let web: Vec<_> = rows.iter().filter(|r| r.kind == Kind::Web).collect();
    let names: Vec<String> = web.iter().map(|r| comm(r.pid)).collect();
    eprintln!("[lab-procnames] rows: {rows:?}");
    eprintln!("[lab-procnames] web comms: {names:?}");
    c.push(("has-web-row", !web.is_empty()));
    c.push((
        "every-web-process-is-mmb-web",
        !names.is_empty() && names.iter().all(|n| n == crate::procstat::WEB_COMM),
    ));
    c.push((
        "has-network-row",
        rows.iter().any(|r| r.kind == Kind::Network),
    ));
    c.push(("has-ui-row", rows.iter().any(|r| r.kind == Kind::Ui)));
    c.push(("all-rows-have-pss", rows.iter().all(|r| r.pss_kb > 0)));
    report("lab-procnames", &c);
}

/// Finds the page's process: the one whose RSS grows most while the page touches 80 MB. WebKit
/// has no API from view to pid.
async fn mark_pid(v: &WebView) -> Option<u32> {
    let rss = || -> std::collections::HashMap<u32, u64> {
        let web = task_rows().into_iter().filter(|r| r.kind == Kind::Web);
        web.map(|r| (r.pid, r.rss_kb)).collect()
    };
    let before = rss();
    js(v, "window.__a=new Uint8Array(80<<20).fill(7);0").await;
    let grown = |(pid, kb): (u32, u64)| (kb.saturating_sub(*before.get(&pid).unwrap_or(&0)), pid);
    let after = rss();
    eprintln!(
        "[lab-procrelease] {:?} rss {before:?} -> {after:?}",
        v.uri()
    );
    after.into_iter().map(grown).max().map(|(_, pid)| pid)
}

fn web_pss_mb() -> u64 {
    let web = task_rows().into_iter().filter(|r| r.kind == Kind::Web);
    web.map(|r| r.pss_kb).sum::<u64>() / 1024
}

async fn released(what: &str, pid: Option<u32>) -> bool {
    let before = web_pss_mb();
    let Some(pid) = pid else { return false };
    let gone = wait(|| !web_pids().contains(&pid)).await;
    eprintln!(
        "[lab-procrelease] {what}: pid {pid} gone={gone}, web PSS {before} -> {} MB",
        web_pss_mb()
    );
    gone
}

async fn procrelease(app: Rc<BrowserApp>, v: WebView) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-procrelease", &[("fixture-server", false)]);
    };
    let a = format!("http://127.0.0.1:{}/long.html", srv.1);
    let b = format!("http://localhost:{}/long2.html", srv.1);
    let mut c: Vec<(&str, bool)> = Vec::new();
    v.load_uri(&a);
    c.push(("loaded-a", wait(|| title_is(&v, "Long Test Page")).await));
    let pid = mark_pid(&v).await;
    v.load_uri(&b);
    c.push(("loaded-b", wait(|| title_is(&v, "Long Test Page 2")).await));
    ms(1000).await;
    c.push((
        "old-process-kept-during-grace",
        pid.is_some_and(|p| web_pids().contains(&p)),
    ));
    c.push(("navigated-away-released", released("navigate", pid).await));
    c.push(("current-page-alive", js(&v, "1+1").await == "2"));
    v.go_back();
    c.push(("back-works", wait(|| title_is(&v, "Long Test Page")).await));

    for what in ["suspend", "close"] {
        let id = app.open_tab(&b);
        let view = app.tabs.borrow().get(&id).and_then(|t| t.view.clone());
        let Some(view) = view else {
            c.push(("tab-has-view", false));
            break;
        };
        wait(|| title_is(&view, "Long Test Page 2")).await;
        let pid = mark_pid(&view).await;
        drop(view);
        if what == "suspend" {
            app.open_tab("about:home"); // takes the focus: a focused tab is never suspended
            crate::suspend::suspend(&app, id).await;
            c.push(("suspended-released", released(what, pid).await));
        } else {
            app.close_tab(id);
            c.push(("closed-released", released(what, pid).await));
        }
    }
    report("lab-procrelease", &c);
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    gtk::glib::MainContext::default().spawn_local(async move {
        if !util::arg("--lab-child", "").is_empty() {
            return run_child().await;
        }
        ms(2500).await;
        if util::flag("--lab-cache-cap") {
            return cache_cap().await;
        }
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        match view {
            Some(v) if util::flag("--lab-procrelease") => procrelease(app, v).await,
            Some(v) => procnames(app, v).await,
            None => report("lab-procnames", &[("live-view", false)]),
        }
    });
}
