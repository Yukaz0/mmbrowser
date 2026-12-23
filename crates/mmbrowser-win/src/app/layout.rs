// Where the shell and the current page sit in the window.
use super::*;

impl App {
    pub(super) fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
        self.window
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        self.layout();
    }

    pub(super) fn page_bounds(&self) -> Rect {
        match (self.fullscreen, self.sidebar) {
            (true, _) => bounds(&self.window, 0.0, 0.0),
            (_, true) => bounds(&self.window, SIDEBAR_W, TOOLBAR_H + self.notice()),
            (_, false) => bounds(&self.window, 0.0, TOOLBAR_H + self.notice()),
        }
    }

    pub(super) fn layout(&self) {
        let _ = self.shell.set_bounds(bounds(&self.window, 0.0, 0.0));
        if let Some(v) = self.active_view() {
            let mut at = self.page_bounds();
            if !self.fullscreen && self.room > 0.0 {
                // Moved, not resized: the page keeps its layout.
                let x = if self.sidebar { SIDEBAR_W } else { 0.0 };
                at.position =
                    LogicalPosition::new(x, TOOLBAR_H + self.room.max(self.notice())).into();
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
}
