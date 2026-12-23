use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use javascriptcore::ValueExt;
use webkit2gtk::{WebViewExt, glib};

use crate::capture::with_timeout;
pub(crate) use crate::keymap::KeyAction;
#[cfg(feature = "labs")]
pub(crate) use crate::keymap::map_key;
use crate::scheduler;
use crate::store::{Store, StoreError};
use crate::tabs::Tab;
use crate::ui::install_dark_theme;
pub(crate) use crate::ui::resolve_data_dir;

pub struct BrowserApp {
    pub(crate) window: gtk::Window,
    pub(crate) notebook: gtk::Notebook,
    pub(crate) sidebar: crate::sidebar::Sidebar,
    pub(crate) split: crate::split::SplitView,
    pub(crate) store: Rc<RefCell<Store>>,
    pub(crate) cfg: scheduler::SchedCfg,
    pub(crate) snap_dir: PathBuf,
    pub(crate) tabs: RefCell<HashMap<i64, Tab>>,
    pub(crate) page_to_id: RefCell<HashMap<u32, i64>>,
    pub(crate) focused: RefCell<Option<i64>>,
    pub(crate) resume_armed: Rc<std::cell::Cell<bool>>,
    pub(crate) url_bar: gtk::Entry,
    pub(crate) url_completion: RefCell<Option<(gtk::ListStore, gtk::EntryCompletion)>>,
    pub(crate) adblock: Rc<crate::adblock::Adblock>,
    pub(crate) url_entry: gtk::Entry,
    pub(crate) btn_back: gtk::Button,
    pub(crate) btn_fwd: gtk::Button,
    pub(crate) btn_reload: gtk::Button,
    pub(crate) btn_pin: gtk::ToggleButton,
    pub(crate) btn_burger: gtk::MenuButton,
    pub(crate) data_saver: Rc<std::cell::Cell<bool>>,
    pub(crate) in_flight: RefCell<scheduler::InFlightGuard>,
    pub(crate) download_dir: PathBuf,
    pub(crate) config: crate::config::Config,
    pub(crate) extras: crate::page_state::BrowserExtras,
}

impl BrowserApp {
    pub fn new(
        cfg: scheduler::SchedCfg,
        snap_dir: PathBuf,
        adblock: Rc<crate::adblock::Adblock>,
        file_cfg: &crate::config::Config,
    ) -> Result<Rc<Self>, StoreError> {
        let db_path = resolve_data_dir().join("state.db");
        let store = Store::open(&db_path)?;
        std::fs::create_dir_all(&snap_dir)?;

        let ui = crate::builder::build_ui();
        let data_saver = Rc::new(std::cell::Cell::new(false));
        let app = Rc::new(Self {
            window: ui.window,
            notebook: ui.notebook,
            sidebar: ui.sidebar,
            split: ui.split,
            store: Rc::new(RefCell::new(store)),
            cfg,
            snap_dir,
            tabs: RefCell::new(HashMap::new()),
            page_to_id: RefCell::new(HashMap::new()),
            focused: RefCell::new(None),
            resume_armed: Rc::new(std::cell::Cell::new(false)),
            url_bar: ui.url_bar,
            url_completion: RefCell::new(Some(ui.url_completion)),
            adblock,
            url_entry: ui.url_entry,
            btn_back: ui.btn_back,
            btn_fwd: ui.btn_fwd,
            btn_reload: ui.btn_reload,
            btn_pin: ui.btn_pin,
            btn_burger: ui.btn_burger,
            data_saver,
            in_flight: RefCell::new(scheduler::InFlightGuard::new()),
            download_dir: crate::download::resolve_download_dir(file_cfg.download_dir.as_deref()),
            config: file_cfg.clone(),
            extras: ui.extras,
        });
        install_dark_theme();
        crate::download::connect_downloads(&app);
        let popover = crate::burger::build_menu_popup(&app, &app.data_saver);
        app.btn_burger.set_popover(Some(&popover));
        app.store
            .borrow_mut()
            .ensure_pinned_defaults()
            .unwrap_or_else(|e| eprintln!("[store] pinned defaults: {e}"));
        let restored = crate::tabs::restore_tabs(&app);
        if restored > 0 {
            eprintln!("[app] restored {restored} tabs as suspended snapshots");
        }
        crate::signals::connect_signals(&app);
        crate::split::restore(&app);
        Ok(app)
    }

    pub fn sched_cfg(&self, avail_kb: u64) -> scheduler::SchedCfg {
        let mut cfg = self.cfg;
        cfg.aggressive =
            crate::procstat::under_pressure(avail_kb, self.config.mem_backpressure_threshold_kb());
        cfg
    }

    pub fn sched_cfg_now(&self) -> scheduler::SchedCfg {
        self.sched_cfg(crate::procstat::mem_available_kb())
    }

    pub fn has_tabs(&self) -> bool {
        !self.tabs.borrow().is_empty()
    }

    pub fn open_tab(self: &Rc<Self>, raw_url: &str) -> i64 {
        crate::navigation::open_tab(self, raw_url)
    }

    pub fn close_tab(self: &Rc<Self>, id: i64) {
        crate::navigation::close_tab(self, id)
    }

    pub fn focus_tab(&self, id: i64) {
        crate::navigation::focus_tab(self, id)
    }

    pub fn reload_tab(self: &Rc<Self>, id: i64) {
        crate::navigation::reload_tab(self, id)
    }

    pub fn default_snap_dir() -> PathBuf {
        resolve_data_dir().join("snapshots")
    }

    pub fn tab_ids(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = self.tabs.borrow().keys().copied().collect();
        ids.sort();
        ids
    }

    pub(crate) fn cycle_tab(&self, dir: i32) {
        crate::navigation::cycle_tab(self, dir)
    }

    pub(crate) fn jump_tab(&self, n: u32) {
        crate::navigation::jump_tab(self, n)
    }

    pub fn tab_list_json(&self) -> String {
        crate::tabs::tab_list_json(self)
    }

    #[cfg(feature = "labs")]
    pub(crate) fn current_page_num(&self) -> Option<u32> {
        self.notebook.current_page()
    }

    pub(crate) fn handle_key_action(self: &Rc<Self>, action: KeyAction) -> bool {
        crate::actions::handle_key_action(self, action)
    }

    pub async fn eval_probe(&self, id: i64, js: &str, tag: &str) {
        match self.eval_probe_value(id, js).await {
            Some(v) => eprintln!("[lab] {tag}: {v}"),
            None => eprintln!("[lab] {tag}: TIMEOUT/ERR"),
        }
    }

    pub async fn eval_probe_value(&self, id: i64, js: &str) -> Option<String> {
        let view = self.tabs.borrow().get(&id).and_then(|t| t.view.clone())?;
        let fut = view.evaluate_javascript_future(js, None, None);
        match with_timeout(fut, Duration::from_secs(3)).await {
            Some(Ok(v)) => Some(v.to_str().to_string()),
            _ => None,
        }
    }

    pub fn commit_url_bar(self: &Rc<Self>) {
        crate::urlbar::commit_url_bar(self);
    }

    pub fn commit_header_url(self: &Rc<Self>) {
        crate::urlbar::commit_header_url(self);
    }

    pub(crate) fn collect_tab_metas(&self) -> Vec<scheduler::TabMeta> {
        let tabs = self.tabs.borrow();
        let in_use = crate::popup::in_use(&tabs);
        tabs.iter()
            .map(|(id, t)| {
                let (last, keep) = if crate::private::is_private_id(*id) {
                    (crate::ui::now_ms(), true)
                } else {
                    self.store
                        .borrow()
                        .get(*id)
                        .map(|r| (r.last_focus_ms, r.keep_alive))
                        .unwrap_or((0, false))
                };
                scheduler::TabMeta::new(
                    *id,
                    t.state,
                    keep || in_use.contains(id),
                    crate::split::is_focused(*self.focused.borrow(), *self.split.id.borrow(), *id),
                    last,
                    t.media_playing.get(),
                )
            })
            .collect()
    }

    pub fn run(&self) {
        self.window.show_all();
        let armed = Rc::clone(&self.resume_armed);
        glib::idle_add_local_once(move || armed.set(true));
        // Nothing quit the main loop when the window was closed: do it, so shutdown is clean.
        self.window.connect_destroy(|_| gtk::main_quit());
        gtk::main();
        // M5: close & unlink single-instance socket before clear-on-exit pumps MainContext.
        crate::single_instance::cleanup();
        // 10.7: clear configured browsing data on clean exit before WAL checkpoint.
        crate::clear_on_exit::run(self);
        // 10.21: clean shutdown (window closed, --run-for, labs): truncate the WAL.
        if let Err(e) = self.store.borrow().checkpoint() {
            eprintln!("[store] wal checkpoint failed: {e}");
        }
    }
}

#[path = "app_tests.rs"]
#[cfg(test)]
mod app_tests;
