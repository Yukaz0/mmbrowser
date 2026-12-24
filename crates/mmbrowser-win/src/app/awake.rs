// Sites whose tabs never go to sleep by themselves: music, chat, a page that has to keep running.
use super::*;
use crate::icon::site_of;

/// One site on each line.
const KEY: &str = "awake_sites";

/// Whether `url` is on one of `sites` or on a subdomain of one.
pub(super) fn covers(sites: &[String], url: &str) -> bool {
    site_of(url).is_some_and(|host| sites.iter().any(|s| within(&host, s)))
}

fn within(host: &str, site: &str) -> bool {
    host.strip_suffix(site)
        .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
}

impl App {
    pub(super) fn awake_sites(&self) -> Vec<String> {
        let all = self.store.kv_get(KEY).unwrap_or_default();
        all.lines().map(str::to_string).collect()
    }

    /// Whether the current site stays awake. None where that cannot be chosen: a private tab
    /// always does, and its site must not be written down.
    pub(super) fn active_awake(&self) -> Option<bool> {
        let t = &self.tabs[self.pos(self.active)?];
        (!t.is_private() && library::is_web(&t.url)).then(|| covers(&self.awake_sites(), &t.url))
    }

    pub(super) fn toggle_awake(&mut self) {
        let (Some(on), Some(i)) = (self.active_awake(), self.pos(self.active)) else {
            return;
        };
        let Some(host) = site_of(&self.tabs[i].url) else {
            return;
        };
        let mut sites = self.awake_sites();
        if on {
            sites.retain(|s| !within(&host, s));
        } else {
            sites.push(host);
        }
        if let Err(e) = self.keep_awake(&sites) {
            eprintln!("[awake] {e}");
        }
    }

    pub(super) fn let_sleep(&mut self, site: &str) -> Result<(), String> {
        let mut sites = self.awake_sites();
        sites.retain(|s| s != site);
        self.keep_awake(&sites)
    }

    fn keep_awake(&mut self, sites: &[String]) -> Result<(), String> {
        self.store
            .kv_set(KEY, &sites.join("\n"))
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::covers;

    #[test]
    fn a_site_covers_its_subdomains_and_nothing_else() {
        let sites = ["youtube.com".to_string(), "chat.a.test".to_string()];
        assert!(covers(&sites, "https://www.youtube.com/watch?v=1"));
        assert!(covers(&sites, "https://music.youtube.com/"));
        assert!(!covers(&sites, "https://notyoutube.com/"));
        assert!(!covers(&sites, "https://a.test/"));
        assert!(!covers(&sites, "about:home"));
        assert!(!covers(&[], "https://youtube.com/"));
    }
}
