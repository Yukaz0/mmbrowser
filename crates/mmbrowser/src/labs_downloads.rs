// --lab-downloads: cancel, retry and filename-collision acceptance against
// scripts/fixture_server.py (/slow/<name>, /download/<name>). Run with
// `--url http://127.0.0.1:PORT/` and XDG_DOWNLOAD_DIR / MM_DOWNLOAD_DIR in a scratch dir.
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::{DownloadExt, WebViewExt, glib};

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
        let bar = &app.extras.download_bar.root;
        check("bar shows after a download", bar.is_visible());
        bar.hide();
        check("first same.txt", dir.join("same.txt").exists());
        check("second same (1).txt", dir.join("same (1).txt").exists());

        // 4. dialog rows build from the list.
        let list = gtk::ListBox::new();
        crate::download::populate_downloads(&app, &list);
        let (rows, n) = (list.children().len(), app.extras.downloads.borrow().len());
        check("dialog rows match items", rows == n);

        // 5. page-initiated download requires confirm prompt and writes nothing if cancelled (10.15).
        let view = app.tabs.borrow().values().find_map(|t| t.view.clone());
        if let Some(v) = view {
            let dl_url = format!("{base}/download/prompted.txt");
            v.load_uri(&dl_url);
            let prompt_seen = wait(10, || {
                gtk::Window::list_toplevels().iter().any(|w| {
                    w.downcast_ref::<gtk::Window>()
                        .and_then(|win| win.title())
                        .as_deref()
                        == Some("Confirm download")
                })
            })
            .await;
            check("page download shows confirm prompt", prompt_seen);
            check(
                "not written before confirm",
                !dir.join("prompted.txt").exists(),
            );
            for w in gtk::Window::list_toplevels() {
                if let Ok(d) = w.downcast::<gtk::Dialog>()
                    && d.title().as_deref() == Some("Confirm download")
                {
                    d.response(gtk::ResponseType::Cancel);
                }
            }
            let cancelled = wait(5, || {
                app.extras
                    .downloads
                    .borrow()
                    .iter()
                    .any(|i| i.filename == "prompted.txt" && i.cancelled)
            })
            .await;
            check("cancelled prompt cancels download", cancelled);
            check(
                "cancelled prompt leaves no file",
                !dir.join("prompted.txt").exists(),
            );
            check("no bar for a cancelled download", !bar.is_visible());

            // 6. "Save as…" writes where the file dialog says.
            v.load_uri(&dl_url);
            let answer = |title: &'static str, r: gtk::ResponseType, file: Option<PathBuf>| {
                let find = move || {
                    let mut all = gtk::Window::list_toplevels().into_iter();
                    all.find_map(|w| {
                        let d = w.downcast::<gtk::Dialog>().ok()?;
                        (d.is_visible() && d.title().as_deref() == Some(title)).then_some(d)
                    })
                };
                async move {
                    let seen = wait(10, || find().is_some()).await;
                    if let (Some(d), Some(f)) = (find(), &file)
                        && let Some(fc) = d.dynamic_cast_ref::<gtk::FileChooser>()
                    {
                        fc.set_current_folder(f.parent().unwrap_or(f));
                        fc.set_current_name(&f.file_name().unwrap_or_default().to_string_lossy());
                        ms(500).await;
                    }
                    // Not from here: the file dialog runs its own loop inside this answer.
                    glib::idle_add_local_once(move || {
                        if let Some(d) = find() {
                            d.response(r);
                        }
                    });
                    seen
                }
            };
            let other = dir.join("picked");
            let _ = std::fs::create_dir_all(&other);
            let file = other.join("mine.txt");
            check(
                "asks again",
                answer("Confirm download", gtk::ResponseType::Other(1), None).await,
            );
            check(
                "file dialog opens",
                answer("Save file", gtk::ResponseType::Accept, Some(file.clone())).await,
            );
            check(
                "saved as picked",
                wait(10, || {
                    bar.is_visible() && std::fs::metadata(&file).is_ok_and(|m| m.len() > 0)
                })
                .await,
            );
        }

        let verdict = if fails.is_empty() { "PASS" } else { "FAIL" };
        println!("[lab-downloads] failed={fails:?} SUMMARY: {verdict}");
        gtk::main_quit();
    });
}
