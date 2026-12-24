// The window's own page: toolbar, sidebar and, while a new tab is showing, the new tab page.
// Pure text work, so its tests need no WebView2 and run under Wine.

pub const SIDEBAR_W: f64 = 248.0;
pub const TOOLBAR_H: f64 = 52.0;

pub fn html() -> String {
    include_str!("../assets/shell.html").replace(
        "/*TOKENS*/",
        include_str!("../../mmbrowser/assets/tokens.css"),
    )
}

/// A JavaScript string literal. `<` is escaped too, so a title cannot end a script element.
pub fn js_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '<' | '\u{2028}' | '\u{2029}' | '\0'..='\u{1f}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub struct Row<'a> {
    pub id: i64,
    pub title: &'a str,
    /// Empty for the new tab page.
    pub url: &'a str,
    pub loading: bool,
    pub asleep: bool,
    pub audio: bool,
}

pub struct State<'a> {
    pub tabs: Vec<Row<'a>>,
    pub pins: Vec<(&'a str, &'a str)>,
    pub active: i64,
    pub url: &'a str,
    pub loading: bool,
    pub back: bool,
    pub forward: bool,
    pub sidebar: bool,
    pub maximized: bool,
    pub pinned: bool,
    pub saved: bool,
}

/// The call that brings the shell page up to date.
pub fn state_js(s: &State) -> String {
    let tabs: Vec<String> = s
        .tabs
        .iter()
        .map(|t| {
            format!(
                "[{},{},{},{},{},{}]",
                t.id,
                js_str(t.title),
                t.asleep,
                t.audio,
                js_str(t.url),
                t.loading
            )
        })
        .collect();
    let pins: Vec<String> = s
        .pins
        .iter()
        .map(|(url, label)| format!("[{},{}]", js_str(url), js_str(label)))
        .collect();
    format!(
        "state({{tabs:[{}],pins:[{}],active:{},url:{},loading:{},back:{},forward:{},sidebar:{},maximized:{},pinned:{},saved:{}}})",
        tabs.join(","),
        pins.join(","),
        s.active,
        js_str(s.url),
        s.loading,
        s.back,
        s.forward,
        s.sidebar,
        s.maximized,
        s.pinned,
        s.saved
    )
}

/// Shell command for a key press (Windows virtual-key code), or None to leave it to the page.
/// Find, print, zoom and developer tools are WebView2's own.
pub fn shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    const TAB: u32 = 0x09;
    const F5: u32 = 0x74;
    const COMMA: u32 = 0xbc;
    let key = u8::try_from(vk).unwrap_or(0);
    // AltGr arrives as Ctrl+Alt and types characters.
    match (ctrl && !alt, shift, key) {
        (true, false, b'T') => Some("newtab"),
        (true, true, b'N') => Some("newprivate"),
        (true, false, b'W') => Some("closeactive"),
        (true, false, b'L') => Some("focusurl"),
        (true, false, b'R') => Some("reload"),
        (true, false, b'B') => Some("sidebar"),
        (true, false, b'D') => Some("bookmark"),
        (true, false, b'H') => Some("history"),
        (true, true, b'O') => Some("bookmarks"),
        (true, false, _) if vk == COMMA => Some("settings"),
        (false, false, b'M') if alt && !ctrl => Some("askmenu"),
        (true, _, _) if vk == TAB => Some(if shift { "prev" } else { "next" }),
        (false, false, _) if vk == F5 && !alt => Some("reload"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_strings_cannot_break_out() {
        assert_eq!(js_str("a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(
            js_str("</script>\n\u{2028}"),
            r#""\u003c/script>\u000a\u2028""#
        );
    }

    #[test]
    fn altgr_and_page_keys_are_left_alone() {
        assert_eq!(shortcut(b'T'.into(), true, false, false), Some("newtab"));
        assert_eq!(shortcut(b'N'.into(), true, true, false), Some("newprivate"));
        assert_eq!(shortcut(b'L'.into(), true, false, true), None);
        assert_eq!(shortcut(b'M'.into(), false, false, true), Some("askmenu"));
        assert_eq!(shortcut(b'M'.into(), true, false, true), None);
        assert_eq!(shortcut(b'F'.into(), true, false, false), None);
        assert_eq!(shortcut(0x09, true, true, false), Some("prev"));
        assert_eq!(shortcut(0x09, false, false, false), None);
        assert_eq!(shortcut(0x174, false, false, false), None);
    }

    #[test]
    fn shell_page_gets_the_shared_tokens() {
        let h = html();
        assert!(h.contains("--color-accent: #d98e5f") && !h.contains("/*TOKENS*/"));
    }

    /// Writes the shell page for a look in any browser: MMB_DUMP=dir, test `dump --ignored`
    #[test]
    #[ignore = "writes a file"]
    fn dump() {
        let row = |id, title, asleep, audio| Row {
            id,
            title,
            url: "https://a.test/",
            loading: id == 2,
            asleep,
            audio,
        };
        let s = State {
            tabs: vec![
                row(
                    1,
                    "PoE 2 Beginner Guide: classes, gear and more",
                    true,
                    false,
                ),
                row(2, "WebKit - Wikipedia", false, true),
                row(3, "New Tab", false, false),
            ],
            pins: vec![
                ("https://github.com", "GitHub"),
                ("https://docs.rs", "Docs.rs"),
            ],
            active: 3,
            url: "",
            loading: false,
            back: false,
            forward: false,
            sidebar: true,
            maximized: false,
            pinned: false,
            saved: false,
        };
        let home = crate::homepage::render(&crate::homepage::Home {
            pinned: &[],
            sites: &[("https://github.com/".into(), "GitHub".into())],
            sleeping: &[],
            awake: 2,
            ram_mb: 210,
            now_ms: 0,
            clock: "14:05",
            suspend_after_secs: 90,
            engine_name: "Google",
            engine_template: "https://www.google.com/search?q=%s",
        });
        let page = html().replace(
            "<script>",
            "<script>window.ipc={postMessage:m=>(window.sent=window.sent||[]).push(m)};",
        ) + &format!("<script>{};home({})</script>", state_js(&s), js_str(&home));
        std::fs::write(
            std::path::Path::new(&std::env::var("MMB_DUMP").unwrap()).join("shell.html"),
            page,
        )
        .unwrap();
    }
}
