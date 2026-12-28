// 9.4 Settings page (10.27: inside the window, see panel.rs). Changes apply immediately, no Apply
// button; the few that need a restart say so in their label.
use gio::prelude::*;
use gtk::prelude::*;
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::panel::{heading, hint, row};
use crate::search;

pub(crate) fn build(app: &Rc<BrowserApp>, area: &gtk::Box) {
    heading(area, "Search and default browser");
    let (engine, custom) = {
        let s = app.store.borrow();
        (s.kv_get(search::KEY_ENGINE), s.kv_get(search::KEY_CUSTOM))
    };

    let combo = gtk::ComboBoxText::new();
    for (name, _) in search::ENGINES {
        combo.append(Some(name), name);
    }
    combo.append(Some(search::CUSTOM), "Custom…");
    if !combo.set_active_id(Some(engine.as_deref().unwrap_or(search::DEFAULT_ENGINE))) {
        combo.set_active_id(Some(search::DEFAULT_ENGINE));
    }
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("https://example.com/search?q=%s"));
    entry.set_width_chars(34);
    entry.set_text(custom.as_deref().unwrap_or(""));
    entry.set_sensitive(combo.active_id().as_deref() == Some(search::CUSTOM));
    row(area, "Search engine", &combo);
    row(area, "Custom URL", &entry);
    let hint = hint(area);

    let apply = {
        let (app, combo, entry, hint) =
            (Rc::clone(app), combo.clone(), entry.clone(), hint.clone());
        move || {
            let id = combo.active_id().map(|s| s.to_string()).unwrap_or_default();
            entry.set_sensitive(id == search::CUSTOM);
            match search::set_engine(&app, &id, entry.text().as_str()) {
                Ok(()) => hint.set_text(""),
                Err(e) => hint.set_text(&e),
            }
        }
    };
    let a = apply.clone();
    combo.connect_changed(move |_| a());
    entry.connect_changed(move |_| apply());

    attach_default_browser(area);

    heading(area, "Web pages");
    let a = Rc::clone(app);
    check(
        area,
        "Dark mode for web pages",
        crate::dark_mode::enabled(app),
        move |on| crate::dark_mode::set_enabled(&a, on),
    );
    let a = Rc::clone(app);
    check(
        area,
        "Spellcheck (Indonesian / English)",
        crate::web_ctx::spellcheck(),
        move |on| crate::web_ctx::set_spellcheck(&a, on),
    );
    let a = Rc::clone(app);
    check(
        area,
        "Developer tools (right-click Inspect; applies to new tabs)",
        crate::web_ctx::dev_tools(),
        move |on| crate::web_ctx::set_dev_tools(&a, on),
    );

    heading(area, "Memory and disk");
    let a = Rc::clone(app);
    number(
        area,
        "Web page memory limit (MB, applies at next start)",
        crate::web_ctx::MEM_RANGE,
        64.0,
        crate::web_ctx::limit_mb(),
        move |v| crate::web_ctx::set_limit_mb(&a, v),
    );
    let a = Rc::clone(app);
    number(
        area,
        "Disk cache limit (MB, pruned at next start)",
        crate::cache_cap::RANGE,
        50.0,
        crate::cache_cap::limit_mb(),
        move |v| crate::cache_cap::set_limit_mb(&a, v),
    );
    let note = gtk::Label::new(Some(
        "Tab suspension and download folder: edit config.toml (restart required).",
    ));
    note.set_xalign(0.0);
    note.set_line_wrap(true);
    note.style_context().add_class("dim-label");
    area.pack_start(&note, false, false, 0);

    heading(area, "Connection and cookies");
    let a = Rc::clone(app);
    check(
        area,
        "HTTPS-only mode (upgrade http:// to https://)",
        crate::https_only::enabled(app),
        move |on| crate::https_only::set_enabled(&a, on),
    );
    let a = Rc::clone(app);
    check(
        area,
        "Block third-party cookies",
        crate::web_ctx::block_3p(),
        move |on| crate::web_ctx::set_block_3p(&a, on),
    );
    crate::privacy::ui::attach(app, area);
    crate::clear_data::attach(app, area);
    crate::clear_on_exit::attach(app, area);

    heading(area, "Updates");
    let auto = app.store.borrow().kv_get(crate::update::KEY);
    let a = Rc::clone(app);
    check(
        area,
        "Update automatically (checks GitHub at start and once a day)",
        crate::update::enabled(auto.as_deref()),
        move |on| {
            crate::update::set(on);
            let v = if on { "1" } else { "0" };
            if let Err(e) = a.store.borrow_mut().kv_set(crate::update::KEY, v) {
                eprintln!("[update] cannot save the setting: {e}");
            }
        },
    );
    let version = match crate::update::waiting() {
        Some(v) => format!("{v} is installed. Restart mmbrowser to use it."),
        None => env!("CARGO_PKG_VERSION").to_string(),
    };
    row(area, "Version", &gtk::Label::new(Some(&version)));
}

fn check(area: &gtk::Box, label: &str, on: bool, set: impl Fn(bool) + 'static) {
    let c = gtk::CheckButton::with_label(label);
    c.set_active(on);
    c.connect_toggled(move |c| set(c.is_active()));
    area.pack_start(&c, false, false, 0);
}

fn number(
    area: &gtk::Box,
    label: &str,
    range: std::ops::RangeInclusive<u32>,
    step: f64,
    value: u32,
    set: impl Fn(u32) + 'static,
) {
    let (lo, hi) = range.into_inner();
    let spin = gtk::SpinButton::with_range(f64::from(lo), f64::from(hi), step);
    spin.set_width_chars(5);
    spin.set_value(f64::from(value));
    spin.connect_value_changed(move |s| set(s.value() as u32));
    row(area, label, &spin);
}

const DESKTOP_ID: &str = "mmbrowser.desktop";
const DEFAULT_TYPES: [&str; 3] = [
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
];

fn is_default() -> bool {
    DEFAULT_TYPES.iter().all(|t| {
        gio::AppInfo::default_for_type(t, false)
            .and_then(|a| a.id())
            .as_deref()
            == Some(DESKTOP_ID)
    })
}

/// 9.5: button + status label. Needs the installed desktop file (scripts/install.sh).
fn attach_default_browser(area: &gtk::Box) {
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    let btn = gtk::Button::with_label("Make default browser");
    let refresh = {
        let (status, btn) = (status.clone(), btn.clone());
        move || {
            let on = is_default();
            status.set_text(if on {
                "mmbrowser is the default browser"
            } else {
                "mmbrowser is not the default browser"
            });
            btn.set_sensitive(!on);
        }
    };
    refresh();
    let status2 = status.clone();
    btn.connect_clicked(move |_| {
        let res = match gio::DesktopAppInfo::new(DESKTOP_ID) {
            None => Err(format!(
                "{DESKTOP_ID} is not installed (run scripts/install.sh)"
            )),
            Some(info) => DEFAULT_TYPES
                .iter()
                .try_for_each(|t| info.set_as_default_for_type(t))
                .map_err(|e| e.to_string()),
        };
        match res {
            Ok(()) => refresh(),
            Err(e) => status2.set_text(&e),
        }
    });
    status.style_context().add_class("dim-label");
    row(area, "Default browser", &btn);
    area.pack_start(&status, false, false, 0);
}
