use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use glib::gobject_ffi;
use glib::translate::{FromGlibPtrFull, ToGlibPtr};

use webkit2gtk::ffi as wk;
use webkit2gtk::{gio, glib};

use super::Adblock;
use super::rules::{filter_dir, rules_json_path};

pub type GMainPtr = glib::ffi::gpointer;

#[derive(Debug)]
pub struct ContentFilter(*mut wk::WebKitUserContentFilter);

impl ContentFilter {
    pub(crate) unsafe fn from_raw_full(ptr: *mut wk::WebKitUserContentFilter) -> Self {
        unsafe {
            wk::webkit_user_content_filter_ref(ptr);
            Self(ptr)
        }
    }

    pub(crate) fn as_ptr(&self) -> *mut wk::WebKitUserContentFilter {
        self.0
    }
}

impl Drop for ContentFilter {
    fn drop(&mut self) {
        unsafe { wk::webkit_user_content_filter_unref(self.0) }
    }
}

unsafe impl Send for ContentFilter {}
unsafe impl Sync for ContentFilter {}

#[derive(Clone, Copy)]
pub(crate) struct MgrEntry(pub(crate) *mut wk::WebKitUserContentManager);

pub(crate) unsafe fn box_rc(a: &Rc<Adblock>) -> GMainPtr {
    Box::into_raw(Box::new(Rc::clone(a))) as *mut _ as GMainPtr
}

pub(crate) unsafe fn unbox_rc(p: GMainPtr) -> Rc<Adblock> {
    unsafe { *Box::from_raw(p as *mut Rc<Adblock>) }
}

fn err_msg(err: *mut glib::ffi::GError) -> String {
    if err.is_null() {
        "(no error detail)".to_string()
    } else {
        unsafe { glib::Error::from_glib_full(err) }.to_string()
    }
}

pub(crate) unsafe extern "C" fn on_fetch(
    _source: *mut gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    ud: GMainPtr,
) {
    unsafe {
        if ud.is_null() {
            return;
        }
        let a = unbox_rc(ud);
        let st = store_get();
        if st.is_null() {
            eprintln!("[adblock] store is null in on_fetch");
            return;
        }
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
        let json = rules_json_path();
        // WebKit names a compiled list `ContentRuleList-<identifier>`.
        let cache = filter_dir().join("ContentRuleList-easylist");
        if !have_cache {
            start_compile(&a, "easylist", &json, on_compile);
        } else if cache_is_stale(&cache, &json) {
            start_compile(&a, "easylist", &json, on_recompile);
        } else {
            start_load(&a, "easylist");
        }
        for (id, path) in a.extra.clone() {
            start_compile(&a, &id, &path, on_compile);
        }
    }
}

pub(crate) unsafe extern "C" fn on_load(
    _source: *mut gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    ud: GMainPtr,
) {
    unsafe {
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
            // err_msg takes ownership of err and frees it.
            eprintln!("[adblock] load failed: {}", err_msg(err));
            a.settled.set(a.settled.get() + 1);
            return;
        }
        if !err.is_null() {
            glib::ffi::g_error_free(err);
        }
        on_filter_ready(&a, f);
    }
}

pub(crate) unsafe extern "C" fn on_compile(
    _source: *mut gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    ud: GMainPtr,
) {
    unsafe {
        if ud.is_null() {
            return;
        }
        let a = unbox_rc(ud);
        match save_finish(res) {
            Some(f) => on_filter_ready(&a, f),
            None => a.settled.set(a.settled.get() + 1),
        }
    }
}

/// Recompile of an outdated cache: a broken rules file must not turn adblock off, so a
/// failure falls back to the old compiled cache.
unsafe extern "C" fn on_recompile(
    _source: *mut gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    ud: GMainPtr,
) {
    unsafe {
        if ud.is_null() {
            return;
        }
        let a = unbox_rc(ud);
        match save_finish(res) {
            Some(f) => on_filter_ready(&a, f),
            None => start_load(&a, "easylist"),
        }
    }
}

unsafe fn save_finish(
    res: *mut gio::ffi::GAsyncResult,
) -> Option<*mut wk::WebKitUserContentFilter> {
    unsafe {
        let st = store_get();
        if st.is_null() {
            eprintln!("[adblock] store is null after compile");
            return None;
        }
        let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
        let f = wk::webkit_user_content_filter_store_save_from_file_finish(st, res, &mut err);
        if f.is_null() {
            // err_msg takes ownership of err and frees it.
            eprintln!(
                "[adblock] compile (save_from_file) failed: {}",
                err_msg(err)
            );
            return None;
        }
        Some(f)
    }
}

/// True when the rules JSON was refreshed after the cache was compiled from it.
fn cache_is_stale(cache: &Path, json: &Path) -> bool {
    let mtime = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
    matches!((mtime(cache), mtime(json)), (Some(c), Some(j)) if j > c)
}

unsafe fn on_filter_ready(a: &Rc<Adblock>, f: *mut wk::WebKitUserContentFilter) {
    unsafe {
        if f.is_null() {
            a.settled.set(a.settled.get() + 1);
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
        a.settled.set(a.settled.get() + 1);
        eprintln!(
            "[adblock] filter {}/{} ready (attached to {n} manager(s))",
            a.filters.borrow().len(),
            a.expected
        );
    }
}

thread_local! {
    static STORE: std::cell::Cell<*mut wk::WebKitUserContentFilterStore> =
        const { std::cell::Cell::new(std::ptr::null_mut()) };
}

pub(crate) fn store_get() -> *mut wk::WebKitUserContentFilterStore {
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

type ReadyFn =
    unsafe extern "C" fn(*mut gobject_ffi::GObject, *mut gio::ffi::GAsyncResult, GMainPtr);

unsafe fn start_compile(a: &Rc<Adblock>, id: &str, json: &PathBuf, done: ReadyFn) {
    unsafe {
        if !json.exists() {
            eprintln!(
                "[adblock] rules JSON missing ({}), skipping filter '{id}'",
                json.display()
            );
            a.settled.set(a.settled.get() + 1);
            return;
        }
        let st = store_get();
        if st.is_null() {
            eprintln!("[adblock] filter store unavailable, skipping compile for '{id}'");
            a.settled.set(a.settled.get() + 1);
            return;
        }
        let gfile = gio::File::for_path(json);
        let Ok(cid) = CString::new(id) else {
            eprintln!("[adblock] filter id '{id}' contains NUL");
            a.settled.set(a.settled.get() + 1);
            return;
        };
        wk::webkit_user_content_filter_store_save_from_file(
            st,
            cid.as_ptr(),
            gfile.to_glib_none().0,
            std::ptr::null_mut(),
            Some(done),
            box_rc(a),
        );
        eprintln!("[adblock] compiling '{id}' from {}", json.display());
    }
}

pub(crate) unsafe fn start_load(a: &Rc<Adblock>, id: &str) {
    unsafe {
        let st = store_get();
        if st.is_null() {
            eprintln!("[adblock] filter store unavailable, skipping load for '{id}'");
            a.settled.set(a.settled.get() + 1);
            return;
        }
        let Ok(cid) = CString::new(id) else {
            eprintln!("[adblock] filter id '{id}' contains NUL");
            a.settled.set(a.settled.get() + 1);
            return;
        };
        wk::webkit_user_content_filter_store_load(
            st,
            cid.as_ptr(),
            std::ptr::null_mut(),
            Some(on_load),
            box_rc(a),
        );
        eprintln!("[adblock] loading compiled '{id}' cache");
    }
}

#[cfg(test)]
mod tests {
    use super::cache_is_stale;
    use std::time::{Duration, SystemTime};

    #[test]
    fn cache_is_stale_only_when_json_is_newer() {
        let dir = std::env::temp_dir().join(format!("mmb-stale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (cache, json) = (dir.join("cache"), dir.join("json"));
        assert!(!cache_is_stale(&cache, &json));
        let at = |p: &std::path::Path, secs| {
            let f = std::fs::File::create(p).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
                .unwrap();
        };
        at(&cache, 100);
        assert!(!cache_is_stale(&cache, &json)); // rules file missing: keep the cache
        at(&json, 50);
        assert!(!cache_is_stale(&cache, &json));
        at(&json, 200);
        assert!(cache_is_stale(&cache, &json));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
