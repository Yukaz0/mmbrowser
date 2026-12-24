// Ads and trackers, with Brave's filter engine and the public lists it uses (D19).
//
// Also a memory feature: each ad frame gets a web process of its own (45-70 MB on a real PC).
// The lists can only refuse requests and hide elements. Their scripts ("+js") are left out: a list
// must not run code in the pages you open.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;

use crate::shell::js_str;
use crate::update::tool;
use crate::view::{Ev, Proxy};

const LISTS: [(&str, &str); 10] = [
    ("easylist", "https://easylist.to/easylist/easylist.txt"),
    (
        "easyprivacy",
        "https://easylist.to/easylist/easyprivacy.txt",
    ),
    (
        "ublock-filters",
        "https://ublockorigin.github.io/uAssets/filters/filters.min.txt",
    ),
    (
        "ublock-privacy",
        "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt",
    ),
    (
        "ublock-badware",
        "https://ublockorigin.github.io/uAssets/filters/badware.min.txt",
    ),
    (
        "ublock-quick-fixes",
        "https://ublockorigin.github.io/uAssets/filters/quick-fixes.min.txt",
    ),
    (
        "ublock-unbreak",
        "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt",
    ),
    (
        "brave-unbreak",
        "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-unbreak.txt",
    ),
    (
        "brave-specific",
        "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-specific.txt",
    ),
    (
        "brave-firstparty",
        "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty.txt",
    ),
];
/// The parsed lists, as the engine stores them: loads in a tenth of the time the lists take.
const PARSED: &str = "engine.dat";
const FRESH: Duration = Duration::from_secs(4 * 24 * 60 * 60);

#[derive(Default)]
pub struct Blocklist {
    engine: RefCell<Option<Engine>>,
    /// The Settings switch; it also applies to pages that are already open.
    pub on: Arc<AtomicBool>,
    /// The web engine's name for youtube.js in the view of each tab that has it.
    pub scripts: RefCell<HashMap<i64, String>>,
}

impl Blocklist {
    /// Loads the parsed lists from `dir`. Without them nothing is blocked until refresh() is done.
    pub fn load(dir: &Path, on: bool) -> Self {
        let ads = Self::default();
        ads.on.store(on, Ordering::Relaxed);
        if let Ok(bytes) = std::fs::read(dir.join(PARSED)) {
            ads.replace(&bytes);
        }
        ads
    }

    /// Fails for a file from another version of the engine; refresh() then makes a new one.
    pub fn replace(&self, bytes: &[u8]) {
        let mut engine = Engine::new_with_filter_set(FilterSet::new(false));
        match engine.deserialize(bytes) {
            Ok(()) => *self.engine.borrow_mut() = Some(engine),
            Err(e) => eprintln!("[adblock] cannot use the parsed lists: {e:?}"),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.engine.borrow().is_none()
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Whether `page` may not load `url`; `kind` is "script" or "subdocument".
    pub fn blocks(&self, url: &str, page: &str, kind: &str) -> bool {
        self.is_on()
            && self.engine.borrow().as_ref().is_some_and(|engine| {
                Request::new(url, page, kind, "get")
                    .is_ok_and(|r| engine.check_network_request(&r).should_block())
            })
    }

    /// A script that hides what the lists name for this page. None if there is nothing to hide.
    pub fn hide_js(&self, page: &str) -> Option<String> {
        if !self.is_on() || !page.starts_with("http") {
            return None;
        }
        let found = self.engine.borrow().as_ref()?.url_cosmetic_resources(page);
        if found.hide_selectors.is_empty() {
            return None;
        }
        let all: Vec<String> = found.hide_selectors.iter().map(|s| js_str(s)).collect();
        // insertRule takes exactly one rule, so a broken selector, or one only
        // uBlock knows (:has-text), cannot spoil or add others.
        Some(format!(
            "(()=>{{const s=new CSSStyleSheet();for(const r of [{}])try{{s.insertRule(r+'{{display:none!important}}')}}catch{{}}document.adoptedStyleSheets.push(s)}})()",
            all.join(",")
        ))
    }

    /// Keeps the lists fresh in the background while the switch is on, and reports new ones as
    /// Ev::Filters.
    pub fn refresh(&self, dir: PathBuf, proxy: &Proxy) {
        let (on, proxy) = (Arc::clone(&self.on), proxy.clone());
        let mut have = !self.is_empty();
        std::thread::spawn(move || {
            let mut last: Option<Instant> = None;
            loop {
                // Not at once when there is something to block with: the first pages come first.
                std::thread::sleep(Duration::from_secs(if have { 20 } else { 1 }));
                // After a failure, an hour until the next try.
                let waiting = last.is_some_and(|t| t.elapsed() < Duration::from_secs(3600));
                if !on.load(Ordering::Relaxed) || waiting || (have && is_fresh(&dir)) {
                    continue;
                }
                last = Some(Instant::now());
                let fetched = download(&dir);
                if have && !fetched {
                    continue;
                }
                let Some(bytes) = parse(&read(&dir)) else {
                    continue;
                };
                // Its date says when the lists were fetched, so lists that were not are not saved.
                if fetched && let Err(e) = save(&dir.join(PARSED), &bytes) {
                    eprintln!("[adblock] cannot save the parsed lists: {e}");
                }
                have = true;
                if proxy.send_event(Ev::Filters(bytes)).is_err() {
                    return;
                }
            }
        });
    }
}

fn is_fresh(dir: &Path) -> bool {
    let date = std::fs::metadata(dir.join(PARSED)).and_then(|m| m.modified());
    date.is_ok_and(|d| d.elapsed().is_ok_and(|age| age < FRESH))
}

/// Fetches every list and says whether any arrived. One that fails keeps its old copy.
fn download(dir: &Path) -> bool {
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("[adblock] {}: {e}", dir.display());
        return false;
    }
    let mut any = false;
    for (name, url) in LISTS {
        let new = dir.join(format!("{name}.new"));
        let ran = tool("curl")
            .args(["-sSfL", "--proto", "=https", "--connect-timeout", "10"])
            .args(["--max-time", "60", "--max-filesize", "20000000", "-o"])
            .arg(&new)
            .arg(url)
            .status();
        // A sign-in page of a public network also answers, but not with a list.
        let good = ran.is_ok_and(|s| s.success())
            && std::fs::read(&new).is_ok_and(|b| matches!(b.first(), Some(b'!' | b'[')));
        if good && std::fs::rename(&new, dir.join(format!("{name}.txt"))).is_ok() {
            any = true;
        } else {
            eprintln!("[adblock] {name} could not be downloaded");
            let _ = std::fs::remove_file(&new);
        }
    }
    any
}

fn save(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let new = file.with_extension("new");
    std::fs::write(&new, bytes)?;
    std::fs::rename(&new, file)
}

/// Every .txt list in `dir`.
fn read(dir: &Path) -> String {
    let mut text = String::new();
    for file in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if file.path().extension().is_some_and(|e| e == "txt") {
            text += &std::fs::read_to_string(file.path()).unwrap_or_default();
            text.push('\n');
        }
    }
    text
}

/// The lists in the engine's own form. None if there is no rule in them.
fn parse(text: &str) -> Option<Vec<u8>> {
    let rules = usable(text);
    if !rules
        .iter()
        .any(|l| !l.is_empty() && !l.starts_with(['!', '[']))
    {
        return None;
    }
    let mut set = FilterSet::new(false);
    set.add_filter_list(rules.join("\n"), ParseOptions::default());
    Some(Engine::new_with_filter_set(set).serialize())
}

/// The lines meant for this browser: the engine reads uBlock's "!#if" blocks as comments, and would
/// use the rules for other browsers too.
fn usable(text: &str) -> Vec<&str> {
    let mut blocks: Vec<bool> = Vec::new();
    let mut out = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(test) = line.strip_prefix("!#if ") {
            // shortcut: a test with && or || counts as false, upgrade when the lists use them.
            blocks.push(match test.trim().strip_prefix('!') {
                Some(not) => not != "env_chromium" && !not.contains(['&', '|']),
                None => test.trim() == "env_chromium",
            });
        } else if line.starts_with("!#else") {
            if let Some(b) = blocks.last_mut() {
                *b = !*b;
            }
        } else if line.starts_with("!#endif") {
            blocks.pop();
        } else if blocks.iter().all(|b| *b) && !line.contains("+js(") {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(text: &str) -> Blocklist {
        let b = Blocklist::default();
        b.on.store(true, Ordering::Relaxed);
        b.replace(&parse(text).unwrap());
        b
    }

    #[test]
    fn follows_hosts_paths_kinds_and_exceptions() {
        let b = list(
            "! note\n||ads.test^\n||track.test^$third-party\n||site.test/ads/\n||frame.test^$subdocument\n\
             ||stub.test^$script,redirect-rule=noopjs\n||ok.test^\n@@||ok.test/fine.js\n",
        );
        let page = "https://news.example/";
        let script = |url: &str, page: &str| b.blocks(url, page, "script");
        assert!(script("https://ads.test/a.js", page));
        assert!(script("https://cdn.track.test/x", page));
        assert!(!script("https://track.test/x", "https://www.track.test/"));
        assert!(!script("https://badads.test/", page));
        assert!(script("https://site.test/ads/a.js", page));
        assert!(!script("https://site.test/app.js", page));
        assert!(!script("https://frame.test/", page));
        assert!(b.blocks("https://frame.test/", page, "subdocument"));
        assert!(!script("https://stub.test/a.js", page));
        assert!(script("https://ok.test/a.js", page));
        assert!(!script("https://ok.test/fine.js", page));
        assert!(!script("about:blank", page));
        assert!(!script("https://ads.test/a.js", "about:blank"));
        b.on.store(false, Ordering::Relaxed);
        assert!(!script("https://ads.test/a.js", page));
        assert!(!Blocklist::default().blocks("https://ads.test/", page, "script"));
    }

    #[test]
    fn hides_only_what_is_named_for_the_site() {
        let b = list("shop.test##.promo\nother.test##.x\n");
        let js = b.hide_js("https://www.shop.test/").unwrap();
        assert!(js.contains("\".promo\"") && !js.contains(".x"), "{js}");
        assert!(b.hide_js("https://third.test/").is_none());
        assert!(b.hide_js("about:blank").is_none());
        b.on.store(false, Ordering::Relaxed);
        assert!(b.hide_js("https://www.shop.test/").is_none());
    }

    #[test]
    fn keeps_the_lines_for_this_browser_and_no_scripts() {
        let text = "a\n!#if env_firefox\nb\n!#else\nc\n!#endif\n!#if env_chromium\nd\n!#if !ext_ubol\ne\n!#endif\n\
                    !#endif\n!#if !env_chromium\nf\n!#endif\n!#if env_chromium && x\ng\n!#endif\nx.test##+js(set, a, 1)\nh";
        assert_eq!(usable(text), ["a", "c", "d", "e", "h"]);
        assert!(parse("! only a note\n[Adblock Plus 2.0]\n").is_none());
    }

    #[test]
    fn a_damaged_file_blocks_nothing() {
        let b = Blocklist::default();
        b.replace(b"not an engine");
        assert!(b.is_empty());
    }
}
