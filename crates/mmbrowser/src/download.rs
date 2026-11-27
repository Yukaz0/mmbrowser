use gtk::prelude::*;
use std::path::PathBuf;
use std::rc::Rc;
use webkit2gtk::{DownloadExt, WebContextExt};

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

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub filename: String,
    pub path: PathBuf,
    pub progress: f64,
    pub done: bool,
    pub failed: bool,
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
            });
            i
        };
        {
            let list = Rc::clone(&list);
            download.connect_decide_destination(move |d, suggested| {
                let safe_name = sanitize_download_filename(suggested);
                let path = dir.join(&safe_name);
                if let Some(item) = list.borrow_mut().get_mut(idx) {
                    item.filename = safe_name;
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
            download.connect_failed(move |_d, _err| {
                if let Some(item) = list.borrow_mut().get_mut(idx) {
                    item.failed = true;
                }
            });
        }
        {
            let list = Rc::clone(&list);
            download.connect_finished(move |_d| {
                if let Some(item) = list.borrow_mut().get_mut(idx) {
                    item.done = true;
                    item.progress = 1.0;
                }
                eprintln!("[download] finished");
            });
        }
    });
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
    fn download_dir_resolution_precedence() {
        let temp = std::env::temp_dir().join(format!("test-dl-{}", std::process::id()));
        let resolved = resolve_download_dir(Some(temp.to_str().unwrap()));
        assert_eq!(resolved, temp);
        let _ = std::fs::remove_dir_all(&temp);
    }
}
