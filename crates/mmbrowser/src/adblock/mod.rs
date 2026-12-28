mod engine;
pub mod refresh;
mod rules;

pub use engine::ContentFilter;
use engine::{MgrEntry, box_rc, on_fetch, store_get};
pub use rules::{escape_json_string, filter_dir, make_block_filter_json, rules_json_path};

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use webkit2gtk::UserContentManager;
use webkit2gtk::ffi as wk;
use webkit2gtk::glib::translate::ToGlibPtr;

pub struct Adblock {
    pub(crate) filters: RefCell<Vec<Rc<ContentFilter>>>,
    pub(crate) live_managers: RefCell<Vec<MgrEntry>>,
    pub(crate) expected: usize,
    pub(crate) settled: Cell<usize>,
    pub(crate) extra: Vec<(String, PathBuf)>,
}

pub fn disabled() -> Rc<Adblock> {
    Rc::new(Adblock {
        filters: RefCell::new(Vec::new()),
        live_managers: RefCell::new(Vec::new()),
        expected: 0,
        settled: Cell::new(0),
        extra: Vec::new(),
    })
}

pub fn start(extra: Vec<(&'static str, PathBuf)>) -> Rc<Adblock> {
    let a = Rc::new(Adblock {
        filters: RefCell::new(Vec::new()),
        live_managers: RefCell::new(Vec::new()),
        expected: 1 + extra.len(),
        settled: Cell::new(0),
        extra: extra
            .into_iter()
            .map(|(id, p)| (id.to_string(), p))
            .collect(),
    });
    unsafe {
        let st = store_get();
        if st.is_null() {
            eprintln!("[adblock] filter store unavailable, adblock disabled");
            a.settled.set(a.expected);
            return a;
        }
        wk::webkit_user_content_filter_store_fetch_identifiers(
            st,
            std::ptr::null_mut(),
            Some(on_fetch),
            box_rc(&a),
        );
    }
    a
}

impl Adblock {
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

    pub fn detach(&self, mgr: &UserContentManager) {
        let raw: *mut wk::WebKitUserContentManager = mgr.to_glib_none().0;
        if raw.is_null() {
            return;
        }
        self.live_managers
            .borrow_mut()
            .retain(|m| m.0 != raw && !m.0.is_null());
    }

    pub fn is_ready(&self) -> bool {
        self.settled.get() >= self.expected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_adblock_lifecycle() {
        let adblock = disabled();
        assert!(adblock.is_ready());
        assert_eq!(adblock.expected, 0);
        assert!(adblock.filters.borrow().is_empty());
    }

    #[test]
    fn adblock_empty_extra_filters() {
        let a = Adblock {
            filters: RefCell::new(Vec::new()),
            live_managers: RefCell::new(Vec::new()),
            expected: 1,
            settled: Cell::new(0),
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
            settled: Cell::new(0),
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
