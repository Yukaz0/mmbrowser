use std::path::PathBuf;

pub fn filter_dir() -> PathBuf {
    crate::ui::resolve_data_dir().join("filters")
}

pub fn rules_json_path() -> PathBuf {
    #[cfg(feature = "labs")]
    if let Ok(p) = std::env::var("MM_RULES") {
        return PathBuf::from(p);
    }
    filter_dir().join("easylist-rules.json")
}

/// Pure JSON string escaping (handles quotes, backslashes, and control characters).
pub fn escape_json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0C' => out.push_str("\\f"),
            c if c < ' ' => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

/// Constructs a valid WebKit content-blocker rule JSON for a single URL filter regex.
pub fn make_block_filter_json(url_pattern: &str) -> String {
    let escaped = escape_json_string(url_pattern);
    format!("[{{\"trigger\":{{\"url-filter\":\"{escaped}\"}},\"action\":{{\"type\":\"block\"}}}}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_json_string_preserves_plain_text() {
        assert_eq!(escape_json_string("hello world"), "hello world");
    }

    #[test]
    fn escape_json_string_escapes_special_chars() {
        assert_eq!(escape_json_string("quote: \""), "quote: \\\"");
        assert_eq!(escape_json_string("slash: \\"), "slash: \\\\");
        assert_eq!(escape_json_string("newline: \n"), "newline: \\n");
        assert_eq!(escape_json_string("tab: \t"), "tab: \\t");
    }

    #[test]
    fn make_block_filter_json_valid_format() {
        let pattern = r".*://127\.0\.0\.1:[0-9]+/blocked\.js";
        let json = make_block_filter_json(pattern);
        assert!(json.starts_with(r#"[{"trigger":{"url-filter":""#));
        assert!(json.ends_with(r#""},"action":{"type":"block"}}]"#));
        assert!(json.contains(r#".*://127\\.0\\.0\\.1:[0-9]+/blocked\\.js"#));
    }

    #[test]
    fn filter_dir_resolves_under_data_dir() {
        let dir = filter_dir();
        assert!(dir.ends_with("filters"));
    }
}
