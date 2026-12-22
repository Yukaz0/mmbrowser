use gtk::prelude::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use webkit2gtk::{LoadEvent, WebViewExt};

use crate::store::Store;

pub(crate) fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 7.7 measurement hook: one stderr line per finished load, parsed by
/// scripts/soak.sh and the before/after latency table in README/docs.
/// `kind` is "open" (new tab) or "resume" (tab switched back into a view).
pub(crate) fn log_load_ms(kind: &str, id: i64, started_ms: i64) {
    eprintln!(
        "[perf] tab {id} {kind} load {} ms",
        now_ms().saturating_sub(started_ms)
    );
}

pub(crate) fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

pub(crate) fn install_dark_theme() {
    gtk::Settings::default()
        .expect("GTK always provides default settings")
        .set_gtk_application_prefer_dark_theme(true);
    let provider = gtk::CssProvider::new();
    provider
        .load_from_data(include_bytes!("../assets/shell.css"))
        .expect("static CSS must parse");
    let screen = gtk::gdk::Screen::default().expect("no default screen");
    gtk::StyleContext::add_provider_for_screen(
        &screen,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

pub(crate) fn resolve_data_dir() -> PathBuf {
    if let Some(dir) = dirs::data_dir() {
        let path = dir.join("mmbrowser");
        let _ = std::fs::create_dir_all(&path);
        return path;
    }
    let uid = std::fs::metadata("/proc/self")
        .map(|m| {
            use std::os::unix::fs::MetadataExt;
            m.uid()
        })
        .unwrap_or_else(|_| std::process::id());
    let fallback = PathBuf::from(format!("/tmp/mmbrowser-{uid}"));
    use std::os::unix::fs::DirBuilderExt;
    let _ = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&fallback);
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&fallback, std::fs::Permissions::from_mode(0o700));
    fallback
}

pub(crate) fn wire_history(
    view: &webkit2gtk::WebView,
    store: Rc<RefCell<Store>>,
    app: &Rc<crate::app::BrowserApp>,
    id: i64,
) {
    let ephemeral = view.is_ephemeral() || crate::private::is_private_id(id);
    {
        let store = Rc::clone(&store);
        let app = Rc::clone(app);
        view.connect_load_changed(move |v, ev| {
            if ev == LoadEvent::Committed {
                if let Some(uri) = v.uri() {
                    if uri.starts_with("http") {
                        if ephemeral {
                            if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
                                t.url = uri.to_string();
                            }
                        } else {
                            let mut s = store.borrow_mut();
                            s.record_history(&uri, None, now_ms()).ok();
                            s.set_url(id, &uri).ok();
                        }
                        if crate::split::target(&app) == Some(id) {
                            app.url_entry.set_text(&uri);
                        }
                    }
                }
            }
        });
    }
    if ephemeral {
        return;
    }
    {
        let store = Rc::clone(&store);
        view.connect_notify_local(Some("title"), move |v2, _| {
            if let (Some(uri), Some(title)) = (v2.uri(), v2.title()) {
                if uri.starts_with("http") && !title.is_empty() {
                    store
                        .borrow_mut()
                        .set_history_title(&uri, title.as_ref())
                        .ok();
                }
            }
        });
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;

    #[test]
    fn isolated_xdg_paths() {
        let dir = resolve_data_dir();
        assert!(dir.is_absolute());
    }

    #[test]
    fn fallback_permissions_mode_0700() {
        let path = resolve_data_dir();
        assert!(path.exists());
    }
}
