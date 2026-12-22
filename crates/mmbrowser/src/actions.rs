use gtk::prelude::*;
use std::rc::Rc;
use webkit2gtk::{WebInspectorExt, WebViewExt};

use crate::app::{BrowserApp, KeyAction};
use crate::page_state::{active_view, toggle_bookmark};
use crate::panel::Page;

pub(crate) fn handle_key_action(app: &Rc<BrowserApp>, action: KeyAction) -> bool {
    if crate::panel::intercept(app, &action) {
        return true;
    }
    match action {
        KeyAction::NewTab => {
            app.open_tab("about:home");
        }
        KeyAction::NewPrivateTab => {
            crate::private::open_private_tab(app, "about:home");
        }
        KeyAction::CloseTab => match crate::split::target(app) {
            Some(id) => app.close_tab(id),
            None => return false,
        },
        KeyAction::UrlBar => crate::urlbar::open_url_bar(app),
        KeyAction::Cycle(dir) => app.cycle_tab(dir),
        KeyAction::Jump(n) => app.jump_tab(n),
        KeyAction::Zoom(dir) => return crate::site_zoom::zoom_step(app, dir),
        KeyAction::Reload => {
            if let Some(id) = crate::split::target(app) {
                match active_view(app).filter(|v| v.is_loading()) {
                    Some(v) => v.stop_loading(),
                    None => app.reload_tab(id),
                }
            }
        }
        KeyAction::Back => {
            if let Some(v) = active_view(app) {
                v.go_back();
            }
        }
        KeyAction::Forward => {
            if let Some(v) = active_view(app) {
                v.go_forward();
            }
        }
        KeyAction::HideUrlBar => {
            if crate::findbar::is_open(app) {
                crate::findbar::close(app);
            } else if app.extras.pw_bar.is_open() {
                app.extras.pw_bar.hide();
            } else if app.extras.perm_bar.is_open() {
                app.extras.perm_bar.dismiss();
            } else if WidgetExt::is_visible(&app.url_bar) {
                app.url_bar.hide();
            } else if app.extras.panel.current().is_some() {
                crate::panel::close(app);
            } else if let Some(v) = active_view(app).filter(|v| v.is_loading()) {
                v.stop_loading();
            } else {
                return false;
            }
        }
        KeyAction::BurgerMenu => app.btn_burger.clicked(),
        KeyAction::ToggleSplit => crate::split::toggle(app),
        KeyAction::ToggleSidebar => {
            let vis = WidgetExt::is_visible(&app.sidebar.root);
            crate::sidebar::set_sidebar_visible(app, !vis);
        }
        KeyAction::PinTab => app.btn_pin.set_active(!app.btn_pin.is_active()),
        KeyAction::FindInPage => crate::findbar::open(app),
        KeyAction::ReopenClosedTab => {
            let closed = app.extras.closed_tabs.borrow_mut().pop();
            if let Some((url, _)) = closed {
                app.open_tab(&url);
            }
        }
        KeyAction::ToggleBookmark => toggle_bookmark(app),
        KeyAction::ShowHistory => crate::panel::open(app, Page::History),
        KeyAction::ShowDownloads => crate::panel::open(app, Page::Downloads),
        KeyAction::ShowPasswords => crate::panel::open(app, Page::Passwords),
        KeyAction::ToggleFullscreen => {
            let next = !app.extras.is_fullscreen.get();
            app.extras.is_fullscreen.set(next);
            if next {
                app.window.fullscreen();
            } else {
                app.window.unfullscreen();
            }
        }
        KeyAction::Print => crate::printing::print_active(app),
        KeyAction::ShowSettings => crate::panel::open(app, Page::Settings),
        KeyAction::SearchTabs => crate::panel::open(app, Page::Tabs),
        KeyAction::ViewSource => crate::view_source::open(app),
        KeyAction::Reader => crate::reader::toggle(app),
        KeyAction::TaskManager => crate::panel::open(app, Page::Tasks),
        KeyAction::ToggleDevTools => {
            if let Some(insp) = active_view(app).and_then(|v| v.inspector()) {
                insp.show();
            }
        }
    }
    true
}
