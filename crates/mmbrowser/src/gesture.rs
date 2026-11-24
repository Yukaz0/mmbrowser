// Two-finger horizontal touchpad swipe: back / forward.
//
// GTK3 delivers touchpad two-finger scrolls as smooth scroll events; deltas are summed
// until the stop event, then a mostly-horizontal swipe past the threshold navigates.
// shortcut: no check whether the page itself scrolls sideways, so a wide table can
// trigger back; upgrade by asking the page (JS scrollWidth) before navigating.

use gtk::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

use crate::app::BrowserApp;
use crate::keymap::KeyAction;

const THRESHOLD: f64 = 120.0;

/// `Some(action)` when a finished swipe summing to (dx, dy) should navigate.
pub(crate) fn swipe_action(dx: f64, dy: f64) -> Option<KeyAction> {
    if dx.abs() < THRESHOLD || dx.abs() < dy.abs() * 2.0 {
        return None;
    }
    Some(if dx < 0.0 {
        KeyAction::Back
    } else {
        KeyAction::Forward
    })
}

pub(crate) fn wire_swipe(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView) {
    let acc = Rc::new(Cell::new((0.0_f64, 0.0_f64)));
    let me = Rc::clone(app);
    view.connect_scroll_event(move |_, ev| {
        if ev.is_stop() {
            let (dx, dy) = acc.replace((0.0, 0.0));
            if let Some(action) = swipe_action(dx, dy) {
                me.handle_key_action(action);
            }
        } else if let Some((dx, dy)) = ev.scroll_deltas() {
            let (ax, ay) = acc.get();
            acc.set((ax + dx * 30.0, ay + dy * 30.0));
        }
        gtk::glib::Propagation::Proceed
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_needs_distance_and_horizontal_bias() {
        assert!(swipe_action(-200.0, 10.0).is_some());
        assert!(matches!(swipe_action(-200.0, 10.0), Some(KeyAction::Back)));
        assert!(matches!(
            swipe_action(200.0, 10.0),
            Some(KeyAction::Forward)
        ));
        assert!(swipe_action(-50.0, 0.0).is_none());
        assert!(swipe_action(-200.0, 150.0).is_none());
    }
}
