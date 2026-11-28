// 9.5 Single instance. One primary process per profile (data dir) listens on a Unix
// socket; a later normal launch sends its URL there and exits 0. Protocol: client
// writes one line (URL, possibly empty) and half-closes; server answers "ok\n" after
// opening the tab and presenting the window. No ack = client becomes a primary itself.
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::glib;

use crate::app::BrowserApp;

const MAX_URL: u64 = 4096;
const TIMEOUT: Duration = Duration::from_millis(500);

fn sock_path() -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    crate::ui::resolve_data_dir().hash(&mut h);
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(std::env::temp_dir);
    dir.join(format!("mmbrowser-{:016x}.sock", h.finish()))
}

/// A normal launch is `mmbrowser` or `mmbrowser <url>`; any flag means a lab, check or CLI tool.
pub fn normal_launch_url(args: &[String]) -> Option<String> {
    match args {
        [_] => Some(String::new()),
        [_, u] if !u.starts_with('-') => Some(u.clone()),
        _ => None,
    }
}

/// True when a running primary accepted the URL; the caller should exit 0.
pub fn forward(url: &str) -> bool {
    let Ok(mut s) = UnixStream::connect(sock_path()) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(TIMEOUT));
    let _ = s.set_write_timeout(Some(TIMEOUT));
    let mut ack = String::new();
    s.write_all(url.replace(['\n', '\r'], "").as_bytes())
        .is_ok()
        && s.write_all(b"\n").is_ok()
        && BufReader::new(&s).read_line(&mut ack).is_ok()
        && ack == "ok\n"
}

fn handle(app: &Rc<BrowserApp>, s: UnixStream) {
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(TIMEOUT));
    let mut line = String::new();
    // shortcut: a stalled client blocks the UI up to TIMEOUT; upgrade if it ever matters.
    let _ = BufReader::new((&s).take(MAX_URL)).read_line(&mut line);
    let text = line.trim();
    if !text.is_empty() {
        let norm =
            crate::sanitize::normalize_url_input(text, &crate::search::current_template(app));
        if !norm.is_empty() {
            let id = app.open_tab(&norm);
            app.focus_tab(id);
        }
    }
    app.window.present();
    let _ = (&s).write_all(b"ok\n");
}

/// Become the primary: bind the socket (replacing a stale one) and watch it on the main loop.
pub fn listen(app: &Rc<BrowserApp>) -> bool {
    let path = sock_path();
    if UnixStream::connect(&path).is_ok() {
        eprintln!("[single] another instance owns {}", path.display());
        return false;
    }
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[single] bind {}: {e}", path.display());
            return false;
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    let _ = listener.set_nonblocking(true);
    let app = Rc::clone(app);
    let fd = listener.as_raw_fd();
    glib::source::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
        while let Ok((s, _)) = listener.accept() {
            handle(&app, s);
        }
        glib::ControlFlow::Continue
    });
    true
}

pub fn cleanup() {
    let _ = std::fs::remove_file(sock_path());
}

#[cfg(test)]
mod tests {
    use super::normal_launch_url;
    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn only_bare_or_single_url_forwards() {
        assert_eq!(normal_launch_url(&v(&["m"])), Some(String::new()));
        assert_eq!(normal_launch_url(&v(&["m", "a.com"])), Some("a.com".into()));
        assert_eq!(normal_launch_url(&v(&["m", "--tab-list"])), None);
        assert_eq!(normal_launch_url(&v(&["m", "--lab-x", "u"])), None);
        assert_eq!(normal_launch_url(&v(&["m", "a", "b"])), None);
    }
}
