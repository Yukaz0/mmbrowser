// UserContentFilterStore driver (task 4.2 adblock).
//
// The webkit2gtk 2.0.2 high-level crate does NOT generate
// UserContentFilterStore/Filter bindings (see docs/VERIFIED-API.md
// "UserContentFilterStore facts"), so this module drives the C API through
// the webkit2gtk-sys FFI directly. Everything used here is grep-proven
// against the installed headers and the vendored sys crate.
//
// Flow at startup: ask the shared filter store (storage dir
// $XDG_DATA_HOME/mmbrowser/filters/) for its identifiers. "easylist" is
// load()-ed from WebKit's compiled binary cache when present, otherwise
// compiled once from the content-blocker JSON produced by
// scripts/fetch-filters.sh (+easylist_convert.py). Extra (id, json) pairs
// — used by the --lab-adblock acceptance driver — always compile fresh.
// The resulting WebKitUserContentFilter(s) are attached to every
// UserContentManager before any network load happens.

use std::cell::RefCell;
use std::ffi::CString;
use std::path::PathBuf;
use std::rc::Rc;

use glib::gobject_ffi;
use glib::translate::{FromGlibPtrFull, ToGlibPtr};

use webkit2gtk::ffi as wk;
use webkit2gtk::{gio, glib, UserContentManager};

type GMainPtr = glib::ffi::gpointer;

/// WebKitUserContentFilter boxed wrapper: ref'd on wrap, unref'd on drop
/// (unref verified: webkit2gtk-sys lib.rs:3950, WebKitAutocleanups.h:95).
#[derive(Debug)]
pub struct ContentFilter(*mut wk::WebKitUserContentFilter);

impl ContentFilter {
    unsafe fn from_raw_full(ptr: *mut wk::WebKitUserContentFilter) -> Self {
        wk::webkit_user_content_filter_ref(ptr);
        Self(ptr)
    }

    fn as_ptr(&self) -> *mut wk::WebKitUserContentFilter {
        self.0
    }
}

impl Drop for ContentFilter {
    fn drop(&mut self) {
        unsafe { wk::webkit_user_content_filter_unref(self.0) }
    }
}

// SAFETY: WebKitUserContentFilter is an immutable compiled rule set; WebKit
// itself shares one compiled filter across all web processes internally.
unsafe impl Send for ContentFilter {}
unsafe impl Sync for ContentFilter {}

/// Raw-pointer entry in the live-manager table. We do NOT own a ref: the
/// widget owns its manager; entries are removed via detach() when the view
/// is destroyed.
#[derive(Clone, Copy)]
struct MgrEntry(*mut wk::WebKitUserContentManager);

/// Shared adblock state: every compiled filter + the managers it must reach.
pub struct Adblock {
    filters: RefCell<Vec<Rc<ContentFilter>>>,
    live_managers: RefCell<Vec<MgrEntry>>,
    /// How many filters we expect (1 + extra lab filters).
    expected: usize,
    /// (identifier, rules JSON) pairs beyond "easylist".
    extra: Vec<(String, PathBuf)>,
}

unsafe fn box_rc(a: &Rc<Adblock>) -> GMainPtr {
    Box::into_raw(Box::new(Rc::clone(a))) as *mut _ as GMainPtr
}

unsafe fn unbox_rc(p: GMainPtr) -> Rc<Adblock> {
    *Box::from_raw(p as *mut Rc<Adblock>)
}

fn err_msg(err: *mut glib::ffi::GError) -> String {
    if err.is_null() {
        "(no error detail)".to_string()
    } else {
        unsafe { glib::Error::from_glib_full(err) }.to_string()
    }
}

// ---- C callbacks (extern "C": no panics, no unwinding across FFI) ----------

unsafe extern "C" fn on_fetch(
    _source: *mut gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    ud: GMainPtr,
) {
    if ud.is_null() {
        return;
    }
    let a = unbox_rc(ud);
    let st = store_get();
    if st.is_null() {
        eprintln!("[adblock] store is null in on_fetch");
        return;
    }
    // fetch_identifiers_finish has NO error out-param (2 args, verified in
    // the sys crate); NULL = no identifiers.
    let ids = wk::webkit_user_content_filter_store_fetch_identifiers_finish(st, res);
    let have_cache = if ids.is_null() {
        eprintln!("[adblock] fetch_identifiers returned NULL (empty store)");
        false
    } else {
        let mut found = false;
        let mut it = ids;
        while !(*it).is_null() {
            if std::ffi::CStr::from_ptr(*it).to_string_lossy() == "easylist" {
                found = true;
            }
            it = it.add(1);
        }
        glib::ffi::g_strfreev(ids);
        found
    };
    // EasyList: binary cache when we have one, else compile once.
    if have_cache {
        start_load(&a, "easylist");
    } else {
        start_compile(&a, "easylist", &rules_json_path());
    }
    // Lab extras: always compile fresh (tiny, may change between runs).
    for (id, path) in a.extra.clone() {
        start_compile(&a, &id, &path);
    }
}

unsafe extern "C" fn on_load(
    _source: *mut gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    ud: GMainPtr,
) {
    if ud.is_null() {
        return;
    }
    let a = unbox_rc(ud);
    let st = store_get();
    if st.is_null() {
        eprintln!("[adblock] store is null in on_load");
        return;
    }
    let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
    let f = wk::webkit_user_content_filter_store_load_finish(st, res, &mut err);
    if f.is_null() {
        eprintln!("[adblock] load failed: {}", err_msg(err));
        return;
    }
    if !err.is_null() {
        glib::ffi::g_error_free(err);
    }
    on_filter_ready(&a, f);
}

unsafe extern "C" fn on_compile(
    _source: *mut gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    ud: GMainPtr,
) {
    if ud.is_null() {
        return;
    }
    let a = unbox_rc(ud);
    let st = store_get();
    if st.is_null() {
        eprintln!("[adblock] store is null in on_compile");
        return;
    }
    let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
    let f = wk::webkit_user_content_filter_store_save_from_file_finish(st, res, &mut err);
    if f.is_null() {
        eprintln!(
            "[adblock] compile (save_from_file) failed: {}",
            err_msg(err)
        );
        return;
    }
    if !err.is_null() {
        glib::ffi::g_error_free(err);
    }
    on_filter_ready(&a, f);
}

/// Shared tail of load/compile: keep one ref, attach to every live manager.
unsafe fn on_filter_ready(a: &Rc<Adblock>, f: *mut wk::WebKitUserContentFilter) {
    if f.is_null() {
        return;
    }
    let filter = Rc::new(ContentFilter::from_raw_full(f));
    let n = a.live_managers.borrow().len();
    for m in a.live_managers.borrow().iter() {
        if !m.0.is_null() {
            wk::webkit_user_content_manager_add_filter(m.0, filter.as_ptr());
        }
    }
    a.filters.borrow_mut().push(filter);
    eprintln!(
        "[adblock] filter {}/{} ready (attached to {n} manager(s))",
        a.filters.borrow().len(),
        a.expected
    );
}

// ---- process-level singleton store ------------------------------------------

thread_local! {
    /// One storage dir, one compiled cache per process. Raw pointer, never
    /// dropped (lives as long as GTK itself).
    static STORE: std::cell::Cell<*mut wk::WebKitUserContentFilterStore> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

fn store_get() -> *mut wk::WebKitUserContentFilterStore {
    STORE.with(|s| {
        if s.get().is_null() {
            let dir = filter_dir();
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!(
                    "[adblock] failed to create filter dir {}: {e}",
                    dir.display()
                );
                return std::ptr::null_mut();
            }
            let Ok(cpath) = CString::new(dir.to_string_lossy().into_owned()) else {
                eprintln!("[adblock] filter dir path contains NUL");
                return std::ptr::null_mut();
            };
            // Leak the CString on purpose: WebKit keeps the path pointer.
            let path = cpath.into_raw();
            let st = unsafe { wk::webkit_user_content_filter_store_new(path) };
            if st.is_null() {
                eprintln!("[adblock] WebKitUserContentFilterStore alloc failed");
                return std::ptr::null_mut();
            }
            s.set(st);
        }
        s.get()
    })
}

pub fn filter_dir() -> PathBuf {
    crate::app::resolve_data_dir().join("filters")
}

fn rules_json_path() -> PathBuf {
    // Generated rules live in the user data dir, written by
    // scripts/fetch-filters.sh to $XDG_DATA_HOME/mmbrowser/filters/ —
    // the same dir WebKit's compiled-filter store uses. Overridable via
    // MM_RULES for tests/labs.
    if let Ok(p) = std::env::var("MM_RULES") {
        return PathBuf::from(p);
    }
    filter_dir().join("easylist-rules.json")
}

// ---- kick-off helpers -------------------------------------------------------

unsafe fn start_compile(a: &Rc<Adblock>, id: &str, json: &PathBuf) {
    if !json.exists() {
        eprintln!(
            "[adblock] rules JSON missing ({}), skipping filter '{id}'",
            json.display()
        );
        return;
    }
    let st = store_get();
    if st.is_null() {
        eprintln!("[adblock] filter store unavailable, skipping compile for '{id}'");
        return;
    }
    let gfile = gio::File::for_path(json);
    let Ok(cid) = CString::new(id) else {
        eprintln!("[adblock] filter id '{id}' contains NUL");
        return;
    };
    wk::webkit_user_content_filter_store_save_from_file(
        st,
        cid.as_ptr(),
        gfile.to_glib_none().0,
        std::ptr::null_mut(), // cancellable
        Some(on_compile),
        box_rc(a),
    );
    eprintln!("[adblock] compiling '{id}' from {}", json.display());
}

unsafe fn start_load(a: &Rc<Adblock>, id: &str) {
    let st = store_get();
    if st.is_null() {
        eprintln!("[adblock] filter store unavailable, skipping load for '{id}'");
        return;
    }
    let Ok(cid) = CString::new(id) else {
        eprintln!("[adblock] filter id '{id}' contains NUL");
        return;
    };
    wk::webkit_user_content_filter_store_load(
        st,
        cid.as_ptr(),
        std::ptr::null_mut(), // cancellable
        Some(on_load),
        box_rc(a),
    );
    eprintln!("[adblock] loading compiled '{id}' cache");
}

// ---- public API ------------------------------------------------------------

/// No-filter instance for config `adblock = false`: attach() still
/// registers managers but never adds filters; is_ready() is trivially true.
pub fn disabled() -> Rc<Adblock> {
    Rc::new(Adblock {
        filters: RefCell::new(Vec::new()),
        live_managers: RefCell::new(Vec::new()),
        expected: 0,
        extra: Vec::new(),
    })
}

/// Create the Adblock state and start the async cache-or-compile chain.
/// `extra` carries additional (identifier, JSON) filters (lab driver).
pub fn start(extra: Vec<(&'static str, PathBuf)>) -> Rc<Adblock> {
    let a = Rc::new(Adblock {
        filters: RefCell::new(Vec::new()),
        live_managers: RefCell::new(Vec::new()),
        expected: 1 + extra.len(),
        extra: extra
            .into_iter()
            .map(|(id, p)| (id.to_string(), p))
            .collect(),
    });
    unsafe {
        let st = store_get();
        if st.is_null() {
            eprintln!("[adblock] filter store unavailable, adblock disabled");
            return a;
        }
        wk::webkit_user_content_filter_store_fetch_identifiers(
            st,
            std::ptr::null_mut(), // cancellable
            Some(on_fetch),
            box_rc(&a),
        );
    }
    a
}

impl Adblock {
    /// Register a manager and attach every ready filter. Must be called
    /// BEFORE the view loads anything; late-arriving filters reach the
    /// manager through the live table.
    pub fn attach(&self, mgr: &UserContentManager) {
        let raw: *mut wk::WebKitUserContentManager = mgr.to_glib_none().0;
        if raw.is_null() {
            return;
        }
        {
            let mut live = self.live_managers.borrow_mut();
            live.retain(|m| m.0 != raw && !m.0.is_null());
            live.push(MgrEntry(raw));
        }
        for f in self.filters.borrow().iter() {
            unsafe { wk::webkit_user_content_manager_add_filter(raw, f.as_ptr()) }
        }
    }

    /// Drop a destroyed view's manager from the table.
    pub fn detach(&self, mgr: &UserContentManager) {
        let raw: *mut wk::WebKitUserContentManager = mgr.to_glib_none().0;
        if raw.is_null() {
            return;
        }
        self.live_managers
            .borrow_mut()
            .retain(|m| m.0 != raw && !m.0.is_null());
    }

    /// True when every expected filter (easylist + extras) is compiled and
    /// attached. The lab waits on this before navigating.
    pub fn is_ready(&self) -> bool {
        self.filters.borrow().len() >= self.expected
    }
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
    fn disabled_adblock_lifecycle() {
        let adblock = disabled();
        assert!(adblock.is_ready());
        assert_eq!(adblock.expected, 0);
        assert!(adblock.filters.borrow().is_empty());
    }

    #[test]
    fn filter_dir_resolves_under_data_dir() {
        let dir = filter_dir();
        assert!(dir.ends_with("filters"));
    }

    #[test]
    fn adblock_empty_extra_filters() {
        let a = Adblock {
            filters: RefCell::new(Vec::new()),
            live_managers: RefCell::new(Vec::new()),
            expected: 1,
            extra: Vec::new(),
        };
        assert!(!a.is_ready());
    }

    #[test]
    fn adblock_manager_retain_lifecycle() {
        let a = Adblock {
            filters: RefCell::new(Vec::new()),
            live_managers: RefCell::new(Vec::new()),
            expected: 0,
            extra: Vec::new(),
        };
        {
            let mut live = a.live_managers.borrow_mut();
            live.push(MgrEntry(std::ptr::null_mut()));
            live.retain(|m| !m.0.is_null());
        }
        assert!(a.live_managers.borrow().is_empty());
    }
}
