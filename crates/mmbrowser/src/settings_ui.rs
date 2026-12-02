// 9.4 Settings dialog. One gtk::Grid of label/control rows; add future settings as rows.
// Changes apply immediately (no Apply button, no restart). No RefCell borrow is held
// across dialog.run(): search::* borrow the store only inside their own bodies.
use gio::prelude::*;
use gtk::prelude::*;
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::search;

pub(crate) fn show_settings(app: &Rc<BrowserApp>) {
    let (dialog, area) = crate::dialogs::make_dialog(&app.window, "Settings", 480, -1);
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
    entry.set_hexpand(true);
    entry.set_text(custom.as_deref().unwrap_or(""));
    entry.set_sensitive(combo.active_id().as_deref() == Some(search::CUSTOM));
    let hint = gtk::Label::new(None);
    hint.set_xalign(0.0);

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

    let grid = gtk::Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(16);
    let rows: [(&str, &gtk::Widget); 2] = [
        ("Search engine", combo.upcast_ref()),
        ("Custom URL", entry.upcast_ref()),
    ];
    for (i, (text, w)) in rows.iter().enumerate() {
        let l = gtk::Label::new(Some(text));
        l.set_xalign(0.0);
        grid.attach(&l, 0, i as i32, 1, 1);
        grid.attach(*w, 1, i as i32, 1, 1);
    }
    grid.attach(&hint, 1, 2, 1, 1);
    attach_default_browser(&grid, 3);
    area.pack_start(&grid, true, true, 0);
    let https = gtk::CheckButton::with_label("HTTPS-only mode (upgrade http:// to https://)");
    https.set_active(crate::https_only::enabled(app));
    let a = Rc::clone(app);
    https.connect_toggled(move |c| crate::https_only::set_enabled(&a, c.is_active()));
    area.pack_start(&https, false, false, 0);
    let dark = gtk::CheckButton::with_label("Dark mode for web pages");
    dark.set_active(crate::dark_mode::enabled(app));
    let a = Rc::clone(app);
    dark.connect_toggled(move |c| crate::dark_mode::set_enabled(&a, c.is_active()));
    area.pack_start(&dark, false, false, 0);
    let dev =
        gtk::CheckButton::with_label("Developer tools (right-click Inspect; applies to new tabs)");
    dev.set_active(crate::web_ctx::dev_tools());
    let a = Rc::clone(app);
    dev.connect_toggled(move |c| crate::web_ctx::set_dev_tools(&a, c.is_active()));
    area.pack_start(&dev, false, false, 0);
    let tp = gtk::CheckButton::with_label("Block third-party cookies");
    tp.set_active(crate::web_ctx::block_3p());
    let a = Rc::clone(app);
    tp.connect_toggled(move |c| crate::web_ctx::set_block_3p(&a, c.is_active()));
    area.pack_start(&tp, false, false, 0);
    let spell = gtk::CheckButton::with_label("Spellcheck (Indonesian / English)");
    spell.set_active(crate::web_ctx::spellcheck());
    let a = Rc::clone(app);
    spell.connect_toggled(move |c| crate::web_ctx::set_spellcheck(&a, c.is_active()));
    area.pack_start(&spell, false, false, 0);
    let mem_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    mem_row.pack_start(
        &gtk::Label::new(Some("Web page memory limit (MB, applies at next start)")),
        false,
        false,
        0,
    );
    let (lo, hi) = crate::web_ctx::MEM_RANGE.into_inner();
    let mem = gtk::SpinButton::with_range(f64::from(lo), f64::from(hi), 64.0);
    mem.set_value(f64::from(crate::web_ctx::limit_mb()));
    let a = Rc::clone(app);
    mem.connect_value_changed(move |m| crate::web_ctx::set_limit_mb(&a, m.value() as u32));
    mem_row.pack_start(&mem, false, false, 0);
    area.pack_start(&mem_row, false, false, 0);
    let cache_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    cache_row.pack_start(
        &gtk::Label::new(Some("Disk cache limit (MB, pruned at next start)")),
        false,
        false,
        0,
    );
    let (lo, hi) = crate::cache_cap::RANGE.into_inner();
    let cache = gtk::SpinButton::with_range(f64::from(lo), f64::from(hi), 50.0);
    cache.set_value(f64::from(crate::cache_cap::limit_mb()));
    let a = Rc::clone(app);
    cache.connect_value_changed(move |c| crate::cache_cap::set_limit_mb(&a, c.value() as u32));
    cache_row.pack_start(&cache, false, false, 0);
    area.pack_start(&cache_row, false, false, 0);
    let zoom = gtk::Button::with_label("Zoom levels\u{2026}");
    let a = Rc::clone(app);
    zoom.connect_clicked(move |_| crate::site_zoom::show_dialog(&a));
    area.pack_start(&zoom, false, false, 0);
    crate::privacy::ui::attach(app, &area);
    crate::clear_data::attach(app, &area);
    crate::clear_on_exit::attach(app, &area);
    let note = gtk::Label::new(Some(
        "Tab suspension and download folder: edit config.toml (restart required).",
    ));
    note.set_xalign(0.0);
    area.pack_start(&note, false, false, 0);
    crate::dialogs::run_dialog(&dialog);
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

/// 9.5: status label + button on grid row `row`. Needs the installed desktop file (scripts/install.sh).
fn attach_default_browser(grid: &gtk::Grid, row: i32) {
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
    let l = gtk::Label::new(Some("Default browser"));
    l.set_xalign(0.0);
    grid.attach(&l, 0, row, 1, 1);
    grid.attach(&btn, 1, row, 1, 1);
    grid.attach(&status, 1, row + 1, 1, 1);
}
