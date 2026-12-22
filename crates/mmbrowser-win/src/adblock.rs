// Ad and tracker hosts from the EasyList files install.ps1 downloads.
//
// Mostly a memory feature: each ad frame gets a web process of its own (45-70 MB on a real PC).
// shortcut: only whole-host rules are used, upgrade to path and cosmetic rules when they are missed.
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::Path;

/// Sorted hashes of the hosts: under 1 MB for 100 000 hosts, where strings would take several.
#[derive(Default)]
pub struct Blocklist {
    hosts: Vec<u64>,
    /// The Settings switch; it also applies to pages that are already open.
    pub on: Cell<bool>,
}

fn hash(host: &str) -> u64 {
    let mut h = DefaultHasher::new();
    host.hash(&mut h);
    h.finish()
}

/// Host of a rule that blocks a whole host for every kind of request.
fn rule_host(rule: &str) -> Option<&str> {
    let (host, options) = rule.strip_prefix("||")?.split_once('^')?;
    let plain = host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    (plain && host.contains('.') && matches!(options, "" | "$third-party")).then_some(host)
}

impl Blocklist {
    /// Reads every .txt list in `dir`. A missing folder gives an empty list, which blocks nothing.
    pub fn load(dir: &Path) -> Self {
        let mut text = String::new();
        for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if file.path().extension().is_some_and(|e| e == "txt") {
                text += &std::fs::read_to_string(file.path()).unwrap_or_default();
                text.push('\n');
            }
        }
        Self::parse(&text)
    }

    fn parse(text: &str) -> Self {
        let mut hosts: Vec<u64> = text.lines().filter_map(rule_host).map(hash).collect();
        hosts.sort_unstable();
        hosts.dedup();
        for allowed in text
            .lines()
            .filter_map(|l| rule_host(l.strip_prefix("@@")?))
        {
            if let Ok(i) = hosts.binary_search(&hash(allowed)) {
                hosts.remove(i);
            }
        }
        Self {
            hosts,
            on: Cell::new(true),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.hosts.is_empty()
    }

    /// Whether `url`, requested by `page`, belongs to a listed host other than the page's own.
    pub fn blocks(&self, url: &str, page: &str) -> bool {
        if !self.on.get() {
            return false;
        }
        let Some(host) = crate::store_zoom::host_of(url) else {
            return false;
        };
        let page = crate::store_zoom::host_of(page).unwrap_or_default();
        let mut part = host.as_str();
        loop {
            if self.hosts.binary_search(&hash(part)).is_ok() {
                let own = page.strip_suffix(part);
                return !own.is_some_and(|p| p.is_empty() || p.ends_with('.'));
            }
            match part.split_once('.') {
                Some((_, parent)) => part = parent,
                None => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_listed_hosts_and_their_subdomains_only_on_other_sites() {
        let b = Blocklist::parse(
            "! note\n||ads.test^\n||track.test^$third-party\n||popup.test^$popup\n||site.test/ads^\n\
             ||ok.test^\n@@||ok.test^\n##.banner\n",
        );
        let page = "https://news.example/";
        assert!(b.blocks("https://ads.test/a.js", page));
        assert!(b.blocks("https://cdn.track.test/x", page));
        assert!(!b.blocks("https://badads.test/", page));
        assert!(!b.blocks("https://popup.test/", page));
        assert!(!b.blocks("https://site.test/", page));
        assert!(!b.blocks("https://ok.test/", page));
        assert!(!b.blocks("https://cdn.ads.test/a.js", "https://www.ads.test/"));
        assert!(b.blocks("https://ads.test/", "https://myads.test/"));
        assert!(!b.blocks("about:blank", page));
        b.on.set(false);
        assert!(!b.blocks("https://ads.test/a.js", page));
        assert!(!Blocklist::parse("").blocks("https://ads.test/", page));
    }
}
