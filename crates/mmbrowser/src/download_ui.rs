use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use webkit2gtk::{DownloadExt, URIRequestExt, WebContextExt};

use crate::app::BrowserApp;
use crate::download::{DownloadItem, retry_download};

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

fn kind(i: &DownloadItem) -> u8 {
    (i.cancelled as u8) | ((i.failed as u8) << 1) | ((i.done as u8) << 2)
}

fn snapshot(app: &BrowserApp) -> Vec<DownloadItem> {
    app.extras.downloads.borrow().clone()
}

pub(crate) fn populate_downloads(app: &Rc<BrowserApp>, list: &gtk::ListBox) {
    let shown: Rc<std::cell::RefCell<Shown>> = Default::default();
    let tick = {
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

pub(crate) fn confirm_download_prompt(
    parent: &gtk::Window,
    filename: &str,
    uri: &str,
    dir: &Path,
    on_decision: impl Fn(bool) + 'static,
) {
    let dlg = gtk::MessageDialog::new(
        Some(parent),
        gtk::DialogFlags::DESTROY_WITH_PARENT,
        gtk::MessageType::Question,
        gtk::ButtonsType::None,
        &format!("Download \"{filename}\"?"),
    );
    dlg.set_title("Confirm download");
    let source = if uri.is_empty() { "(unknown)" } else { uri };
    dlg.set_secondary_text(Some(&format!("From: {source}\nSave to: {}", dir.display())));
    dlg.add_button("Cancel", gtk::ResponseType::Cancel);
    dlg.add_button("Save", gtk::ResponseType::Accept);
    dlg.set_default_response(gtk::ResponseType::Cancel);
    let answered = Rc::new(std::cell::Cell::new(false));
    let on_decision: Rc<dyn Fn(bool)> = Rc::new(on_decision);
    {
        let (answered, cb) = (Rc::clone(&answered), Rc::clone(&on_decision));
        dlg.connect_response(move |d, resp| {
            if !answered.replace(true) {
                cb(resp == gtk::ResponseType::Accept);
            }
            d.close();
        });
    }
    dlg.connect_destroy(move |_| {
        if !answered.replace(true) {
            on_decision(false);
        }
    });
    dlg.show_all();
}

/// 10.4: wire downloads on the ephemeral WebContext without adding rows to session downloads.
pub(crate) fn connect_ephemeral_downloads(app: &Rc<BrowserApp>, ctx: &webkit2gtk::WebContext) {
    let dir = app.download_dir.clone();
    let win = app.window.clone();
    let entry = app.url_entry.clone();
    ctx.connect_download_started(move |_ctx, download| {
        let (dir, win, entry) = (dir.clone(), win.clone(), entry.clone());
        let reserved: Rc<std::cell::RefCell<Option<std::path::PathBuf>>> = Default::default();
        let uri = download
            .request()
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        {
            let reserved = Rc::clone(&reserved);
            download.connect_decide_destination(move |d, suggested| {
                let safe_name = crate::download::sanitize_download_filename(suggested);
                let (d2, dir2, name2, res2) = (
                    d.clone(),
                    dir.clone(),
                    safe_name.clone(),
                    Rc::clone(&reserved),
                );
                confirm_download_prompt(&win, &safe_name, &uri, &dir, move |ok| {
                    if !ok {
                        d2.cancel();
                        return;
                    }
                    match crate::download::reserve_unique_path(&dir2, &name2) {
                        Ok(path) => {
                            *res2.borrow_mut() = Some(path.clone());
                            d2.set_allow_overwrite(true);
                            d2.set_destination(&path.to_string_lossy());
                        }
                        Err(_) => d2.cancel(),
                    }
                });
                true
            });
        }
        {
            let e = entry.clone();
            download.connect_estimated_progress_notify(move |d| {
                let p = d.estimated_progress();
                if p > 0.0 && p < 1.0 {
                    e.set_placeholder_text(Some(&format!("downloading {}%", (p * 100.0) as i32)));
                } else {
                    e.set_placeholder_text(None);
                }
            });
        }
        {
            let e = entry.clone();
            download.connect_failed(move |_d, _err| {
                e.set_placeholder_text(None);
                if let Some(p) = reserved.borrow_mut().take() {
                    let _ = std::fs::remove_file(p);
                }
            });
        }
        download.connect_finished(move |_d| {
            entry.set_placeholder_text(None);
        });
    });
}
