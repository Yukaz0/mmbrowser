// --lab-crash (9.6) and --lab-tls (9.7). Self-contained: each spawns scripts/fixture_server.py
// (the TLS one with a throwaway openssl cert in a temp dir) and drives the first live view.
// Run with temp XDG_* dirs, never the real profile.
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use javascriptcore::ValueExt;
use webkit2gtk::{glib, WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::crash_tls::{AUTO_RELOADS, CRASH_LOOPS};

pub(crate) async fn ms(n: u64) {
    glib::timeout_future(Duration::from_millis(n)).await;
}

pub(crate) async fn wait(what: impl Fn() -> bool) -> bool {
    for _ in 0..100 {
        if what() {
            return true;
        }
        ms(100).await;
    }
    false
}

pub(crate) async fn js(v: &WebView, code: &str) -> String {
    match v.evaluate_javascript_future(code, None, None).await {
        Ok(r) => r.to_str().to_string(),
        Err(_) => String::new(),
    }
}

pub(crate) struct Server(Child, pub(crate) u16);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

pub(crate) fn spawn_fixture(tls: Option<(&str, &str)>) -> Option<Server> {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scripts/fixture_server.py"
    );
    let mut c = Command::new("python3");
    c.args([script, "0"]);
    if let Some((cert, key)) = tls {
        c.args(["--tls", cert, key]);
    }
    let mut child = c
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take()?)
        .read_line(&mut line)
        .ok()?;
    let port = line.trim().strip_prefix("READY port=")?.parse().ok()?;
    Some(Server(child, port))
}

/// WebKitWebProcess pids that are descendants of this process.
pub(crate) fn web_pids() -> Vec<u32> {
    let me = std::process::id();
    let ppid = |p: u32| -> Option<u32> {
        let s = std::fs::read_to_string(format!("/proc/{p}/stat")).ok()?;
        s.rsplit_once(')')?
            .1
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    let mut out = Vec::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        if !comm.starts_with("WebKitWebProces") {
            continue;
        }
        let mut cur = pid;
        while let Some(p) = ppid(cur).filter(|p| *p > 1) {
            if p == me {
                out.push(pid);
                break;
            }
            cur = p;
        }
    }
    out
}

fn sigkill(pid: u32) {
    let _ = Command::new("kill")
        .args(["-KILL", &pid.to_string()])
        .status();
}

pub(crate) fn report(tag: &str, checks: &[(&str, bool)]) {
    for (n, p) in checks {
        eprintln!("[{tag}] {n}: {}", if *p { "ok" } else { "FAIL" });
    }
    let ok = checks.iter().all(|(_, p)| *p);
    println!(
        "[{tag}] checks={} SUMMARY: {}",
        checks.len(),
        if ok { "PASS" } else { "FAIL" }
    );
    gtk::main_quit();
}

async fn crash(v: WebView) {
    let Some(srv) = spawn_fixture(None) else {
        return report("lab-crash", &[("fixture-server", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    let target = format!("http://127.0.0.1:{}/long.html", srv.1);
    let init = v.uri().map(|u| u.to_string()).unwrap_or_default();
    v.load_uri(&target);
    c.push((
        "navigated",
        wait(|| v.title().is_some_and(|t| t == "Long Test Page")).await,
    ));
    let pids = web_pids();
    eprintln!("[lab-crash] initial uri {init:?}, web pids {pids:?}");
    c.push(("found-web-process", !pids.is_empty()));
    pids.iter().for_each(|p| sigkill(*p));
    c.push((
        "auto-reload",
        wait(|| AUTO_RELOADS.load(Ordering::Relaxed) == 1).await,
    ));
    ms(500).await;
    let cur = v.uri().map(|u| u.to_string()).unwrap_or_default();
    c.push(("reloaded-current-not-initial", cur == target && cur != init));
    let back = wait(|| v.title().is_some_and(|t| t == "Long Test Page")).await;
    let new_pids = web_pids();
    c.push((
        "page-back-in-new-process",
        back && !new_pids.is_empty() && new_pids.iter().all(|p| !pids.contains(p)),
    ));
    new_pids.iter().for_each(|p| sigkill(*p));
    c.push((
        "loop-guard",
        wait(|| CRASH_LOOPS.load(Ordering::Relaxed) == 1).await,
    ));
    ms(800).await;
    let body = js(&v, "document.body.innerText").await;
    c.push(("error-page-shown", body.contains("Tab crash")));
    c.push((
        "no-second-reload",
        AUTO_RELOADS.load(Ordering::Relaxed) == 1,
    ));
    c.push((
        "error-page-real-url",
        body.contains(&target) && v.uri().is_some_and(|u| u == target),
    ));
    report("lab-crash", &c);
}

async fn tls(v: WebView) {
    let dir = std::env::temp_dir().join(format!("mmb-tls-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let (cert, key) = (dir.join("c.pem"), dir.join("k.pem"));
    let made = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        ])
        .args([
            "-subj",
            "/CN=127.0.0.1",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
        ])
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    let srv = spawn_fixture(Some((
        cert.to_str().unwrap_or(""),
        key.to_str().unwrap_or(""),
    )))
    .filter(|_| made);
    let Some(srv) = srv else {
        return report("lab-tls", &[("openssl+fixture", false)]);
    };
    let mut c: Vec<(&str, bool)> = Vec::new();
    v.load_uri(&format!("https://127.0.0.1:{}/", srv.1));
    c.push((
        "error-page",
        wait(|| v.title().is_some_and(|t| t == "mmb-tls-error")).await,
    ));
    let body = js(&v, "document.body.innerText").await;
    eprintln!("[lab-tls] page text: {}", body.replace('\n', " | "));
    c.push(("states-host", body.contains("127.0.0.1")));
    c.push(("lists-reason", body.contains("not trusted")));
    c.push(("proceed-label", body.contains("Proceed anyway (unsafe)")));
    let href = js(&v, "document.getElementById('proceed').href").await;
    c.push((
        "has-token-link",
        href.starts_with("mmbrowser-tls://proceed/"),
    ));
    // 10.14: the interstitial has an opaque base, not the failing origin, so same-origin
    // script cannot read its DOM; the URL it stands in for is kept for reload.
    c.push((
        "opaque-base-uri",
        v.uri()
            .is_some_and(|u| u == crate::sanitize::INTERSTITIAL_BASE_URI)
            && !js(&v, "location.origin").await.contains("127.0.0.1"),
    ));
    let failing = format!("https://127.0.0.1:{}/", srv.1);
    c.push((
        "reload-target-is-failing-uri",
        crate::crash_tls::interstitial_target(&v).as_deref() == Some(failing.as_str()),
    ));
    // Forged: unknown token, and a real token with another host.
    v.load_uri("mmbrowser-tls://proceed/00000000000000000000000000000000/127.0.0.1");
    ms(1000).await;
    c.push((
        "forged-token-ignored",
        v.title().is_some_and(|t| t == "mmb-tls-error"),
    ));
    if let Some(stem) = href.strip_suffix("/127.0.0.1") {
        v.load_uri(&format!("{stem}/other.test"));
    }
    ms(1000).await;
    c.push((
        "wrong-host-ignored",
        v.title().is_some_and(|t| t == "mmb-tls-error"),
    ));
    c.push(("content-not-loaded", !body.contains("fixture root")));
    // 10.14: a token only works in the view that showed it, and a refusal keeps it alive.
    let other = crate::web_ctx::new_view();
    let refused = crate::crash_tls::try_proceed(&other, &href);
    ms(800).await;
    c.push((
        "wrong-view-ignored",
        refused && other.uri().is_none_or(|u| !u.contains("127.0.0.1")),
    ));
    // 10.14: an expired token is ignored; a fresh interstitial gets a fresh token.
    crate::crash_tls::lab_age_tokens();
    v.load_uri(&href);
    ms(1000).await;
    c.push((
        "expired-token-ignored",
        v.title().is_some_and(|t| t == "mmb-tls-error"),
    ));
    v.load_uri("about:blank");
    ms(500).await;
    v.load_uri(&failing);
    c.push((
        "fresh-interstitial",
        wait(|| v.title().is_some_and(|t| t == "mmb-tls-error")).await,
    ));
    ms(500).await;
    let old = href;
    let href = js(&v, "document.getElementById('proceed').href").await;
    c.push(("fresh-token-differs", href != old && !href.is_empty()));
    // Same path as the button: a navigation to the link target hits the policy handler.
    v.load_uri(&href);
    c.push((
        "proceed-loads",
        wait(|| v.title().is_some_and(|t| t == "Root")).await,
    ));
    let page = js(&v, "document.body.innerText").await;
    c.push(("real-content", page.contains("mmbrowser fixture root")));
    let _ = std::fs::remove_dir_all(&dir);
    report("lab-tls", &c);
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(2500).await;
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        match view {
            Some(v) if crate::util::flag("--lab-crash") => crash(v).await,
            Some(v) => tls(v).await,
            None => report("lab-crash", &[("live-view", false)]),
        }
    });
}
