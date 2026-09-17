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
    pub(crate) state: scheduler::TabState,
    /// False once WE destroy the view (suspend/close) — stops the crash
    /// handler from painting an error page during an intentional teardown.
    pub(crate) alive: Rc<Cell<bool>>,
    /// Scroll position to restore on the NEXT load-changed=FINISHED, shared
    /// with the view's load hook (set at resume; zeroed on fresh navigation
    /// and after one use — see resume() and wire_history()).
    pub(crate) pending_scroll: Rc<Cell<i64>>,
}

pub(crate) fn row_url_display(url: &str) -> String {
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
