// Phase 1 spike (docs/ROADMAP.md 1.1-1.5): the ONE experiment that decides
// the project — does destroying a WebKitWebView terminate its web process
// and return RAM?
//
// Timeline (all automatic, no clicking):
//   t=8s   print web-process table + total RSS          (task 1.2)
//   t=10s  snapshot tab 0 -> /tmp/mmb-spike-snap.png    (task 1.5)
//   t=12s  destroy last tab's view                      (task 1.4a)
//   t=20s  print table + RSS again, delta, quit         (task 1.4b)
//
// Usage: spike --tabs 3 --url https://en.wikipedia.org/wiki/Browser_engine
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::{
    gio, glib, CacheModel, LoadEvent, SnapshotOptions, SnapshotRegion, WebContext, WebContextExt,
    WebViewExt,
};

fn rss_kb_self() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("VmRSS:") {
            return v.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
        }
    }
    0
}

/// (count, total_rss_kb, total_pss_kb) of WebKit web processes currently alive.
/// PSS counts shared pages fairly (split between sharers) — the honest metric
/// for marginal per-tab cost. RSS is what the process maps, not what it owns.
fn web_processes() -> (usize, u64, u64) {
    let mut count = 0usize;
    let mut rss = 0u64;
    let mut pss = 0u64;
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return (0, 0, 0);
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(pid) = name
            .to_str()
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
        else {
            continue;
        };
        let Ok(comm) = std::fs::read_to_string(format!("/proc/{pid}/comm")) else {
            continue;
        };
        if !comm.trim().starts_with("WebKitWebProces") {
            continue;
        }
        count += 1;
        if let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) {
            for line in status.lines() {
                if let Some(v) = line.strip_prefix("VmRSS:") {
                    rss += v
                        .trim()
                        .trim_end_matches(" kB")
                        .trim()
                        .parse::<u64>()
                        .unwrap_or(0);
                }
            }
        }
        if let Ok(sm) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
            for line in sm.lines() {
                if let Some(v) = line.strip_prefix("Pss:") {
                    pss += v
                        .trim()
                        .trim_end_matches(" kB")
                        .trim()
                        .parse::<u64>()
                        .unwrap_or(0);
                }
            }
        }
    }
    (count, rss, pss)
}

fn report(tag: &str) {
    let (n, web_rss, web_pss) = web_processes();
    let ui_kb = rss_kb_self();
    println!(
        "[{tag}] web_processes={n} web_rss={} MB web_pss={} MB ui_rss={} MB",
        web_rss / 1024,
        web_pss / 1024,
        ui_kb / 1024
    );
}

fn arg(flag: &str, default: &str) -> String {
    let a: Vec<String> = std::env::args().collect();
    a.iter()
        .position(|x| x == flag)
        .and_then(|i| a.get(i + 1))
        .cloned()
        .unwrap_or(default.into())
}

fn main() {
    let tabs: usize = arg("--tabs", "3").parse().unwrap_or(3);
    let url = arg("--url", "https://en.wikipedia.org/wiki/Browser_engine");

    gtk::init().expect("gtk init");

    // --cache-model viewer|browser (default: browser = WebKit's own default).
    // Must run BEFORE any WebView is realized so all views share the setting.
    let model = arg("--cache-model", "browser");
    let ctx = WebContext::default().expect("default web context");
    match model.as_str() {
        "viewer" => ctx.set_cache_model(CacheModel::DocumentViewer),
        "browser" => ctx.set_cache_model(CacheModel::WebBrowser),
        other => panic!("--cache-model must be viewer|browser, got {other}"),
    }
    println!(
        "[cfg] cache_model={model} readback={:?} compositing_env={:?}",
        ctx.cache_model(),
        std::env::var("WEBKIT_DISABLE_COMPOSITING_MODE").ok()
    );

    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_default_size(1100, 720);
    window.set_title(&format!("mmb spike: {tabs} tabs"));
    let notebook = gtk::Notebook::new();
    window.add(&notebook);

    let mut views = Vec::new();
    for i in 0..tabs {
        let view = webkit2gtk::WebView::new();
        let idx = i;
        view.connect_load_changed(move |v, ev| match ev {
            LoadEvent::Committed => println!("[load] tab {idx} COMMITTED uri={:?}", v.uri()),
            LoadEvent::Finished => println!("[load] tab {idx} FINISHED"),
            _ => {}
        });
        view.load_uri(&url);
        notebook.append_page(&view, Some(&gtk::Label::new(Some(&format!("tab {i}")))));
        views.push(view);
    }
    notebook.show_all();
    window.show();

    let snap_path = String::from("/tmp/mmb-spike-snap.png");
    let last = tabs - 1;

    // t=8s: process table (task 1.2)
    glib::timeout_add_local_once(Duration::from_secs(8), || report("t+8s BEFORE"));
    // t=10s: snapshot tab 0 (task 1.5)
    {
        let v0 = views[0].clone();
        let snap_path = snap_path.clone();
        glib::timeout_add_local_once(Duration::from_secs(10), move || {
            v0.snapshot(
                SnapshotRegion::Visible,
                SnapshotOptions::NONE,
                None::<&gio::Cancellable>,
                move |res| match res {
                    Ok(surface) => {
                        let mut f = std::io::BufWriter::new(
                            std::fs::File::create(&snap_path).expect("create png"),
                        );
                        match surface.write_to_png(&mut f) {
                            Ok(()) => println!("[snap] wrote {snap_path}"),
                            Err(e) => println!("[snap] FAIL write: {e:?}"),
                        }
                    }
                    Err(e) => println!("[snap] FAIL snapshot: {e:?}"),
                },
            );
        });
    }
    // t=12s: destroy last tab (task 1.4a)
    {
        let nb = notebook.clone();
        let doomed = views[last].clone();
        glib::timeout_add_local_once(Duration::from_secs(12), move || {
            println!("[destroy] removing tab {last}");
            nb.remove_page(Some(last as u32));
            // gtk 0.18: destroy() is unsafe (widget may still be referenced).
            // Safe here: we hold the only refs (page removed, closure drops doomed).
            unsafe { doomed.destroy() };
            drop(doomed);
        });
    }
    // t=20s: measure + quit (task 1.4b)
    glib::timeout_add_local_once(Duration::from_secs(20), || {
        report("t+20s AFTER");
        gtk::main_quit();
    });

    gtk::main();
}
