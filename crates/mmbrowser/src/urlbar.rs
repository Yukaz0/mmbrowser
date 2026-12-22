use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use webkit2gtk::glib;

use crate::app::BrowserApp;
use crate::sanitize::normalize_url_input;

pub fn open_url_bar(app: &Rc<BrowserApp>) {
    refresh_url_completion(app);
    app.url_bar.set_text("");
    app.url_bar.show();
    app.url_bar.grab_focus();
}

/// The click that enters the field selects its text, so typing replaces the URL. Dragging still
/// selects a part, and a second click places the cursor.
pub(crate) fn select_all_on_click(entry: &gtk::Entry) {
    let entering = Rc::new(Cell::new(false));
    let e2 = Rc::clone(&entering);
    entry.connect_button_press_event(move |e, ev| {
        e2.set(ev.button() == 1 && !e.has_focus());
        glib::Propagation::Proceed
    });
    entry.connect_button_release_event(move |e, _| {
        if entering.replace(false) && e.selection_bounds().is_none() {
            e.select_region(0, -1);
        }
        glib::Propagation::Proceed
    });
}

pub fn refresh_url_completion(app: &BrowserApp) {
    let slot = app.url_completion.borrow();
    let (model, _completion) = slot.as_ref().expect("completion built in new()");
    model.clear();
    let Ok(rows) = app.store.borrow().recent_history(50) else {
        return;
    };
    let mut seen = std::collections::HashSet::new();
    for (url, title) in rows {
        if !seen.insert(url.clone()) {
            continue;
        }
        let shown = match &title {
            Some(t) if !t.is_empty() => format!("{t} — {url}"),
            _ => url.clone(),
        };
        model.insert_with_values(None, &[(0u32, &shown)]);
    }
}

pub(crate) fn url_from_row_text(s: &str) -> String {
    match s.rsplit_once(" — ") {
        Some((_, url)) => url.trim().to_string(),
        None => s.trim().to_string(),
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
    let raw = app.url_entry.text().trim().to_string();
    if raw.is_empty() {
        return;
    }
    let text = url_from_row_text(&raw);
    let target = normalize_url_input(&text, &crate::search::current_template(app));
    if !target.is_empty() {
        app.url_entry.set_text(&target);
    }
    navigate_focused(app, &text);
}

pub fn navigate_focused(app: &Rc<BrowserApp>, text: &str) {
    let target = normalize_url_input(text, &crate::search::current_template(app));
    if target.is_empty() {
        return;
    }
    crate::panel::close(app);
    if let Some(u) = target.strip_prefix("view-source:") {
        crate::view_source::open_url(app, u);
        return;
    }
    let id = match crate::split::target(app) {
        Some(id) if app.tabs.borrow().contains_key(&id) => id,
        _ => {
            let cur = app.notebook.current_page();
            if let Some(p) = cur {
                let mapped = app.page_to_id.borrow().get(&p).copied();
                let first = app.tabs.borrow().keys().next().copied();
                if let Some(id) = mapped {
                    *app.focused.borrow_mut() = Some(id);
                    id
                } else if let Some(first_id) = first {
                    *app.focused.borrow_mut() = Some(first_id);
                    first_id
                } else {
                    app.open_tab(text);
                    return;
                }
            } else if let Some(first_id) = app.tabs.borrow().keys().next().copied() {
                let page = app
                    .page_to_id
                    .borrow()
                    .iter()
                    .find(|&(_, &tid)| tid == first_id)
                    .map(|(&p, _)| p);
                if let Some(p) = page {
                    app.notebook.set_current_page(Some(p));
                }
                *app.focused.borrow_mut() = Some(first_id);
                first_id
            } else {
                app.open_tab(text);
                return;
            }
        }
    };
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
        Some(view) if target == "about:home" => {
            if let Some(tmut) = app.tabs.borrow_mut().get_mut(&id) {
                tmut.url = target.clone();
            }
            if !crate::private::is_private_id(id) {
                app.store.borrow_mut().set_url(id, &target).ok();
            }
            crate::homepage::load_homepage(app, &view);
        }
        Some(view) => crate::https_only::load(app, &view, &target),
        None => {
            if let Some(tmut) = app.tabs.borrow_mut().get_mut(&id) {
                tmut.url = target.clone();
            }
            if !crate::private::is_private_id(id) {
                app.store.borrow_mut().set_url(id, &target).ok();
            }
            let me = Rc::clone(app);
            glib::MainContext::default().spawn_local(async move {
                crate::lifecycle::resume(&me, id).await;
            });
        }
    }
}
