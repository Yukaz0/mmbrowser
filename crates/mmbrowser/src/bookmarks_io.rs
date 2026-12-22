// 9.16 / 10.11 Bookmark import/export in the Netscape bookmark HTML format (Firefox and Chrome
// both read and write it). Preserves nested folder paths (`folder` column) on import and export.
// The parser is a tolerant hand-written scanner: no crate.
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;

use crate::app::BrowserApp;
use crate::sanitize::escape_html;
use crate::store::Store;
use crate::store_bookmarks::{BookmarkRow, clean_folder};

pub(crate) const MAX_BYTES: u64 = 20 * 1024 * 1024;
pub(crate) const MAX_ENTRIES: usize = 50_000;
const MAX_URL: usize = 8192;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Parsed {
    pub items: Vec<(String, String, i64, String)>, // url, title, added_ms, folder
    pub unsafe_skipped: usize,
    pub folders: usize,
    pub truncated: bool,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Summary {
    pub imported: usize,
    pub duplicates: usize,
    pub unsafe_skipped: usize,
    pub folders: usize,
    pub truncated: bool,
}

impl Summary {
    pub(crate) fn message(&self) -> String {
        let mut s = format!(
            "{} imported, {} skipped ({} duplicate, {} unsafe or invalid).",
            self.imported,
            self.duplicates + self.unsafe_skipped,
            self.duplicates,
            self.unsafe_skipped
        );
        if self.folders > 0 {
            s += &format!("\n{} folders preserved.", self.folders);
        }
        if self.truncated {
            s += &format!("\nStopped after {MAX_ENTRIES} entries.");
        }
        s
    }
}

#[derive(Default)]
struct FolderNode<'a> {
    items: Vec<&'a BookmarkRow>,
    children: BTreeMap<String, FolderNode<'a>>,
}

fn emit_folder(out: &mut String, node: &FolderNode<'_>, depth: usize) {
    let pad = "    ".repeat(depth);
    for r in &node.items {
        out.push_str(&format!(
            "{pad}<DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
            escape_html(&r.url),
            r.created_ms / 1000,
            escape_html(&r.title)
        ));
    }
    for (name, child) in &node.children {
        out.push_str(&format!(
            "{pad}<DT><H3>{}</H3>\n{pad}<DL><p>\n",
            escape_html(name)
        ));
        emit_folder(out, child, depth + 1);
        out.push_str(&format!("{pad}</DL><p>\n"));
    }
}

pub(crate) fn to_netscape(rows: &[BookmarkRow]) -> String {
    let mut root = FolderNode::default();
    for r in rows {
        let mut cur = &mut root;
        let path = clean_folder(&r.folder);
        if !path.is_empty() {
            for seg in path.split('/') {
                cur = cur.children.entry(seg.to_string()).or_default();
            }
        }
        cur.items.push(r);
    }
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    emit_folder(&mut out, &root, 1);
    out + "</DL><p>\n"
}

fn url_allowed(u: &str) -> bool {
    let l = u.get(..8).unwrap_or(u).to_ascii_lowercase();
    u.len() <= MAX_URL
        && (l.starts_with("http://")
            || l.starts_with("https://")
            || l.starts_with("file:")
            || l.starts_with("about:"))
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let dec = rest.find(';').filter(|e| *e <= 10).and_then(|e| {
            let ent = &rest[1..e];
            let c = match ent {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let n = if let Some(h) = ent.strip_prefix("#x").or(ent.strip_prefix("#X")) {
                        u32::from_str_radix(h, 16).ok()?
                    } else {
                        ent.strip_prefix('#')?.parse().ok()?
                    };
                    char::from_u32(n)?
                }
            };
            Some((c, e))
        });
        match dec {
            Some((c, e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Value of attribute `key` inside a tag's inner text (after the tag name).
fn attr(inner: &str, key: &str) -> Option<String> {
    let b = inner.as_bytes();
    let mut i = inner.find(|c: char| c.is_whitespace())?;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let ks = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' {
            i += 1;
        }
        let k = &inner[ks..i];
        if i >= b.len() || b[i] != b'=' {
            continue;
        }
        i += 1;
        let (vs, ve);
        if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
            let q = b[i];
            vs = i + 1;
            ve = b[vs..]
                .iter()
                .position(|c| *c == q)
                .map_or(b.len(), |p| vs + p);
            i = (ve + 1).min(b.len());
        } else {
            vs = i;
            while i < b.len() && !b[i].is_ascii_whitespace() {
                i += 1;
            }
            ve = i;
        }
        if k.eq_ignore_ascii_case(key) {
            return Some(decode_entities(&inner[vs..ve]));
        }
    }
    None
}

/// Index of the '>' closing a tag that starts after `from`, skipping quoted attribute text.
fn tag_end(b: &[u8], from: usize) -> usize {
    let mut q = 0u8;
    for (k, c) in b[from..].iter().enumerate() {
        match (*c, q) {
            (b'"' | b'\'', 0) => q = *c,
            (c2, q2) if c2 == q2 => q = 0,
            (b'>', 0) => return from + k,
            _ => {}
        }
    }
    b.len()
}

pub(crate) fn parse_netscape(html: &str) -> Parsed {
    let b = html.as_bytes();
    let mut out = Parsed::default();
    let mut dl_stack: Vec<Option<String>> = Vec::new();
    let mut pending_folder: Option<String> = None;
    let mut i = 0;
    while let Some(off) = html[i..].find('<') {
        let start = i + off;
        let end = tag_end(b, start + 1);
        let inner = &html[start + 1..end];
        i = (end + 1).min(b.len());
        let name = inner
            .split(|c: char| c.is_whitespace())
            .next()
            .unwrap_or("");
        if name.eq_ignore_ascii_case("h3") {
            let close = b[i..]
                .windows(4)
                .position(|w| w.eq_ignore_ascii_case(b"</h3"))
                .map_or(b.len(), |p| i + p);
            let fname = decode_entities(&html[i..close]).replace('/', "-");
            let fname = fname.trim().to_string();
            out.folders += 1;
            pending_folder = (!fname.is_empty()).then_some(fname);
            i = close;
        } else if name.eq_ignore_ascii_case("dl") {
            dl_stack.push(pending_folder.take());
        } else if name.eq_ignore_ascii_case("/dl") {
            dl_stack.pop();
            pending_folder = None;
        } else if name.eq_ignore_ascii_case("a") {
            let close = b[i..]
                .windows(3)
                .position(|w| w.eq_ignore_ascii_case(b"</a"))
                .map_or(b.len(), |p| i + p);
            let title = decode_entities(&html[i..close]);
            let url = attr(inner, "href").unwrap_or_default().trim().to_string();
            if !url_allowed(&url) {
                out.unsafe_skipped += 1;
            } else if out.items.len() >= MAX_ENTRIES {
                out.truncated = true;
                break;
            } else {
                let added = attr(inner, "add_date")
                    .and_then(|d| d.trim().parse::<i64>().ok())
                    .map_or(0, |s| s.saturating_mul(1000));
                let folder = dl_stack
                    .iter()
                    .filter_map(|f| f.as_deref())
                    .collect::<Vec<_>>()
                    .join("/");
                out.items
                    .push((url, title.trim().to_string(), added, folder));
            }
            i = close;
        }
    }
    out
}

pub(crate) fn import_text(store: &mut Store, text: &str, now_ms: i64) -> Result<Summary, String> {
    let p = parse_netscape(text);
    let items: Vec<(&str, &str, i64, &str)> = p
        .items
        .iter()
        .map(|(u, t, d, f)| {
            (
                u.as_str(),
                t.as_str(),
                if *d > 0 { *d } else { now_ms },
                f.as_str(),
            )
        })
        .collect();
    let imported = store.bookmark_import(&items).map_err(|e| e.to_string())?;
    Ok(Summary {
        imported,
        duplicates: items.len() - imported,
        unsafe_skipped: p.unsafe_skipped,
        folders: p.folders,
        truncated: p.truncated,
    })
}

pub(crate) fn import_file(store: &mut Store, path: &Path, now_ms: i64) -> Result<Summary, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_BYTES {
        return Err(format!("File is larger than {} MB.", MAX_BYTES >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    import_text(store, &String::from_utf8_lossy(&bytes), now_ms)
}

pub(crate) fn export_file(store: &Store, path: &Path) -> Result<usize, String> {
    let rows = store.bookmark_list().map_err(|e| e.to_string())?;
    std::fs::write(path, to_netscape(&rows)).map_err(|e| e.to_string())?;
    Ok(rows.len())
}

fn choose(app: &BrowserApp, action: gtk::FileChooserAction) -> Option<std::path::PathBuf> {
    let (title, accept) = if action == gtk::FileChooserAction::Save {
        ("Export bookmarks", "Save")
    } else {
        ("Import bookmarks", "Open")
    };
    let fc =
        gtk::FileChooserNative::new(Some(title), Some(&app.window), action, Some(accept), None);
    if action == gtk::FileChooserAction::Save {
        fc.set_current_name("bookmarks.html");
        fc.set_do_overwrite_confirmation(true);
    }
    let accepted = fc.run() == gtk::ResponseType::Accept;
    accepted.then(|| fc.filename()).flatten()
}

fn info(app: &BrowserApp, text: &str) {
    let d = gtk::MessageDialog::new(
        Some(&app.window),
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Info,
        gtk::ButtonsType::Close,
        text,
    );
    d.run();
    d.close();
}

/// Store borrows are taken only after the (nested-loop) dialogs return.
pub fn import_dialog(app: &Rc<BrowserApp>) -> bool {
    let Some(path) = choose(app, gtk::FileChooserAction::Open) else {
        return false;
    };
    let res = import_file(&mut app.store.borrow_mut(), &path, crate::ui::now_ms());
    match res {
        Ok(s) => {
            info(app, &s.message());
            s.imported > 0
        }
        Err(e) => {
            info(app, &format!("Import failed: {e}"));
            false
        }
    }
}

pub fn export_dialog(app: &Rc<BrowserApp>) {
    let Some(path) = choose(app, gtk::FileChooserAction::Save) else {
        return;
    };
    let res = export_file(&app.store.borrow(), &path);
    match res {
        Ok(n) => info(app, &format!("Exported {n} bookmarks.")),
        Err(e) => info(app, &format!("Export failed: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(url: &str, title: &str, ms: i64, folder: &str) -> BookmarkRow {
        BookmarkRow {
            id: 0,
            url: url.into(),
            title: title.into(),
            created_ms: ms,
            folder: folder.into(),
        }
    }

    #[test]
    fn round_trip_with_escaping() {
        let rows = vec![
            row("https://a.test/?x=1&y=\"2\"", "Tom & <Jerry> 'q'", 5000, ""),
            row("https://b.test/", "Nested", 6000, "Work/Docs"),
        ];
        let html = to_netscape(&rows);
        assert!(html.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        assert!(html.contains("Tom &amp; &lt;Jerry&gt; &#39;q&#39;"));
        assert!(html.contains("&amp;y=&quot;2&quot;"));
        assert!(html.contains("ADD_DATE=\"5\""));
        assert!(html.contains("<H3>Work</H3>"));
        assert!(html.contains("<H3>Docs</H3>"));
        let p = parse_netscape(&html);
        assert_eq!(
            p.items,
            vec![
                (rows[0].url.clone(), rows[0].title.clone(), 5000, "".into()),
                (
                    rows[1].url.clone(),
                    rows[1].title.clone(),
                    6000,
                    "Work/Docs".into()
                ),
            ]
        );
    }

    #[test]
    fn firefox_nested_folders_and_unsafe() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<TITLE>Bookmarks</TITLE><H1>Bookmarks Menu</H1>
<DL><p>
<DT><H3 ADD_DATE="1" LAST_MODIFIED="2">Toolbar</H3>
<DL><p>
<DT><A HREF="https://a.test/" ADD_DATE="100" ICON="data:image/png;base64,AAA>">A &amp; B</A>
<DT><H3>Inner</H3>
<DL><p><DT><a href='http://b.test/' add_date=7>B&#33;&#x41;</a></DL><p>
<DT><A HREF="javascript:alert(1)">bad</A>
<DT><A HREF="place:parent=1">place</A>
<DT><A HREF="data:text/html,x">data</A>
<DT><A HREF="JAVASCRIPT:x">up</A>
<DT><A HREF="about:blank">blank</A>
<DT><A HREF="file:///tmp/x">file</A>
</DL><p></DL><p>"#;
        let p = parse_netscape(html);
        let urls: Vec<&str> = p.items.iter().map(|i| i.0.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://a.test/",
                "http://b.test/",
                "about:blank",
                "file:///tmp/x"
            ]
        );
        assert_eq!(p.items[0].1, "A & B");
        assert_eq!(p.items[0].2, 100_000);
        assert_eq!(p.items[0].3, "Toolbar");
        assert_eq!(p.items[1].1, "B!A");
        assert_eq!(p.items[1].2, 7000);
        assert_eq!(p.items[1].3, "Toolbar/Inner");
        assert_eq!(p.items[2].3, "Toolbar");
        assert_eq!((p.unsafe_skipped, p.folders), (4, 2));
    }

    #[test]
    fn malformed_input_does_not_panic() {
        for s in [
            "",
            "<",
            "<a",
            "<a href=",
            "<a href=\"x",
            "<A HREF=\"https://x.test/\">no close",
            "&",
            "&#;",
            "&#x110000;",
            "<<<>>>",
            "<a href=\"é\u{1F600}",
            "<h3><a><a href>",
        ] {
            let _ = parse_netscape(s);
        }
        assert_eq!(
            decode_entities("a & b &bogus; &#99999999;"),
            "a & b &bogus; &#99999999;"
        );
    }

    #[test]
    fn import_dedupes_and_counts() {
        let mut s = Store::open_in_memory().unwrap();
        s.bookmark_add("https://a.test/", "Mine", 1).unwrap();
        let html = "<A HREF=\"https://a.test/\">dup</A><A HREF=\"https://c.test/\">C</A>\
                    <A HREF=\"https://c.test/\">C2</A><A HREF=\"javascript:1\">j</A>";
        let sum = import_text(&mut s, html, 9).unwrap();
        assert_eq!(
            (sum.imported, sum.duplicates, sum.unsafe_skipped),
            (1, 2, 1)
        );
        let l = s.bookmark_list().unwrap();
        assert_eq!(l.len(), 2);
        assert!(
            l.iter()
                .any(|r| r.url == "https://a.test/" && r.title == "Mine")
        );
    }
}
