use gtk::prelude::*;
use gtk::{gio, glib};
use std::path::PathBuf;
use std::rc::Rc;
use webkit2gtk::{DownloadError, DownloadExt, URIRequestExt, WebContextExt};

use crate::app::BrowserApp;
use crate::ui::resolve_data_dir;

/// Sanitizes suggested download filename: strips directory traversals and path
/// separators, strips control chars and leading dots, fallbacks to "download" if empty.
pub(crate) fn sanitize_download_filename(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "download".to_string();
    }
    let raw_name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);

    let mut filtered: String = raw_name
        .chars()
        .filter(|&c| !c.is_control() && c != '/' && c != '\\' && c != '\0')
        .collect();

    while filtered.starts_with('.') {
        filtered.remove(0);
    }
    let filtered = filtered.trim();

    if filtered.is_empty() {
        "download".to_string()
    } else {
        filtered.to_string()
    }
}

/// Phase 4.4: where downloads land. Config download_dir wins, then
/// MM_DOWNLOAD_DIR, then the platform Downloads dir, then data_dir/downloads,
/// then /tmp. Created on first use; failures fall through to the next candidate.
pub(crate) fn resolve_download_dir(cfg_dir: Option<&str>) -> PathBuf {
    let candidates: Vec<PathBuf> = [
        cfg_dir.map(PathBuf::from),
        std::env::var_os("MM_DOWNLOAD_DIR").map(PathBuf::from),
        dirs::download_dir(),
        Some(resolve_data_dir().join("downloads")),
        Some(PathBuf::from("/tmp")),
    ]
    .into_iter()
    .flatten()
    .collect();
    for dir in &candidates {
        if std::fs::create_dir_all(dir).is_ok() {
            return dir.clone();
        }
    }
    PathBuf::from("/tmp")
}

/// First free "name", "stem (1).ext", "stem (2).ext"... in `dir`.
pub(crate) fn unique_path(dir: &std::path::Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .expect("unbounded range")
}

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub filename: String,
    pub path: PathBuf,
    pub progress: f64,
    pub done: bool,
    pub failed: bool,
    pub cancelled: bool,
    /// Original request URI, used by Retry.
    pub uri: String,
    /// Live handle for Cancel.
    pub download: Option<webkit2gtk::Download>,
}

pub(crate) fn connect_downloads(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    let ctx =
        webkit2gtk::WebContext::default().expect("WebKit always provides a default web context");
    ctx.connect_download_started(move |_ctx, download| {
        let dir = me.download_dir.clone();
        let list = Rc::clone(&me.extras.downloads);
        let idx = {
            let mut v = list.borrow_mut();
            let i = v.len();
            v.push(DownloadItem {
                filename: "download".to_string(),
                path: dir.join("download"),
                progress: 0.0,
                done: false,
                failed: false,
                cancelled: false,
                uri: download
                    .request()
                    .and_then(|r| r.uri())
                    .map(|u| u.to_string())
                    .unwrap_or_default(),
                download: Some(download.clone()),
            });
            i
        };
        {
            let list = Rc::clone(&list);
            download.connect_decide_destination(move |d, suggested| {
                let safe_name = sanitize_download_filename(suggested);
                let path = unique_path(&dir, &safe_name);
                if let Some(item) = list.borrow_mut().get_mut(idx) {
                    item.filename = path
                        .file_name()
                        .map_or(safe_name, |n| n.to_string_lossy().into_owned());
                    item.path = path.clone();
                }
                d.set_destination(&path.to_string_lossy());
                true
            });
        }
        {
            let entry = me.url_entry.clone();
            let list = Rc::clone(&list);
            download.connect_estimated_progress_notify(move |d| {
                let p = d.estimated_progress();
                if let Some(item) = list.borrow_mut().get_mut(idx) {
                    item.progress = p;
                }
                if p > 0.0 && p < 1.0 {
                    entry.set_placeholder_text(Some(&format!(
                        "downloading {}%",
                        (p * 100.0) as i32
                    )));
                } else {
                    entry.set_placeholder_text(None);
                }
            });
        }
        {
            let list = Rc::clone(&list);
            let entry = me.url_entry.clone();
            download.connect_failed(move |_d, err| {
                let cancelled = err.matches(DownloadError::CancelledByUser);
                let path = list.borrow_mut().get_mut(idx).map(|item| {
                    item.failed = !cancelled;
                    item.cancelled = cancelled;
                    item.path.clone()
                });
                entry.set_placeholder_text(None);
                if cancelled {
                    // Drop the partial file so a retry gets the original name.
                    if let Some(p) = path {
                        let _ = std::fs::remove_file(p);
                    }
                }
            });
        }
        {
            let list = Rc::clone(&list);
            download.connect_finished(move |_d| {
                if let Some(item) = list.borrow_mut().get_mut(idx) {
                    item.download = None;
                    if !item.failed && !item.cancelled {
                        item.done = true;
                        item.progress = 1.0;
                    }
                }
                eprintln!("[download] finished");
            });
        }
    });
}

/// Row kinds last built + (item index, status label) per row.
type Shown = (Vec<u8>, Vec<(usize, gtk::Label)>);

fn status_text(i: &DownloadItem) -> String {
    if i.cancelled {
        "Cancelled".into()
    } else if i.failed {
        "Failed".into()
    } else if i.done {
        "Done".into()
    } else {
        format!("{}%", (i.progress * 100.0) as i32)
    }
}

/// Row layout changes only when this changes (not on every progress tick).
fn kind(i: &DownloadItem) -> u8 {
    (i.cancelled as u8) | ((i.failed as u8) << 1) | ((i.done as u8) << 2)
}

fn snapshot(app: &BrowserApp) -> Vec<DownloadItem> {
    app.extras.downloads.borrow().clone()
}

/// Fills `list` with one row per download (newest first) and keeps it live:
/// rows are rebuilt when an item changes state, progress labels update in
/// place. No RefCell borrow is held while building widgets or in handlers.
pub(crate) fn populate_downloads(app: &Rc<BrowserApp>, list: &gtk::ListBox) {
    let shown: Rc<std::cell::RefCell<Shown>> = Default::default();
    let tick = {
        // weak: a strong ref here would keep the closed dialog's list (and the timer) alive forever
        let (app, weak, shown) = (Rc::clone(app), list.downgrade(), Rc::clone(&shown));
        move || {
            let Some(list) = weak.upgrade() else {
                return;
            };
            let items = snapshot(&app);
            let sig: Vec<u8> = items.iter().map(kind).collect();
            if sig != shown.borrow().0 {
                for c in list.children() {
                    list.remove(&c);
                }
                let labels = build_rows(&list, &items);
                *shown.borrow_mut() = (sig, labels);
                list.show_all();
            }
            for (i, lbl) in shown.borrow().1.iter() {
                lbl.set_text(&status_text(&items[*i]));
            }
        }
    };
    tick();
    let weak = list.downgrade();
    glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
        if weak.upgrade().is_none() {
            return glib::ControlFlow::Break;
        }
        tick();
        glib::ControlFlow::Continue
    });
}

fn build_rows(list: &gtk::ListBox, items: &[DownloadItem]) -> Vec<(usize, gtk::Label)> {
    let mut labels = Vec::new();
    if items.is_empty() {
        let empty = gtk::Label::new(Some("No downloads in this session."));
        empty.style_context().add_class("dim-label");
        list.add(&empty);
    }
    for (i, item) in items.iter().enumerate().rev() {
        let hb = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let name = gtk::Label::new(Some(&item.filename));
        name.set_xalign(0.0);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let st = gtk::Label::new(Some(&status_text(item)));
        st.style_context().add_class("dim-label");
        hb.pack_start(&name, true, true, 0);
        hb.pack_start(&st, false, false, 6);
        if item.done {
            let open = gtk::Button::with_label("Open");
            let uri = gio::File::for_path(&item.path).uri();
            open.connect_clicked(move |_| {
                gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>).ok();
            });
            hb.pack_end(&open, false, false, 0);
        } else if item.failed || item.cancelled {
            let retry = gtk::Button::with_label("Retry");
            let uri = item.uri.clone();
            retry.set_sensitive(!uri.is_empty());
            retry.connect_clicked(move |b| {
                b.set_sensitive(false);
                retry_download(&uri);
            });
            hb.pack_end(&retry, false, false, 0);
        } else if let Some(d) = item.download.clone() {
            let cancel = gtk::Button::with_label("Cancel");
            cancel.connect_clicked(move |b| {
                b.set_sensitive(false);
                d.cancel();
            });
            hb.pack_end(&cancel, false, false, 0);
        }
        labels.push((i, st));
        let lr = gtk::ListBoxRow::new();
        lr.add(&hb);
        list.add(&lr);
    }
    labels
}

/// Retry = fresh download from the original URI; goes through the normal
/// `download-started` wiring (new list entry). WebKitGTK cannot resume.
pub(crate) fn retry_download(uri: &str) {
    if let Some(ctx) = webkit2gtk::WebContext::default() {
        let _ = ctx.download_uri(uri);
    }
}

#[cfg(test)]
mod download_tests {
    use super::*;

    #[test]
    fn download_filename_sanitization_rules() {
        assert_eq!(sanitize_download_filename("normal.pdf"), "normal.pdf");
        assert_eq!(sanitize_download_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_download_filename("..\\..\\boot.ini"), "boot.ini");
        assert_eq!(sanitize_download_filename(".hidden"), "hidden");
        assert_eq!(sanitize_download_filename("   "), "download");
        assert_eq!(sanitize_download_filename("\x00bad\x1fname"), "badname");
    }

    #[test]
    fn unique_path_appends_counter_before_extension() {
        let d = std::env::temp_dir().join(format!("test-uniq-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(unique_path(&d, "a.txt"), d.join("a.txt"));
        std::fs::write(d.join("a.txt"), "x").unwrap();
        assert_eq!(unique_path(&d, "a.txt"), d.join("a (1).txt"));
        std::fs::write(d.join("a (1).txt"), "x").unwrap();
        assert_eq!(unique_path(&d, "a.txt"), d.join("a (2).txt"));
        std::fs::write(d.join("noext"), "x").unwrap();
        assert_eq!(unique_path(&d, "noext"), d.join("noext (1)"));
        std::fs::write(d.join("x.tar.gz"), "x").unwrap();
        assert_eq!(unique_path(&d, "x.tar.gz"), d.join("x.tar (1).gz"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn download_dir_resolution_precedence() {
        let temp = std::env::temp_dir().join(format!("test-dl-{}", std::process::id()));
        let resolved = resolve_download_dir(Some(temp.to_str().unwrap()));
        assert_eq!(resolved, temp);
        let _ = std::fs::remove_dir_all(&temp);
    }
}
