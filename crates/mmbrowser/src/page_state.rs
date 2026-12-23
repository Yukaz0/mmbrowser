use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use webkit2gtk::WebViewExt;

use crate::app::BrowserApp;
use crate::download::DownloadItem;
use crate::findbar::FindBar;
use crate::menu_icons::{Icon, icon_widget};
use crate::passwords::PasswordBar;
use crate::permissions::PermBar;
use crate::tabs::Tab;
use crate::ui::now_ms;

const MAX_CLOSED_TABS: usize = 20;

pub struct BrowserExtras {
    pub btn_sidebar: gtk::ToggleButton,
    pub btn_bookmark: gtk::Button,
    pub btn_zoom: gtk::Button,
    pub find_bar: FindBar,
    pub download_bar: crate::download_bar::DownloadBar,
    pub pw_bar: PasswordBar,
    pub perm_bar: PermBar,
    pub panel: crate::panel::Panel,
    pub closed_tabs: RefCell<Vec<(String, String)>>,
    pub downloads: Rc<RefCell<Vec<DownloadItem>>>,
    pub is_fullscreen: Cell<bool>,
    pub sidebar_syncing: Cell<bool>,
    pub reload_is_stop: Cell<bool>,
}

pub(crate) fn active_view(app: &BrowserApp) -> Option<webkit2gtk::WebView> {
    let id = crate::split::target(app)?;
    app.tabs.borrow().get(&id).and_then(|t| t.view.clone())
}

fn active_url_title(app: &BrowserApp) -> Option<(String, String)> {
    let id = crate::split::target(app)?;
    let tabs = app.tabs.borrow();
    let tab = tabs.get(&id)?;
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
        .unwrap_or_else(|| tab.label.text().to_string());
    Some((url, title))
}

fn set_reload_stop(app: &BrowserApp, stop: bool) {
    if app.extras.reload_is_stop.replace(stop) != stop {
        let icon = if stop { Icon::Close } else { Icon::Reload };
        let tip = if stop {
            "Stop (Esc)"
        } else {
            "Reload (Ctrl+R / F5)"
        };
        app.btn_reload.set_image(Some(&icon_widget(icon)));
        app.btn_reload.set_tooltip_text(Some(tip));
    }
}

pub fn sync_bookmark_btn(app: &BrowserApp) {
    let btn = &app.extras.btn_bookmark;
    let url = active_url_title(app).map(|(u, _)| u).unwrap_or_default();
    let saved = !url.is_empty()
        && !crate::sanitize::is_internal_page_uri(&url)
        && app.store.borrow().bookmark_exists(&url);
    if saved {
        btn.style_context().add_class("bookmarked");
        btn.set_tooltip_text(Some("Remove bookmark (Ctrl+D)"));
    } else {
        btn.style_context().remove_class("bookmarked");
        btn.set_tooltip_text(Some("Bookmark page (Ctrl+D)"));
    }
}

pub fn sync_nav_chrome(app: &BrowserApp, view: &webkit2gtk::WebView) {
    app.btn_back.set_sensitive(view.can_go_back());
    app.btn_fwd.set_sensitive(view.can_go_forward());
    set_reload_stop(app, view.is_loading());
    let p = view.estimated_load_progress();
    app.url_entry
        .set_progress_fraction(if p > 0.0 && p < 1.0 { p } else { 0.0 });
    sync_bookmark_btn(app);
    crate::site_zoom::sync_indicator(app);
}

pub fn sync_active_chrome(app: &BrowserApp) {
    if let Some(view) = active_view(app) {
        sync_nav_chrome(app, &view);
    } else {
        app.btn_back.set_sensitive(false);
        app.btn_fwd.set_sensitive(false);
        set_reload_stop(app, false);
        app.url_entry.set_progress_fraction(0.0);
        sync_bookmark_btn(app);
        crate::site_zoom::sync_indicator(app);
    }
}

pub fn wire_view_chrome(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView, tab_id: i64) {
    let me = Rc::clone(app);
    view.connect_estimated_load_progress_notify(move |v| {
        if crate::split::target(&me) == Some(tab_id) {
            sync_nav_chrome(&me, v);
        }
    });
    let me = Rc::clone(app);
    view.connect_is_loading_notify(move |v| {
        if crate::split::target(&me) == Some(tab_id) {
            sync_nav_chrome(&me, v);
        }
    });
    let me = Rc::clone(app);
    view.connect_load_changed(move |v, _| {
        if crate::split::target(&me) == Some(tab_id) {
            sync_nav_chrome(&me, v);
        }
    });
    crate::findbar::wire_controller(app, view, tab_id);
}

pub(crate) fn record_closed_tab(app: &BrowserApp, tab: &Tab) {
    let url = tab
        .view
        .as_ref()
        .and_then(|v| v.uri())
        .map(|u| u.to_string())
        .unwrap_or_else(|| tab.url.clone());
    if url.is_empty() || url == "about:home" || crate::sanitize::is_internal_page_uri(&url) {
        return;
    }
    let mut stack = app.extras.closed_tabs.borrow_mut();
    stack.push((url, tab.label.text().to_string()));
    if stack.len() > MAX_CLOSED_TABS {
        stack.remove(0);
    }
}

pub fn toggle_bookmark(app: &BrowserApp) {
    let Some((url, title)) = active_url_title(app) else {
        return;
    };
    if url.is_empty() || url.starts_with("about:") || crate::sanitize::is_internal_page_uri(&url) {
        return;
    }
    let exists = app.store.borrow().bookmark_exists(&url);
    let mut s = app.store.borrow_mut();
    if exists {
        s.bookmark_remove(&url).ok();
    } else {
        s.bookmark_add(&url, &title, now_ms()).ok();
    }
    drop(s);
    sync_bookmark_btn(app);
}

pub fn wire_extras(app: &Rc<BrowserApp>) {
    let vis = app
        .store
        .borrow()
        .kv_get("sidebar_visible")
        .map(|v| v != "0")
        .unwrap_or(true);
    crate::sidebar::set_sidebar_visible(app, vis);
    let me = Rc::clone(app);
    app.extras.btn_sidebar.connect_toggled(move |btn| {
        if !me.extras.sidebar_syncing.get() {
            crate::sidebar::set_sidebar_visible(&me, btn.is_active());
        }
    });
    let me = Rc::clone(app);
    app.extras
        .btn_bookmark
        .connect_clicked(move |_| toggle_bookmark(&me));
    crate::findbar::wire(app);
    crate::passwords::wire_bar(app);
    crate::permissions::wire_bar(app);
    crate::site_zoom::wire_indicator(app);
    sync_active_chrome(app);
}
