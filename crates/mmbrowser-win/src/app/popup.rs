// Windows a page opens, shown as tabs that stay connected to that page. docs/DECISIONS.md D17.
use super::*;
use crate::popup;
use crate::view::Show;

impl App {
    /// The window a page asked for, as a tab.
    pub(super) fn open_popup(&mut self) {
        let Some(asked) = popup::next() else { return };
        // The page may be closed or asleep by now; the request then ends without a window.
        let Some(from) = self
            .pos(asked.opener)
            .filter(|i| self.tabs[*i].view.is_some())
        else {
            return;
        };
        let url = if asked.url.is_empty() {
            "about:blank"
        } else {
            &asked.url
        };
        let private = asked.opener < 0;
        let Some(id) = self.add_tab(url, Some((asked.opener, asked.sized)), private) else {
            return;
        };
        self.make_way(id);
        let at = self.page_bounds();
        let made = match &self.tabs[from].view {
            Some(opener) => view::tab(
                &self.window,
                &mut self.ctx,
                at,
                &self.proxy,
                id,
                Show::PopupOf(opener),
                &self.ads,
            ),
            None => return,
        };
        if let Ok(v) = &made
            && let Err(e) = asked.give(v)
        {
            eprintln!("[popup] {e}");
        }
        self.show_view(id, made);
        self.activate(id);
    }

    /// These stay awake: an open popup, the page waiting for its answer, and a running download.
    pub(super) fn tabs_in_use(&self) -> Vec<i64> {
        self.tabs
            .iter()
            .filter(|t| t.view.is_some())
            .filter_map(|t| t.opener.filter(|(_, sized)| *sized).map(|(o, _)| [t.id, o]))
            .flatten()
            .chain(self.downloads.running.iter().copied())
            .collect()
    }
}
