use crate::scheduler;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct Tab {
    pub(crate) url: String,
    pub(crate) stack: gtk::Stack,
    pub(crate) view: Option<webkit2gtk::WebView>,
    pub(crate) label: gtk::Label,
    pub(crate) icon: gtk::Image,
    pub(crate) mute_btn: gtk::Button,
    pub(crate) state: scheduler::TabState,
    /// False once WE destroy the view (suspend/close) — stops the crash
    /// handler from painting an error page during an intentional teardown.
    pub(crate) alive: Rc<Cell<bool>>,
    /// Scroll position to restore on the NEXT load-changed=FINISHED, shared
    /// with the view's load hook (set at resume; zeroed on fresh navigation
    /// and after one use — see resume() and wire_history()).
    pub(crate) pending_scroll: Rc<Cell<i64>>,
    /// 5.2: True when active audio or video element is playing in this tab.
    pub(crate) media_playing: Rc<Cell<bool>>,
}

/// Sidebar tab label (6.0): left-aligned, ellipsized so the vertical strip stays slim.
pub(crate) fn tab_label(text: &str) -> gtk::Label {
    use gtk::prelude::*;
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_width_chars(18);
    l.set_max_width_chars(22);
    l
}

/// Suspended tabs are dimmed (CSS class), not prefixed with a cryptic mark.
pub(crate) fn mark_suspended(label: &gtk::Label, on: bool) {
    use gtk::prelude::*;
    let sc = label.style_context();
    if on {
        sc.add_class("suspended");
    } else {
        sc.remove_class("suspended");
    }
}

pub(crate) fn row_url_display(url: &str) -> String {
    if url == "about:home" {
        return "New Tab".to_string();
    }
    let mut s = url.to_string();
    if s.len() > 28 {
        s.truncate(27);
        s.push('…');
    }
    s.replace("https://", "").replace("http://", "")
}

impl Tab {
    pub(crate) fn url_display(&self) -> String {
        row_url_display(&self.url)
    }
}

pub(crate) fn reindex_page_to_id(mapping: &mut HashMap<u32, i64>, removed_page: u32) {
    let mut updated = HashMap::new();
    for (page, id) in mapping.drain() {
        match page.cmp(&removed_page) {
            std::cmp::Ordering::Less => {
                updated.insert(page, id);
            }
            std::cmp::Ordering::Greater => {
                updated.insert(page - 1, id);
            }
            std::cmp::Ordering::Equal => {}
        }
    }
    *mapping = updated;
}
pub(crate) fn restore_tabs(app: &crate::app::BrowserApp) -> usize {
    use gtk::prelude::*;
    let rows = match app.store.borrow().all() {
        Ok(r) => r,
        Err(_) => return 0,
    };
    let mut n = 0;
    for row in rows {
        if app.tabs.borrow().contains_key(&row.id) {
            continue;
        }
        let label_text = match &row.title {
            Some(t) if !t.is_empty() => t.clone(),
            _ => row_url_display(&row.url),
        };
        let label = tab_label(&label_text);
        let icon = crate::favicon::tab_icon();
        let mute_btn = crate::tab_mute::mute_button(&app.sidebar.on_mute, row.id);
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_hexpand(true);
        let snap = row
            .snapshot_path
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        stack.add_named(&crate::snapshot::snapshot_pane(&snap), "sus");
        stack.set_visible_child_name("sus");

        crate::sidebar::append_tab(app, &stack, &label, &icon, &mute_btn, row.id);
        app.tabs.borrow_mut().insert(
            row.id,
            Tab {
                url: row.url.clone(),
                stack,
                view: None,
                label,
                icon,
                mute_btn,
                state: scheduler::TabState::Sus,
                alive: Rc::new(Cell::new(false)),
                pending_scroll: Rc::new(Cell::new(0)),
                media_playing: Rc::new(Cell::new(false)),
            },
        );
        if row.live {
            let now = crate::ui::now_ms();
            app.store
                .borrow_mut()
                .mark_suspended(row.id, row.scroll_y, None, now, None)
                .ok();
        }
        n += 1;
    }
    app.notebook.set_current_page(None);
    app.sidebar.list.unselect_all();
    n
}

pub(crate) fn tab_list_json(app: &crate::app::BrowserApp) -> String {
    let rows = match app.store.borrow().all() {
        Ok(rows) => rows,
        Err(_) => return String::new(),
    };
    let mut out = String::new();
    for row in rows {
        let page = if *app.split.id.borrow() == Some(row.id) {
            -1 // split tab has no notebook page
        } else {
            page_to_id_from_store(app, row.id) as i64
        };
        let live = {
            let tabs = app.tabs.borrow();
            tabs.get(&row.id).is_some_and(|t| t.view.is_some())
        };
        out.push_str(&format!(
            "{{\"id\":{},\"page\":{},\"title\":\"{}\",\"url\":\"{}\",\"live\":{}}}\n",
            row.id,
            page,
            crate::ui::json_escape(&row.title.unwrap_or_default()),
            crate::ui::json_escape(&row.url),
            live as u8
        ));
    }
    out
}

pub(crate) fn page_to_id_from_store(app: &crate::app::BrowserApp, id: i64) -> u32 {
    let page = app
        .page_to_id
        .borrow()
        .iter()
        .find(|(_, v)| **v == id)
        .map(|(p, _)| *p);
    if let Some(page) = page {
        return page;
    }
    app.store
        .borrow()
        .all()
        .ok()
        .and_then(|rows| rows.iter().position(|r| r.id == id))
        .map(|p| p as u32)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reindex_page_to_id_middle_close() {
        let mut map: HashMap<u32, i64> = [(0, 10), (1, 20), (2, 30)].into_iter().collect();
        reindex_page_to_id(&mut map, 1);
        assert_eq!(map.get(&0), Some(&10));
        assert_eq!(map.get(&1), Some(&30));
        assert_eq!(map.get(&2), None);
        assert_eq!(map.len(), 2);
    }
}
