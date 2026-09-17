use gtk::prelude::*;
use std::rc::Rc;
use webkit2gtk::{glib, WebViewExt};

use crate::app::BrowserApp;
use crate::sanitize::normalize_url_input;

pub fn open_url_bar(app: &Rc<BrowserApp>) {
    refresh_url_completion(app);
    app.url_bar.set_text("");
    app.url_bar.show();
    app.url_bar.grab_focus();
}

pub fn refresh_url_completion(app: &BrowserApp) {
    let slot = app.url_completion.borrow();
    let (model, _completion) = slot.as_ref().expect("completion built in new()");
    model.clear();
    let Ok(rows) = app.store.borrow().recent_history(50) else {
        return;
    };
    for (url, title) in rows {
        let shown = match &title {
            Some(t) if !t.is_empty() => format!("{t} — {url}"),
            _ => url.clone(),
        };
        model.insert_with_values(None, &[(0u32, &shown)]);
    }
}

fn url_from_row_text(s: &str) -> String {
    match s.rsplit_once(" — ") {
        Some((_, url)) => url.to_string(),
        None => s.to_string(),
    }
}

pub fn commit_url_bar(app: &Rc<BrowserApp>) {
    let raw = app.url_bar.text().trim().to_string();
    app.url_bar.hide();
    if raw.is_empty() {
        return;
    }
    let text = url_from_row_text(&raw);
    navigate_focused(app, &text);
}

pub fn commit_header_url(app: &Rc<BrowserApp>) {
    let text = app.url_entry.text().trim().to_string();
    if text.is_empty() {
        return;
    }
    navigate_focused(app, &text);
}

pub fn navigate_focused(app: &Rc<BrowserApp>, text: &str) {
    let Some(id) = *app.focused.borrow() else {
        return;
    };
    let target = normalize_url_input(text);
    if target.is_empty() {
        return;
    }
    let live = {
        let tabs = app.tabs.borrow();
        match tabs.get(&id) {
            Some(t) => {
                t.pending_scroll.set(0);
                t.view.clone()
            }
            None => return,
        }
    };
    match live {
        Some(view) => view.load_uri(&target),
        None => {
            if let Some(tmut) = app.tabs.borrow_mut().get_mut(&id) {
                tmut.url = target.clone();
            }
            app.store.borrow_mut().set_url(id, &target).ok();
            let me = Rc::clone(app);
            glib::MainContext::default().spawn_local(async move {
                crate::lifecycle::resume(&me, id).await;
            });
        }
    }
}
