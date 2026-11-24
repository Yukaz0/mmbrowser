// Phase 5.0 burger menu popup.
//
// Builds a gtk::Popover attached to the burger MenuButton in the HeaderBar.
// Contains: Keyboard Cheatsheet dialog, Export Session, Hemat Data toggle,
// Pin Current Site to speed dial, open about:home.
//
// API verified: gtk::MenuButton, gtk::Popover, gtk::Dialog in GTK3 crate 0.18.

use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use webkit2gtk::WebViewExt;

use crate::app::BrowserApp;
use crate::menu_icons::{icon_widget, Icon};

/// Build the popover and wire all button actions. Returns the Popover
/// so the caller can attach it to the MenuButton.
pub(crate) fn build_menu_popup(app: &Rc<BrowserApp>, data_saver: &Rc<Cell<bool>>) -> gtk::Popover {
    let popover = gtk::Popover::new(None::<&gtk::Widget>);
    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    vbox.set_margin_top(8);
    vbox.set_margin_bottom(8);
    vbox.set_margin_start(4);
    vbox.set_margin_end(4);

    // ---- Keyboard Shortcuts ----
    let btn_keys = menu_button(Icon::Keyboard, "Keyboard Shortcuts").0;
    {
        let win = app.window.clone();
        let pop = popover.clone();
        btn_keys.connect_clicked(move |_| {
            pop.popdown();
            show_cheatsheet(&win);
        });
    }
    vbox.pack_start(&btn_keys, false, false, 0);

    // ---- Export Session ----
    let btn_export = menu_button(Icon::Save, "Export Session").0;
    {
        let app_rc = Rc::clone(app);
        let win = app.window.clone();
        let pop = popover.clone();
        btn_export.connect_clicked(move |_| {
            pop.popdown();
            export_session(&app_rc, &win);
        });
    }
    vbox.pack_start(&btn_export, false, false, 0);

    // ---- Hemat Data toggle ----
    let (btn_ds, lbl) = menu_button(Icon::NoImage, ds_text(data_saver.get()));
    {
        let app_rc = Rc::clone(app);
        let ds = Rc::clone(data_saver);
        let pop = popover.clone();
        btn_ds.connect_clicked(move |_| {
            pop.popdown();
            let now = !ds.get();
            ds.set(now);
            apply_data_saver(&app_rc, now);
            lbl.set_text(ds_text(now));
        });
    }
    vbox.pack_start(&btn_ds, false, false, 0);

    // ---- Pin Current Site ----
    let btn_pin = menu_button(Icon::Pin, "Pin Situs Ini").0;
    {
        let app_rc = Rc::clone(app);
        let pop = popover.clone();
        btn_pin.connect_clicked(move |_| {
            pop.popdown();
            pin_current_site(&app_rc);
        });
    }
    vbox.pack_start(&btn_pin, false, false, 0);

    // ---- Open Homepage ----
    let btn_home = menu_button(Icon::Home, "Homepage").0;
    {
        let app_rc = Rc::clone(app);
        let pop = popover.clone();
        btn_home.connect_clicked(move |_| {
            pop.popdown();
            crate::urlbar::navigate_focused(&app_rc, "about:home");
        });
    }
    vbox.pack_start(&btn_home, false, false, 0);

    vbox.show_all();
    popover.add(&vbox);
    popover
}

fn ds_text(on: bool) -> &'static str {
    if on {
        "Hemat Data: ON"
    } else {
        "Hemat Data: OFF"
    }
}

/// Flat popover row: drawn icon + left-aligned label. Returns the label for later updates.
fn menu_button(icon: Icon, text: &str) -> (gtk::Button, gtk::Label) {
    let btn = gtk::Button::new();
    btn.set_relief(gtk::ReliefStyle::None);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.pack_start(&icon_widget(icon), false, false, 0);
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    row.pack_start(&label, true, true, 0);
    btn.add(&row);
    (btn, label)
}

// ---------------------------------------------------------------------------
// Keyboard Cheatsheet dialog
// ---------------------------------------------------------------------------

fn show_cheatsheet(parent: &gtk::Window) {
    let dialog = gtk::Dialog::with_buttons(
        Some("Keyboard Shortcuts"),
        Some(parent),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[("Tutup", gtk::ResponseType::Close)],
    );
    dialog.set_default_size(400, -1);

    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(24);
    grid.set_margin_top(16);
    grid.set_margin_bottom(16);
    grid.set_margin_start(24);
    grid.set_margin_end(24);

    let shortcuts: &[(&str, &str)] = &[
        ("Ctrl+T", "Tab baru"),
        ("Ctrl+W", "Tutup tab"),
        ("Ctrl+L", "Focus URL bar"),
        ("Ctrl+Tab", "Tab berikutnya"),
        ("Ctrl+Shift+Tab", "Tab sebelumnya"),
        ("Ctrl+R / F5", "Reload"),
        ("Alt+Left", "Back"),
        ("Alt+Right", "Forward"),
        ("Alt+1..9", "Lompat ke tab N"),
        ("Ctrl++/-/0", "Zoom in/out/reset"),
        ("Alt+P", "Pin tab (keep alive)"),
        ("Alt+M", "Burger menu"),
    ];

    for (i, (key, action)) in shortcuts.iter().enumerate() {
        let key_lbl = gtk::Label::new(Some(key));
        key_lbl.set_xalign(1.0);
        key_lbl.set_markup(&format!("<tt>{key}</tt>"));

        let act_lbl = gtk::Label::new(Some(action));
        act_lbl.set_xalign(0.0);

        grid.attach(&key_lbl, 0, i as i32, 1, 1);
        grid.attach(&act_lbl, 1, i as i32, 1, 1);
    }

    dialog.content_area().pack_start(&grid, true, true, 0);
    dialog.show_all();
    dialog.run();
    dialog.close();
}

// ---------------------------------------------------------------------------
// Export Session
// ---------------------------------------------------------------------------

fn export_session(app: &Rc<BrowserApp>, parent: &gtk::Window) {
    let dialog = gtk::Dialog::with_buttons(
        Some("Export Session"),
        Some(parent),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[
            ("Batal", gtk::ResponseType::Cancel),
            ("Simpan", gtk::ResponseType::Accept),
        ],
    );
    dialog.set_default_size(480, 320);

    let fc = gtk::FileChooserWidget::new(gtk::FileChooserAction::Save);
    fc.set_current_name("mmbrowser-session.txt");
    dialog.content_area().pack_start(&fc, true, true, 0);
    dialog.show_all();

    if dialog.run() == gtk::ResponseType::Accept {
        if let Some(path) = fc.filename() {
            let rows = app.store.borrow().all().unwrap_or_default();
            let content = rows
                .iter()
                .map(|r| r.url.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if let Err(e) = std::fs::write(&path, &content) {
                eprintln!("[export] failed to write session: {e}");
            } else {
                eprintln!("[export] session saved to {}", path.display());
            }
        }
    }
    dialog.close();
}

// ---------------------------------------------------------------------------
// Hemat Data Mode (block images on all live tabs)
// ---------------------------------------------------------------------------

pub(crate) fn apply_data_saver(app: &Rc<BrowserApp>, enabled: bool) {
    use webkit2gtk::SettingsExt;
    let tabs = app.tabs.borrow();
    for tab in tabs.values() {
        if let Some(view) = &tab.view {
            if let Some(s) = webkit2gtk::WebViewExt::settings(view) {
                s.set_auto_load_images(!enabled);
            }
        }
    }
    eprintln!(
        "[data-saver] images {}",
        if enabled { "blocked" } else { "allowed" }
    );
}

// ---------------------------------------------------------------------------
// Pin Current Site to Speed Dial
// ---------------------------------------------------------------------------

fn pin_current_site(app: &Rc<BrowserApp>) {
    let id = match *app.focused.borrow() {
        Some(id) => id,
        None => return,
    };
    let (url, title) = {
        let tabs = app.tabs.borrow();
        let Some(tab) = tabs.get(&id) else { return };
        // Prefer the live URI so pinning works after in-tab navigation away
        // from about:home (Tab.url is only refreshed on suspend/resume).
        let url = tab
            .view
            .as_ref()
            .and_then(|v| v.uri())
            .map(|u| u.to_string())
            .unwrap_or_else(|| tab.url.clone());
        let title = tab
            .view
            .as_ref()
            .and_then(|v| v.title())
            .map(|t| t.to_string())
            .unwrap_or_else(|| url.clone());
        (url, title)
    };
    if crate::sanitize::is_internal_page_uri(url.as_str()) {
        return;
    }
    // Use page title as label, truncated to 24 chars
    let label: String = title.chars().take(24).collect();
    match app.store.borrow_mut().pin_add(&url, &label) {
        Ok(new_id) => eprintln!("[pin] added id={new_id} url={url}"),
        Err(e) => eprintln!("[pin] failed: {e}"),
    }
}
