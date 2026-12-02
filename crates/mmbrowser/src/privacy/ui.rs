// Settings UI section for 10.8 (proxy/Tor), 10.9 (security levels), 10.10 (fingerprinting).
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::BrowserApp;

use super::fingerprint;
use super::proxy::{self, ProxyMode};
use super::security_level::{self, SecurityLevel};

pub(crate) fn attach(app: &Rc<BrowserApp>, area: &gtk::Box) {
    let head = gtk::Label::new(Some("Privacy, proxy & Tor-like mode"));
    head.set_xalign(0.0);
    area.pack_start(&head, false, false, 0);

    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(12);

    let p_combo = gtk::ComboBoxText::new();
    for (id, label) in [
        (ProxyMode::System.as_str(), "System proxy"),
        (ProxyMode::None.as_str(), "No proxy"),
        (ProxyMode::Custom.as_str(), "Custom SOCKS5 / HTTP"),
        (ProxyMode::Tor.as_str(), "Tor (127.0.0.1:9050)"),
    ] {
        p_combo.append(Some(id), label);
    }
    p_combo.set_active_id(Some(proxy::current_mode().as_str()));

    let p_entry = gtk::Entry::new();
    p_entry.set_placeholder_text(Some("socks5://127.0.0.1:1080"));
    p_entry.set_hexpand(true);
    p_entry.set_text(&proxy::custom_uri());
    p_entry.set_sensitive(proxy::current_mode() == ProxyMode::Custom);

    let p_hint = gtk::Label::new(None);
    p_hint.set_xalign(0.0);

    let apply_proxy = {
        let (app, combo, entry, hint) = (
            Rc::clone(app),
            p_combo.clone(),
            p_entry.clone(),
            p_hint.clone(),
        );
        move || {
            let mode = combo
                .active_id()
                .map(|s| ProxyMode::from_str(s.as_str()))
                .unwrap_or(ProxyMode::System);
            entry.set_sensitive(mode == ProxyMode::Custom);
            match proxy::set_proxy(&app, mode, entry.text().as_str()) {
                Ok(()) => hint.set_text(""),
                Err(e) => hint.set_text(&e),
            }
        }
    };
    let ap = apply_proxy.clone();
    p_combo.connect_changed(move |_| ap());
    p_entry.connect_changed(move |_| apply_proxy());

    let s_combo = gtk::ComboBoxText::new();
    for (id, label) in [
        (SecurityLevel::Standard.as_str(), "Standard"),
        (
            SecurityLevel::Safer.as_str(),
            "Safer (no JIT, WebGL off, click-to-play)",
        ),
        (
            SecurityLevel::Safest.as_str(),
            "Safest (JavaScript & WebGL off)",
        ),
    ] {
        s_combo.append(Some(id), label);
    }
    s_combo.set_active_id(Some(security_level::current().as_str()));
    let a = Rc::clone(app);
    s_combo.connect_changed(move |c| {
        let lvl = c
            .active_id()
            .map(|s| SecurityLevel::from_str(s.as_str()))
            .unwrap_or(SecurityLevel::Standard);
        security_level::set_level(&a, lvl);
    });

    for (i, (text, w)) in [
        ("Proxy", p_combo.upcast_ref::<gtk::Widget>()),
        ("Custom proxy", p_entry.upcast_ref::<gtk::Widget>()),
        ("Security level", s_combo.upcast_ref::<gtk::Widget>()),
    ]
    .iter()
    .enumerate()
    {
        let l = gtk::Label::new(Some(text));
        l.set_xalign(0.0);
        grid.attach(&l, 0, i as i32, 1, 1);
        grid.attach(*w, 1, i as i32, 1, 1);
    }
    grid.attach(&p_hint, 1, 3, 1, 1);
    area.pack_start(&grid, false, false, 0);

    let fp = gtk::CheckButton::with_label(
        "Reduce fingerprinting (fixed UA, 200x100 letterboxing, WebGL off, UTC)",
    );
    fp.set_active(fingerprint::enabled());
    let a = Rc::clone(app);
    fp.connect_toggled(move |c| fingerprint::set_enabled(&a, c.is_active()));
    area.pack_start(&fp, false, false, 0);

    let note = gtk::Label::new(Some(
        "Not Tor Browser: WebKitGTK cannot hide canvas, font, or audio fingerprints. \
         Restart required for UTC timezone (main window) and no-JIT.",
    ));
    note.set_xalign(0.0);
    note.set_line_wrap(true);
    note.style_context().add_class("dim-label");
    area.pack_start(&note, false, false, 0);
}
