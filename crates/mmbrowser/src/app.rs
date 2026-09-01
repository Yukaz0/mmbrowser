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
use webkit2gtk::{gio, glib, LoadEvent, SnapshotRegion, SnapshotOptions, WebViewExt};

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

#[derive(Clone, Copy, PartialEq)]
enum PageShown {
    Live,
    Sus,
}

#[derive(Clone)]
struct Tab {
    url: String,
    stack: gtk::Stack,
    view: Option<webkit2gtk::WebView>,
    label: gtk::Label,
    shown: PageShown,
    /// False once WE destroy the view (suspend/close) — stops the crash
    /// handler from painting an error page during an intentional teardown.
    alive: Rc<std::cell::Cell<bool>>,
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
}

impl BrowserApp {
    pub fn new(cfg: scheduler::SchedCfg, snap_dir: PathBuf) -> Result<Rc<Self>, StoreError> {
        let db_path = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("mmbrowser")
            .join("state.db");
        let store = Store::open(&db_path)?;
        std::fs::create_dir_all(&snap_dir)?;

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title("mmbrowser");
        window.set_default_size(1100, 720);

        let notebook = gtk::Notebook::new();
        notebook.set_scrollable(true);
        window.add(&notebook);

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
        });
        // Phase 3.1: restore BEFORE connect_signals — appending pages fires
        // switch_page(-1 -> 0), and with signals live that would resume tab 1
        // at startup. Acceptance: restored tabs are NEVER auto-live.
        let restored = app.restore_tabs();
        if restored > 0 {
            println!("[app] restored {restored} tabs as suspended snapshots");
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
            let snap = row
                .snapshot_path
                .map(PathBuf::from)
                .unwrap_or_default();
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
                    shown: PageShown::Sus,
                    alive: Rc::new(std::cell::Cell::new(false)),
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

    pub fn default_snap_dir() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("mmbrowser")
            .join("snapshots")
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

    /// Run JS in a live tab and print the JSON result tagged `tag` (or
    /// TIMEOUT). Used by the lab to set/read scrollY across suspend/resume.
    pub async fn eval_probe(&self, id: i64, js: &str, tag: &str) {
        let view = self.tabs.borrow().get(&id).and_then(|t| t.view.clone());
        let Some(view) = view else {
            println!("[lab] {tag}: NO LIVE VIEW for tab {id}");
            return;
        };
        let fut = view.evaluate_javascript_future(js, None, None);
        match with_timeout(fut, Duration::from_secs(3)).await {
            Some(Ok(v)) => println!("[lab] {tag}: {}", v.to_str()),
            _ => println!("[lab] {tag}: TIMEOUT/ERR"),
        }
    }

    fn connect_signals(self: &Rc<Self>) {
        let nb = self.notebook.clone();
        let me = Rc::clone(self);
        nb.connect_switch_page(move |_, _, page_num| {
            if let Some(&id) = me.page_to_id.borrow().get(&page_num) {
                *me.focused.borrow_mut() = Some(id);
                let now = now_ms();
                me.store.borrow_mut().touch_focus(id, now).ok();
                // UX rule: the tab you are looking at is never a dead
                // thumbnail — switching to a suspended tab resumes it (§3).
                // Gated until after startup: GTK auto-selects page 0 during
                // show_all, which must NOT count as a user click (3.1).
                if me.resume_armed.get()
                    && me.tabs.borrow().get(&id).is_some_and(|t| t.shown == PageShown::Sus)
                {
                    let me2 = Rc::clone(&me);
                    glib::MainContext::default().spawn_local(async move {
                        me2.resume(id).await;
                    });
                }
            }
        });

        let me = Rc::clone(self);
        glib::timeout_add_local(Duration::from_secs(5), move || {
            me.tick();
            glib::ControlFlow::Continue
        });

        let me = Rc::clone(self);
        self.window.connect_key_press_event(move |_, ev| {
            let ctrl = ev.state().contains(gtk::gdk::ModifierType::CONTROL_MASK);
            if ctrl {
                match ev.keyval() {
                    gtk::gdk::keys::constants::w => {
                        if let Some(id) = *me.focused.borrow() {
                            me.close_tab(id);
                        }
                        return glib::Propagation::Stop;
                    }
                    gtk::gdk::keys::constants::t => {
                        me.open_tab("about:blank");
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            glib::Propagation::Proceed
        });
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

    pub fn open_tab(&self, url: &str) -> i64 {
        let now = now_ms();
        let id = self.store.borrow_mut().insert(url, now).expect("insert tab");

        let view = webkit2gtk::WebView::new();
        view.load_uri(url);
        let label = gtk::Label::new(Some("loading"));
        let alive = Rc::new(std::cell::Cell::new(true));
        attach_crash_handler(&view, url, &alive);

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
        self.page_to_id.borrow_mut().insert(page_num, id);
        self.tabs.borrow_mut().insert(
            id,
            Tab {
                url: url.to_string(),
                stack,
                view: Some(view),
                label,
                shown: PageShown::Live,
                alive,
            },
        );
        self.notebook.set_current_page(Some(page_num));
        id
    }

    fn tick(self: &Rc<Self>) {
        let now = now_ms();
        let metas: Vec<scheduler::TabMeta> = self
            .tabs
            .borrow()
            .iter()
            .filter(|(_, t)| t.shown == PageShown::Live)
            .map(|(id, _)| {
                let last = self
                    .store
                    .borrow()
                    .get(*id)
                    .map(|r| r.last_focus_ms)
                    .unwrap_or(0);
                scheduler::TabMeta {
                    id: *id,
                    live: true,
                    keep_alive: false,
                    focused: Some(*id) == *self.focused.borrow(),
                    last_focus_ms: last,
                }
            })
            .collect();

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
        let Some(view) = self.tabs.borrow().get(&id).and_then(|t| t.view.clone()) else {
            return;
        };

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
        let (stack, label, url_disp, alive) = {
            let tabs = self.tabs.borrow();
            let t = tabs.get(&id).unwrap();
            (t.stack.clone(), t.label.clone(), t.url_display(), t.alive.clone())
        };
        label.set_text(&format!("~{url_disp}"));

        let sus = snapshot_pane(&snap_path);
        stack.add_named(&sus, "sus");
        stack.set_visible_child_name("sus");

        // Safe: view no longer in the widget tree (stack shows "sus"), we hold
        // the only ref — same pattern spike.rs proved terminates the process.
        alive.set(false); // our teardown, not a crash -> no error page
        unsafe { view.destroy() };
        if let Some(t) = self.tabs.borrow_mut().get_mut(&id) {
            t.view = None;
            t.shown = PageShown::Sus;
        }

        let (n, web_rss, web_pss) = procstat::web_processes();
        println!(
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
                Some(t) if t.shown == PageShown::Sus => {}
                _ => return,
            }
        }
        let (stack, label, url) = {
            let tabs = self.tabs.borrow();
            let t = tabs.get(&id).unwrap();
            (t.stack.clone(), t.label.clone(), t.url.clone())
        };

        let row = self.store.borrow().get(id).ok();
        let scroll_y = row.map(|r| r.scroll_y).unwrap_or(0);

        let view = webkit2gtk::WebView::new();
        let alive = Rc::new(std::cell::Cell::new(true));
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
        {
            let v = view.clone();
            // FINISHED, not COMMITTED: at COMMITTED a big cold page (e.g.
            // Wikipedia) is still growing, so scrollTo(1500) clamps to the
            // current height (measured: 577). At FINISHED subresources are
            // in and the document has its full height.
            view.connect_load_changed(move |_, ev| {
                if ev == LoadEvent::Finished && !has_fragment && scroll_y > 0 {
                    let js = format!("window.scrollTo(0, {scroll_y})");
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
                t.shown = PageShown::Live;
                t.alive = alive;
            }
        }
        label.set_text("loading");
        println!("[resume] tab {id} resumed (scroll_y={scroll_y}, fragment={has_fragment})");
    }

    pub fn close_tab(&self, id: i64) {
        let Some(tab) = self.tabs.borrow_mut().remove(&id) else {
            return;
        };
        if let Some((&page, _)) = self
            .page_to_id
            .borrow()
            .iter()
            .find(|(_, v)| **v == id)
        {
            let pos = self.notebook.page_num(&tab.stack).unwrap();
            self.notebook.remove_page(Some(pos));
            self.page_to_id.borrow_mut().remove(&page);
        }
        if let Some(view) = &tab.view {
            tab.alive.set(false); // intentional close, not a crash
            unsafe { view.destroy() };
        }
        self.store.borrow_mut().close(id).ok();
        if *self.focused.borrow() == Some(id) {
            *self.focused.borrow_mut() = None;
        }
    }
}

impl Tab {
    fn url_display(&self) -> String {
        row_url_display(&self.url)
    }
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

/// Phase 2.5 crash isolation: when a tab's web process dies (kill -9, OOM,
/// renderer bug), WebKit fires web-process-terminated on THAT view only.
/// Show an error page in-place so the UI stays alive and other tabs are
/// untouched. Reload = load_uri again on the same (now process-less) view,
/// which spawns a fresh web process.
fn attach_crash_handler(
    view: &webkit2gtk::WebView,
    url: &str,
    alive: &Rc<std::cell::Cell<bool>>,
) {
    let crash_url = url.to_string();
    let alive = Rc::clone(alive);
    view.connect_web_process_terminated(move |v, reason| {
        if !alive.get() {
            return; // intentional teardown (suspend/close), not a crash
        }
        eprintln!("[crash] web process terminated (reason {reason:?}) for {crash_url}");
        let page = format!(
            "<!doctype html><meta charset=utf-8><body style=\"background:#1e1e1e;\
             color:#ddd;font-family:system-ui;display:grid;place-items:center;\
             height:100vh;margin:0\"><div style=\"text-align:center\">\
             <p style=\"font-size:15px\">Tab crash — the page process died ({crash_url}).</p>\
             <a href=\"#\" onclick=\"location.reload();return false\" \
             style=\"color:#7aa2f7\">Reload</a></div></body>"
        );
        v.load_html(&page, Some(&crash_url));
    });
}
