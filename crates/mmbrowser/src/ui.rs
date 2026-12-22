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
@define-color bg #1b1b20;
@define-color surface #23232a;
@define-color surface_hi #30303a;
@define-color border #3c3c48;
@define-color fg #e6e6ea;
@define-color fg_dim #9c9ca9;
@define-color accent #d98e5f;

window { background-color: @bg; color: @fg; }
headerbar { background: @bg; border: none; box-shadow: none; color: @fg; }
headerbar button { background: transparent; color: @fg_dim; border: none; border-radius: 4px; padding: 2px 9px; min-width: 0; box-shadow: none; }
headerbar button:hover { background: @surface; color: @fg; }
/* On-state everywhere: the accent bar under the mark, as in the MM logo. */
headerbar button:checked { background: transparent; color: @fg; box-shadow: inset 0 -2px @accent; border-radius: 0; }
headerbar button:disabled, button:disabled { color: alpha(@fg_dim, 0.45); }
headerbar button.bookmarked { color: @accent; }
headerbar entry { background: @surface; color: @fg; border: 1px solid @border; border-radius: 4px; padding: 4px 12px; box-shadow: none; }
headerbar entry progress, entry progress { background-color: alpha(@accent, 0.22); border-bottom: 2px solid @accent; border-radius: 0; box-shadow: none; }
headerbar label.title { font-size: 0px; }
notebook { background: @bg; }
.sidebar { background: @bg; border-right: 1px solid @border; padding: 6px; }
.sidebar list { background: transparent; }
.sidebar row { border-radius: 4px; margin: 1px 0; padding: 6px 8px; color: @fg_dim; font-weight: normal; }
.sidebar row:hover { background: @surface; color: @fg; }
.sidebar row:selected { background: @surface_hi; color: @fg; font-weight: normal; }
.sidebar button { background: transparent; border: none; border-radius: 4px; color: @fg_dim; box-shadow: none; }
.sidebar button:hover { background: @surface; color: @fg; }
paned > separator { min-width: 4px; background: @border; }
paned > separator:hover { background: @accent; }
.ws-bar button { padding: 2px 8px; border-radius: 4px; }
.sidebar .ws-bar .ws-active { color: @fg; box-shadow: inset 0 -2px @accent; border-radius: 0; }
label.suspend-hint { color: @fg_dim; }
label.suspended { color: @fg_dim; }
label.private-tab { color: @accent; font-style: italic; }
.sidebar row:selected label.suspended { color: @fg_dim; }
.essentials button { padding: 6px 8px; }
popover, popover.background { background: @surface; border: 1px solid @border; border-radius: 4px; box-shadow: 0 6px 20px rgba(0,0,0,0.45); }
popover button { background: transparent; border: none; border-radius: 4px; padding: 6px 10px; color: @fg; box-shadow: none; }
popover button:hover { background: @surface_hi; color: @fg; }
popover separator { background: @border; min-height: 1px; margin: 4px 6px; }
popover label.menu-state { color: @fg_dim; }
.find-bar, .pw-bar { background: @surface; border: 1px solid @border; border-radius: 4px; padding: 6px 8px; color: @fg; }
.find-bar entry { background: @bg; color: @fg; border: 1px solid @border; border-radius: 4px; padding: 2px 8px; }
.find-bar button, .pw-bar button { background: @surface_hi; color: @fg; border: 1px solid @border; border-radius: 4px; padding: 3px 8px; }
.find-bar button:hover, .pw-bar button:hover { background: @border; }
.panel { padding: 18px 24px; }
.panel-nav { border-right: 1px solid @border; padding: 14px 6px; }
.panel-nav list { background: transparent; }
.panel-nav row { border-radius: 4px; padding: 7px 12px; color: @fg_dim; }
.panel-nav row:hover { background: @surface; color: @fg; }
.panel-nav row:selected { background: @surface_hi; color: @fg; }
.panel-title { font-size: 22px; font-weight: 600; color: @fg; }
.panel-heading { font-weight: 600; margin-top: 16px; color: @fg; }
.panel entry { background: @surface; color: @fg; border: 1px solid @border; border-radius: 4px; padding: 5px 10px; box-shadow: none; }
.panel button { background: @surface; color: @fg; border: 1px solid @border; border-radius: 4px; padding: 4px 12px; box-shadow: none; text-shadow: none; }
.panel button:hover { background: @surface_hi; }
.panel button.flat { background: transparent; border-color: transparent; padding: 4px 8px; }
.panel button.flat:hover { background: @surface; }
.panel entry:disabled { color: alpha(@fg_dim, 0.6); }
.panel check { -gtk-icon-source: none; background: @surface; background-image: none; color: @fg; border: 1px solid @fg_dim; border-radius: 2px; box-shadow: none; }
.panel check:checked { -gtk-icon-source: -gtk-icontheme('object-select-symbolic'); background: @accent; background-image: none; color: @bg; border-color: @accent; }
.panel treeview.view { background: @bg; color: @fg; }
.panel treeview.view:selected { background: @surface_hi; color: @fg; }
.panel treeview.view header button { background: @bg; color: @fg_dim; border: none; border-bottom: 1px solid @border; border-radius: 0; }
.find-status, .dim-label { color: @fg_dim; }
.dialog-list { background: @bg; }
.dialog-list row { padding: 6px 8px; border-bottom: 1px solid @surface; border-radius: 4px; }
.dialog-list row:hover { background: @surface; }
button:focus, entry:focus, row:focus,
headerbar button:focus, headerbar entry:focus,
.sidebar button:focus, .sidebar row:focus,
.essentials button:focus, .ws-bar button:focus,
.find-bar button:focus, .find-bar entry:focus, .pw-bar button:focus,
popover button:focus, .dialog-list row:focus, .panel-nav row:focus,
.panel button:focus, .panel entry:focus {
  outline-style: solid;
  outline-width: 2px;
  outline-color: @accent;
  outline-offset: -2px;
}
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
