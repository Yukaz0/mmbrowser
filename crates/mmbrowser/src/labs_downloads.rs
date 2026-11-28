// --lab-downloads: cancel, retry and filename-collision acceptance against
// scripts/fixture_server.py (/slow/<name>, /download/<name>). Run with
// `--url http://127.0.0.1:PORT/` and XDG_DOWNLOAD_DIR / MM_DOWNLOAD_DIR in a scratch dir.
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::{glib, DownloadExt, WebViewExt};

use crate::app::BrowserApp;

async fn ms(n: u64) {
    glib::timeout_future(Duration::from_millis(n)).await;
}

async fn wait(secs: u64, what: impl Fn() -> bool) -> bool {
    for _ in 0..secs * 10 {
        if what() {
            return true;
        }
        ms(100).await;
    }
    false
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(2000).await;
        let base = app
            .tabs
            .borrow()
            .values()
            .find_map(|t| t.view.clone())
            .and_then(|v| v.uri())
            .map(|u| u.trim_end_matches('/').to_string())
            .unwrap_or_default();
        let mut fails: Vec<&str> = Vec::new();
        let mut check = |name: &'static str, ok: bool| {
            println!(
                "[lab-downloads] {} {name}",
                if ok { "ok  " } else { "FAIL" }
            );
            if !ok {
                fails.push(name);
            }
        };
        let get = |i: usize| app.extras.downloads.borrow().get(i).cloned();
        let dir = app.download_dir.clone();

        // 1. start slow download, cancel mid-flight.
        crate::download::retry_download(&format!("{base}/slow/big.bin"));
        check(
            "slow download progressing",
            wait(10, || {
                get(0).is_some_and(|i| i.filename == "big.bin" && i.progress > 0.0)
            })
            .await,
        );
        if let Some(d) = get(0).and_then(|i| i.download) {
            d.cancel();
        }
        check(
            "cancelled state",
            wait(5, || get(0).is_some_and(|i| i.cancelled)).await,
        );
        let it = get(0).unwrap_or_else(|| unreachable!());
        check("cancel is not a failure", !it.failed && !it.done);
        check(
            "partial file removed",
            wait(5, || !dir.join("big.bin").exists()).await,
        );

        // 2. retry from the recorded URI -> completes under the original name.
        crate::download::retry_download(&it.uri);
        check(
            "retry completes",
            wait(40, || get(1).is_some_and(|i| i.done)).await,
        );
        let len = std::fs::metadata(dir.join("big.bin"))
            .map(|m| m.len())
            .unwrap_or(0);
        check("retried file is complete", len == 20 * 1024 * 1024);

        // 3. same file twice -> second gets " (1)".
        for _ in 0..2 {
            let n = app.extras.downloads.borrow().len();
            crate::download::retry_download(&format!("{base}/download/same.txt"));
            wait(10, || {
                app.extras.downloads.borrow().get(n).is_some_and(|i| i.done)
            })
            .await;
        }
        check("first same.txt", dir.join("same.txt").exists());
        check("second same (1).txt", dir.join("same (1).txt").exists());

        // 4. dialog rows build from the list.
        let list = gtk::ListBox::new();
        crate::download::populate_downloads(&app, &list);
        let (rows, n) = (list.children().len(), app.extras.downloads.borrow().len());
        check("dialog rows match items", rows == n);

        let verdict = if fails.is_empty() { "PASS" } else { "FAIL" };
        println!("[lab-downloads] failed={fails:?} SUMMARY: {verdict}");
        gtk::main_quit();
    });
}
