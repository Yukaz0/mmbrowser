// 9.5 / 10.16 Single instance. One primary process per profile (data dir) listens on a
// private 0700 Unix socket with umask(0077) around bind, SO_PEERCRED UID verification,
// and non-blocking main-loop reads so a stalled client never blocks the UI.
use std::cell::Cell;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use webkit2gtk::glib;

use crate::app::BrowserApp;

const MAX_URL: usize = 4096;
const TIMEOUT: Duration = Duration::from_millis(500);

thread_local! {
    static LISTENER_SRC: Cell<Option<glib::SourceId>> = const { Cell::new(None) };
    static OWNS_SOCKET: Cell<bool> = const { Cell::new(false) };
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct Ucred {
    pid: i32,
    uid: u32,
    gid: u32,
}

unsafe extern "C" {
    fn getuid() -> u32;
    fn umask(mask: u32) -> u32;
    #[cfg(target_os = "linux")]
    fn getsockopt(fd: i32, lvl: i32, opt: i32, val: *mut std::ffi::c_void, len: *mut u32) -> i32;
}

fn my_uid() -> u32 {
    unsafe { getuid() }
}

struct UmaskGuard(u32);
impl UmaskGuard {
    fn set(mask: u32) -> Self {
        Self(unsafe { umask(mask) })
    }
}
impl Drop for UmaskGuard {
    fn drop(&mut self) {
        unsafe {
            umask(self.0);
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn peer_uid(stream: &UnixStream) -> Option<u32> {
    let mut cred = Ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<Ucred>() as u32;
    let rc = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            1,
            17,
            (&mut cred as *mut Ucred).cast(),
            &mut len,
        )
    };
    (rc == 0 && len == std::mem::size_of::<Ucred>() as u32).then_some(cred.uid)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn peer_uid(_stream: &UnixStream) -> Option<u32> {
    Some(my_uid())
}

fn ensure_private_dir(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let Ok(m) = std::fs::symlink_metadata(dir) else {
        return false;
    };
    if m.file_type().is_symlink() || !m.is_dir() || m.uid() != my_uid() {
        return false;
    }
    if (m.mode() & 0o777) != 0o700
        && std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).is_err()
    {
        return false;
    }
    std::fs::symlink_metadata(dir)
        .map(|m| !m.file_type().is_symlink() && m.uid() == my_uid() && (m.mode() & 0o777) == 0o700)
        .unwrap_or(false)
}

pub(crate) fn sock_path() -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    crate::ui::resolve_data_dir().hash(&mut h);
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("mmbrowser"))
        .unwrap_or_else(crate::ui::resolve_data_dir);
    if !ensure_private_dir(&dir) {
        eprintln!("[single] unsafe socket dir {}, disabled", dir.display());
        return None;
    }
    Some(dir.join(format!("mmbrowser-{:016x}.sock", h.finish())))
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
    let Some(path) = sock_path() else {
        return false;
    };
    let Ok(mut s) = UnixStream::connect(path) else {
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

fn dispatch_line(app: &Rc<BrowserApp>, buf: &[u8], stream: &mut UnixStream) {
    let text = String::from_utf8_lossy(buf);
    let text = text.trim();
    if !text.is_empty() {
        let norm =
            crate::sanitize::normalize_url_input(text, &crate::search::current_template(app));
        if !norm.is_empty() {
            let id = app.open_tab(&norm);
            app.focus_tab(id);
        }
    }
    app.window.present();
    let _ = stream.write_all(b"ok\n");
}

fn handle(app: &Rc<BrowserApp>, mut s: UnixStream) {
    if peer_uid(&s) != Some(my_uid()) {
        eprintln!("[single] rejected connection from foreign uid");
        return;
    }
    if s.set_nonblocking(true).is_err() {
        return;
    }
    let fd = s.as_raw_fd();
    let app = Rc::clone(app);
    let source_id: Rc<Cell<Option<glib::SourceId>>> = Rc::new(Cell::new(None));
    let sid_cb = Rc::clone(&source_id);
    let mut buf = Vec::with_capacity(256);
    let id = glib::source::unix_fd_add_local(
        fd,
        glib::IOCondition::IN | glib::IOCondition::HUP | glib::IOCondition::ERR,
        move |_, _| {
            let mut chunk = [0u8; 512];
            loop {
                match s.read(&mut chunk) {
                    Ok(0) => {
                        sid_cb.set(None);
                        dispatch_line(&app, &buf, &mut s);
                        return glib::ControlFlow::Break;
                    }
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n.min(MAX_URL.saturating_sub(buf.len()))]);
                        if buf.contains(&b'\n') {
                            sid_cb.set(None);
                            dispatch_line(&app, &buf, &mut s);
                            return glib::ControlFlow::Break;
                        }
                        if buf.len() >= MAX_URL {
                            sid_cb.set(None);
                            eprintln!("[single] rejected oversized URL (> {MAX_URL} bytes)");
                            return glib::ControlFlow::Break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        return glib::ControlFlow::Continue;
                    }
                    Err(_) => {
                        sid_cb.set(None);
                        return glib::ControlFlow::Break;
                    }
                }
            }
        },
    );
    source_id.set(Some(id));
    glib::timeout_add_local_once(TIMEOUT, move || {
        if let Some(id) = source_id.take() {
            id.remove();
        }
    });
}

/// Become the primary: bind the socket with umask 0077 and watch it on the main loop.
pub fn listen(app: &Rc<BrowserApp>) -> bool {
    let Some(path) = sock_path() else {
        return false;
    };
    if UnixStream::connect(&path).is_ok() {
        eprintln!("[single] another instance owns {}", path.display());
        return false;
    }
    let _ = std::fs::remove_file(&path);
    let bound = {
        let _guard = UmaskGuard::set(0o077);
        UnixListener::bind(&path)
    };
    let Ok(listener) = bound else {
        eprintln!("[single] bind failed: {}", path.display());
        return false;
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    let _ = listener.set_nonblocking(true);
    let app = Rc::clone(app);
    let fd = listener.as_raw_fd();
    let src_id = glib::source::unix_fd_add_local(fd, glib::IOCondition::IN, move |_, _| {
        loop {
            match listener.accept() {
                Ok((s, _)) => handle(&app, s),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    return glib::ControlFlow::Continue;
                }
                Err(e) => {
                    eprintln!("[single] accept error (stopping listener): {e}");
                    LISTENER_SRC.with(|c| c.set(None));
                    return glib::ControlFlow::Break;
                }
            }
        }
    });
    LISTENER_SRC.with(|c| c.set(Some(src_id)));
    OWNS_SOCKET.with(|c| c.set(true));
    true
}

pub fn cleanup() {
    if let Some(id) = LISTENER_SRC.with(|c| c.take()) {
        id.remove();
    }
    if OWNS_SOCKET.with(|c| c.replace(false))
        && let Some(path) = sock_path()
    {
        let _ = std::fs::remove_file(path);
    }
}

#[path = "single_instance_tests.rs"]
#[cfg(test)]
mod tests;
