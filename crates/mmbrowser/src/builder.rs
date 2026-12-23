use crate::menu_icons::{Icon, icon_widget};
use crate::page_state::BrowserExtras;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use webkit2gtk::glib;

pub struct UiWidgets {
    pub window: gtk::Window,
    pub notebook: gtk::Notebook,
    pub sidebar: crate::sidebar::Sidebar,
    pub split: crate::split::SplitView,
    pub url_bar: gtk::Entry,
    pub url_completion: (gtk::ListStore, gtk::EntryCompletion),
    pub url_entry: gtk::Entry,
    pub btn_back: gtk::Button,
    pub btn_fwd: gtk::Button,
    pub btn_reload: gtk::Button,
    pub btn_pin: gtk::ToggleButton,
    pub btn_burger: gtk::MenuButton,
    pub extras: BrowserExtras,
}

pub fn build_ui() -> UiWidgets {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("mmbrowser");
    window.set_default_size(1100, 720);

    let header = gtk::HeaderBar::new();
    // No close/minimise/maximise buttons (owner 2026-12-22): the window manager's keys do that.
    header.set_show_close_button(false);
    header.set_custom_title(None::<&gtk::Widget>);

    let btn_sidebar = gtk::ToggleButton::new();
    btn_sidebar.set_image(Some(&icon_widget(Icon::Sidebar)));
    btn_sidebar.set_tooltip_text(Some("Toggle sidebar (Ctrl+B / Alt+B)"));
    btn_sidebar.set_focus_on_click(false);
    header.pack_start(&btn_sidebar);

    let btn_back = gtk::Button::new();
    btn_back.set_image(Some(&icon_widget(Icon::Back)));
    btn_back.set_tooltip_text(Some("Back (Alt+Left)"));
    let btn_fwd = gtk::Button::new();
    btn_fwd.set_image(Some(&icon_widget(Icon::Forward)));
    btn_fwd.set_tooltip_text(Some("Forward (Alt+Right)"));
    let btn_reload = gtk::Button::new();
    btn_reload.set_image(Some(&icon_widget(Icon::Reload)));
    btn_reload.set_tooltip_text(Some("Reload (Ctrl+R / F5)"));
    for b in [&btn_back, &btn_fwd, &btn_reload] {
        b.set_focus_on_click(false);
    }
    header.pack_start(&btn_back);
    header.pack_start(&btn_fwd);
    header.pack_start(&btn_reload);

    // 9.12: zoom indicator beside the URL entry; shown only when zoom != 100%.
    let btn_zoom = gtk::Button::new();
    btn_zoom.set_tooltip_text(Some("Zoom level, click to reset (Ctrl+0)"));
    btn_zoom.set_focus_on_click(false);
    btn_zoom.set_no_show_all(true);
    header.pack_start(&btn_zoom);

    let url_entry = gtk::Entry::new();
    url_entry.set_hexpand(true);
    url_entry.set_width_chars(42);
    url_entry.set_placeholder_text(Some("search or type a URL (Ctrl+L)"));
    header.set_custom_title(Some(&url_entry));

    let btn_burger = gtk::MenuButton::new();
    btn_burger.set_image(Some(&icon_widget(Icon::Menu)));
    btn_burger.set_tooltip_text(Some("Menu (Alt+M)"));
    btn_burger.set_focus_on_click(false);

    let split = crate::split::SplitView::build();

    let btn_bookmark = gtk::Button::new();
    btn_bookmark.set_image(Some(&icon_widget(Icon::Bookmark)));
    btn_bookmark.set_tooltip_text(Some("Bookmark page (Ctrl+D)"));
    btn_bookmark.set_focus_on_click(false);

    let btn_pin = gtk::ToggleButton::new();
    btn_pin.set_image(Some(&icon_widget(Icon::Pin)));
    btn_pin.set_tooltip_text(Some("Pin tab — keep alive (Alt+P)"));
    btn_pin.set_focus_on_click(false);

    // pack_end fills from the right: the menu sits in the corner, page actions next to the URL.
    header.pack_end(&btn_burger);
    header.pack_end(&split.btn);
    header.pack_end(&btn_pin);
    header.pack_end(&btn_bookmark);

    window.set_titlebar(Some(&header));

    let notebook = gtk::Notebook::new();
    notebook.set_scrollable(true);
    notebook.set_show_tabs(false);
    notebook.set_show_border(false);
    let sidebar = crate::sidebar::Sidebar::build();
    sidebar.root.show_all();
    sidebar.root.set_no_show_all(true);
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.pack_start(&sidebar.root, false, false, 0);
    split.paned.pack1(&notebook, true, false);
    split.paned.pack2(&split.pane, true, false);
    let panel = crate::panel::Panel::build(&split.paned);
    content.pack_start(&panel.stack, true, true, 0);

    let overlay = gtk::Overlay::new();
    overlay.add(&content);
    let url_bar = gtk::Entry::new();
    url_bar.set_placeholder_text(Some("search history or type a URL"));
    url_bar.set_no_show_all(true);
    overlay.add_overlay(&url_bar);

    let find_bar = crate::findbar::FindBar::build();
    overlay.add_overlay(&find_bar.root);

    let pw_bar = crate::passwords::PasswordBar::build();
    overlay.add_overlay(&pw_bar.root);
    let perm_bar = crate::permissions::PermBar::build();
    overlay.add_overlay(&perm_bar.root);

    let download_bar = crate::download_bar::DownloadBar::build();
    overlay.add_overlay(&download_bar.root);

    window.add(&overlay);

    let url_completion_model = gtk::ListStore::new(&[glib::Type::STRING]);
    let url_completion = gtk::EntryCompletion::new();
    url_completion.set_model(Some(&url_completion_model));
    url_completion.set_text_column(0);
    url_completion.set_minimum_key_length(1);
    url_completion.set_popup_completion(true);
    url_bar.set_completion(Some(&url_completion));

    let header_completion = gtk::EntryCompletion::new();
    header_completion.set_model(Some(&url_completion_model));
    header_completion.set_text_column(0);
    header_completion.set_minimum_key_length(1);
    header_completion.set_popup_completion(true);
    url_entry.set_completion(Some(&header_completion));
    // History URLs can be 2000 chars (search redirects): one line per row, cut at the end.
    for comp in [&url_completion, &header_completion] {
        for cell in comp.cells() {
            cell.set_property("ellipsize", gtk::pango::EllipsizeMode::End);
        }
    }

    let extras = BrowserExtras {
        btn_sidebar,
        btn_bookmark,
        btn_zoom,
        find_bar,
        download_bar,
        pw_bar,
        perm_bar,
        panel,
        closed_tabs: RefCell::new(Vec::new()),
        downloads: Rc::new(RefCell::new(Vec::new())),
        is_fullscreen: Cell::new(false),
        sidebar_syncing: Cell::new(false),
        reload_is_stop: Cell::new(false),
    };

    UiWidgets {
        window,
        notebook,
        sidebar,
        split,
        url_bar,
        url_completion: (url_completion_model, url_completion),
        url_entry,
        btn_back,
        btn_fwd,
        btn_reload,
        btn_pin,
        btn_burger,
        extras,
    }
}
