// Windows a page opens with window.open. The new view is related to the page that opened it, so
// window.opener, postMessage and window.close work; "Sign in with ..." windows need all three.
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use webkit2gtk::{WebView, WebViewExt, WindowPropertiesExt, glib};

use crate::app::BrowserApp;
use crate::tabs::Tab;

/// The view for a window `from` opens, or None when it may not. WebKit loads the address itself.
pub(crate) fn open(app: &Rc<BrowserApp>, from: &WebView, uri: &str) -> Option<WebView> {
    let uri = if uri.is_empty() { "about:blank" } else { uri };
    let opener = app
        .tabs
        .borrow()
        .iter()
        .find(|(_, t)| t.view.as_ref() == Some(from))
        .map(|(id, _)| *id);
    if opener.is_none() || !crate::scheme_guard::page_may_load(uri) {
        crate::scheme_guard::open_from_page_ex(app, uri, from.is_ephemeral());
        return None;
    }
    let id = crate::navigation::open_tab_from(app, uri, from.is_ephemeral(), opener);
    let view = app.tabs.borrow().get(&id)?.view.clone()?;
    let app = Rc::clone(app);
    view.connect_close(move |_| {
        let app = Rc::clone(&app);
        // Deferred: closing destroys the view, not from inside its own signal.
        glib::idle_add_local_once(move || app.close_tab(id));
    });
    Some(view)
}

/// A view in the same web process as `from`, with its own settings and scripts.
pub(crate) fn related_view(from: &WebView) -> WebView {
    WebView::builder().related_view(from).build()
}

/// Tabs that must stay awake: an open popup window and the page waiting for its answer. Only
/// windows with a size count, so a plain new tab still goes to sleep.
pub(crate) fn in_use(tabs: &HashMap<i64, Tab>) -> HashSet<i64> {
    let sized = |v: &WebView| {
        v.window_properties()
            .is_some_and(|p| p.geometry().width() > 0)
    };
    tabs.iter()
        .filter(|(_, t)| t.view.as_ref().is_some_and(sized))
        .filter_map(|(id, t)| Some([*id, t.opener?]))
        .flatten()
        .collect()
}
