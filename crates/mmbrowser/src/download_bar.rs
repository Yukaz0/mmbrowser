// Tells the user a download ended: a bar in the window, and a desktop notification when the window
// is not in front.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::app::BrowserApp;

pub struct DownloadBar {
    pub root: gtk::Box,
    label: gtk::Label,
    open: gtk::Button,
    folder: gtk::Button,
    file: Rc<RefCell<PathBuf>>,
}

impl DownloadBar {
    pub fn build() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.style_context().add_class("pw-bar");
        root.set_halign(gtk::Align::End);
        root.set_valign(gtk::Align::End);
        root.set_margin_bottom(12);
        root.set_margin_end(12);
        let label = gtk::Label::new(None);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        label.set_max_width_chars(60);
        let button = |text| {
            let b = gtk::Button::with_label(text);
            b.set_focus_on_click(false);
            b
        };
        let (open, folder, close) = (button("Open"), button("Open folder"), button("Dismiss"));
        root.pack_start(&label, false, false, 0);
        for b in [&open, &folder, &close] {
            root.pack_start(b, false, false, 0);
        }
        root.show_all();
        root.hide();
        root.set_no_show_all(true);

        let file: Rc<RefCell<PathBuf>> = Default::default();
        for (b, whole_folder) in [(&open, false), (&folder, true)] {
            let (file, root) = (Rc::clone(&file), root.clone());
            b.connect_clicked(move |_| {
                let path = file.borrow();
                let target = if whole_folder {
                    path.parent()
                } else {
                    Some(path.as_path())
                };
                if let Some(t) = target {
                    let uri = gio::File::for_path(t).uri();
                    gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>).ok();
                }
                root.hide();
            });
        }
        let bar = root.clone();
        close.connect_clicked(move |_| bar.hide());
        Self {
            root,
            label,
            open,
            folder,
            file,
        }
    }
}

/// `private` downloads get no desktop notification: the desktop may keep those in a list.
pub(crate) fn ended(app: &BrowserApp, path: &std::path::Path, ok: bool, private: bool) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let text = if ok {
        format!("{name} is downloaded.")
    } else {
        format!("{name} could not be downloaded.")
    };
    let bar = &app.extras.download_bar;
    bar.label.set_text(&text);
    bar.open.set_visible(ok);
    bar.folder.set_visible(ok);
    *bar.file.borrow_mut() = path.to_path_buf();
    bar.root.show();
    if !private && !app.window.is_active() {
        notify(&text);
    }
}

fn notify(text: &str) {
    // The body may hold markup, and the name comes from a website.
    let body = crate::sanitize::escape_html(text);
    let args = (
        "mmbrowser",
        0u32,
        "folder-download",
        "Downloads",
        body.as_str(),
        Vec::<String>::new(),
        HashMap::<String, glib::Variant>::new(),
        -1i32,
    )
        .to_variant();
    glib::MainContext::default().spawn_local(async move {
        let sent = async {
            gio::bus_get_future(gio::BusType::Session)
                .await?
                .call_future(
                    Some("org.freedesktop.Notifications"),
                    "/org/freedesktop/Notifications",
                    "org.freedesktop.Notifications",
                    "Notify",
                    Some(&args),
                    None,
                    gio::DBusCallFlags::NONE,
                    5000,
                )
                .await
        };
        if let Err(e) = sent.await {
            eprintln!("[download] no desktop notification: {e}");
        }
    });
}
