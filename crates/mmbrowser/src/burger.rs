// Phase 5.0 burger menu popup.
//
// Builds a gtk::Popover attached to the burger MenuButton in the HeaderBar.
// Contains: Keyboard Cheatsheet dialog, Export Session, Data Saver toggle,
// Pin Current Site to speed dial, open about:home.
//
// API verified: gtk::MenuButton, gtk::Popover, gtk::Dialog in GTK3 crate 0.18.

use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use webkit2gtk::WebViewExt;

use crate::app::{BrowserApp, KeyAction};
use crate::menu_icons::{icon_widget, Icon};

fn add_item(
    vbox: &gtk::Box,
    pop: &gtk::Popover,
    icon: Icon,
    label: &str,
    hint: &str,
    f: impl Fn() + 'static,
) {
    let btn = menu_button(icon, label, hint).0;
    let p = pop.clone();
    btn.connect_clicked(move |_| {
        p.popdown();
        f();
    });
    vbox.pack_start(&btn, false, false, 0);
}

fn add_sep(vbox: &gtk::Box) {
    vbox.pack_start(
        &gtk::Separator::new(gtk::Orientation::Horizontal),
        false,
        false,
        4,
    );
}

pub(crate) fn build_menu_popup(app: &Rc<BrowserApp>, data_saver: &Rc<Cell<bool>>) -> gtk::Popover {
    let popover = gtk::Popover::new(None::<&gtk::Widget>);
    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    vbox.set_margin_top(8);
    vbox.set_margin_bottom(8);
    vbox.set_margin_start(4);
    vbox.set_margin_end(4);

    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Bookmark,
        "Bookmarks",
        "Ctrl+D",
        move || {
            crate::panel::open(&a, crate::panel::Page::Bookmarks);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::History,
        "History",
        "Ctrl+H",
        move || {
            crate::panel::open(&a, crate::panel::Page::History);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Download,
        "Downloads",
        "Ctrl+J",
        move || {
            crate::panel::open(&a, crate::panel::Page::Downloads);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Key,
        "Passwords",
        "Alt+K",
        move || {
            crate::panel::open(&a, crate::panel::Page::Passwords);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Shield,
        "Site permissions",
        "",
        move || {
            crate::panel::open(&a, crate::panel::Page::Permissions);
        },
    );
    add_sep(&vbox);

    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Private,
        "New Private Tab",
        "Ctrl+Shift+N",
        move || {
            a.handle_key_action(KeyAction::NewPrivateTab);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Tabs,
        "Search Tabs",
        "Ctrl+Shift+A",
        move || {
            a.handle_key_action(KeyAction::SearchTabs);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Undo,
        "Reopen Closed Tab",
        "Ctrl+Shift+T",
        move || {
            a.handle_key_action(KeyAction::ReopenClosedTab);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Sidebar,
        "Toggle Sidebar",
        "Ctrl+B",
        move || {
            a.handle_key_action(KeyAction::ToggleSidebar);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Search,
        "Find in Page",
        "Ctrl+F",
        move || {
            a.handle_key_action(KeyAction::FindInPage);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Code,
        "View Source",
        "Ctrl+U",
        move || {
            a.handle_key_action(KeyAction::ViewSource);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Reader,
        "Reader Mode",
        "Ctrl+Alt+R",
        move || {
            a.handle_key_action(KeyAction::Reader);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Contrast,
        "Dark mode on this site",
        "",
        move || {
            crate::dark_mode::toggle_site(&a);
        },
    );
    let (btn_js, js_lbl) = menu_button(Icon::Braces, "JavaScript on this site", "");
    {
        let (a, pop, lbl) = (Rc::clone(app), popover.clone(), js_lbl.clone());
        btn_js.connect_clicked(move |_| {
            pop.popdown();
            crate::site_js::toggle_site(&a);
            lbl.set_text(crate::site_js::active_state_label(&a));
        });
        let a2 = Rc::clone(app);
        popover.connect_show(move |_| {
            js_lbl.set_text(crate::site_js::active_state_label(&a2));
        });
    }
    vbox.pack_start(&btn_js, false, false, 0);
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Print,
        "Print…",
        "Ctrl+P",
        move || {
            a.handle_key_action(KeyAction::Print);
        },
    );
    add_sep(&vbox);

    let a = Rc::clone(app);
    add_item(&vbox, &popover, Icon::Pin, "Pin This Site", "", move || {
        pin_current_site(&a);
    });
    let a = Rc::clone(app);
    add_item(&vbox, &popover, Icon::Home, "Homepage", "", move || {
        crate::urlbar::navigate_focused(&a, "about:home");
    });
    add_sep(&vbox);

    let (btn_ds, lbl) = menu_button(Icon::NoImage, "Data Saver", ds_text(data_saver.get()));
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

    let a = Rc::clone(app);
    let win = app.window.clone();
    add_item(
        &vbox,
        &popover,
        Icon::Export,
        "Export Session",
        "",
        move || {
            export_session(&a, &win);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Gear,
        "Settings",
        "Ctrl+,",
        move || {
            a.handle_key_action(KeyAction::ShowSettings);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Activity,
        "Task Manager",
        "Shift+Esc",
        move || {
            crate::panel::open(&a, crate::panel::Page::Tasks);
        },
    );
    let a = Rc::clone(app);
    add_item(
        &vbox,
        &popover,
        Icon::Keyboard,
        "Keyboard Shortcuts",
        "",
        move || {
            crate::panel::open(&a, crate::panel::Page::Shortcuts);
        },
    );

    vbox.show_all();
    popover.add(&vbox);
    popover
}

fn ds_text(on: bool) -> &'static str {
    if on {
        "On"
    } else {
        "Off"
    }
}

fn menu_button(icon: Icon, text: &str, state: &str) -> (gtk::Button, gtk::Label) {
    let btn = gtk::Button::new();
    btn.set_relief(gtk::ReliefStyle::None);
    btn.set_focus_on_click(false);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.pack_start(&icon_widget(icon), false, false, 0);
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    row.pack_start(&label, true, true, 0);
    let st = gtk::Label::new(Some(state));
    st.style_context().add_class("menu-state");
    row.pack_end(&st, false, false, 0);
    btn.add(&row);
    (btn, st)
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
            ("Cancel", gtk::ResponseType::Cancel),
            ("Save", gtk::ResponseType::Accept),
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
// Data Saver Mode (block images on all live tabs)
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
    if crate::sanitize::is_internal_page_uri(url.as_str())
        || !crate::homepage::is_allowed_pin_url(&url)
    {
        return;
    }
    // Use page title as label, truncated to 24 chars
    let label: String = title.chars().take(24).collect();
    match app.store.borrow_mut().pin_add(&url, &label) {
        Ok(new_id) => eprintln!("[pin] added id={new_id} url={url}"),
        Err(e) => eprintln!("[pin] failed: {e}"),
    }
}
