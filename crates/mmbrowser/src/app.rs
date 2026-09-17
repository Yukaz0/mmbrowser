// BrowserApp — Phase 2.3: wire scheduler tick to the real suspend path (§3).
//
// Each notebook page is a `gtk::Stack` whose visible child is one of:
//   "live"  -> a WebKitWebView (tab is alive; ~250MB RSS / ~104MB PSS on a
//              heavy page; this is the RAM the scheduler fights to free)
//   "sus"   -> a SnapshotPane (Image of the saved PNG + "resume" hint)
//
// Suspend (called from the tick, never from user input):
//   view.evaluate_javascript_future("window.scrollY") -- async
//   view.snapshot_future(Visible)                     -- async, -> Surface
//   PNG bytes -> $SNAP_DIR/<id>.png                   -- sync after await
//   store.mark_suspended(id, scroll_y, title, now)    -- DB, live=0
//   stack switch to "sus"; unsafe { view.destroy() }  -- web process exits
//
// IMPORTANT: order matters. JS + snapshot MUST complete before destroy(), so
// the whole path is `.await`ed inside a MainContext::spawn_local future, never
// nested callbacks. Each await has a 2s timeout via glib::timeout_future —
// on timeout we suspend anyway (losing scroll+snapshot is fine; leaking a
// process is not — IMPLEMENTATION.md §3).
//
// The tick runs every 5s (SchedCfg::suspend_after_ms is checked, not the
// tick period) and calls scheduler::decide(), executing only Suspend().
// Resume (§4) is Phase 2.4, not here.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use javascriptcore::ValueExt;
use webkit2gtk::DownloadExt;
use webkit2gtk::{
    gio, glib, LoadEvent, SnapshotOptions, SnapshotRegion, WebContextExt, WebViewExt,
};

use crate::procstat;
use crate::scheduler;
use crate::store::{Store, StoreError};

/// Race `fut` against a 2s timer; whichever wins. `None` on timeout. This is
/// the §3 "timeout the capture, never leak a process" guard. `glib::timeout_
/// future` sleeps; `futures_util::future::select` does the race. The futures
/// handed to us are `Pin<Box<dyn Future>>` (Box is Unpin), so `select`'s
/// `Unpin` bound is satisfied.
async fn with_timeout<F: std::future::Future + Unpin>(fut: F, dur: Duration) -> Option<F::Output> {
    use futures_util::future::{select, Either};
    let timer = glib::timeout_future(dur);
    match select(fut, timer).await {
        Either::Left((out, _)) => Some(out),
        Either::Right(_) => None,
    }
}

#[derive(Clone)]
struct Tab {
    url: String,
    stack: gtk::Stack,
    view: Option<webkit2gtk::WebView>,
    label: gtk::Label,
    state: scheduler::TabState,
    /// False once WE destroy the view (suspend/close) — stops the crash
    /// handler from painting an error page during an intentional teardown.
    alive: Rc<std::cell::Cell<bool>>,
    /// Scroll position to restore on the NEXT load-changed=FINISHED, shared
    /// with the view's load hook (set at resume; zeroed on fresh navigation
    /// and after one use — see resume() and wire_history()).
    pending_scroll: Rc<std::cell::Cell<i64>>,
}

pub struct BrowserApp {
    window: gtk::Window,
    notebook: gtk::Notebook,
    store: Rc<RefCell<Store>>,
    cfg: scheduler::SchedCfg,
    snap_dir: PathBuf,
    /// interior mutability: the app is shared via Rc across multiple GTK
    /// callbacks + spawn_local futures, so `&self` must be enough to mutate.
    tabs: RefCell<HashMap<i64, Tab>>,
    page_to_id: RefCell<HashMap<u32, i64>>,
    focused: RefCell<Option<i64>>,
    /// False until the startup realization storm settles (one-shot idle).
    /// switch_page during startup must NOT resume — restored tabs stay
    /// suspended thumbnails until the USER clicks one (Phase 3.1: zero
    /// network at startup).
    resume_armed: Rc<std::cell::Cell<bool>>,
    /// Phase 3.3: Ctrl+L bar, floats over the content (gtk::Overlay).
    /// pub(crate): the --lab-* acceptance drivers in main.rs commit it.
    pub(crate) url_bar: gtk::Entry,
    /// Its (model, completion), built once on first open.
    url_completion: RefCell<Option<(gtk::ListStore, gtk::EntryCompletion)>>,
    /// Task 4.2: compiled content filters; attached to every view's
    /// UserContentManager BEFORE its first load.
    pub(crate) adblock: Rc<crate::adblock::Adblock>,
    /// 4.6: permanent URL entry living in the header. Shows the committed
    /// page URL; typing + Enter commits exactly like the Ctrl+L bar.
    pub(crate) url_entry: gtk::Entry,
    /// 4.6 toolbar buttons (kept for connect_signals wiring).
    btn_back: gtk::Button,
    btn_fwd: gtk::Button,
    btn_reload: gtk::Button,
    btn_new: gtk::Button,
    /// Per-tab keep-alive toggle in the header
    pub(crate) btn_pin: gtk::ToggleButton,
    in_flight: RefCell<scheduler::InFlightGuard>,
    /// 4.4: resolved destination directory for downloads (config download_dir
    /// > MM_DOWNLOAD_DIR > platform Downloads dir > /tmp), created lazily.
    download_dir: PathBuf,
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

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title("mmbrowser");
        window.set_default_size(1100, 720);

        // Phase 4.6: permanent toolbar in a HeaderBar — back/forward/reload
        // on the left, "+" new tab on the right, URL entry in the middle.
        // Text glyphs, no icons, per the UI constraints in AGENTS.md.
        let header = gtk::HeaderBar::new();
        header.set_show_close_button(true);
        header.set_custom_title(None::<&gtk::Widget>);
        let btn_back = gtk::Button::with_label("<");
        let btn_fwd = gtk::Button::with_label(">");
        let btn_reload = gtk::Button::with_label("r");
        btn_back.set_tooltip_text(Some("back (Alt+Left)"));
        btn_fwd.set_tooltip_text(Some("forward (Alt+Right)"));
        btn_reload.set_tooltip_text(Some("reload (F5)"));
        for b in [&btn_back, &btn_fwd, &btn_reload] {
            b.set_focus_on_click(false);
        }
        header.pack_start(&btn_back);
        header.pack_start(&btn_fwd);
        header.pack_start(&btn_reload);
        let url_entry = gtk::Entry::new();
        url_entry.set_hexpand(true);
        url_entry.set_width_chars(42);
        url_entry.set_placeholder_text(Some("search or type a URL (Ctrl+L)"));
        header.set_custom_title(Some(&url_entry));
        let btn_pin = gtk::ToggleButton::with_label("pin");
        btn_pin.set_tooltip_text(Some("keep alive (never auto-suspend)"));
        btn_pin.set_focus_on_click(false);
        header.pack_end(&btn_pin);
        let btn_new = gtk::Button::with_label("+");
        btn_new.set_tooltip_text(Some("new tab (Ctrl+T)"));
        btn_new.set_focus_on_click(false);
        header.pack_end(&btn_new);
        window.set_titlebar(Some(&header));

        let notebook = gtk::Notebook::new();
        notebook.set_scrollable(true);

        // Phase 3.3: the Ctrl+L url bar floats at the top of the content
        // area. Hidden until Ctrl+L; no_show_all keeps window.show_all()
        // from revealing it, Escape/activation hide it again.
        let overlay = gtk::Overlay::new();
        overlay.add(&notebook);
        let url_bar = gtk::Entry::new();
        url_bar.set_placeholder_text(Some("search history or type a URL"));
        url_bar.set_no_show_all(true);
        overlay.add_overlay(&url_bar);
        window.add(&overlay);

        // Build model+completion NOW: connect_signals (later in new()) wires
        // match_selected on it, so it must exist before the first Ctrl+L.
        let url_completion_model = gtk::ListStore::new(&[glib::Type::STRING]);
        let url_completion = gtk::EntryCompletion::new();
        url_completion.set_model(Some(&url_completion_model));
        url_completion.set_text_column(0);
        url_completion.set_minimum_key_length(1);
        url_completion.set_popup_completion(true);
        url_bar.set_completion(Some(&url_completion));

        let app = Rc::new(Self {
            window,
            notebook,
            store: Rc::new(RefCell::new(store)),
            cfg,
            snap_dir,
            tabs: RefCell::new(HashMap::new()),
            page_to_id: RefCell::new(HashMap::new()),
            focused: RefCell::new(None),
            resume_armed: Rc::new(std::cell::Cell::new(false)),
            url_bar,
            url_completion: RefCell::new(Some((url_completion_model, url_completion))),
            adblock,
            url_entry,
            btn_back,
            btn_fwd,
            btn_reload,
            btn_new,
            btn_pin,
            in_flight: RefCell::new(scheduler::InFlightGuard::new()),
            download_dir: resolve_download_dir(file_cfg.download_dir.as_deref()),
        });
        // Phase 3.1: restore BEFORE connect_signals — appending pages fires
        // switch_page(-1 -> 0), and with signals live that would resume tab 1
        // at startup. Acceptance: restored tabs are NEVER auto-live.
        install_dark_theme();
        app.connect_downloads();
        let restored = app.restore_tabs();
        if restored > 0 {
            eprintln!("[app] restored {restored} tabs as suspended snapshots");
        }
        app.connect_signals();
        Ok(app)
    }

    /// Phase 3.1 (§5): rebuild the tab strip from the DB as suspended tabs
    /// showing their snapshot PNG. No WebView is created, no URI loaded —
    /// zero network at startup. Returns the number of restored tabs.
    fn restore_tabs(&self) -> usize {
        let rows = match self.store.borrow().all() {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[restore] store read failed: {e}");
                return 0;
            }
        };
        let mut n = 0;
        for row in rows {
            if self.tabs.borrow().contains_key(&row.id) {
                continue; // already open (defensive; startup has none yet)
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
            // Invariant §5: never persist live=1. A row can be live=1 here if
            // the previous run died (SIGKILL/SIGTERM) before its suspend
            // write. We restore it as suspended, so make the DB agree.
            if row.live {
                let now = now_ms();
                let mut store = self.store.borrow_mut();
                if let Err(e) = store.mark_suspended(row.id, row.scroll_y, None, now) {
                    eprintln!("[restore] normalize live tab {}: {e}", row.id);
                }
            }
            n += 1;
        }
        // No page selected at startup: the first click on ANY tab (including
        // the leftmost) then fires switch_page -> resume. If page 0 stayed
        // current, clicking it would be a no-op dead thumbnail (§5: user
        // clicks what they need; startup must stay zero-network).
        self.notebook.set_current_page(None);
        n
    }

    /// True if the tab strip already has tabs (restored or opened).
    pub fn has_tabs(&self) -> bool {
        !self.tabs.borrow().is_empty()
    }

    /// Task 4.2 (lab): navigate the tab's CURRENT view to the row URL again.
    /// The --lab-adblock driver uses this to reload after filters are ready
    /// (first load at open_tab necessarily races filter compilation).
    pub fn reload_tab(&self, id: i64) {
        let view = self.tabs.borrow().get(&id).and_then(|t| t.view.clone());
        let url = self.tabs.borrow().get(&id).map(|t| t.url.clone());
        if let (Some(view), Some(url)) = (view, url) {
            view.load_uri(&url);
        }
    }

    pub fn default_snap_dir() -> PathBuf {
        resolve_data_dir().join("snapshots")
    }

    // ---- lab hooks (used by main.rs --lab-resume; no production callers) ----

    pub fn tab_ids(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = self.tabs.borrow().keys().copied().collect();
        ids.sort();
        ids
    }

    /// Switch the notebook to the tab owning `id` — fires switch_page, which
    /// resumes it if suspended. This is the same path a user click takes.
    pub fn focus_tab(&self, id: i64) {
        let page = self
            .page_to_id
            .borrow()
            .iter()
            .find(|(_, v)| **v == id)
            .map(|(p, _)| *p);
        if let Some(p) = page {
            self.notebook.set_current_page(Some(p));
        }
    }

    /// Phase 4.1: cycle tab pages (Ctrl+Tab). Wraps at both ends; no-op with
    /// fewer than 2 tabs.
    pub(crate) fn cycle_tab(&self, dir: i32) {
        let n = self.notebook.n_pages();
        if n < 2 {
            return;
        }
        let cur = self.notebook.current_page().unwrap_or(0);
        let next = (cur as i32 + dir).rem_euclid(n as i32) as u32;
        self.notebook.set_current_page(Some(next));
    }

    /// Phase 4.1: Alt+N jumps to the Nth page (1-based). Out-of-range N is
    /// ignored (a dead key beats a surprising focus change).
    pub(crate) fn jump_tab(&self, n: u32) {
        if n == 0 || n > self.notebook.n_pages() {
            return;
        }
        self.notebook.set_current_page(Some(n - 1));
    }

    /// Phase 4.1 `--tab-list`: one JSON object per line,
    /// {id, page, title, url, live}. live=1 means a web process exists.
    /// Widget-free: reads the tabs table, so it also works before app.run()
    /// (query mode never shows a window; page_to_id may still be empty).
    pub fn tab_list_json(&self) -> String {
        let rows = match self.store.borrow().all() {
            Ok(rows) => rows,
            Err(e) => {
                eprintln!("[tab-list] store read failed: {e}");
                return String::new();
            }
        };
        let mut out = String::new();
        for row in rows {
            let page = self.page_to_id_from_store(row.id);
            // Borrow of tabs must END before the next loop iteration's
            // borrow in page_to_id_from_store (same RefCell class as the
            // close_tab panic).
            let live = {
                let tabs = self.tabs.borrow();
                tabs.get(&row.id).is_some_and(|t| t.view.is_some())
            };
            out.push_str(&format!(
                "{{\"id\":{},\"page\":{},\"title\":\"{}\",\"url\":\"{}\",\"live\":{}}}\n",
                row.id,
                page,
                json_escape(&row.title.unwrap_or_default()),
                json_escape(&row.url),
                live as u8
            ));
        }
        out
    }

    /// Notebook page for tab `id` without touching the widget tree: the
    /// page_to_id map when the window has been built, else tab order in the
    /// tabs table (id ASC == page order at startup).
    fn page_to_id_from_store(&self, id: i64) -> u32 {
        let page = self
            .page_to_id
            .borrow()
            .iter()
            .find(|(_, v)| **v == id)
            .map(|(p, _)| *p);
        if let Some(page) = page {
            return page;
        }
        self.store
            .borrow()
            .all()
            .ok()
            .and_then(|rows| rows.iter().position(|r| r.id == id))
            .map(|p| p as u32)
            .unwrap_or(0)
    }

    /// Lab hook: currently shown notebook page.
    pub(crate) fn current_page_num(&self) -> Option<u32> {
        self.notebook.current_page()
    }

    /// Phase 4.1: carry out one mapped KeyAction. Shared by the toplevel
    /// key handler and the --lab-keys driver so both exercise the identical
    /// dispatch path. Returns false when the action is a no-op in the
    /// current state (handler then lets GTK proceed).
    pub(crate) fn handle_key_action(self: &Rc<Self>, action: KeyAction) -> bool {
        match action {
            KeyAction::NewTab => {
                self.open_tab("about:blank");
            }
            KeyAction::CloseTab => {
                // let-else drops the borrow at the statement end; a match
                // scrutinee would hold it across close_tab -> borrow_mut
                // panic ("RefCell already borrowed").
                let Some(id) = *self.focused.borrow() else {
                    return false;
                };
                self.close_tab(id);
            }
            KeyAction::UrlBar => self.open_url_bar(),
            KeyAction::Cycle(dir) => self.cycle_tab(dir),
            KeyAction::Jump(n) => self.jump_tab(n),
            KeyAction::Zoom(dir) => return self.zoom_step(dir),
            KeyAction::Reload => self.current_view_action(|v| v.reload()),
            KeyAction::Back => self.current_view_action(|v| v.go_back()),
            KeyAction::Forward => self.current_view_action(|v| v.go_forward()),
            KeyAction::HideUrlBar => {
                // Escape closes the url bar without navigating (no ctrl
                // needed); when the bar is hidden the key is not ours.
                if gtk::prelude::WidgetExt::is_visible(&self.url_bar) {
                    self.url_bar.hide();
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// Run `f` on the focused tab's live view; no-op (suspended or absent).
    /// Shared by Reload/Back/Forward so buttons and keys hit one path.
    fn current_view_action(&self, f: impl FnOnce(&webkit2gtk::WebView)) {
        let view = self
            .focused
            .borrow()
            .and_then(|id| self.tabs.borrow().get(&id).and_then(|t| t.view.clone()));
        if let Some(v) = view {
            f(&v);
        }
    }

    /// Phase 4.5: zoom the focused live tab in ZOOM_STEPS (dir +1/-1) or
    /// reset to 1.0 (dir 0). Returns false when nothing changed (no live
    /// view) so the key falls through to GTK.
    fn zoom_step(&self, dir: i32) -> bool {
        let id = match *self.focused.borrow() {
            Some(id) => id,
            None => return false,
        };
        let view = match self.tabs.borrow().get(&id).and_then(|t| t.view.clone()) {
            Some(v) => v,
            None => return false,
        };
        let current = view.zoom_level();
        let target = if dir == 0 {
            ZOOM_STEPS[ZOOM_DEFAULT]
        } else {
            let pos = ZOOM_STEPS
                .iter()
                .position(|&z| z >= current)
                .unwrap_or(ZOOM_DEFAULT);
            let next = (pos as i32 + dir).clamp(0, ZOOM_STEPS.len() as i32 - 1) as usize;
            ZOOM_STEPS[next]
        };
        view.set_zoom_level(target);
        self.store.borrow_mut().set_zoom(id, target).ok();
        true
    }

    /// Run JS in a live tab and print the JSON result tagged `tag` (or
    /// TIMEOUT). Used by the lab to set/read scrollY across suspend/resume.
    pub async fn eval_probe(&self, id: i64, js: &str, tag: &str) {
        match self.eval_probe_value(id, js).await {
            Some(v) => eprintln!("[lab] {tag}: {v}"),
            None => eprintln!("[lab] {tag}: TIMEOUT/ERR"),
        }
    }

    /// eval_probe that RETURNS the JS string result (None = no live view /
    /// timeout) so a lab can build a boolean verdict from page state.
    pub async fn eval_probe_value(&self, id: i64, js: &str) -> Option<String> {
        let view = self.tabs.borrow().get(&id).and_then(|t| t.view.clone())?;
        let fut = view.evaluate_javascript_future(js, None, None);
        match with_timeout(fut, Duration::from_secs(3)).await {
            Some(Ok(v)) => Some(v.to_str().to_string()),
            _ => None,
        }
    }

    /// Phase 4.4: route every WebKit download to our resolved directory with
    /// the server-suggested filename; a percent label rides on the URL entry
    /// placeholder while running. decide_destination returning true = handled
    /// (no GTK chooser dialog appears).
    fn connect_downloads(self: &Rc<Self>) {
        let me = Rc::clone(self);
        // Every view here uses WebView::new() = WebContext::default(), so the
        // default context is where download-started fires.
        let ctx = webkit2gtk::WebContext::default()
            .expect("WebKit always provides a default web context");
        ctx.connect_download_started(move |_ctx, download| {
            // decide_destination passes the server-suggested filename as its
            // second arg (there is no separate getter in the 2.0.2 bindings).
            let dir = me.download_dir.clone();
            download.connect_decide_destination(move |d, suggested| {
                let safe_name = sanitize_download_filename(suggested);
                let path = dir.join(safe_name);
                // set_destination takes a path STRING (verified: download.rs:159).
                d.set_destination(&path.to_string_lossy());
                true // handled — suppress the file chooser
            });
            // Progress on the URL entry: "45%" as placeholder. estimated_
            // progress (0..1) notifies per chunk; received_bytes is NOT
            // generated in webkit2gtk 2.0.2 bindings (verified).
            let entry = me.url_entry.clone();
            download.connect_estimated_progress_notify(move |d| {
                let p = d.estimated_progress();
                if p > 0.0 && p < 1.0 {
                    entry.set_placeholder_text(Some(&format!(
                        "downloading {}%",
                        (p * 100.0) as i32
                    )));
                } else {
                    entry.set_placeholder_text(None);
                }
            });
            download.connect_finished(move |_d| {
                eprintln!("[download] finished");
            });
        });
    }

    fn connect_signals(self: &Rc<Self>) {
        let nb = self.notebook.clone();
        let me = Rc::clone(self);
        nb.connect_switch_page(move |_, _, page_num| {
            // Copy the id out and drop the borrow before anything can
            // borrow page_to_id again (same class as the close_tab panic).
            let Some(&id) = me.page_to_id.borrow().get(&page_num) else {
                return;
            };
            *me.focused.borrow_mut() = Some(id);
            let now = now_ms();
            me.store.borrow_mut().touch_focus(id, now).ok();
            let is_pinned = me
                .store
                .borrow()
                .get(id)
                .map(|r| r.keep_alive)
                .unwrap_or(false);
            me.btn_pin.set_active(is_pinned);
            // UX rule: the tab you are looking at is never a dead
            // thumbnail — switching to a suspended tab resumes it (§3).
            // Gated until after startup: GTK auto-selects page 0 during
            // show_all, which must NOT count as a user click (3.1).
            if me.resume_armed.get()
                && me
                    .tabs
                    .borrow()
                    .get(&id)
                    .is_some_and(|t| t.state == scheduler::TabState::Sus)
            {
                let me2 = Rc::clone(&me);
                glib::MainContext::default().spawn_local(async move {
                    me2.resume(id).await;
                });
            }
        });

        {
            let me = Rc::clone(self);
            self.btn_pin.connect_toggled(move |btn| {
                if let Some(focused_id) = *me.focused.borrow() {
                    let active = btn.is_active();
                    let current = me
                        .store
                        .borrow()
                        .get(focused_id)
                        .map(|r| r.keep_alive)
                        .unwrap_or(false);
                    if active != current {
                        me.store
                            .borrow_mut()
                            .set_keep_alive(focused_id, active)
                            .ok();
                    }
                }
            });
        }

        let me = Rc::clone(self);
        glib::timeout_add_local(Duration::from_secs(5), move || {
            me.tick();
            glib::ControlFlow::Continue
        });

        let me = Rc::clone(self);
        self.window.connect_key_press_event(move |_, ev| {
            // Phase 4.1: pure mapping (unit-tested in app.rs tests) keeps this
            // dispatch thin — the handler only carries out the action.
            let Some(action) = map_key(*ev.keyval(), ev.state().bits()) else {
                return glib::Propagation::Proceed;
            };
            if me.handle_key_action(action) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });

        // Phase 3.3: Enter in the url bar navigates; picking a completion
        // row navigates to that row's URL. Both hide the bar first.
        {
            let me = Rc::clone(self);
            self.url_bar.connect_activate(move |_| {
                me.commit_url_bar();
            });
        }
        {
            let me = Rc::clone(self);
            let bar = self.url_bar.clone();
            self.url_bar
                .completion()
                .expect("url bar completion was set in refresh_url_completion")
                .connect_match_selected(move |_c, model, iter| {
                    let val = model.value(iter, 0).get::<String>().unwrap_or_default();
                    bar.set_text(&val);
                    me.commit_url_bar();
                    glib::Propagation::Stop
                });
        }

        // Phase 4.6: permanent toolbar. Buttons dispatch the same
        // KeyAction path as keys; the header entry navigates on Enter.
        {
            let me = Rc::clone(self);
            self.url_entry.connect_activate(move |_| {
                me.commit_header_url();
            });
            let me = Rc::clone(self);
            self.btn_back.clone().connect_clicked(move |_| {
                me.handle_key_action(KeyAction::Back);
            });
            let me = Rc::clone(self);
            self.btn_fwd.clone().connect_clicked(move |_| {
                me.handle_key_action(KeyAction::Forward);
            });
            let me = Rc::clone(self);
            self.btn_reload.clone().connect_clicked(move |_| {
                me.handle_key_action(KeyAction::Reload);
            });
            let me = Rc::clone(self);
            self.btn_new.clone().connect_clicked(move |_| {
                me.handle_key_action(KeyAction::NewTab);
            });
        }
    }

    pub fn run(&self) {
        self.window.show_all();
        // show_all() makes the notebook auto-select page 0 (switch_page
        // storm). Arm resume only after that settles: from the next main-loop
        // iteration on, switch_page means a real user click (§3 UX rule).
        let armed = Rc::clone(&self.resume_armed);
        glib::idle_add_local_once(move || armed.set(true));
        gtk::main();
    }

    pub fn open_tab(self: &Rc<Self>, raw_url: &str) -> i64 {
        let normalized = normalize_url_input(raw_url);
        let url = if normalized.is_empty() {
            "about:blank"
        } else {
            &normalized
        };

        // Enforce I1 cap BEFORE creating view
        let metas = self.collect_tab_metas();
        let evictions = scheduler::decide_admission(&metas, None, &self.cfg);
        for cmd in evictions {
            if let scheduler::Cmd::Suspend(evict_id) = cmd {
                let me = Rc::clone(self);
                glib::MainContext::default().spawn_local(async move {
                    me.suspend(evict_id).await;
                });
            }
        }

        let now = now_ms();
        let id = self
            .store
            .borrow_mut()
            .insert(url, now)
            .expect("insert tab");

        let view = webkit2gtk::WebView::new();
        // 4.2: content filters must be on the manager before the first load.
        if let Some(mgr) = view.user_content_manager() {
            self.adblock.attach(&mgr);
        }
        view.load_uri(url);
        let label = gtk::Label::new(Some("loading"));
        let alive = Rc::new(std::cell::Cell::new(true));
        attach_crash_handler(&view, url, &alive);
        wire_history(&view, Rc::clone(&self.store), &self.url_entry, id);

        {
            let app = Rc::clone(self);
            view.connect_load_changed(move |_, ev| {
                if ev == LoadEvent::Committed || ev == LoadEvent::Finished {
                    let now = now_ms();
                    app.store.borrow_mut().touch_focus(id, now).ok();
                    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
                        t.state = scheduler::TabState::Live;
                    }
                }
            });
        }

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.set_hexpand(true);
        stack.add_named(&view, "live");

        // update tab label when the page title loads
        {
            let lbl = label.clone();
            let v = view.clone();
            view.connect_notify_local(Some("title"), move |view2, _| {
                if let Some(t) = view2.title() {
                    lbl.set_text(t.as_ref());
                }
            });
            let _ = v;
        }

        let page_num = self.notebook.append_page(&stack, Some(&label));
        // GTK3 gotcha (found by --lab-keys): a page appended after the
        // initial show_all() is invisible, and real_switch_page silently
        // ignores invisible children — the tab would exist but never become
        // current (set_current_page dropped on the floor). Show the page
        // subtree and its tab label before selecting it.
        stack.show_all();
        label.show();
        self.page_to_id.borrow_mut().insert(page_num, id);
        self.tabs.borrow_mut().insert(
            id,
            Tab {
                url: url.to_string(),
                stack,
                view: Some(view),
                label,
                state: scheduler::TabState::Loading,
                alive,
                pending_scroll: Rc::new(std::cell::Cell::new(0)),
            },
        );
        self.notebook.set_current_page(Some(page_num));
        // Focus invariant must not depend on GTK signal ordering: for the
        // seeded page, switch_page fires (append/show_all) BEFORE page_to_id
        // is populated, and set_current_page above is then a no-op (page
        // already current) — the handler would never run and focused would
        // stay None (found by --lab-urlbar after the 4.1 show_all move).
        // The tab open_tab just created IS the page now shown.
        *self.focused.borrow_mut() = Some(id);
        self.store.borrow_mut().touch_focus(id, now).ok();
        let is_pinned = self
            .store
            .borrow()
            .get(id)
            .map(|r| r.keep_alive)
            .unwrap_or(false);
        self.btn_pin.set_active(is_pinned);
        id
    }

    /// Phase 3.3: reveal the url bar with fresh history completions.
    fn open_url_bar(self: &Rc<Self>) {
        self.refresh_url_completion();
        self.url_bar.set_text("");
        self.url_bar.show();
        self.url_bar.grab_focus();
    }

    /// (Re)fill the completion model from the history table. The model +
    /// EntryCompletion are built once in new() (connect_signals wires
    /// match_selected on them); this only clears and refills. `set_text_
    /// column` does case-insensitive substring matching over column 0,
    /// which is exactly typeahead.
    fn refresh_url_completion(&self) {
        let slot = self.url_completion.borrow();
        let (model, _completion) = slot.as_ref().expect("completion built in new()");
        model.clear();
        let Ok(rows) = self.store.borrow().recent_history(50) else {
            return;
        };
        for (url, title) in rows {
            let shown = match &title {
                Some(t) if !t.is_empty() => format!("{t} — {url}"),
                _ => url.clone(),
            };
            model.insert_with_values(None, &[(0u32, &shown)]);
        }
    }

    /// Pick the history URL out of a completion row ("title — url").
    fn url_from_row_text(s: &str) -> String {
        match s.rsplit_once(" — ") {
            Some((_, url)) => url.to_string(),
            None => s.to_string(),
        }
    }

    /// Phase 3.3: commit the url bar — navigate the focused tab. Typed text
    /// with a dot/scheme is taken as a URL; anything else searches. Stored
    /// in history by the COMMITTED hook like any other load.
    /// pub(crate): --lab-urlbar drives it.
    pub(crate) fn commit_url_bar(self: &Rc<Self>) {
        let raw = self.url_bar.text().trim().to_string();
        self.url_bar.hide();
        if raw.is_empty() {
            return; // empty commit = close the bar, never "search empty"
        }
        // A picked completion row carries "title — url"; strip to the URL.
        // Plain typed text (no separator) passes through unchanged.
        let text = Self::url_from_row_text(&raw);
        self.navigate_focused(&text);
    }

    /// Phase 4.6: commit the permanent header URL entry. Same rule set as
    /// the Ctrl+L bar; the entry is never hidden.
    pub(crate) fn commit_header_url(self: &Rc<Self>) {
        let text = self.url_entry.text().trim().to_string();
        if text.is_empty() {
            return;
        }
        self.navigate_focused(&text);
    }

    /// Shared navigation rule: "scheme://x" passes through, "domain.tld"
    /// becomes https://, free text becomes a DuckDuckGo search. Applied to
    /// the focused tab — live views load in place, suspended tabs resume
    /// with the new URL.
    fn navigate_focused(self: &Rc<Self>, text: &str) {
        let Some(id) = *self.focused.borrow() else {
            return;
        };
        let target = normalize_url_input(text);
        if target.is_empty() {
            return;
        }
        // Borrow of tabs must END before the borrow_mut below (panics were
        // real here: "RefCell already borrowed" on Ctrl+L of a suspended tab).
        let live = {
            let tabs = self.tabs.borrow();
            match tabs.get(&id) {
                Some(t) => {
                    t.pending_scroll.set(0); // fresh navigation: no scroll restore
                    t.view.clone()
                }
                None => return,
            }
        };
        match live {
            Some(view) => view.load_uri(&target),
            None => {
                // suspended tab: full resume with the new URL
                if let Some(tmut) = self.tabs.borrow_mut().get_mut(&id) {
                    tmut.url = target.clone();
                }
                self.store.borrow_mut().set_url(id, &target).ok();
                let me = Rc::clone(self);
                glib::MainContext::default().spawn_local(async move {
                    me.resume(id).await;
                });
            }
        }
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

    fn tick(self: &Rc<Self>) {
        let now = now_ms();
        let metas = self.collect_tab_metas();
        let cmds = scheduler::decide(&metas, now, &self.cfg);
        for cmd in cmds {
            if let scheduler::Cmd::Suspend(id) = cmd {
                let me = Rc::clone(self);
                glib::MainContext::default().spawn_local(async move {
                    me.suspend(id).await;
                });
            }
        }
    }

    /// The real suspend path (§3). Runs inside a spawn_local future.
    async fn suspend(self: &Rc<Self>, id: i64) {
        if self.in_flight.borrow_mut().try_start_suspend(id).is_err() {
            eprintln!("[suspend] tab {id} already in-flight suspending");
            return;
        }

        let Some(view) = self.tabs.borrow().get(&id).and_then(|t| t.view.clone()) else {
            self.in_flight.borrow_mut().finish_suspend(id);
            return;
        };

        if let Some(t) = self.tabs.borrow_mut().get_mut(&id) {
            t.state = scheduler::TabState::Suspending;
        }

        let snap_path = self.snap_dir.join(format!("{id}.png"));

        // 1. capture scroll + title BEFORE teardown (view still alive)
        let scroll_and_title = capture_scroll(&view).await;

        // 2. snapshot -> Surface -> PNG bytes (async, then sync write)
        let png = capture_snapshot(&view).await;
        if let Some(png) = &png {
            write_png(&snap_path, png);
        }

        // 3. persist row: live=0, scroll_y, title, snapshot_path
        let (title, scroll_y) = match scroll_and_title {
            Some(t) => (Some(t.1), t.0),
            None => (None, 0),
        };
        let now = now_ms();
        let mut store = self.store.borrow_mut();
        store
            .mark_suspended(id, scroll_y, title.as_deref(), now)
            .ok();
        store.set_snapshot(id, &snap_path.to_string_lossy()).ok();
        drop(store);

        // 4. swap to SnapshotPane + destroy (web process exits -> RAM back)
        let (stack, label, fallback_disp, alive) = {
            let tabs = self.tabs.borrow();
            let t = tabs.get(&id).unwrap();
            (
                t.stack.clone(),
                t.label.clone(),
                t.url_display(),
                t.alive.clone(),
            )
        };
        // Label shows where the page actually is (row URL follows the last
        // COMMITTED page via wire_history), not where the tab was opened.
        let url_disp = self
            .store
            .borrow()
            .get(id)
            .map(|r| row_url_display(&r.url))
            .unwrap_or(fallback_disp);
        label.set_text(&format!("~{url_disp}"));

        let sus = snapshot_pane(&snap_path);
        stack.add_named(&sus, "sus");
        stack.set_visible_child_name("sus");

        // Safe: view no longer in the widget tree (stack shows "sus"), we hold
        // the only ref — same pattern spike.rs proved terminates the process.
        alive.set(false); // our teardown, not a crash -> no error page
        if let Some(mgr) = view.user_content_manager() {
            self.adblock.detach(&mgr);
        }
        unsafe { view.destroy() };
        if let Some(t) = self.tabs.borrow_mut().get_mut(&id) {
            t.view = None;
            t.state = scheduler::TabState::Sus;
        }
        self.in_flight.borrow_mut().finish_suspend(id);

        let (n, web_rss, web_pss) = procstat::web_processes();
        eprintln!(
            "[suspend] tab {id} suspended. web_processes={n} web_rss={}MB web_pss={}MB",
            web_rss / 1024,
            web_pss / 1024
        );
    }

    /// The resume path (§3): fresh view -> load_uri -> on COMMITTED restore
    /// scroll -> swap stack back to "live". The SnapshotPane stays visible
    /// until the new page commits, so the user never sees a blank flash.
    async fn resume(self: &Rc<Self>, id: i64) {
        // Guard against double-resume (switch_page can fire while awaiting).
        {
            let tabs = self.tabs.borrow();
            match tabs.get(&id) {
                Some(t) if t.state == scheduler::TabState::Sus => {}
                _ => return,
            }
        }
        // Enforce I1 cap before creating a new view
        let metas = self.collect_tab_metas();
        let evictions = scheduler::decide_admission(&metas, Some(id), &self.cfg);
        for cmd in evictions {
            if let scheduler::Cmd::Suspend(evict_id) = cmd {
                let me = Rc::clone(self);
                glib::MainContext::default().spawn_local(async move {
                    me.suspend(evict_id).await;
                });
            }
        }

        if let Some(t) = self.tabs.borrow_mut().get_mut(&id) {
            t.state = scheduler::TabState::Loading;
        }

        let (stack, label, pending, fallback_url) = {
            let tabs = self.tabs.borrow();
            let t = tabs.get(&id).unwrap();
            (
                t.stack.clone(),
                t.label.clone(),
                Rc::clone(&t.pending_scroll),
                t.url.clone(),
            )
        };
        let row = self.store.borrow().get(id).ok();
        // The row URL is the fresh one: wire_history rewrites it on every
        // COMMITTED, so a resume after in-page navigation loads where the
        // user IS. fallback_url only covers a missing row (defensive).
        let (url, scroll_y, zoom) =
            row.map(|r| (r.url, r.scroll_y, r.zoom))
                .unwrap_or((fallback_url, 0, 1.0));

        let view = webkit2gtk::WebView::new();
        // 4.2: same rule as open_tab — filters before the first load.
        if let Some(mgr) = view.user_content_manager() {
            self.adblock.attach(&mgr);
        }
        // 4.5: the row's zoom level rides along with URL + scroll restore.
        view.set_zoom_level(zoom);
        let alive = Rc::new(std::cell::Cell::new(true));
        // History + row-URL persistence must cover EVERY view we ever create.
        // 4.1 review bug: resume rebuilt the view WITHOUT wire_history, so a
        // resumed tab wrote no history rows and in-page navigation never
        // updated tabs.url (the 3.3 audit fix only reached open_tab's views).
        wire_history(&view, Rc::clone(&self.store), &self.url_entry, id);
        {
            let lbl = label.clone();
            view.connect_notify_local(Some("title"), move |v2, _| {
                if let Some(t) = v2.title() {
                    lbl.set_text(t.as_ref());
                }
            });
        }
        // Fragment guard (§3 resume step 4): with a '#anchor' WebKit restores
        // the target itself — a JS scrollTo on top would double-scroll.
        let has_fragment = url.contains('#');
        // pending_scroll lives in the Tab, not in this closure: one hook
        // serves every future navigation of this view (3.3), and a fresh
        // navigation zeroes it so an old scrollY can never re-apply.
        pending.set(scroll_y);
        {
            let v = view.clone();
            let app = Rc::clone(self);
            view.connect_load_changed(move |_, ev| {
                if ev == LoadEvent::Committed || ev == LoadEvent::Finished {
                    let now = now_ms();
                    app.store.borrow_mut().touch_focus(id, now).ok();
                    if let Some(t) = app.tabs.borrow_mut().get_mut(&id) {
                        t.state = scheduler::TabState::Live;
                    }
                }
                let y = pending.get();
                if ev == LoadEvent::Finished && !has_fragment && y > 0 {
                    pending.set(0); // consume: applies to this load only
                    let js = format!("window.scrollTo(0, {y})");
                    v.evaluate_javascript(&js, None, None, gio::Cancellable::NONE, |_| {});
                }
            });
        }
        stack.add_named(&view, "live");
        stack.set_visible_child_name("live");
        if let Some(sus) = stack.child_by_name("sus") {
            stack.remove(&sus);
        }
        attach_crash_handler(&view, &url, &alive);
        view.load_uri(&url);

        let now = now_ms();
        self.store.borrow_mut().mark_live(id, now).ok();
        {
            let mut tabs = self.tabs.borrow_mut();
            if let Some(t) = tabs.get_mut(&id) {
                t.view = Some(view);
                t.state = scheduler::TabState::Loading;
                t.alive = alive;
            }
        }
        label.set_text("loading");
        eprintln!("[resume] tab {id} resumed (scroll_y={scroll_y}, fragment={has_fragment})");
    }

    pub fn close_tab(self: &Rc<Self>, id: i64) {
        self.in_flight.borrow_mut().finish_suspend(id);
        let Some(tab) = self.tabs.borrow_mut().remove(&id) else {
            return;
        };
        // Compute the page number FIRST and drop the borrow: the borrow_mut
        // below panicked ("RefCell already borrowed") when the scrutinee's
        // temporary outlived the if-let body. Found by --lab-keys Ctrl+W.
        let page = self
            .page_to_id
            .borrow()
            .iter()
            .find(|(_, v)| **v == id)
            .map(|(p, _)| *p);
        if let Some(page) = page {
            let pos = self.notebook.page_num(&tab.stack).unwrap_or(page);
            self.notebook.remove_page(Some(pos));
            reindex_page_to_id(&mut self.page_to_id.borrow_mut(), page);
        }
        if let Some(view) = &tab.view {
            tab.alive.set(false); // intentional close, not a crash
            if let Some(mgr) = view.user_content_manager() {
                self.adblock.detach(&mgr);
            }
            unsafe { view.destroy() };
        }

        // Snapshot-returning close transition with safe path check
        match self.store.borrow_mut().close(id) {
            Ok(Some(snap_str)) => {
                let snap_path = PathBuf::from(&snap_str);
                if is_safe_snapshot_path(&self.snap_dir, id, &snap_path) {
                    if let Err(e) = std::fs::remove_file(&snap_path) {
                        if e.kind() != std::io::ErrorKind::NotFound {
                            eprintln!(
                                "[close] failed to unlink snapshot {}: {e}",
                                snap_path.display()
                            );
                        } else {
                            eprintln!("[close] snapshot file already missing for tab {id}: {e}");
                        }
                    }
                } else {
                    eprintln!("[close] rejecting unsafe snapshot path '{snap_str}' for tab {id}");
                }
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("[close] store close failed for tab {id}: {e}");
            }
        }

        let was_focused = *self.focused.borrow() == Some(id);
        if was_focused {
            let next_focused = self
                .notebook
                .current_page()
                .and_then(|p| self.page_to_id.borrow().get(&p).copied());
            *self.focused.borrow_mut() = next_focused;
            if let Some(f_id) = next_focused {
                let now = now_ms();
                self.store.borrow_mut().touch_focus(f_id, now).ok();
                let is_pinned = self
                    .store
                    .borrow()
                    .get(f_id)
                    .map(|r| r.keep_alive)
                    .unwrap_or(false);
                self.btn_pin.set_active(is_pinned);
                if let Ok(row) = self.store.borrow().get(f_id) {
                    self.url_entry.set_text(&row.url);
                }
            } else {
                self.btn_pin.set_active(false);
                self.url_entry.set_text("");
            }
        }
    }
}

pub(crate) fn is_safe_snapshot_path(
    snap_dir: &std::path::Path,
    id: i64,
    path: &std::path::Path,
) -> bool {
    let expected_name = format!("{id}.png");
    if path.file_name().and_then(|s| s.to_str()) != Some(&expected_name) {
        return false;
    }
    for comp in path.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return false;
        }
    }
    if let (Ok(c_snap), Ok(c_path)) = (snap_dir.canonicalize(), path.canonicalize()) {
        c_path.parent() == Some(&c_snap)
    } else {
        path.parent() == Some(snap_dir)
    }
}

pub(crate) fn reindex_page_to_id(page_to_id: &mut HashMap<u32, i64>, removed_page: u32) {
    let old = std::mem::take(page_to_id);
    for (page, id) in old {
        if page < removed_page {
            page_to_id.insert(page, id);
        } else if page > removed_page {
            page_to_id.insert(page - 1, id);
        }
        // page == removed_page is discarded
    }
}

impl Tab {
    fn url_display(&self) -> String {
        row_url_display(&self.url)
    }
}

/// Phase 3.3: history capture for every view we ever create. On COMMITTED
/// (first navigation of each load — redirects fire one COMMITTED per hop, the
/// LAST one is the real page) insert into the history table; when the
/// <title> later arrives, backfill it. about:blank and crash error pages
/// (load_html) are excluded. Scroll-restore zeroing for fresh navigations
/// lives on Tab.pending_scroll (see commit_url_bar / resume), not here.
/// 4.6: also mirrors the committed URL into the permanent header entry so
/// the toolbar always shows where the tab actually is.
fn wire_history(
    view: &webkit2gtk::WebView,
    store: Rc<RefCell<Store>>,
    url_entry: &gtk::Entry,
    id: i64,
) {
    {
        let store = Rc::clone(&store);
        let entry = url_entry.clone();
        view.connect_load_changed(move |v, ev| {
            if ev == LoadEvent::Committed {
                if let Some(uri) = v.uri() {
                    if uri.starts_with("http") {
                        let mut s = store.borrow_mut();
                        s.record_history(&uri, None, now_ms()).ok();
                        // AUDIT FIX (3.x): the tab row URL follows the last
                        // committed page. Without this, an in-page link
                        // click + suspend + relaunch resurrects the tab at
                        // the URL it OPENED with, not where the user was.
                        s.set_url(id, &uri).ok();
                        // 4.6: header shows the committed page URL. The
                        // borrow ends here; the entry update is cheap.
                        entry.set_text(&uri);
                    }
                }
            }
        });
    }
    {
        let store = Rc::clone(&store);
        view.connect_notify_local(Some("title"), move |v2, _| {
            if let (Some(uri), Some(title)) = (v2.uri(), v2.title()) {
                if uri.starts_with("http") && !title.is_empty() {
                    store
                        .borrow_mut()
                        .set_history_title(&uri, title.as_ref())
                        .ok();
                }
            }
        });
    }
}

/// Phase 4.1 (extended 4.5): an action produced by the keymap. The toplevel
/// key-press handler and the --lab-keys driver both execute these via
/// App::handle_key_action.
#[derive(Debug, PartialEq)]
pub(crate) enum KeyAction {
    NewTab,
    CloseTab,
    UrlBar,
    /// Cycle notebook pages; +1 forward, -1 backward (wraps).
    Cycle(i32),
    /// Jump to the Nth page (1-based).
    Jump(u32),
    HideUrlBar,
    /// 4.5: zoom the focused live tab. +1 in / -1 out (index into ZOOM_STEPS),
    /// 0 = reset to 1.0. No-op on suspended/absent tabs.
    Zoom(i32),
    /// 4.6: per-view page actions. Fired by toolbar buttons and keys.
    Reload,
    Back,
    Forward,
}

/// 4.5: zoom steps (WebKit fraction, 1.0 = 100%).
const ZOOM_STEPS: [f64; 9] = [0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.1, 1.25, 1.5];
const ZOOM_DEFAULT: usize = 5; // index of 1.0

/// Phase 4.1 keymap (extended 4.5/4.6): (keyval, modifier state) -> action.
/// Pure function so the mapping is unit-tested without a running GTK loop.
pub(crate) fn map_key(keyval: u32, state: u32) -> Option<KeyAction> {
    use gtk::gdk::keys::constants as kc;
    use gtk::gdk::ModifierType as MT;

    let m = MT::from_bits_truncate(state);
    if m.contains(MT::CONTROL_MASK) {
        if keyval == *kc::t {
            return Some(KeyAction::NewTab);
        }
        if keyval == *kc::w {
            return Some(KeyAction::CloseTab);
        }
        if keyval == *kc::l {
            return Some(KeyAction::UrlBar);
        }
        if keyval == *kc::Tab {
            let back = m.contains(MT::SHIFT_MASK);
            return Some(KeyAction::Cycle(if back { -1 } else { 1 }));
        }
        // 4.5 zoom: Ctrl+plus/minus/0 (equal carries the unshifted '+' key
        // on US layouts). Shift is tolerated (Shift+plus == '+').
        if keyval == *kc::plus || keyval == *kc::equal {
            return Some(KeyAction::Zoom(1));
        }
        if keyval == *kc::minus {
            return Some(KeyAction::Zoom(-1));
        }
        if keyval == *kc::_0 {
            return Some(KeyAction::Zoom(0));
        }
    }
    if m.contains(MT::MOD1_MASK) {
        let digits = [
            kc::_1,
            kc::_2,
            kc::_3,
            kc::_4,
            kc::_5,
            kc::_6,
            kc::_7,
            kc::_8,
            kc::_9,
        ];
        if let Some(i) = digits.iter().position(|k| keyval == **k) {
            return Some(KeyAction::Jump((i + 1) as u32));
        }
        // 4.6: Alt+Left / Alt+Right = back / forward (page history).
        if keyval == *kc::Left {
            return Some(KeyAction::Back);
        }
        if keyval == *kc::Right {
            return Some(KeyAction::Forward);
        }
    }
    if keyval == *kc::F5 {
        return Some(KeyAction::Reload);
    }
    if keyval == *kc::Escape {
        return Some(KeyAction::HideUrlBar);
    }
    None
}

/// Minimal JSON string escaping for tab_list_json (quotes + backslashes;
/// GString is UTF-8, so no other control chars in practice).
fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Short, scheme-less URL text for tab labels (restore path has no Tab yet).
fn row_url_display(url: &str) -> String {
    let mut s = url.to_string();
    if s.len() > 28 {
        s.truncate(27);
        s.push('…');
    }
    s.replace("https://", "").replace("http://", "")
}

/// Evaluate `window.scrollY` + title, 2s timeout. None on timeout/error — we
/// settle for losing scroll rather than leaking a process (§3).
async fn capture_scroll(view: &webkit2gtk::WebView) -> Option<(i64, String)> {
    let js = "JSON.stringify({y: window.scrollY, t: document.title})";
    let fut = view.evaluate_javascript_future(js, None, None);
    let res = with_timeout(fut, Duration::from_secs(2)).await;
    // evaluate_javascript_future resolves to Result<Value, Error>, so `res`
    // is Option<Result<..>>; `?` folds the timeout, `.ok()?` the load error.
    let val = res?.ok()?;
    let s = val.to_str().to_string();
    Some((parse_scroll(&s), parse_title(&s)))
}

fn parse_scroll(s: &str) -> i64 {
    let y = s
        .split("\"y\":")
        .nth(1)
        .and_then(|rest| rest.split(',').next())
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(0.0);
    y as i64
}

fn parse_title(s: &str) -> String {
    if let Some(rest) = s.split("\"t\":\"").nth(1) {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    String::new()
}

/// Snapshot the visible region -> PNG bytes, 2s timeout.
async fn capture_snapshot(view: &webkit2gtk::WebView) -> Option<Vec<u8>> {
    let fut = view.snapshot_future(SnapshotRegion::Visible, SnapshotOptions::NONE);
    let res = with_timeout(fut, Duration::from_secs(2)).await;
    // snapshot_future resolves to Result<Surface, Error> (Err e.g. zero-size
    // view); `?` folds the timeout, `.ok()?` the error.
    let surface = res?.ok()?;
    let mut png: Vec<u8> = Vec::new();
    surface.write_to_png(&mut png).ok()?;
    Some(png)
}

fn write_png(path: &Path, png: &[u8]) {
    if png.is_empty() {
        return;
    }
    if let Err(e) = std::fs::write(path, png) {
        eprintln!("[suspend] snapshot write failed: {e:?}");
    }
}

fn snapshot_pane(path: &Path) -> gtk::Widget {
    use gtk::{Image, Label, Orientation};
    let v = gtk::Box::new(Orientation::Vertical, 6);
    if path.exists() {
        let img = Image::from_file(path);
        img.set_vexpand(true);
        img.set_hexpand(true);
        v.pack_start(&img, true, true, 0);
    }
    let hint = Label::new(Some("suspended — this tab is not using any RAM"));
    v.pack_start(&hint, false, false, 0);
    v.show_all();
    v.upcast::<gtk::Widget>()
}

fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Phase 4.3: force the GTK dark theme + a dark webview background so pages
/// do not flash white before their CSS loads. Idempotent; called once at
/// startup. No gradients, no glassmorphism — flat #1e1e1e per AGENTS.md.
fn install_dark_theme() {
    gtk::Settings::default()
        .expect("GTK always provides default settings")
        .set_gtk_application_prefer_dark_theme(true);
    let css = b"
window { background-color: #1e1e1e; }
headerbar { background: #252526; border-bottom: 1px solid #333; }
headerbar button { background: transparent; border: none; padding: 2px 8px; min-width: 0; }
headerbar entry { background: #1e1e1e; color: #ddd; }
headerbar label.title { font-size: 0px; } /* title hidden: entry IS the address */
notebook header { background: #252526; }
notebook tab { background: transparent; padding: 4px 10px; }
notebook tab:checked { background: #1e1e1e; }
label.suspend-hint { color: #777; font-family: system-ui; }
";
    let provider = gtk::CssProvider::new();
    provider.load_from_data(css).expect("static CSS must parse");
    let screen = gtk::gdk::Screen::default().expect("no default screen");
    gtk::StyleContext::add_provider_for_screen(
        &screen,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// Resolve the application data directory. Uses XDG_DATA_HOME / `dirs::data_dir()`,
/// or falls back securely to `/tmp/mmbrowser-<uid>` with mode 0700 permissions.
pub(crate) fn resolve_data_dir() -> PathBuf {
    if let Some(dir) = dirs::data_dir() {
        let path = dir.join("mmbrowser");
        let _ = std::fs::create_dir_all(&path);
        return path;
    }
    let uid = std::fs::metadata("/proc/self")
        .map(|m| {
            use std::os::unix::fs::MetadataExt;
            m.uid()
        })
        .unwrap_or_else(|_| std::process::id());
    let fallback = PathBuf::from(format!("/tmp/mmbrowser-{uid}"));
    use std::os::unix::fs::DirBuilderExt;
    let _ = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&fallback);
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&fallback, std::fs::Permissions::from_mode(0o700));
    fallback
}

/// Phase 4.4: where downloads land. Config download_dir wins, then
/// MM_DOWNLOAD_DIR, then the platform Downloads dir, then data_dir/downloads,
/// then /tmp. Created on first use; failures fall through to the next candidate (never panic).
fn resolve_download_dir(cfg_dir: Option<&str>) -> PathBuf {
    let candidates: Vec<PathBuf> = [
        cfg_dir.map(PathBuf::from),
        std::env::var_os("MM_DOWNLOAD_DIR").map(PathBuf::from),
        dirs::download_dir(),
        Some(resolve_data_dir().join("downloads")),
        Some(PathBuf::from("/tmp")),
    ]
    .into_iter()
    .flatten()
    .collect();
    for dir in &candidates {
        if std::fs::create_dir_all(dir).is_ok() {
            return dir.clone();
        }
    }
    PathBuf::from("/tmp")
}

/// Pure HTML entity escaping for user-controlled or external strings.
pub(crate) fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Pure percent-encoder for search queries.
pub(crate) fn url_encode_query(s: &str) -> String {
    let mut encoded = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match *b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*b as char);
            }
            b' ' => encoded.push('+'),
            b => {
                use std::fmt::Write;
                let _ = write!(encoded, "%{:02X}", b);
            }
        }
    }
    encoded
}

/// Normalizes user-entered URL input. Preserves explicit schemes (`http://`,
/// `https://`, `about:blank`, `file://`, `data:`). Domain-like strings get `https://`,
/// free text becomes a DuckDuckGo search query.
pub(crate) fn normalize_url_input(text: &str) -> String {
    let t = text.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.starts_with("about:")
        || t.starts_with("http://")
        || t.starts_with("https://")
        || t.starts_with("file://")
        || t.starts_with("data:")
        || t.contains("://")
    {
        return t.to_string();
    }
    if t.contains('.') && !t.contains(' ') {
        return format!("https://{t}");
    }
    format!("https://duckduckgo.com/?q={}", url_encode_query(t))
}

/// Sanitizes suggested download filename: strips directory traversals and path
/// separators, strips control chars and leading dots, fallbacks to "download" if empty.
pub(crate) fn sanitize_download_filename(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "download".to_string();
    }
    let raw_name = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);

    let mut filtered: String = raw_name
        .chars()
        .filter(|&c| !c.is_control() && c != '/' && c != '\\' && c != '\0')
        .collect();

    while filtered.starts_with('.') {
        filtered.remove(0);
    }
    let filtered = filtered.trim();

    if filtered.is_empty() {
        "download".to_string()
    } else {
        filtered.to_string()
    }
}

/// Phase 4.3: dark error page for crashes. Inline styles (no CSS file), flat
/// colors, system-ui, no emoji — per AGENTS.md.
pub(crate) fn error_page_html(reason: &str, url: &str) -> String {
    let escaped_reason = escape_html(reason);
    let escaped_url = escape_html(url);
    format!(
        "<!doctype html><meta charset=utf-8>\
<body style=\"background:#1e1e1e;color:#ddd;font-family:system-ui;\
display:grid;place-items:center;height:100vh;margin:0\">\
<div style=\"text-align:center\">\
<p style=\"font-size:15px\">{escaped_reason}</p>\
<p style=\"color:#777;font-size:12px\">{escaped_url}</p>\
<a href=\"#\" onclick=\"location.reload();return false\" style=\"color:#7aa2f7\">Reload</a>\
</div></body>"
    )
}

/// Phase 2.5 crash isolation: when a tab's web process dies (kill -9, OOM,
/// renderer bug), WebKit fires web-process-terminated on THAT view only.
/// Show an error page in-place so the UI stays alive and other tabs are
/// untouched. Reload = load_uri again on the same (now process-less) view,
/// which spawns a fresh web process.
fn attach_crash_handler(view: &webkit2gtk::WebView, url: &str, alive: &Rc<std::cell::Cell<bool>>) {
    let crash_url = url.to_string();
    let alive = Rc::clone(alive);
    view.connect_web_process_terminated(move |v, reason| {
        if !alive.get() {
            return; // intentional teardown (suspend/close), not a crash
        }
        eprintln!("[crash] web process terminated (reason {reason:?}) for {crash_url}");
        let page = error_page_html("Tab crash — the page process died", &crash_url);
        v.load_html(&page, Some(&crash_url));
    });
}

#[cfg(test)]
mod keymap_tests {
    use super::{map_key, KeyAction};
    use gtk::gdk::keys::constants as kc;
    use gtk::gdk::ModifierType as MT;

    // fns, not consts: bitflags .bits() is not const-evaluable here.
    fn ctrl() -> u32 {
        MT::CONTROL_MASK.bits()
    }
    fn alt() -> u32 {
        MT::MOD1_MASK.bits()
    }
    fn ctrl_shift() -> u32 {
        (MT::CONTROL_MASK | MT::SHIFT_MASK).bits()
    }

    #[test]
    fn ctrl_letters_map_to_actions() {
        assert_eq!(map_key(*kc::t, ctrl()), Some(KeyAction::NewTab));
        assert_eq!(map_key(*kc::w, ctrl()), Some(KeyAction::CloseTab));
        assert_eq!(map_key(*kc::l, ctrl()), Some(KeyAction::UrlBar));
    }

    #[test]
    fn ctrl_tab_cycles_forward_and_shift_backward() {
        assert_eq!(map_key(*kc::Tab, ctrl()), Some(KeyAction::Cycle(1)));
        assert_eq!(map_key(*kc::Tab, ctrl_shift()), Some(KeyAction::Cycle(-1)));
    }

    #[test]
    fn alt_digits_1_to_9_jump() {
        assert_eq!(map_key(*kc::_1, alt()), Some(KeyAction::Jump(1)));
        assert_eq!(map_key(*kc::_9, alt()), Some(KeyAction::Jump(9)));
        assert_eq!(map_key(*kc::_5, alt()), Some(KeyAction::Jump(5)));
    }

    #[test]
    fn escape_hides_url_bar_without_modifiers() {
        assert_eq!(map_key(*kc::Escape, 0), Some(KeyAction::HideUrlBar));
    }

    #[test]
    fn unbound_keys_are_none() {
        assert_eq!(map_key(*kc::a, 0), None);
        assert_eq!(map_key(*kc::_1, 0), None); // Alt required
        assert_eq!(map_key(*kc::_0, alt()), None); // only 1..=9
        assert_eq!(map_key(*kc::t, 0), None); // Ctrl required
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::{
        is_safe_snapshot_path, reindex_page_to_id, resolve_data_dir, resolve_download_dir,
    };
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
        // Loading (1) and focused (2) protected; only 3 evicted
        assert_eq!(evictions, vec![scheduler::Cmd::Suspend(3)]);
    }

    #[test]
    fn keep_alive_protection_busts_cap_when_all_pinned() {
        let metas = vec![
            TabMeta::new(1, TabState::Live, true, false, 100),
            TabMeta::new(2, TabState::Live, true, false, 200),
        ];
        let cfg = SchedCfg {
            suspend_after_ms: 90_000,
            max_live: 1,
        };
        let evictions = scheduler::decide_admission(&metas, None, &cfg);
        assert!(evictions.is_empty());
    }

    #[test]
    fn in_flight_duplicate_suspend_suppression() {
        let mut guard = InFlightGuard::new();
        assert!(guard.try_start_suspend(10).is_ok());
        assert!(guard.is_suspending(10));
        assert!(guard.try_start_suspend(10).is_err());
        guard.finish_suspend(10);
        assert!(!guard.is_suspending(10));
        assert!(guard.try_start_suspend(10).is_ok());
    }

    #[test]
    fn reindex_page_to_id_middle_close() {
        let mut map = std::collections::HashMap::new();
        map.insert(0, 10);
        map.insert(1, 20);
        map.insert(2, 30);
        reindex_page_to_id(&mut map, 1);
        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&0), Some(&10));
        assert_eq!(map.get(&1), Some(&30));
        assert_eq!(map.get(&2), None);
    }

    #[test]
    fn safe_snapshot_path_eligibility() {
        let snap_dir = std::path::Path::new("/tmp/mmb-snaps");
        let safe = snap_dir.join("42.png");
        assert!(is_safe_snapshot_path(snap_dir, 42, &safe));

        let wrong_id = snap_dir.join("43.png");
        assert!(!is_safe_snapshot_path(snap_dir, 42, &wrong_id));

        let etc = std::path::Path::new("/etc/passwd");
        assert!(!is_safe_snapshot_path(snap_dir, 42, etc));

        let traversal = snap_dir.join("../passwd");
        assert!(!is_safe_snapshot_path(snap_dir, 42, &traversal));
    }

    #[test]
    fn tampered_database_path_not_deleted() {
        let snap_dir = std::env::temp_dir().join(format!("mmb-snap-test-{}", std::process::id()));
        std::fs::create_dir_all(&snap_dir).unwrap();
        let sensitive = std::env::temp_dir().join("mmb-test-passwd.txt");
        std::fs::write(&sensitive, "secret").unwrap();

        let tampered = sensitive.clone();
        assert!(!is_safe_snapshot_path(&snap_dir, 1, &tampered));

        assert!(sensitive.exists());
        let content = std::fs::read_to_string(&sensitive).unwrap();
        assert_eq!(content, "secret");

        std::fs::remove_file(&sensitive).ok();
        std::fs::remove_dir_all(&snap_dir).ok();
    }

    #[test]
    fn missing_snapshot_file_handled_gracefully() {
        let snap_dir = std::env::temp_dir().join(format!("mmb-snap-test2-{}", std::process::id()));
        std::fs::create_dir_all(&snap_dir).unwrap();
        let target = snap_dir.join("99.png");
        if target.exists() {
            std::fs::remove_file(&target).unwrap();
        }
        assert!(is_safe_snapshot_path(&snap_dir, 99, &target));
        let res = std::fs::remove_file(&target);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err().kind(), std::io::ErrorKind::NotFound);
        std::fs::remove_dir_all(&snap_dir).ok();
    }

    #[test]
    fn fallback_permissions_mode_0700() {
        use std::os::unix::fs::PermissionsExt;
        let test_dir = std::env::temp_dir().join(format!("mmb-perm-test-{}", std::process::id()));
        use std::os::unix::fs::DirBuilderExt;
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&test_dir);
        let _ = std::fs::set_permissions(&test_dir, std::fs::Permissions::from_mode(0o700));

        let meta = std::fs::metadata(&test_dir).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o700);
        std::fs::remove_dir_all(&test_dir).ok();
    }

    #[test]
    fn download_dir_resolution_precedence() {
        let temp = std::env::temp_dir().join(format!("mmb-down-precedence-{}", std::process::id()));
        std::fs::create_dir_all(&temp).unwrap();
        let chosen = resolve_download_dir(Some(temp.to_str().unwrap()));
        assert_eq!(chosen, temp);
        std::fs::remove_dir_all(&temp).ok();
    }

    #[test]
    fn isolated_xdg_paths() {
        let dir = resolve_data_dir();
        assert!(dir.exists());
        assert!(dir.ends_with("mmbrowser"));
    }
}

#[cfg(test)]
mod sanitization_tests {
    use super::*;

    #[test]
    fn escape_html_sanitizes_xss() {
        let xss = "<script>alert('xss') & \"evil\"</script>";
        let escaped = escape_html(xss);
        assert_eq!(
            escaped,
            "&lt;script&gt;alert(&#39;xss&#39;) &amp; &quot;evil&quot;&lt;/script&gt;"
        );
    }

    #[test]
    fn error_page_html_escapes_xss_in_reason_and_url() {
        let page = error_page_html("<script>bad()</script>", "http://x.com?a=<1>&b=\"2\"");
        assert!(!page.contains("<script>bad()</script>"));
        assert!(page.contains("&lt;script&gt;bad()&lt;/script&gt;"));
        assert!(page.contains("&lt;1&gt;"));
        assert!(page.contains("&quot;2&quot;"));
    }

    #[test]
    fn url_normalization_rules() {
        assert_eq!(normalize_url_input(""), "");
        assert_eq!(normalize_url_input("   "), "");
        assert_eq!(normalize_url_input("about:blank"), "about:blank");
        assert_eq!(
            normalize_url_input("http://example.com"),
            "http://example.com"
        );
        assert_eq!(
            normalize_url_input("https://example.com/test"),
            "https://example.com/test"
        );
        assert_eq!(
            normalize_url_input("file:///etc/hosts"),
            "file:///etc/hosts"
        );
        assert_eq!(normalize_url_input("custom://scheme"), "custom://scheme");
        assert_eq!(normalize_url_input("example.com"), "https://example.com");
        assert_eq!(
            normalize_url_input("rust language"),
            "https://duckduckgo.com/?q=rust+language"
        );
        assert_eq!(
            normalize_url_input("c++ & rust"),
            "https://duckduckgo.com/?q=c%2B%2B+%26+rust"
        );
    }

    #[test]
    fn download_filename_sanitization_rules() {
        assert_eq!(sanitize_download_filename(""), "download");
        assert_eq!(sanitize_download_filename("   "), "download");
        assert_eq!(sanitize_download_filename("."), "download");
        assert_eq!(sanitize_download_filename(".."), "download");
        assert_eq!(sanitize_download_filename("../../etc/passwd"), "passwd");
        assert_eq!(
            sanitize_download_filename("..\\..\\windows\\system32"),
            "system32"
        );
        assert_eq!(
            sanitize_download_filename("/absolute/path/file.zip"),
            "file.zip"
        );
        assert_eq!(sanitize_download_filename(".hidden.txt"), "hidden.txt");
        assert_eq!(sanitize_download_filename("bad\0null.txt"), "badnull.txt");
        assert_eq!(
            sanitize_download_filename("line\nbreak.pdf"),
            "linebreak.pdf"
        );
        assert_eq!(
            sanitize_download_filename("clean_document-1.pdf"),
            "clean_document-1.pdf"
        );
    }
}
