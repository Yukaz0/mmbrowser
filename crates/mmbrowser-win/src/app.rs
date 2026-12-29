// The Windows browser window: tabs, sleep, session. Runs on one thread, driven by Ev.
use std::rc::Rc;
use std::time::{Duration, Instant};

use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Fullscreen, ResizeDirection, Theme, Window, WindowBuilder},
};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::System::{
    SystemInformation::GetLocalTime,
    Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess},
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW, PostMessageW, WM_CLOSE};
use windows::core::{HSTRING, w};
use wry::{MemoryUsageLevel, Rect, WebContext, WebView, WebViewExtWindows};

use crate::adblock::Blocklist;
use crate::scheduler::{Cmd, SchedCfg, TabMeta, TabState, decide, decide_admission};
use crate::shell::{Row, SIDEBAR_W, State, TOOLBAR_H, js_str, state_js};
use crate::view::{self, Ev, Proxy};
use crate::{config::Config, homepage, instance, procstat, sanitize, search, store::Store, update};

const HOME: &str = "about:home";
const TICK: Duration = Duration::from_secs(5);
/// Pinned sites shown in the sidebar; the new tab page lists all.
const SIDEBAR_PINS: usize = 6;

mod awake;
mod downloads;
mod ext_install;
pub mod extensions;
mod import;
mod layout;
mod library;
mod passwords;
mod popup;
mod settings;
mod sites;
mod tabs;
mod ui;

struct Tab {
    /// Below zero for a private tab, which is never written to the store.
    id: i64,
    url: String,
    title: String,
    /// The last address this tab wrote to the history.
    visited: String,
    /// None while asleep, and always for the new tab page (the shell draws that one).
    view: Option<WebView>,
    loading: bool,
    audio: bool,
    keep_alive: bool,
    /// Waiting for Ev::Scrolled; closed on the next tick if the page does not answer.
    going_to_sleep: bool,
    scroll_y: i64,
    focus_ms: i64,
    /// The tab whose page opened this one, and whether as a popup window with a size.
    opener: Option<(i64, bool)>,
}

impl Tab {
    fn is_home(&self) -> bool {
        self.url == HOME
    }

    fn is_private(&self) -> bool {
        self.id < 0
    }
}

struct App {
    // Views before the window: they are dropped in this order and live inside it.
    shell: WebView,
    tabs: Vec<Tab>,
    window: Window,
    ready: bool,
    ctx: WebContext,
    proxy: Proxy,
    store: Store,
    cfg: Config,
    ads: Rc<Blocklist>,
    active: i64,
    /// The id of the newest private tab; they count down from -1.
    last_private: i64,
    sidebar: bool,
    fullscreen: bool,
    maximized: bool,
    /// Settings or a list, showing in place of the current web page.
    page: Option<library::Page>,
    /// An extension is being downloaded or added; one at a time.
    installing: bool,
    /// Height of the open suggestion list. A web page covers the shell, so it moves down by this.
    room: f64,
    downloads: downloads::Downloads,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn fail(text: &str) -> ! {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("mmbrowser"), MB_ICONERROR) };
    std::process::exit(1);
}

pub fn run() {
    // Two copies would share one session database and each write its own tabs into it.
    let _one = unsafe { CreateMutexW(None, false, w!("Local\\mmbrowser")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let arg = std::env::args().nth(1).unwrap_or_default();
        if instance::forward(instance::CLASS, &arg) {
            return;
        }
        fail("mmbrowser is already running, but does not answer.");
    }
    if wry::webview_version().is_err() {
        fail(
            "mmbrowser needs the Microsoft Edge WebView2 Runtime.\n\nInstall it from https://developer.microsoft.com/microsoft-edge/webview2/ and start mmbrowser again.",
        );
    }
    let Some(dir) = dirs::data_local_dir().map(|d| d.join("mmbrowser")) else {
        fail("Windows did not give a local application data folder.");
    };
    let store = Store::open(&dir.join("state.db")).unwrap_or_else(|e| {
        fail(&format!(
            "Cannot open the session file in {}: {e}",
            dir.display()
        ))
    });

    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("mmbrowser")
        .with_window_classname(instance::CLASS)
        .with_theme(Some(Theme::Dark))
        // The toolbar is the title bar; the shadow keeps Windows' own resize edges and snapping.
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_window_icon(icon())
        .with_inner_size(LogicalSize::new(1200.0, 800.0))
        .with_min_inner_size(LogicalSize::new(560.0, 360.0))
        .build(&event_loop)
        .unwrap_or_else(|e| fail(&format!("Cannot open a window: {e}")));
    let cfg = Config::load();
    let filters = dir.join("filters");
    let ads = Blocklist::load(&filters, cfg.adblock);
    ads.refresh(filters, &proxy);
    let mut ctx = WebContext::new(Some(dir.join("webview2")));
    let shell = view::shell(&window, &mut ctx, bounds(&window, 0.0, 0.0), &proxy)
        .unwrap_or_else(|e| fail(&format!("WebView2 did not start: {e}")));

    let sidebar = store.kv_get("sidebar_visible").as_deref() != Some("0");
    let mut app = App {
        window,
        shell,
        ready: false,
        ctx,
        proxy,
        store,
        cfg,
        ads: Rc::new(ads),
        tabs: Vec::new(),
        active: 0,
        last_private: 0,
        sidebar,
        fullscreen: false,
        maximized: false,
        page: None,
        installing: false,
        room: 0.0,
        downloads: Default::default(),
    };
    app.restore_extensions();
    app.apply_passwords();
    app.restore();
    app.open_icons();
    let auto = app.store.kv_get(update::KEY);
    update::start(update::enabled(auto.as_deref()));
    let p = app.proxy.clone();
    instance::listen(HWND(app.window.hwnd() as _), move |arg| {
        let _ = p.send_event(Ev::Open(arg));
    });
    let mut open = Some(app);

    let mut next_tick = Instant::now() + TICK;
    event_loop.run(move |event, _, flow| {
        let Some(app) = &mut open else { return };
        match event {
            Event::UserEvent(e) => app.on(e),
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => app.resized(),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                // The engine can take seconds to stop; nobody has to watch that.
                app.window.set_visible(false);
                app.save();
                // Closes the views, then the window.
                open = None;
                // A normal exit was seen to hang in library cleanup (under Wine), and a process
                // left behind would block the next start. Everything is saved and closed here.
                let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
                return;
            }
            _ => {}
        }
        if Instant::now() >= next_tick {
            next_tick = Instant::now() + TICK;
            app.tick();
        }
        *flow = ControlFlow::WaitUntil(next_tick);
    });
}

/// The icon build-windows.sh linked into the exe; a build without it gets the default icon.
fn icon() -> Option<tao::window::Icon> {
    use tao::platform::windows::IconExtWindows;
    tao::window::Icon::from_resource(1, None).ok()
}

/// The window area right of `x` and below `y`.
fn bounds(w: &Window, x: f64, y: f64) -> Rect {
    let s = w.inner_size().to_logical::<f64>(w.scale_factor());
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LogicalSize::new((s.width - x).max(1.0), (s.height - y).max(1.0)).into(),
    }
}

impl App {
    fn restore(&mut self) {
        if let Err(e) = self.store.ensure_pinned_defaults() {
            eprintln!("[store] {e}");
        }
        for r in self.store.all().unwrap_or_default() {
            if r.url == HOME {
                let _ = self.store.delete(r.id);
                continue;
            }
            // Still marked live after a crash or a shutdown.
            if r.live {
                let _ = self
                    .store
                    .mark_suspended(r.id, r.scroll_y, None, now_ms(), None);
            }
            self.tabs.push(Tab {
                id: r.id,
                title: r
                    .title
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| r.url.clone()),
                visited: r.url.clone(),
                url: r.url,
                view: None,
                loading: false,
                audio: false,
                keep_alive: r.keep_alive,
                going_to_sleep: false,
                scroll_y: r.scroll_y,
                focus_ms: r.last_focus_ms,
                opener: None,
            });
        }
        let url = std::env::args().nth(1).map(|a| self.typed(&a));
        self.new_tab(url.as_deref().unwrap_or(HOME), true, false);
    }

    fn save(&mut self) {
        for t in self.tabs.iter().filter(|t| t.view.is_some()) {
            let _ = self
                .store
                .mark_suspended(t.id, t.scroll_y, Some(&t.title), now_ms(), None);
        }
        let _ = self.store.checkpoint();
        self.tabs.clear();
    }

    fn pos(&self, id: i64) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn tab(&mut self, id: i64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn active_view(&self) -> Option<&WebView> {
        self.tabs[self.pos(self.active)?].view.as_ref()
    }
}
