use gtk::prelude::*;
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
    pub btn_new: gtk::Button,
    pub btn_pin: gtk::ToggleButton,
    pub btn_burger: gtk::MenuButton,
}

pub fn build_ui() -> UiWidgets {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("mmbrowser");
    window.set_default_size(1100, 720);

    let header = gtk::HeaderBar::new();
    header.set_show_close_button(true);
    header.set_custom_title(None::<&gtk::Widget>);
    let btn_back = gtk::Button::from_icon_name(Some("go-previous-symbolic"), gtk::IconSize::Button);
    btn_back.set_tooltip_text(Some("Back (Alt+Left)"));
    let btn_fwd = gtk::Button::from_icon_name(Some("go-next-symbolic"), gtk::IconSize::Button);
    btn_fwd.set_tooltip_text(Some("Forward (Alt+Right)"));
    let btn_reload =
        gtk::Button::from_icon_name(Some("view-refresh-symbolic"), gtk::IconSize::Button);
    btn_reload.set_tooltip_text(Some("Reload (Ctrl+R / F5)"));
    for b in [&btn_back, &btn_fwd, &btn_reload] {
        b.set_focus_on_click(false);
    }
    header.pack_start(&btn_back);
    header.pack_start(&btn_fwd);
    header.pack_start(&btn_reload);

    let url_entry = gtk::Entry::new();
    url_entry.set_hexpand(true);
    url_entry.set_width_chars(42);
    url_entry.set_placeholder_text(Some("search or type a URL (Ctrl+L)"));
    header.set_custom_title(Some(&url_entry));

    let btn_pin = gtk::ToggleButton::new();
    let img_pin = gtk::Image::from_icon_name(Some("view-pin-symbolic"), gtk::IconSize::Button);
    btn_pin.set_image(Some(&img_pin));
    btn_pin.set_tooltip_text(Some("Pin tab — keep alive (Alt+P)"));
    btn_pin.set_focus_on_click(false);
    header.pack_end(&btn_pin);

    let btn_new = gtk::Button::from_icon_name(Some("tab-new-symbolic"), gtk::IconSize::Button);
    btn_new.set_tooltip_text(Some("New tab (Ctrl+T)"));
    btn_new.set_focus_on_click(false);
    header.pack_end(&btn_new);

    let split = crate::split::SplitView::build();
    header.pack_end(&split.btn);

    let btn_burger = gtk::MenuButton::new();
    let img_burger = gtk::Image::from_icon_name(Some("open-menu-symbolic"), gtk::IconSize::Button);
    btn_burger.set_image(Some(&img_burger));
    btn_burger.set_tooltip_text(Some("Menu (Alt+M)"));
    btn_burger.set_focus_on_click(false);
    header.pack_end(&btn_burger);

    window.set_titlebar(Some(&header));

    let notebook = gtk::Notebook::new();
    notebook.set_scrollable(true);
    // 6.1: tabs live in the sidebar; the notebook is only the page container.
    notebook.set_show_tabs(false);
    notebook.set_show_border(false);
    let sidebar = crate::sidebar::Sidebar::build();
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.pack_start(&sidebar.root, false, false, 0);
    // 7.4: the divider between the two panes is draggable; a hidden pane2 shows no handle.
    split.paned.pack1(&notebook, true, false);
    split.paned.pack2(&split.pane, true, false);
    content.pack_start(&split.paned, true, true, 0);

    let overlay = gtk::Overlay::new();
    overlay.add(&content);
    let url_bar = gtk::Entry::new();
    url_bar.set_placeholder_text(Some("search history or type a URL"));
    url_bar.set_no_show_all(true);
    overlay.add_overlay(&url_bar);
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
        btn_new,
        btn_pin,
        btn_burger,
    }
}
