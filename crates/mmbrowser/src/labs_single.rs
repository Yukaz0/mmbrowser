// --lab-single-instance: this process is the primary. It spawns itself with a URL
// (a normal second launch), and checks that the child exited 0 and that the URL
// arrived as a new tab here. A no-URL forward must exit 0 without adding a tab.
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use webkit2gtk::glib;

use crate::app::BrowserApp;

async fn second_launch(args: &[&str]) -> Option<i32> {
    let mut c = Command::new(std::env::current_exe().ok()?)
        .args(args)
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    for _ in 0..100 {
        if let Ok(Some(st)) = c.try_wait() {
            return st.code();
        }
        glib::timeout_future(Duration::from_millis(100)).await;
    }
    let _ = c.kill();
    None
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        glib::timeout_future(Duration::from_secs(2)).await;
        let before = app.tab_ids().len();
        let url = "http://127.0.0.1:9/forwarded-by-second-launch";
        let code = second_launch(&[url]).await;
        glib::timeout_future(Duration::from_millis(300)).await;
        let ids = app.tab_ids();
        let has_url = ids.iter().any(|id| {
            app.store
                .borrow()
                .get(*id)
                .map(|r| r.url.contains("forwarded-by-second-launch"))
                .unwrap_or(false)
        });
        eprintln!(
            "[lab-single] second exit={code:?} tabs {before}->{}",
            ids.len()
        );
        let code2 = second_launch(&[]).await;
        let after_empty = app.tab_ids().len();

        // 10.16: a stalled client that never sends '\n' must not block a concurrent launch.
        let stalled_stream = crate::single_instance::sock_path()
            .and_then(|p| std::os::unix::net::UnixStream::connect(p).ok());
        let t0 = std::time::Instant::now();
        let code3 = second_launch(&[]).await;
        let elapsed_ms = t0.elapsed().as_millis();
        drop(stalled_stream);

        let checks = [
            ("second-exit-0", code == Some(0)),
            ("tab-added", ids.len() == before + 1),
            ("tab-has-url", has_url),
            ("empty-exit-0", code2 == Some(0)),
            ("empty-no-tab", after_empty == ids.len()),
            (
                "stalled-client-nonblocking",
                code3 == Some(0) && elapsed_ms < 450,
            ),
        ];
        let ok = checks.iter().all(|(_, p)| *p);
        for (n, p) in &checks {
            eprintln!("[lab-single] {n}: {}", if *p { "ok" } else { "FAIL" });
        }
        println!(
            "[lab-single] checks={} SUMMARY: {}",
            checks.len(),
            if ok { "PASS" } else { "FAIL" }
        );
        gtk::main_quit();
    });
}
