use std::rc::Rc;

use gtk::prelude::*;
use webkit2gtk::{WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::menu_icons::{icon_widget, Icon};
use crate::sidebar::{fire, Cb};

pub(crate) const CLASS: &str = "tab-mute";

pub(crate) fn should_show(playing_audio: bool, muted: bool) -> bool {
    playing_audio || muted
}

pub(crate) fn mute_button(on_mute: &Cb<i64>, id: i64) -> gtk::Button {
    let btn = gtk::Button::new();
    btn.style_context().add_class(CLASS);
    btn.set_image(Some(&icon_widget(Icon::Volume)));
    btn.set_relief(gtk::ReliefStyle::None);
    btn.set_focus_on_click(false);
    btn.set_tooltip_text(Some("Mute tab"));
    btn.set_no_show_all(true);
    btn.hide();
    let cb = on_mute.clone();
    btn.connect_clicked(move |_| fire(&cb, id));
    btn
}

pub(crate) fn sync(btn: &gtk::Button, playing_audio: bool, muted: bool) {
    let icon = if muted { Icon::Muted } else { Icon::Volume };
    btn.set_image(Some(&icon_widget(icon)));
    btn.set_tooltip_text(Some(if muted { "Unmute tab" } else { "Mute tab" }));
    if should_show(playing_audio, muted) {
        btn.show();
    } else {
        btn.hide();
    }
}

pub(crate) fn clear(btn: &gtk::Button) {
    btn.hide();
}

pub(crate) fn wire_view(view: &WebView, btn: &gtk::Button) {
    sync(btn, view.is_playing_audio(), view.is_muted());
    let b1 = btn.clone();
    view.connect_is_playing_audio_notify(move |v| {
        sync(&b1, v.is_playing_audio(), v.is_muted());
    });
    let b2 = btn.clone();
    view.connect_is_muted_notify(move |v| {
        sync(&b2, v.is_playing_audio(), v.is_muted());
    });
}

pub(crate) fn toggle(app: &BrowserApp, id: i64) -> Option<bool> {
    let view = app.tabs.borrow().get(&id).and_then(|t| t.view.clone())?;
    let next = !view.is_muted();
    view.set_is_muted(next);
    Some(next)
}

pub(crate) fn wire(app: &Rc<BrowserApp>) {
    let me = Rc::clone(app);
    *app.sidebar.on_mute.borrow_mut() = Some(Rc::new(move |id| {
        toggle(&me, id);
    }));
}

#[cfg(test)]
mod tests {
    use super::should_show;

    #[test]
    fn indicator_visible_when_audible_or_muted() {
        assert!(!should_show(false, false));
        assert!(should_show(true, false));
        assert!(should_show(false, true));
        assert!(should_show(true, true));
    }
}
