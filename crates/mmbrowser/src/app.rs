use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use javascriptcore::ValueExt;
use webkit2gtk::{glib, WebViewExt};

use crate::capture::with_timeout;
pub(crate) use crate::keymap::{map_key, KeyAction};
use crate::scheduler;
use crate::snapshot::snapshot_pane;
use crate::store::{Store, StoreError};
use crate::tabs::{row_url_display, Tab};
pub(crate) use crate::ui::resolve_data_dir;
use crate::ui::{install_dark_theme, now_ms};

pub struct BrowserApp {
    pub(crate) window: gtk::Window,
    pub(crate) notebook: gtk::Notebook,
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
    pub(crate) btn_new: gtk::Button,
    pub(crate) btn_pin: gtk::ToggleButton,
    pub(crate) in_flight: RefCell<scheduler::InFlightGuard>,
    pub(crate) download_dir: PathBuf,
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
        let app = Rc::new(Self {
            window: ui.window,
            notebook: ui.notebook,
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
            btn_new: ui.btn_new,
            btn_pin: ui.btn_pin,
            in_flight: RefCell::new(scheduler::InFlightGuard::new()),
            download_dir: crate::download::resolve_download_dir(file_cfg.download_dir.as_deref()),
        });
        install_dark_theme();
        crate::download::connect_downloads(&app);
        let restored = app.restore_tabs();
        if restored > 0 {
            eprintln!("[app] restored {restored} tabs as suspended snapshots");
        }
        crate::signals::connect_signals(&app);
        Ok(app)
    }

    fn restore_tabs(&self) -> usize {
        let rows = match self.store.borrow().all() {
            Ok(r) => r,
            Err(_) => return 0,
        };
        let mut n = 0;
        for row in rows {
            if self.tabs.borrow().contains_key(&row.id) {
                continue;
            }
            let label_text = match &row.title {
                Some(t) if !t.is_empty() => format!("~{t}"),
                _ => format!("~{}", row_url_display(&row.url)),
            };
            let label = gtk::Label::new(Some(&label_text));
            let stack = gtk::Stack::new();
            stack.set_vexpand(true);
            stack.set_hexpand(true);
            let snap = row.snapshot_path.map(PathBuf::from).unwrap_or_default();
            stack.add_named(&snapshot_pane(&snap), "sus");
            stack.set_visible_child_name("sus");

            let page_num = self.notebook.append_page(&stack, Some(&label));
            self.page_to_id.borrow_mut().insert(page_num, row.id);
            self.tabs.borrow_mut().insert(
                row.id,
                Tab {
                    url: row.url.clone(),
                    stack,
                    view: None,
                    label,
                    state: scheduler::TabState::Sus,
                    alive: Rc::new(std::cell::Cell::new(false)),
                    pending_scroll: Rc::new(std::cell::Cell::new(0)),
                },
            );
            if row.live {
                let now = now_ms();
                self.store
                    .borrow_mut()
                    .mark_suspended(row.id, row.scroll_y, None, now)
                    .ok();
            }
            n += 1;
        }
        self.notebook.set_current_page(None);
        n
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

    pub fn reload_tab(&self, id: i64) {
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

    pub(crate) fn current_page_num(&self) -> Option<u32> {
        self.notebook.current_page()
    }

    pub(crate) fn handle_key_action(self: &Rc<Self>, action: KeyAction) -> bool {
        match action {
            KeyAction::NewTab => {
                self.open_tab("about:blank");
            }
            KeyAction::CloseTab => {
                let Some(id) = *self.focused.borrow() else {
                    return false;
                };
                self.close_tab(id);
            }
            KeyAction::UrlBar => crate::urlbar::open_url_bar(self),
            KeyAction::Cycle(dir) => self.cycle_tab(dir),
            KeyAction::Jump(n) => self.jump_tab(n),
            KeyAction::Zoom(dir) => return crate::navigation::zoom_step(self, dir),
            KeyAction::Reload => self.current_view_action(|v| v.reload()),
            KeyAction::Back => self.current_view_action(|v| v.go_back()),
            KeyAction::Forward => self.current_view_action(|v| v.go_forward()),
            KeyAction::HideUrlBar => {
                if gtk::prelude::WidgetExt::is_visible(&self.url_bar) {
                    self.url_bar.hide();
                } else {
                    return false;
                }
            }
        }
        true
    }

    fn current_view_action(&self, f: impl FnOnce(&webkit2gtk::WebView)) {
        let view = self
            .focused
            .borrow()
            .and_then(|id| self.tabs.borrow().get(&id).and_then(|t| t.view.clone()));
        if let Some(v) = view {
            f(&v);
        }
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
        self.tabs
            .borrow()
            .iter()
            .map(|(id, t)| {
                let (last, keep) = self
                    .store
                    .borrow()
                    .get(*id)
                    .map(|r| (r.last_focus_ms, r.keep_alive))
                    .unwrap_or((0, false));
                scheduler::TabMeta::new(
                    *id,
                    t.state,
                    keep,
                    Some(*id) == *self.focused.borrow(),
                    last,
                )
            })
            .collect()
    }

    pub fn run(&self) {
        self.window.show_all();
        let armed = Rc::clone(&self.resume_armed);
        glib::idle_add_local_once(move || armed.set(true));
        gtk::main();
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use crate::scheduler::{self, InFlightGuard, SchedCfg, TabMeta, TabState};

    #[test]
    fn cap_admission_evicts_lru_and_protects_loading() {
        let metas = vec![
            TabMeta::new(1, TabState::Loading, false, false, 100),
            TabMeta::new(2, TabState::Live, false, true, 200),
            TabMeta::new(3, TabState::Live, false, false, 300),
        ];
        let cfg = SchedCfg {
            suspend_after_ms: 90_000,
            max_live: 2,
        };
        let evictions = scheduler::decide_admission(&metas, None, &cfg);
        assert_eq!(evictions, vec![scheduler::Cmd::Suspend(3)]);
    }

    #[test]
    fn keep_alive_protection_busts_cap_when_all_pinned() {
        let metas = vec![
            TabMeta::new(1, TabState::Live, true, false, 100),
            TabMeta::new(2, TabState::Live, true, true, 200),
        ];
        let cfg = SchedCfg {
            suspend_after_ms: 90_000,
            max_live: 1,
        };
        let evictions = scheduler::decide_admission(&metas, None, &cfg);
        assert_eq!(evictions, vec![]);
    }

    #[test]
    fn in_flight_duplicate_suspend_suppression() {
        let mut guard = InFlightGuard::new();
        assert!(guard.try_start_suspend(42).is_ok());
        assert!(guard.is_suspending(42));
        assert!(guard.try_start_suspend(42).is_err());
        guard.finish_suspend(42);
        assert!(!guard.is_suspending(42));
    }
}
