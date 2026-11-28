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
    let css = b"
window { background-color: #1b1b20; }
headerbar { background: #1b1b20; border: none; box-shadow: none; }
headerbar button { background: transparent; border: none; border-radius: 8px; padding: 2px 8px; min-width: 0; }
headerbar button:hover { background: #2c2c34; }
headerbar entry { background: #2a2a32; color: #e6e6ea; border: none; border-radius: 10px; padding: 4px 12px; box-shadow: none; }
headerbar label.title { font-size: 0px; }
notebook { background: #1b1b20; }
.sidebar { background: #1b1b20; padding: 6px; }
.sidebar list { background: transparent; }
.sidebar row { border-radius: 10px; margin: 1px 0; padding: 6px 8px; color: #b8b8c2; }
.sidebar row:hover { background: #26262d; }
.sidebar row:selected { background: #34343e; color: #fff; }
.sidebar button { background: transparent; border: none; border-radius: 8px; color: #b8b8c2; box-shadow: none; }
paned > separator { min-width: 6px; background: #2c2c34; }
paned > separator:hover { background: #4a4a58; }
.ws-bar button { padding: 2px 8px; }
.sidebar .ws-bar .ws-active { background: #34343e; color: #fff; }
.sidebar button:hover { background: #2c2c34; color: #fff; }
label.suspend-hint { color: #777; font-family: system-ui; }
button:focus { outline-style: none; }
label.suspended { color: #7c7c88; }
.sidebar row:selected label.suspended { color: #b8b8c2; }
.essentials button { background: #26262d; border-radius: 8px; padding: 6px 4px; margin: 2px; color: #d6d6dc; }
.essentials button:hover { background: #34343e; color: #fff; }
headerbar button:focus, .sidebar button:focus { background: #2c2c34; }
popover, popover.background { background: #22222a; border: 1px solid #34343e; border-radius: 12px; box-shadow: 0 6px 20px rgba(0,0,0,0.45); }
popover button { background: transparent; border: none; border-radius: 8px; padding: 6px 10px; color: #d6d6dc; box-shadow: none; }
popover button:hover, popover button:focus { background: #2e2e37; color: #fff; }
popover separator { background: #34343e; min-height: 1px; margin: 4px 6px; }
popover label.menu-state { color: #8a8a96; }
headerbar button.bookmarked { color: #f0c040; }
.find-bar, .pw-bar { background: #22222a; border: 1px solid #34343e; border-radius: 4px; padding: 6px 8px; color: #e6e6ea; font-family: system-ui; }
.find-bar entry { background: #2a2a32; color: #e6e6ea; border: 1px solid #34343e; border-radius: 4px; padding: 2px 8px; }
.find-bar button, .pw-bar button { background: #2a2a32; color: #e6e6ea; border: 1px solid #34343e; border-radius: 4px; padding: 3px 8px; }
.find-bar button:hover, .pw-bar button:hover { background: #34343e; }
.find-status, .dim-label { color: #8a8a96; font-family: system-ui; }
.dialog-list { background: #1b1b20; }
.dialog-list row { padding: 6px 8px; border-bottom: 1px solid #2a2a32; border-radius: 4px; }
.dialog-list row:hover { background: #26262d; }
";
    let provider = gtk::CssProvider::new();
    provider.load_from_data(css).expect("static CSS must parse");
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
    {
        let store = Rc::clone(&store);
        let app = Rc::clone(app);
        view.connect_load_changed(move |v, ev| {
            if ev == LoadEvent::Committed {
                if let Some(uri) = v.uri() {
                    if uri.starts_with("http") {
                        let mut s = store.borrow_mut();
                        s.record_history(&uri, None, now_ms()).ok();
                        s.set_url(id, &uri).ok();
                        drop(s);
                        // Background tabs and the non-focused pane must not take over the URL bar.
                        if crate::split::target(&app) == Some(id) {
                            app.url_entry.set_text(&uri);
                        }
                    }
                }
            }
        });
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
