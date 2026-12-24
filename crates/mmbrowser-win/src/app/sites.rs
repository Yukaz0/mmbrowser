// Site icons kept between runs, and the sites on the new tab page.
use std::collections::{HashMap, HashSet};

use rusqlite::params;

use super::*;
use crate::icon::site_of;
use crate::store_passwords::extract_origin;

/// Sites on the new tab page; pinned ones always show.
const SITES: usize = 12;
/// How far back in the history to count visits.
const LOOK_BACK: u32 = 2000;

impl App {
    pub(super) fn open_icons(&mut self) {
        let made = self.store.conn.execute(
            "CREATE TABLE IF NOT EXISTS site_icons (site TEXT PRIMARY KEY, png TEXT NOT NULL)",
            [],
        );
        if let Err(e) = made {
            eprintln!("[icons] {e}");
        }
        self.prune_icons();
    }

    pub(super) fn add_icon(&mut self, site: &str, png: &str) {
        let done = self.store.conn.execute(
            "INSERT OR REPLACE INTO site_icons(site, png) VALUES (?1, ?2)",
            params![site, png],
        );
        if let Err(e) = done {
            eprintln!("[icons] {e}");
        }
        self.js(&format!("icon({},{})", js_str(site), js_str(png)));
    }

    /// Gives the shell page every icon, once it is there.
    pub(super) fn send_icons(&self) {
        for (site, png) in self.icons().unwrap_or_default() {
            self.js(&format!("icon({},{})", js_str(&site), js_str(&png)));
        }
    }

    fn icons(&self) -> rusqlite::Result<Vec<(String, String)>> {
        let mut all = self
            .store
            .conn
            .prepare("SELECT site, png FROM site_icons")?;
        all.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    }

    /// Drops the icons of sites that are shown nowhere: an icon tells that its site was visited.
    pub(super) fn prune_icons(&mut self) {
        let (pins, marks) = (self.store.pinned_list(), self.store.bookmark_list());
        let tabs = self.tabs.iter().filter(|t| !t.is_private());
        let tabs = tabs.map(|t| t.url.clone());
        let urls = tabs
            .chain(pins.unwrap_or_default().into_iter().map(|p| p.url))
            .chain(marks.unwrap_or_default().into_iter().map(|b| b.url))
            .chain(self.sites().into_iter().map(|(url, _)| url));
        let keep: HashSet<String> = urls.filter_map(|u| site_of(&u)).collect();
        for (site, _) in self.icons().unwrap_or_default() {
            if !keep.contains(&site) {
                let sql = "DELETE FROM site_icons WHERE site = ?1";
                let _ = self.store.conn.execute(sql, params![site]);
            }
        }
    }

    /// Address and label: the pinned sites, then the ones visited most.
    pub(super) fn sites(&self) -> Vec<(String, String)> {
        let pins = self.store.pinned_list().unwrap_or_default();
        let mut out: Vec<_> = pins.into_iter().map(|p| (p.url, p.label)).collect();
        let mut skip: HashSet<_> = out.iter().filter_map(|(u, _)| site_of(u)).collect();
        // Every search is a visit to the search engine, and the page has a search field.
        skip.extend(site_of(&self.engine().1));
        let seen = self.store.recent_history(LOOK_BACK).unwrap_or_default();
        let often = most_visited(seen.iter().map(|(u, _)| u.as_str()), &skip);
        let room = SITES.saturating_sub(out.len());
        out.extend(often.into_iter().take(room));
        out
    }
}

/// Start page and name of each site, most visits first; of two equal ones the newer.
fn most_visited<'a>(
    newest_first: impl Iterator<Item = &'a str>,
    skip: &HashSet<String>,
) -> Vec<(String, String)> {
    let mut at = HashMap::new();
    let mut out: Vec<(usize, String, String)> = Vec::new();
    for url in newest_first {
        let (Some(site), Some(origin)) = (site_of(url), extract_origin(url)) else {
            continue;
        };
        if skip.contains(&site) {
            continue;
        }
        let i = *at.entry(site.clone()).or_insert_with(|| {
            out.push((0, format!("{origin}/"), site));
            out.len() - 1
        });
        out[i].0 += 1;
    }
    out.sort_by_key(|(n, ..)| std::cmp::Reverse(*n));
    out.into_iter().map(|(_, url, site)| (url, site)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_are_ordered_by_visits_and_skip_the_pinned() {
        let seen = [
            "https://new.test/1",
            "https://www.a.test/x",
            "https://a.test/y",
            "https://pin.test/",
            "about:home",
        ];
        let got = most_visited(seen.into_iter(), &HashSet::from(["pin.test".to_string()]));
        let own = |u: &str, s: &str| (u.to_string(), s.to_string());
        assert_eq!(
            got,
            [
                own("https://www.a.test/", "a.test"),
                own("https://new.test/", "new.test")
            ]
        );
    }
}
