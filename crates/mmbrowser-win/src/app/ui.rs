// What the window reacts to and what it shows: events, commands, layout and the shell page.
use super::library::Page;
use super::*;

impl App {
    pub(super) fn on(&mut self, e: Ev) {
        match e {
            Ev::Shell(m) => {
                let (cmd, arg) = m.split_once('\n').unwrap_or((&m, ""));
                self.command(cmd, arg);
            }
            Ev::Url(id) => {
                let Some(t) = self.tab(id) else { return };
                let url = t
                    .view
                    .as_ref()
                    .and_then(|v| v.url().ok())
                    .unwrap_or_default();
                if url.is_empty() || url == "about:blank" {
                    return;
                }
                t.url.clone_from(&url);
                let _ = self.store.set_url(id, &url);
                self.record_visit(id);
            }
            Ev::Title(id, title) => {
                match self.tab(id) {
                    Some(t) if !title.is_empty() => t.title = title,
                    _ => return,
                }
                self.record_title(id);
            }
            Ev::Loading(id, on) => {
                let Some(t) = self.tab(id) else { return };
                t.loading = on;
                if let (false, y @ 1.., Some(v)) = (on, t.scroll_y, t.view.as_ref()) {
                    let _ = v.evaluate_script(&format!("scrollTo(0,{y})"));
                    t.scroll_y = 0;
                }
            }
            Ev::Audio(id, on) => match self.tab(id) {
                Some(t) => t.audio = on,
                None => return,
            },
            Ev::Fullscreen(id, on) => {
                if id == self.active {
                    self.set_fullscreen(on);
                }
                return;
            }
            Ev::EngineGone => {
                self.save();
                fail(
                    "The WebView2 web engine stopped working. Your tabs are saved; start mmbrowser again to go on.",
                );
            }
            Ev::Scrolled(id, y) => match self.tab(id) {
                // The user may have come back to the tab in the meantime.
                Some(t) if t.going_to_sleep => {
                    t.scroll_y = y;
                    self.sleep(id);
                }
                _ => return,
            },
        }
        self.push();
    }

    pub(super) fn command(&mut self, cmd: &str, arg: &str) {
        let id = arg.parse::<i64>().unwrap_or(0);
        match cmd {
            "ready" => {
                self.ready = true;
                self.show_home();
            }
            "go" => self.go(&self.typed(arg)),
            "search" => {
                let q = sanitize::url_encode_query(arg.trim());
                self.go(&search::search_url(&self.engine().1, &q));
            }
            "open" => self.new_tab(&self.typed(arg), false),
            "popup" => self.new_tab(arg, true),
            "newtab" => self.new_tab(HOME, true),
            "tab" => self.activate(id),
            "close" => self.close(id),
            // On a shell page these two leave it; the tab behind it is not touched.
            "back" | "closeactive" if self.page.is_some() => self.activate(self.active),
            "closeactive" => self.close(self.active),
            "next" => self.step(1),
            "prev" => self.step(self.tabs.len() - 1),
            "focusurl" => {
                let _ = self.shell.focus();
                self.js("focusUrl()");
            }
            "sidebar" => {
                self.sidebar = !self.sidebar;
                let _ = self
                    .store
                    .kv_set("sidebar_visible", if self.sidebar { "1" } else { "0" });
                self.layout();
            }
            "pin" => self.toggle_pin(),
            "askmenu" => self.js("menu()"),
            "menu" => self.menu(arg),
            "settings" => self.toggle_page(Page::Settings),
            "bookmarks" => self.toggle_page(Page::Bookmarks),
            "history" => self.toggle_page(Page::History),
            "bookmark" => self.toggle_bookmark(),
            "unbookmark" => self.remove_bookmark(arg),
            "find" => self.find(arg),
            "folder" => self.move_bookmark(arg),
            "forget" => self.forget(arg),
            "import" => self.import(arg),
            "hints" => self.hints(arg),
            "room" => self.make_room(arg),
            "clearhistory" => self.clear_history(),
            "set" => self.set(arg),
            "zoomin" | "zoomout" | "zoomreset" => self.zoom(cmd),
            "drag" => drop(self.window.drag_window()),
            "sizetop" => drop(self.window.drag_resize_window(ResizeDirection::North)),
            "minimize" => self.window.set_minimized(true),
            "maximize" => self.window.set_maximized(!self.window.is_maximized()),
            "quit" => unsafe {
                // The same way out as Alt+F4: the event loop saves the tabs first.
                let hwnd = HWND(self.window.hwnd() as _);
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            _ => {
                if let Some(v) = self.active_view() {
                    let _ = match cmd {
                        "back" => v.go_back(),
                        "forward" => v.go_forward(),
                        "reload" => v.reload(),
                        "print" => v.print(),
                        "downloads" => view::show_downloads(v),
                        "stop" => unsafe { v.webview().Stop() }.map_err(Into::into),
                        _ => Ok(()),
                    };
                }
            }
        }
    }

    pub(super) fn page_bounds(&self) -> Rect {
        match (self.fullscreen, self.sidebar) {
            (true, _) => bounds(&self.window, 0.0, 0.0),
            (_, true) => bounds(&self.window, SIDEBAR_W, TOOLBAR_H),
            (_, false) => bounds(&self.window, 0.0, TOOLBAR_H),
        }
    }

    pub(super) fn layout(&self) {
        let _ = self.shell.set_bounds(bounds(&self.window, 0.0, 0.0));
        if let Some(v) = self.active_view() {
            let mut at = self.page_bounds();
            if !self.fullscreen && self.room > 0.0 {
                // Moved, not resized: the page keeps its layout.
                let x = if self.sidebar { SIDEBAR_W } else { 0.0 };
                at.position = LogicalPosition::new(x, TOOLBAR_H + self.room).into();
            }
            let _ = v.set_bounds(at);
        }
    }

    pub(super) fn resized(&mut self) {
        self.layout();
        if self.maximized != self.window.is_maximized() {
            self.maximized = !self.maximized;
            self.push();
        }
    }

    pub(super) fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
        self.window
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        self.layout();
    }

    pub(super) fn js(&self, script: &str) {
        if self.ready {
            let _ = self.shell.evaluate_script(script);
        }
    }

    /// Draws Settings, or the new tab page when it is the current tab, and hides them otherwise.
    pub(super) fn show_home(&self) {
        if !self.ready {
            return;
        }
        self.js("settings(null);library(null)");
        if let Some(page) = self.page {
            return self.show_page(page);
        }
        if !self
            .pos(self.active)
            .is_some_and(|i| self.tabs[i].is_home())
        {
            return self.js("home(null)");
        }
        let asleep = |id| {
            self.tabs
                .iter()
                .any(|t| t.id == id && t.view.is_none() && !t.is_home())
        };
        let mut sleeping = self.store.all().unwrap_or_default();
        sleeping.retain(|r| asleep(r.id));
        let pins = self.store.pinned_list().unwrap_or_default();
        let in_sidebar = if self.sidebar { SIDEBAR_PINS } else { 0 };
        let (engine_name, engine_template) = self.engine();
        let t = unsafe { GetLocalTime() };
        let html = homepage::render(&homepage::Home {
            pinned: &pins[in_sidebar.min(pins.len())..],
            sleeping: &sleeping,
            awake: self.tabs.len() - sleeping.len(),
            ram_mb: view::memory_mb(&self.shell),
            now_ms: now_ms(),
            clock: &format!("{:02}:{:02}", t.wHour, t.wMinute),
            suspend_after_secs: self.cfg.suspend_after_secs,
            engine_name: &engine_name,
            engine_template: &engine_template,
        });
        let _ = self.shell.focus();
        self.js(&format!("home({})", js_str(&html)));
    }

    pub(super) fn push(&self) {
        let Some(i) = self.pos(self.active) else {
            return;
        };
        let t = &self.tabs[i];
        let can = |f: fn(&WebView) -> wry::Result<bool>| {
            t.view.as_ref().is_some_and(|v| f(v).unwrap_or(false))
        };
        let pins = self.store.pinned_list().unwrap_or_default();
        self.js(&state_js(&State {
            tabs: self
                .tabs
                .iter()
                .map(|t| Row {
                    id: t.id,
                    title: &t.title,
                    asleep: t.view.is_none() && !t.is_home(),
                    audio: t.audio,
                })
                .collect(),
            pins: pins
                .iter()
                .take(SIDEBAR_PINS)
                .map(|p| (p.url.as_str(), p.label.as_str()))
                .collect(),
            active: t.id,
            url: if t.is_home() { "" } else { &t.url },
            loading: t.loading,
            back: can(WebView::can_go_back),
            forward: can(WebView::can_go_forward),
            sidebar: self.sidebar,
            maximized: self.maximized,
            pinned: pins.iter().any(|p| p.url == t.url),
            saved: self.store.bookmark_exists(&t.url),
        }));
        self.window.set_title(&format!("{} - mmbrowser", t.title));
    }
}
