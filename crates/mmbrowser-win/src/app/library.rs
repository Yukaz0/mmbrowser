// Bookmarks and history: what is recorded, and the two list pages the shell shows.
use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_YESNO};

use super::*;
use crate::store::StoreError;
use crate::store_bookmarks::BookmarkRow;

/// Rows shown at once; the search looks through all of them.
const SHOWN: usize = 1000;
/// Suggestions under the address field.
const HINTS: usize = 8;

/// A page the shell shows in place of the current web page.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Settings,
    Bookmarks,
    History,
    Extensions,
}

pub(super) fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

/// Whether two addresses differ in more than the part after `#`.
fn other_page(a: &str, b: &str) -> bool {
    a.split('#').next() != b.split('#').next()
}

/// The engine reports the address as the title until the page has one of its own.
fn is_address(title: &str, url: &str) -> bool {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest);
    title == url || title.trim_end_matches('/') == bare.trim_end_matches('/')
}

impl App {
    /// Adds the tab's address to the history, unless it was the last one recorded for this tab.
    pub(super) fn record_visit(&mut self, id: i64) {
        let Some(i) = self.pos(id) else { return };
        let t = &mut self.tabs[i];
        if !t.is_private() && is_web(&t.url) && other_page(&t.url, &t.visited) {
            t.visited.clone_from(&t.url);
            if let Err(e) = self.store.record_history(&t.url, None, now_ms()) {
                eprintln!("[history] {e}");
            }
        }
    }

    pub(super) fn record_title(&mut self, id: i64) {
        let Some(i) = self.pos(id) else { return };
        let t = &self.tabs[i];
        if !t.is_private() && !is_address(&t.title, &t.url) {
            let _ = self.store.set_history_title(&t.url, &t.title);
        }
    }

    /// Opens a page over the current tab. The same command again goes back to the tab.
    pub(super) fn toggle_page(&mut self, page: Page) {
        if self.page == Some(page) {
            return self.activate(self.active);
        }
        self.page = Some(page);
        if let Some(v) = self.active_view() {
            let _ = v.set_visible(false);
        }
        self.show_home();
    }

    pub(super) fn show_page(&self, page: Page) {
        let _ = self.shell.focus();
        self.js("home(null)");
        match page {
            Page::Settings => self.js(&self.settings_js()),
            Page::Bookmarks => {
                let from: Vec<String> = Self::import_names().iter().map(|n| js_str(n)).collect();
                self.js(&format!("library('Bookmarks',[{}])", from.join(",")));
            }
            Page::History => self.js("library('History')"),
            Page::Extensions => self.js("library('Extensions')"),
        }
    }

    pub(super) fn toggle_bookmark(&mut self) {
        let Some(i) = self.pos(self.active) else {
            return;
        };
        let (url, title) = (&self.tabs[i].url, &self.tabs[i].title);
        if !is_web(url) {
            return;
        }
        let done = if self.store.bookmark_exists(url) {
            self.store.bookmark_remove(url)
        } else {
            self.store.bookmark_add(url, title, now_ms())
        };
        if let Err(e) = done {
            eprintln!("[bookmarks] {e}");
        }
        self.js("find()");
    }

    pub(super) fn remove_bookmark(&mut self, url: &str) {
        if let Err(e) = self.store.bookmark_remove(url) {
            eprintln!("[bookmarks] {e}");
        }
        self.js("find()");
    }

    /// Sends the rows of the open list page that match `query`.
    pub(super) fn find(&self, query: &str) {
        let found = match self.page {
            Some(Page::History) => self.store.search_history(query, SHOWN + 1).map(|all| {
                all.into_iter()
                    .map(|(url, title, ms)| (url, title, ms, String::new()))
                    .collect()
            }),
            Some(Page::Bookmarks) => self.matching_bookmarks(query, SHOWN + 1).map(|all| {
                all.into_iter()
                    .map(|b| (b.url, Some(b.title), b.created_ms, b.folder))
                    .collect()
            }),
            Some(Page::Extensions) => return self.find_extensions(query),
            _ => return,
        };
        let rows: Vec<_> = found.unwrap_or_else(|e| {
            eprintln!("[library] {e}");
            Vec::new()
        });
        let list: Vec<String> = rows
            .iter()
            .take(SHOWN)
            .map(|(url, title, ms, folder)| {
                let title = title.as_deref().unwrap_or(url);
                format!(
                    "[{},{},{ms},{}]",
                    js_str(url),
                    js_str(title),
                    js_str(folder)
                )
            })
            .collect();
        self.js(&format!(
            "rows([{}],{})",
            list.join(","),
            rows.len() > SHOWN
        ));
    }

    /// Bookmarks with `query` in the title, address or folder, by folder, newest first.
    fn matching_bookmarks(&self, query: &str, max: usize) -> Result<Vec<BookmarkRow>, StoreError> {
        let q = query.trim().to_lowercase();
        let mut all = self.store.bookmark_list()?;
        all.retain(|b| {
            let text = format!("{}\n{}\n{}", b.title, b.url, b.folder);
            text.to_lowercase().contains(&q)
        });
        all.truncate(max);
        Ok(all)
    }

    /// Suggestions for the address field: bookmarks first, then pages visited, newest first.
    pub(super) fn hints(&self, query: &str) {
        let mut list: Vec<(String, String)> = Vec::new();
        if !query.trim().is_empty() {
            let saved = self
                .matching_bookmarks(query, HINTS / 2)
                .unwrap_or_default();
            // One page can fill many rows of the history, so look at more than are shown.
            let seen = self.store.search_history(query, 200).unwrap_or_default();
            let seen = seen.into_iter().map(|(u, t, _)| (t.unwrap_or_default(), u));
            for (title, url) in saved.into_iter().map(|b| (b.title, b.url)).chain(seen) {
                if list.len() < HINTS && list.iter().all(|(u, _)| *u != url) {
                    list.push((url, title));
                }
            }
        }
        let list: Vec<String> = list
            .iter()
            .map(|(u, t)| format!("[{},{}]", js_str(u), js_str(t)))
            .collect();
        self.js(&format!("hints({},[{}])", js_str(query), list.join(",")));
    }

    /// Moves the web page down by the height of the suggestion list.
    pub(super) fn make_room(&mut self, height: &str) {
        self.room = height.parse().unwrap_or(0.0);
        self.layout();
    }

    /// Moves a bookmark: `arg` is the address, a line break and the folder ("" for none).
    pub(super) fn move_bookmark(&mut self, arg: &str) {
        let (url, folder) = arg.split_once('\n').unwrap_or((arg, ""));
        if let Err(e) = self.store.bookmark_set_folder(url, folder) {
            eprintln!("[bookmarks] {e}");
        }
        self.js("find()");
    }

    /// Deletes one visit: `arg` is its time, a line break and the address.
    pub(super) fn forget(&mut self, arg: &str) {
        let Some((Ok(ms), url)) = arg.split_once('\n').map(|(ms, u)| (ms.parse::<i64>(), u)) else {
            return;
        };
        let done = self.store.conn.execute(
            "DELETE FROM history WHERE visited_ms = ?1 AND url = ?2",
            rusqlite::params![ms, url],
        );
        if let Err(e) = done {
            eprintln!("[history] {e}");
        }
        self.prune_icons();
        self.js("find()");
    }

    pub(super) fn clear_history(&mut self) {
        let sure = unsafe {
            MessageBoxW(
                Some(HWND(self.window.hwnd() as _)),
                w!(
                    "Delete the whole history?\n\nThis cannot be undone. Your bookmarks and open tabs stay."
                ),
                w!("mmbrowser"),
                MB_YESNO | MB_ICONWARNING,
            )
        };
        if sure == IDYES {
            if let Err(e) = self.store.clear_history() {
                eprintln!("[history] {e}");
            }
            self.prune_icons();
            self.js("find()");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_web_pages_count_as_visits() {
        assert!(is_web("https://a.test/") && !is_web("about:home") && !is_web("file:///c:/x"));
        assert!(other_page("https://a.test/2", "https://a.test/1"));
        assert!(!other_page("https://a.test/1#top", "https://a.test/1"));
    }

    #[test]
    fn an_address_is_not_a_title() {
        assert!(is_address("a.test/x", "https://a.test/x"));
        assert!(is_address("a.test", "https://a.test/"));
        assert!(!is_address("github", "https://github.com/"));
    }
}
