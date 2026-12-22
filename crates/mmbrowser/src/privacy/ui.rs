// Settings UI section for 10.8 (proxy/Tor), 10.9 (security levels), 10.10 (fingerprinting).
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::BrowserApp;

use super::fingerprint;
use super::proxy::{self, ProxyMode};
use super::security_level::{self, SecurityLevel};

pub(crate) fn attach(app: &Rc<BrowserApp>, area: &gtk::Box) {
    crate::panel::heading(area, "Privacy, proxy & Tor-like mode");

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
    p_entry.set_width_chars(34);
    p_entry.set_text(&proxy::custom_uri());
    p_entry.set_sensitive(proxy::current_mode() == ProxyMode::Custom);

    crate::panel::row(area, "Proxy", &p_combo);
    crate::panel::row(area, "Custom proxy", &p_entry);
    let p_hint = crate::panel::hint(area);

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

    crate::panel::row(area, "Security level", &s_combo);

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
