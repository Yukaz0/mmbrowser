// Tab life: open, show, sleep, wake, close. The policy itself is the shared scheduler.rs.
use super::*;
use crate::view::Show;

/// What a tab is called until its page has a title.
fn first_title(id: i64, url: &str) -> String {
    match (url == HOME, id < 0) {
        (true, true) => "New Private Tab".into(),
        (true, false) => "New Tab".into(),
        _ => url.to_string(),
    }
}

impl App {
    pub(super) fn go(&mut self, url: &str) {
        let Some(i) = self.pos(self.active) else {
            return;
        };
        let url = if url == "about:blank" || sanitize::is_home_uri(url) {
            HOME
        } else {
            url
        };
        let id = self.active;
        let _ = self.store.set_url(id, url);
        let t = &mut self.tabs[i];
        t.url = url.to_string();
        t.scroll_y = 0;
        t.title = first_title(id, url);
        if url == HOME {
            t.view = None;
            (t.loading, t.audio) = (false, false);
        } else if let Some(v) = &t.view
            && let Err(e) = v.load_url(url)
        {
            eprintln!("[load] {url}: {e}");
        }
        self.activate(id);
    }

    pub(super) fn new_tab(&mut self, url: &str, focus: bool, private: bool) {
        let Some(id) = self.add_tab(url, None, private) else {
            return;
        };
        if focus {
            self.activate(id);
        } else {
            self.wake(id);
        }
    }

    pub(super) fn add_tab(
        &mut self,
        url: &str,
        opener: Option<(i64, bool)>,
        private: bool,
    ) -> Option<i64> {
        let id = if private {
            self.last_private -= 1;
            self.last_private
        } else {
            self.store
                .insert(url, now_ms())
                .map_err(|e| eprintln!("[store] {e}"))
                .ok()?
        };
        self.tabs.push(Tab {
            id,
            title: first_title(id, url),
            url: url.to_string(),
            visited: String::new(),
            view: None,
            loading: false,
            audio: false,
            keep_alive: false,
            going_to_sleep: false,
            scroll_y: 0,
            focus_ms: now_ms(),
            opener,
        });
        Some(id)
    }

    pub(super) fn activate(&mut self, id: i64) {
        if self.pos(id).is_none() {
            return;
        }
        if self.fullscreen {
            self.set_fullscreen(false);
        }
        self.page = None;
        self.room = 0.0;
        let old = std::mem::replace(&mut self.active, id);
        for touched in [old, id] {
            let _ = self.store.touch_focus(touched, now_ms());
            if let Some(t) = self.tab(touched) {
                t.focus_ms = now_ms();
            }
        }
        if old != id
            && let Some(v) = self.tab(old).and_then(|t| t.view.as_ref())
        {
            let _ = v.set_visible(false);
            let _ = v.set_memory_usage_level(MemoryUsageLevel::Low);
        }
        self.wake(id);
        self.layout();
        if let Some(t) = self.tab(id) {
            t.going_to_sleep = false;
            if let Some(v) = &t.view {
                let _ = v.set_memory_usage_level(MemoryUsageLevel::Normal);
                let _ = v.set_visible(true);
                let _ = v.focus();
            }
        }
        self.show_home();
        self.push();
    }

    /// Gives a sleeping tab its view back. Does nothing for the new tab page.
    pub(super) fn wake(&mut self, id: i64) {
        let Some(i) = self.pos(id) else { return };
        if self.tabs[i].view.is_some() || self.tabs[i].is_home() {
            return;
        }
        self.make_way(id);
        let (url, at) = (self.tabs[i].url.clone(), self.page_bounds());
        let made = view::tab(
            &self.window,
            &mut self.ctx,
            at,
            &self.proxy,
            id,
            Show::Url(&url),
            &self.ads,
        );
        self.show_view(id, made);
    }

    /// Puts other tabs to sleep when this one would be one too many.
    pub(super) fn make_way(&mut self, id: i64) {
        for c in decide_admission(&self.metas(), Some(id), &self.sched(false)) {
            self.start_sleep(c);
        }
    }

    pub(super) fn show_view(&mut self, id: i64, made: wry::Result<WebView>) {
        let Some(i) = self.pos(id) else { return };
        match made {
            Ok(v) => {
                if id != self.active {
                    let _ = v.set_visible(false);
                }
                self.tabs[i].view = Some(v);
                self.tabs[i].loading = true;
                let _ = self.store.mark_live(id, now_ms());
            }
            Err(e) => self.tabs[i].title = format!("Cannot open: {e}"),
        }
    }

    pub(super) fn close(&mut self, id: i64) {
        let Some(i) = self.pos(id) else { return };
        let opener = self.tabs.remove(i).opener.map(|(o, _)| o);
        let _ = self.store.close(id);
        if self.tabs.is_empty() {
            self.new_tab(HOME, true, false);
        } else if let Some(o) = opener.filter(|o| id == self.active && self.pos(*o).is_some()) {
            self.activate(o);
        } else if id == self.active {
            self.activate(self.tabs[i.min(self.tabs.len() - 1)].id);
        }
    }

    pub(super) fn step(&mut self, by: usize) {
        if let Some(i) = self.pos(self.active) {
            self.activate(self.tabs[(i + by) % self.tabs.len()].id);
        }
    }

    pub(super) fn toggle_pin(&mut self) {
        let Some(i) = self.pos(self.active) else {
            return;
        };
        let (url, title) = (self.tabs[i].url.clone(), self.tabs[i].title.clone());
        let pins = self.store.pinned_list().unwrap_or_default();
        // A page that cannot be pinned (about:, file:) is refused by the store.
        let _ = match pins.iter().find(|p| p.url == url) {
            Some(p) => self.store.pin_remove(p.id),
            None => self.store.pin_add(&url, &title).map(|_| ()),
        };
    }

    pub(super) fn sched(&self, aggressive: bool) -> SchedCfg {
        SchedCfg {
            suspend_after_ms: self.cfg.suspend_after_secs * 1000,
            max_live: self.cfg.max_live_tabs,
            aggressive,
        }
    }

    pub(super) fn metas(&self) -> Vec<TabMeta> {
        let (in_use, awake) = (self.tabs_in_use(), self.awake_sites());
        self.tabs
            .iter()
            .filter(|t| !t.is_home())
            .map(|t| {
                let state = match (&t.view, t.going_to_sleep, t.loading) {
                    (None, ..) => TabState::Sus,
                    (_, true, _) => TabState::Suspending,
                    (_, _, true) => TabState::Loading,
                    _ => TabState::Live,
                };
                TabMeta::new(
                    t.id,
                    state,
                    // The engine forgets private cookies with the last private view, so a
                    // private tab that went to sleep would come back signed out.
                    t.keep_alive
                        || t.is_private()
                        || in_use.contains(&t.id)
                        || awake::covers(&awake, &t.url),
                    t.id == self.active,
                    t.focus_ms,
                    t.audio,
                )
            })
            .collect()
    }

    pub(super) fn tick(&mut self) {
        let stuck: Vec<i64> = self
            .tabs
            .iter()
            .filter(|t| t.going_to_sleep)
            .map(|t| t.id)
            .collect();
        for id in &stuck {
            self.sleep(*id);
        }
        let low = procstat::under_pressure(self.cfg.mem_backpressure_threshold_kb());
        for c in decide(&self.metas(), now_ms(), &self.sched(low)) {
            self.start_sleep(c);
        }
        if !stuck.is_empty() {
            self.push();
        }
    }

    /// Asks the page where it is scrolled to; the answer (Ev::Scrolled) puts it to sleep.
    pub(super) fn start_sleep(&mut self, cmd: Cmd) {
        let Cmd::Suspend(id) = cmd else { return };
        let p = self.proxy.clone();
        if let Some(t) = self.tab(id) {
            t.going_to_sleep = true;
            if let Some(v) = &t.view {
                let _ = v.evaluate_script_with_callback("Math.round(scrollY)", move |y| {
                    let _ = p.send_event(Ev::Scrolled(id, y.parse().unwrap_or(0)));
                });
            }
        }
    }

    pub(super) fn sleep(&mut self, id: i64) {
        let Some(i) = self.pos(id) else { return };
        let t = &mut self.tabs[i];
        t.view = None;
        (t.going_to_sleep, t.loading, t.audio) = (false, false, false);
        let _ = self
            .store
            .mark_suspended(id, t.scroll_y, Some(&t.title), now_ms(), None);
    }
}
