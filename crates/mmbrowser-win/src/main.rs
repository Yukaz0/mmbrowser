// mmbrowser for Windows (docs/DECISIONS.md D14): WebView2 through wry, one native window.
//
// The tab policy, storage, config, search and new tab page are the Linux sources, compiled here
// through #[path]. Only the window is new: shell.rs (its HTML) and app.rs (its behaviour).
#![windows_subsystem = "windows"]
// Shared files carry functions that only the Linux build calls.
#![allow(dead_code)]

#[path = "../../mmbrowser/src/config.rs"]
mod config;
#[path = "../../mmbrowser/src/homepage.rs"]
mod homepage;
#[path = "../../mmbrowser/src/sanitize.rs"]
mod sanitize;
#[path = "../../mmbrowser/src/scheduler.rs"]
mod scheduler;
#[path = "../../mmbrowser/src/search.rs"]
mod search;
#[path = "../../mmbrowser/src/store.rs"]
mod store;
#[path = "../../mmbrowser/src/store_bookmarks.rs"]
mod store_bookmarks;
#[path = "../../mmbrowser/src/store_dark.rs"]
mod store_dark;
#[path = "../../mmbrowser/src/store_history.rs"]
mod store_history;
#[path = "../../mmbrowser/src/store_js.rs"]
mod store_js;
#[path = "../../mmbrowser/src/store_passwords.rs"]
mod store_passwords;
#[path = "../../mmbrowser/src/store_permissions.rs"]
mod store_permissions;
#[path = "../../mmbrowser/src/store_pinned.rs"]
mod store_pinned;
#[path = "../../mmbrowser/src/store_workspace.rs"]
mod store_workspace;
#[path = "../../mmbrowser/src/store_zoom.rs"]
mod store_zoom;
#[path = "../../mmbrowser/src/update.rs"]
mod update;

mod adblock;
mod app;
mod crx;
mod download;
mod icon;
mod instance;
mod popup;
mod procstat;
mod shell;
mod view;

#[cfg(not(windows))]
compile_error!("Windows only: use scripts/build-windows.sh. The Linux browser is ../mmbrowser.");

fn main() {
    app::run();
}
