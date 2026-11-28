// 9.4 Settings dialog. One gtk::Grid of label/control rows; add future settings as rows.
// Changes apply immediately (no Apply button, no restart). No RefCell borrow is held
// across dialog.run(): search::* borrow the store only inside their own bodies.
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
    area.pack_start(&grid, true, true, 0);
    let note = gtk::Label::new(Some(
        "Tab suspension and download folder: edit config.toml (restart required).",
    ));
    note.set_xalign(0.0);
    area.pack_start(&note, false, false, 0);
    crate::dialogs::run_dialog(&dialog);
}
