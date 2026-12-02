use std::cell::RefCell;
use std::fs::OpenOptions;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use webkit2gtk::{DownloadError, DownloadExt, URIRequestExt, WebContextExt};

use crate::app::BrowserApp;
pub(crate) use crate::download_ui::populate_downloads;
use crate::ui::resolve_data_dir;

const MAX_UNIQUE_ATTEMPTS: usize = 10_000;

fn is_bidi_format(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
    )
}

pub(crate) fn sanitize_download_filename(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "download".to_string();
    }
    let raw_name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);

    let mut filtered: String = raw_name
        .chars()
        .filter(|&c| !c.is_control() && !is_bidi_format(c) && c != '/' && c != '\\' && c != '\0')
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

pub(crate) fn resolve_download_dir(cfg_dir: Option<&str>) -> PathBuf {
    let fallback = resolve_data_dir().join("downloads");
    let candidates: Vec<PathBuf> = [
        cfg_dir.map(PathBuf::from),
        std::env::var_os("MM_DOWNLOAD_DIR").map(PathBuf::from),
        dirs::download_dir(),
        Some(fallback.clone()),
    ]
    .into_iter()
    .flatten()
    .collect();
    for dir in &candidates {
        if std::fs::create_dir_all(dir).is_ok() {
            if dir == &fallback {
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
            return dir.clone();
        }
    }
    fallback
}

/// Atomically reserve "name", "stem (1).ext", ... with O_CREAT | O_EXCL so symlinks
/// and concurrent downloads cannot hijack the destination.
pub(crate) fn reserve_unique_path(dir: &Path, name: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 0..=MAX_UNIQUE_ATTEMPTS {
        let candidate = if n == 0 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({n}){ext}"))
        };
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free download filename",
    ))
}

#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub filename: String,
    pub path: PathBuf,
    pub reserved: bool,
    pub progress: f64,
    pub done: bool,
    pub failed: bool,
    pub cancelled: bool,
    pub uri: String,
    pub download: Option<webkit2gtk::Download>,
}

fn accept_destination(
    d: &webkit2gtk::Download,
    dir: &Path,
    safe_name: &str,
    list: &Rc<RefCell<Vec<DownloadItem>>>,
    idx: usize,
) {
    if list
        .borrow()
        .get(idx)
        .is_some_and(|i| i.cancelled || i.failed)
    {
        return;
    }
    match reserve_unique_path(dir, safe_name) {
        Ok(path) => {
            if let Some(item) = list.borrow_mut().get_mut(idx) {
                item.filename = path.file_name().map_or_else(
                    || safe_name.to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                item.path = path.clone();
                item.reserved = true;
            }
            d.set_allow_overwrite(true);
            d.set_destination(&path.to_string_lossy());
        }
        Err(e) => {
            eprintln!("[download] reserve failed: {e}");
            d.cancel();
        }
    }
}

pub(crate) fn needs_confirm_prompt(has_web_view: bool) -> bool {
    has_web_view
}

pub(crate) fn connect_downloads(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    let ctx = crate::web_ctx::get();
    ctx.connect_download_started(move |_ctx, download| {
        let dir = me.download_dir.clone();
        let list = Rc::clone(&me.extras.downloads);
        let uri = download
            .request()
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        let idx = {
            let mut v = list.borrow_mut();
            let i = v.len();
            v.push(DownloadItem {
                filename: "download".to_string(),
                path: dir.join("download"),
                reserved: false,
                progress: 0.0,
                done: false,
                failed: false,
                cancelled: false,
                uri: uri.clone(),
                download: Some(download.clone()),
            });
            i
        };
        {
            let list = Rc::clone(&list);
            let win = me.window.clone();
            download.connect_decide_destination(move |d, suggested| {
                let safe_name = sanitize_download_filename(suggested);
                if let Some(item) = list.borrow_mut().get_mut(idx) {
                    item.filename = safe_name.clone();
                }
                if needs_confirm_prompt(d.web_view().is_some()) {
                    let (d2, dir2, list2, name2) =
                        (d.clone(), dir.clone(), Rc::clone(&list), safe_name.clone());
                    crate::download_ui::confirm_download_prompt(
                        &win,
                        &safe_name,
                        &uri,
                        &dir,
                        move |accepted| {
                            if accepted {
                                accept_destination(&d2, &dir2, &name2, &list2, idx);
                            } else {
                                d2.cancel();
                            }
                        },
                    );
                } else {
                    accept_destination(d, &dir, &safe_name, &list, idx);
                }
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
                let path = list.borrow_mut().get_mut(idx).and_then(|item| {
                    item.failed = !cancelled;
                    item.cancelled = cancelled;
                    item.reserved.then(|| item.path.clone())
                });
                entry.set_placeholder_text(None);
                if cancelled {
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

pub(crate) fn retry_download(uri: &str) {
    let _ = crate::web_ctx::get().download_uri(uri);
}

#[path = "download_tests.rs"]
#[cfg(test)]
mod download_tests;
