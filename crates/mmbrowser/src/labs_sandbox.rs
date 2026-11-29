// --lab-sandbox (10.1 + 10.3) and --lab-memlimit (10.23). Each spawns scripts/fixture_server.py
// and drives the first live view. Run with temp XDG_* dirs, never the real profile.
// sandbox: web processes live in their own mount+user namespace, a cross-site navigation
// (127.0.0.1 -> localhost) brings a new web process (PSON), a file:// page still loads, the
// secure defaults hold, and cookie + localStorage survive a restart (two child launches on
// the same profile: `--lab-child write|read`).
// memlimit: the limit is forced to 128 MB, a page allocates until WebKit kills its process
// with ExceededMemoryLimit, and the 9.6 crash path reloads it once.
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::Ordering;

use webkit2gtk::{
    glib, CookieManagerExt, SettingsExt, TLSErrorsPolicy, WebContextExt, WebView, WebViewExt,
    WebsiteDataManagerExt,
};

use crate::app::BrowserApp;
use crate::crash_tls::AUTO_RELOADS;
use crate::labs_crash::{js, ms, report, spawn_fixture, wait, web_pids};
use crate::util;

fn ns(pid: &str, kind: &str) -> String {
    std::fs::read_link(format!("/proc/{pid}/ns/{kind}"))
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

fn title_is(v: &WebView, t: &str) -> bool {
    v.title().is_some_and(|x| x == t)
}

/// One restart leg in a fresh process on the same profile; returns its stdout line.
fn child(mode: &str, port: u16) -> String {
    let Ok(exe) = std::env::current_exe() else {
        return String::new();
    };
    let out = Command::new(exe)
        .args(["--url", "about:blank", "--lab-sandbox", "--lab-child", mode])
        .args(["--lab-port", &port.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

async fn run_child(mode: String) {
    let port = util::arg("--lab-port", "0");
    let v = crate::web_ctx::new_view();
    let base = format!("http://127.0.0.1:{port}");
    if mode == "write" {
        v.load_uri(&format!("{base}/data.html"));
        wait(|| title_is(&v, "data")).await;
        ms(4000).await; // let localStorage flush to disk
        println!("child-write done");
    } else {
        v.load_uri(&format!("{base}/"));
        wait(|| v.uri().is_some_and(|u| u.starts_with(&base)) && !v.is_loading()).await;
        println!(
            "child-read {}",
            js(&v, "localStorage.getItem('mmb') + '|' + document.cookie").await
        );
    }
    gtk::main_quit();
}

/// `enable-hyperlink-auditing` is deprecated since 2.50 and its setter no longer changes the
/// getter (stays TRUE), so check behaviour: a clicked `<a ping>` must not reach the target.
async fn ping_reaches_target(v: &WebView) -> bool {
    let Ok(l) = std::net::TcpListener::bind("127.0.0.1:0") else {
        return true;
    };
    let _ = l.set_nonblocking(true);
    let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
    js(
        v,
        &format!(
            "var a=document.createElement('a');a.href='#x';a.ping='http://127.0.0.1:{port}/ping';\
             a.textContent='x';document.body.appendChild(a);a.click();0"
        ),
    )
    .await;
    for _ in 0..30 {
        if l.accept().is_ok() {
            return true;
        }
        ms(100).await;
    }
    false
}

async fn sandbox(app: Rc<BrowserApp>, v: WebView) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-sandbox", &[("fixture-server", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    let a = format!("http://127.0.0.1:{}/long.html", srv.1);
    let b = format!("http://localhost:{}/long2.html", srv.1);

    // 10.3 secure defaults.
    let s = WebViewExt::settings(&v);
    let flags = s.as_ref().map(|s| {
        [
            s.enables_developer_extras(),
            s.enables_dns_prefetching(),
            s.enables_webrtc(),
            s.is_javascript_can_access_clipboard(),
        ]
    });
    eprintln!("[lab-sandbox] devextras/dns/webrtc/clipboard {flags:?}");
    c.push(("settings-secure", flags == Some([false; 4])));
    let mgr = crate::web_ctx::get().website_data_manager();
    c.push((
        "tls-fail-itp-on",
        mgr.as_ref()
            .is_some_and(|m| m.tls_errors_policy() == TLSErrorsPolicy::Fail && m.is_itp_enabled()),
    ));
    let policy = match mgr.and_then(|m| m.cookie_manager()) {
        Some(cm) => cm.accept_policy_future().await.ok(),
        None => None,
    };
    eprintln!("[lab-sandbox] cookie policy {policy:?}");

    c.push(("https-only-new-profile", crate::https_only::enabled(&app)));

    // 10.1 sandbox + PSON.
    v.load_uri(&a);
    c.push(("loaded-a", wait(|| title_is(&v, "Long Test Page")).await));
    c.push(("no-hyperlink-ping", !ping_reaches_target(&v).await));
    let before = web_pids();
    let (my_mnt, my_user) = (ns("self", "mnt"), ns("self", "user"));
    eprintln!("[lab-sandbox] self mnt={my_mnt} user={my_user}");
    let mut isolated = !before.is_empty();
    for p in &before {
        let (m, u) = (ns(&p.to_string(), "mnt"), ns(&p.to_string(), "user"));
        eprintln!("[lab-sandbox] web pid {p} mnt={m} user={u}");
        isolated &= !m.is_empty() && m != my_mnt && !u.is_empty() && u != my_user;
    }
    c.push(("web-process-in-own-mnt-and-user-ns", isolated));

    v.load_uri(&b);
    c.push(("loaded-b", wait(|| title_is(&v, "Long Test Page 2")).await));
    ms(1000).await;
    let after = web_pids();
    eprintln!("[lab-sandbox] pids before {before:?} after {after:?}");
    c.push((
        "pson-new-process-on-cross-site",
        after.iter().any(|p| !before.contains(p)),
    ));

    // file:// still loads under the sandbox.
    let dir = std::env::temp_dir().join(format!("mmb-lab-sandbox-{}", std::process::id()));
    let file = dir.join("f.html");
    let wrote = std::fs::create_dir_all(&dir).is_ok()
        && std::fs::write(&file, "<title>filepage</title><p>local</p>").is_ok();
    let furl = format!("file://{}", file.display());
    crate::scheme_guard::mark_app_nav(&furl); // lab load stands in for a typed URL
    v.load_uri(&furl);
    c.push((
        "file-url-loads",
        wrote && wait(|| title_is(&v, "filepage")).await,
    ));
    let _ = std::fs::remove_dir_all(&dir);

    // The 2.54 getter reports Always for NoThirdParty, so check behaviour: a localhost image
    // embedded in a 127.0.0.1 page sets a cookie; the localhost page must not receive it.
    let (first, third) = (
        format!("http://127.0.0.1:{}", srv.1),
        format!("http://localhost:{}", srv.1),
    );
    v.load_uri(&format!("{first}/3p.html"));
    wait(|| title_is(&v, "3p")).await;
    ms(1500).await;
    v.load_uri(&format!("{third}/echo-cookie"));
    wait(|| v.title().is_some_and(|t| t.starts_with("cookie["))).await;
    let got = v.title().map(|t| t.to_string()).unwrap_or_default();
    eprintln!("[lab-sandbox] third-party probe {got}");
    c.push(("no-third-party-cookies", got == "cookie[]"));

    // Persistence across a restart, through the data manager.
    let w = child("write", srv.1);
    let r = child("read", srv.1);
    eprintln!("[lab-sandbox] restart legs: {w:?} / {r:?}");
    c.push(("write-leg", w == "child-write done"));
    c.push((
        "cookie+localStorage-survive-restart",
        r == "child-read 1|mmb=1",
    ));
    report("lab-sandbox", &c);
}

async fn memlimit(v: WebView) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-memlimit", &[("fixture-server", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    c.push(("limit-is-128", crate::web_ctx::limit_mb() == 128));
    v.load_uri(&format!("http://127.0.0.1:{}/long.html", srv.1));
    c.push(("loaded", wait(|| title_is(&v, "Long Test Page")).await));
    let before = web_pids();
    let v2 = v.clone();
    glib::MainContext::default().spawn_local(async move {
        let _ = v2
            .evaluate_javascript_future(
                "window.__a=[];setInterval(()=>{__a.push(new Uint8Array(16<<20).fill(7))},100);0",
                None,
                None,
            )
            .await;
    });
    // Poll interval is 5 s; allow a generous 60 s.
    let mut killed = false;
    for _ in 0..600 {
        if AUTO_RELOADS.load(Ordering::Relaxed) >= 1 {
            killed = true;
            break;
        }
        ms(100).await;
    }
    c.push(("killed-and-auto-reloaded", killed));
    let back = wait(|| title_is(&v, "Long Test Page")).await;
    let after = web_pids();
    c.push((
        "page-back-in-new-process",
        back && after.iter().any(|p| !before.contains(p)),
    ));
    report("lab-memlimit", &c);
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        let mode = util::arg("--lab-child", "");
        if !mode.is_empty() {
            return run_child(mode).await;
        }
        ms(2500).await;
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        match view {
            Some(v) if util::flag("--lab-memlimit") => memlimit(v).await,
            Some(v) => sandbox(app, v).await,
            None => report("lab-sandbox", &[("live-view", false)]),
        }
    });
}
