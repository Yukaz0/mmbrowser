use gtk::prelude::*;
use webkit2gtk::glib;

const DIM_ALPHA: u16 = 36_000;

pub(crate) fn host_byte_range(url: &str) -> Option<(usize, usize)> {
    let scheme_end = if url
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
    {
        8
    } else if url
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
    {
        7
    } else {
        return None;
    };
    let rest = &url[scheme_end..];
    let auth_len = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = &rest[..auth_len];
    if auth.is_empty() {
        return None;
    }
    let (host_start, host_part) = match auth.rfind('@') {
        Some(at) => (scheme_end + at + 1, &auth[at + 1..]),
        None => (scheme_end, auth),
    };
    if host_part.is_empty() {
        return None;
    }
    let host_end = if let Some(inner) = host_part.strip_prefix('[') {
        let close = inner.find(']')?;
        if close == 0 {
            return None;
        }
        let after = &inner[close + 1..];
        if !after.is_empty() && !after.starts_with(':') {
            return None;
        }
        host_start + 1 + close + 1
    } else {
        let len = host_part.find(':').unwrap_or(host_part.len());
        if len == 0 {
            return None;
        }
        host_start + len
    };
    (host_start < host_end).then_some((host_start, host_end))
}

fn add_dim(attrs: &gtk::pango::AttrList, start: usize, end: usize) {
    if start < end {
        let mut attr = gtk::pango::AttrInt::new_foreground_alpha(DIM_ALPHA);
        attr.set_start_index(start as u32);
        attr.set_end_index(end as u32);
        attrs.insert(attr);
    }
}

pub(crate) fn clear(entry: &gtk::Entry) {
    entry.set_attributes(&gtk::pango::AttrList::new());
}

pub(crate) fn apply(entry: &gtk::Entry) {
    if entry.has_focus() {
        clear(entry);
        return;
    }
    let text = entry.text();
    let Some((start, end)) = host_byte_range(text.as_str()) else {
        clear(entry);
        return;
    };
    let attrs = gtk::pango::AttrList::new();
    add_dim(&attrs, 0, start);
    add_dim(&attrs, end, text.len());
    entry.set_attributes(&attrs);
}

pub(crate) fn wire(entry: &gtk::Entry) {
    entry.connect_changed(apply);
    entry.connect_focus_in_event(|e, _| {
        clear(e);
        glib::Propagation::Proceed
    });
    entry.connect_focus_out_event(|e, _| {
        apply(e);
        glib::Propagation::Proceed
    });
}

#[cfg(test)]
mod tests {
    use super::host_byte_range;

    fn host(u: &str) -> Option<&str> {
        host_byte_range(u).map(|(a, b)| &u[a..b])
    }

    #[test]
    fn http_and_https_hosts() {
        assert_eq!(host("http://example.com"), Some("example.com"));
        assert_eq!(host("https://docs.rs/gtk/latest"), Some("docs.rs"));
        assert_eq!(host("HTTPS://Example.COM/Path?q=1#h"), Some("Example.COM"));
    }

    #[test]
    fn ports_and_userinfo() {
        assert_eq!(host("https://example.com:8443/app"), Some("example.com"));
        assert_eq!(
            host("http://alice:secret@example.com:8080/"),
            Some("example.com")
        );
        assert_eq!(
            host("https://user@sub.domain.org?x=1"),
            Some("sub.domain.org")
        );
    }

    #[test]
    fn ipv6_literals() {
        assert_eq!(host("http://[::1]:8080/api"), Some("[::1]"));
        assert_eq!(host("https://[2001:db8::1]/"), Some("[2001:db8::1]"));
        assert_eq!(host("http://user@[::1]:3000/x"), Some("[::1]"));
        assert_eq!(host("http://[::1/bad"), None);
        assert_eq!(host("http://[]/bad"), None);
    }

    #[test]
    fn non_http_and_invalid_have_no_emphasis() {
        assert_eq!(host("about:home"), None);
        assert_eq!(host("about:blank"), None);
        assert_eq!(host("file:///tmp/index.html"), None);
        assert_eq!(host("view-source:https://example.com"), None);
        assert_eq!(host("rust gtk entry"), None);
        assert_eq!(host("https://"), None);
        assert_eq!(host("http://:8080/x"), None);
        assert_eq!(host("http://user@/x"), None);
    }
}
