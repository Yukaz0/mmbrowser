use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use webkit2gtk::WebViewExt;

use crate::app::BrowserApp;
use crate::passwords::{fill_active_tab, keyring_delete, keyring_lookup, keyring_store};
use crate::store_passwords::extract_origin;
use crate::ui::now_ms;

fn active_origin(app: &BrowserApp) -> Option<String> {
    let id = crate::split::target(app)?;
    let tabs = app.tabs.borrow();
    let tab = tabs.get(&id)?;
    let url = tab
        .view
        .as_ref()
        .and_then(|v| v.uri())
        .map(|u| u.to_string())
        .unwrap_or_else(|| tab.url.clone());
    extract_origin(&url)
}

pub fn show_passwords_dialog(app: &Rc<BrowserApp>) {
    let dialog = gtk::Dialog::with_buttons(
        Some("Passwords"),
        Some(&app.window),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[("Close", gtk::ResponseType::Close)],
    );
    dialog.set_default_size(600, 420);

    let area = dialog.content_area();
    area.set_spacing(8);
    area.set_margin_top(10);
    area.set_margin_bottom(10);
    area.set_margin_start(12);
    area.set_margin_end(12);

    let search = gtk::Entry::new();
    search.set_placeholder_text(Some("Filter by site or username..."));
    area.pack_start(&search, false, false, 0);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.style_context().add_class("dialog-list");
    let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.add(&list);
    area.pack_start(&scroll, true, true, 0);

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.style_context().add_class("dim-label");

    let cur_origin = active_origin(app);

    let expander = gtk::Expander::new(Some("Add Credential"));
    let add_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    add_box.set_margin_top(6);
    let e_origin = gtk::Entry::new();
    e_origin.set_placeholder_text(Some("https://example.com"));
    if let Some(ref o) = cur_origin {
        e_origin.set_text(o);
    }
    let e_user = gtk::Entry::new();
    e_user.set_placeholder_text(Some("Username"));
    let e_pass = gtk::Entry::new();
    e_pass.set_placeholder_text(Some("Password"));
    e_pass.set_visibility(false);
    let btn_add = gtk::Button::with_label("Save");
    add_box.pack_start(&e_origin, true, true, 0);
    add_box.pack_start(&e_user, true, true, 0);
    add_box.pack_start(&e_pass, true, true, 0);
    add_box.pack_start(&btn_add, false, false, 0);
    expander.add(&add_box);
    area.pack_start(&expander, false, false, 0);
    area.pack_start(&status, false, false, 0);

    type RefreshCb = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let refresh_slot: RefreshCb = Rc::default();
    {
        let app_rc = Rc::clone(app);
        let list_c = list.clone();
        let search_c = search.clone();
        let status_c = status.clone();
        let dlg_c = dialog.clone();
        let cur_o = cur_origin.clone();
        let slot_c = Rc::clone(&refresh_slot);
        let refresh = Rc::new(move || {
            for c in list_c.children() {
                list_c.remove(&c);
            }
            let q = search_c.text().trim().to_ascii_lowercase();
            let rows = app_rc.store.borrow().cred_list().unwrap_or_default();
            for row in rows {
                if !q.is_empty()
                    && !row.origin.to_ascii_lowercase().contains(&q)
                    && !row.username.to_ascii_lowercase().contains(&q)
                {
                    continue;
                }
                let hb = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let vb = gtk::Box::new(gtk::Orientation::Vertical, 2);
                let lo = gtk::Label::new(Some(&row.origin));
                lo.set_xalign(0.0);
                let lu = gtk::Label::new(Some(&row.username));
                lu.set_xalign(0.0);
                lu.style_context().add_class("dim-label");
                vb.pack_start(&lo, false, false, 0);
                vb.pack_start(&lu, false, false, 0);
                hb.pack_start(&vb, true, true, 0);

                if cur_o.as_deref() == Some(row.origin.as_str()) {
                    let btn_fill = gtk::Button::with_label("Fill");
                    let (a, o, u, st, d) = (
                        Rc::clone(&app_rc),
                        row.origin.clone(),
                        row.username.clone(),
                        status_c.clone(),
                        dlg_c.clone(),
                    );
                    btn_fill.connect_clicked(move |_| match fill_active_tab(&a, &o, &u) {
                        Ok(()) => d.response(gtk::ResponseType::Close),
                        Err(e) => st.set_text(&e),
                    });
                    hb.pack_start(&btn_fill, false, false, 0);
                }

                let btn_copy = gtk::Button::with_label("Copy");
                {
                    let (o, u, st) = (row.origin.clone(), row.username.clone(), status_c.clone());
                    btn_copy.connect_clicked(move |_| match keyring_lookup(&o, &u) {
                        Ok(Some(pw)) => {
                            let clip = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
                            clip.set_text(&pw);
                            st.set_text(&format!("Copied password for {u}"));
                        }
                        Ok(None) => st.set_text("No password found in OS keyring"),
                        Err(e) => st.set_text(&format!("Keyring error: {e}")),
                    });
                }
                hb.pack_start(&btn_copy, false, false, 0);

                let btn_del = gtk::Button::with_label("Delete");
                {
                    let (a, o, u, st, sc) = (
                        Rc::clone(&app_rc),
                        row.origin.clone(),
                        row.username.clone(),
                        status_c.clone(),
                        Rc::clone(&slot_c),
                    );
                    btn_del.connect_clicked(move |_| {
                        if let Err(e) = keyring_delete(&o, &u) {
                            st.set_text(&format!("Keyring delete warning: {e}"));
                        }
                        a.store.borrow_mut().cred_delete(&o, &u).ok();
                        if let Some(f) = sc.borrow().clone() {
                            f();
                        }
                    });
                }
                hb.pack_start(&btn_del, false, false, 0);

                let lr = gtk::ListBoxRow::new();
                lr.add(&hb);
                list_c.add(&lr);
            }
            list_c.show_all();
        });
        *refresh_slot.borrow_mut() = Some(refresh);
    }

    {
        let sc = Rc::clone(&refresh_slot);
        search.connect_changed(move |_| {
            if let Some(f) = sc.borrow().clone() {
                f();
            }
        });
    }
    {
        let app_rc = Rc::clone(app);
        let st = status.clone();
        let sc = Rc::clone(&refresh_slot);
        btn_add.connect_clicked(move |_| {
            let raw_o = e_origin.text().trim().to_string();
            let norm = if raw_o.contains("://") {
                raw_o
            } else {
                format!("https://{raw_o}")
            };
            let Some(origin) = extract_origin(&norm) else {
                st.set_text("Invalid origin (use http:// or https://)");
                return;
            };
            let user = e_user.text().trim().to_string();
            let pass = e_pass.text().to_string();
            if pass.is_empty() {
                st.set_text("Password cannot be empty");
                return;
            }
            match keyring_store(&origin, &user, &pass) {
                Ok(()) => {
                    app_rc
                        .store
                        .borrow_mut()
                        .cred_upsert(&origin, &user, now_ms())
                        .ok();
                    e_pass.set_text("");
                    st.set_text(&format!("Saved credential for {origin}"));
                    if let Some(f) = sc.borrow().clone() {
                        f();
                    }
                }
                Err(e) => st.set_text(&format!("Keyring error: {e}")),
            }
        });
    }

    if let Some(f) = refresh_slot.borrow().clone() {
        f();
    }
    dialog.show_all();
    dialog.run();
    dialog.close();
}
