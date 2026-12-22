// --lab-bookmarks (9.16): seeds bookmarks, exports through `export_file` (the function the
// Export button calls), asserts the file, re-imports it into a fresh Store, then imports a
// Firefox-like sample (nested folders, javascript:/place:/data:, a duplicate, entities) and
// checks the counts. The GTK file chooser and message dialogs are not exercised here.
// Run with temp XDG_DATA_HOME/CONFIG/CACHE/RUNTIME dirs, never the real profile.
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::bookmarks_io::{MAX_BYTES, export_file, import_file};
use crate::labs_crash::{ms, report};
use crate::store::Store;

const FIREFOX: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">
<TITLE>Bookmarks</TITLE>
<H1>Bookmarks Menu</H1>
<DL><p>
    <DT><H3 ADD_DATE="1700000000" PERSONAL_TOOLBAR_FOLDER="true">Bookmarks Toolbar</H3>
    <DL><p>
        <DT><A HREF="https://one.test/" ADD_DATE="1700000001" ICON_URI="fake-favicon-uri:x">One &amp; Only</A>
        <DT><H3>Nested</H3>
        <DL><p>
            <DT><A HREF="https://two.test/?a=1&amp;b=2" ADD_DATE="1700000002">Two &lt;2&gt;</A>
            <DT><A HREF="javascript:alert(1)">js</A>
        </DL><p>
        <DT><A HREF="place:type=6&sort=14">History</A>
        <DT><A HREF="data:text/html,hi">data</A>
        <DT><A HREF="https://one.test/">One again</A>
    </DL><p>
    <DT><A HREF="https://seeded.test/">dup of seeded</A>
    <DT><A HREF="about:blank">Blank</A>
</DL><p>
"#;

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    gtk::glib::MainContext::default().spawn_local(async move {
        ms(1500).await;
        let dir = std::env::temp_dir().join(format!("mmb-lab-bookmarks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok();
        let mut c: Vec<(&str, bool)> = Vec::new();
        c.push((
            "temp-profile",
            crate::app::resolve_data_dir().starts_with(std::env::temp_dir()),
        ));

        {
            let mut s = app.store.borrow_mut();
            s.bookmark_add("https://seeded.test/", "Seeded <b> & \"q\"", 3_000)
                .ok();
            s.bookmark_add("https://other.test/", "Other", 4_000).ok();
        }
        let out = dir.join("export.html");
        let n = export_file(&app.store.borrow(), &out);
        let text = std::fs::read_to_string(&out).unwrap_or_default();
        c.push(("export-count", n == Ok(2)));
        c.push((
            "export-header",
            text.starts_with("<!DOCTYPE NETSCAPE-Bookmark-file-1>") && text.contains("<DL><p>"),
        ));
        c.push((
            "export-escaped-title",
            text.contains(">Seeded &lt;b&gt; &amp; &quot;q&quot;</A>"),
        ));
        c.push((
            "export-entry",
            text.contains("<DT><A HREF=\"https://other.test/\" ADD_DATE=\"4\">Other</A>"),
        ));

        let mut fresh = Store::open(&dir.join("fresh.db")).expect("fresh store");
        let r = import_file(&mut fresh, &out, 1).ok();
        c.push(("roundtrip-count", r.as_ref().map(|s| s.imported) == Some(2)));
        let back = fresh.bookmark_list().unwrap_or_default();
        c.push((
            "roundtrip-title",
            back.iter()
                .any(|b| b.url == "https://seeded.test/" && b.title == "Seeded <b> & \"q\""),
        ));

        let ff = dir.join("firefox.html");
        std::fs::write(&ff, FIREFOX).ok();
        let r = import_file(&mut fresh, &ff, 5).ok();
        eprintln!("[lab-bookmarks] firefox import: {r:?}");
        // New: one, two, about:blank. Duplicates: one again, seeded. Unsafe: js, place, data.
        c.push(("ff-imported", r.as_ref().map(|s| s.imported) == Some(3)));
        c.push(("ff-duplicates", r.as_ref().map(|s| s.duplicates) == Some(2)));
        c.push(("ff-unsafe", r.as_ref().map(|s| s.unsafe_skipped) == Some(3)));
        c.push(("ff-folders", r.as_ref().map(|s| s.folders) == Some(2)));
        let all = fresh.bookmark_list().unwrap_or_default();
        let find = |u: &str| all.iter().find(|b| b.url == u);
        c.push((
            "ff-no-unsafe-stored",
            all.iter().all(|b| {
                !b.url.starts_with("javascript:")
                    && !b.url.starts_with("place:")
                    && !b.url.starts_with("data:")
            }),
        ));
        c.push((
            "ff-entities-decoded",
            find("https://two.test/?a=1&b=2").map(|b| b.title.as_str()) == Some("Two <2>")
                && find("https://one.test/").map(|b| b.title.as_str()) == Some("One & Only"),
        ));
        c.push((
            "ff-add-date",
            find("https://one.test/").map(|b| b.created_ms) == Some(1_700_000_001_000),
        ));
        c.push((
            "ff-dup-keeps-existing",
            find("https://seeded.test/").map(|b| b.title.as_str()) == Some("Seeded <b> & \"q\""),
        ));
        // 10.11: Firefox nested folders preserved on import and round-tripped on export.
        c.push((
            "ff-folders-preserved",
            find("https://one.test/").map(|b| b.folder.as_str()) == Some("Bookmarks Toolbar")
                && find("https://two.test/?a=1&b=2").map(|b| b.folder.as_str())
                    == Some("Bookmarks Toolbar/Nested")
                && find("about:blank").map(|b| b.folder.as_str()) == Some(""),
        ));
        fresh
            .bookmark_set_folder("https://other.test/", "Reading/Rust")
            .ok();
        let nested_out = dir.join("nested.html");
        let _ = export_file(&fresh, &nested_out);
        let mut fresh2 = Store::open(&dir.join("fresh2.db")).expect("fresh2 store");
        let _ = import_file(&mut fresh2, &nested_out, 7);
        let back2 = fresh2.bookmark_list().unwrap_or_default();
        let find2 = |u: &str| back2.iter().find(|b| b.url == u);
        c.push((
            "folders-export-roundtrip",
            find2("https://two.test/?a=1&b=2").map(|b| b.folder.as_str())
                == Some("Bookmarks Toolbar/Nested")
                && find2("https://other.test/").map(|b| b.folder.as_str()) == Some("Reading/Rust"),
        ));
        let again = import_file(&mut fresh, &ff, 6).ok();
        c.push((
            "ff-reimport-idempotent",
            again.map(|s| s.imported) == Some(0),
        ));

        let big = dir.join("big.html");
        let f = std::fs::File::create(&big).expect("big file");
        f.set_len(MAX_BYTES + 1).ok();
        c.push((
            "oversize-rejected",
            import_file(&mut fresh, &big, 1).is_err(),
        ));
        c.push((
            "missing-file-error",
            import_file(&mut fresh, &dir.join("nope"), 1).is_err(),
        ));

        std::fs::remove_dir_all(&dir).ok();
        report("lab-bookmarks", &c);
    });
}
