use gtk::gdk::ModifierType as MT;
use gtk::gdk::keys::constants as kc;

/// Phase 4.1 (extended 4.5): an action produced by the keymap. The toplevel
/// key-press handler and the --lab-keys driver both execute these via
/// App::handle_key_action.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum KeyAction {
    NewTab,
    NewPrivateTab,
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
    /// 5.0: toggle the burger menu popover.
    BurgerMenu,
    /// 5.0: toggle keep-alive (pin) state on the focused tab.
    PinTab,
    /// 6.0: show/hide the vertical tab sidebar.
    ToggleSidebar,
    ToggleSplit,
    FindInPage,
    ReopenClosedTab,
    ToggleBookmark,
    ShowHistory,
    ShowDownloads,
    ShowPasswords,
    ToggleFullscreen,
    ToggleDevTools,
    /// 9.3: open the GTK print dialog (also Print to File = PDF).
    Print,
    /// 9.4: open the Settings dialog.
    ShowSettings,
    /// 9.10: search open tabs across workspaces.
    SearchTabs,
    /// 9.13: show the page source of the focused tab in a new tab.
    ViewSource,
    /// 9.14: toggle reader mode on the focused tab (Ctrl+Alt+R).
    Reader,
    /// 10.22: open the Task Manager (Shift+Esc).
    TaskManager,
}

pub(crate) const ZOOM_STEPS: [f64; 9] = [0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.1, 1.25, 1.5];
pub(crate) const ZOOM_DEFAULT: usize = 5;

pub(crate) fn map_key(keyval: u32, state: u32) -> Option<KeyAction> {
    let m = MT::from_bits_truncate(state);
    if m.contains(MT::CONTROL_MASK) {
        let shift = m.contains(MT::SHIFT_MASK);
        if m.contains(MT::MOD1_MASK) && (keyval == *kc::r || keyval == *kc::R) {
            return Some(KeyAction::Reader);
        }
        if shift && (keyval == *kc::T || keyval == *kc::t) {
            return Some(KeyAction::ReopenClosedTab);
        }
        if shift && (keyval == *kc::N || keyval == *kc::n) {
            return Some(KeyAction::NewPrivateTab);
        }
        if shift && (keyval == *kc::A || keyval == *kc::a) {
            return Some(KeyAction::SearchTabs);
        }
        if shift && (keyval == *kc::I || keyval == *kc::i) {
            return Some(KeyAction::ToggleDevTools);
        }
        if keyval == *kc::t {
            return Some(KeyAction::NewTab);
        }
        if keyval == *kc::w {
            return Some(KeyAction::CloseTab);
        }
        if keyval == *kc::l {
            return Some(KeyAction::UrlBar);
        }
        if keyval == *kc::r {
            return Some(KeyAction::Reload);
        }
        if keyval == *kc::b {
            return Some(KeyAction::ToggleSidebar);
        }
        if keyval == *kc::f {
            return Some(KeyAction::FindInPage);
        }
        if keyval == *kc::d {
            return Some(KeyAction::ToggleBookmark);
        }
        if keyval == *kc::h {
            return Some(KeyAction::ShowHistory);
        }
        if keyval == *kc::j {
            return Some(KeyAction::ShowDownloads);
        }
        if keyval == *kc::p {
            return Some(KeyAction::Print);
        }
        if keyval == *kc::u {
            return Some(KeyAction::ViewSource);
        }
        if keyval == *kc::comma {
            return Some(KeyAction::ShowSettings);
        }
        // GTK reports Shift+Tab as ISO_Left_Tab.
        if keyval == *kc::Tab || keyval == *kc::ISO_Left_Tab {
            return Some(KeyAction::Cycle(if shift { -1 } else { 1 }));
        }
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
        if keyval == *kc::Left {
            return Some(KeyAction::Back);
        }
        if keyval == *kc::Right {
            return Some(KeyAction::Forward);
        }
        if keyval == *kc::m {
            return Some(KeyAction::BurgerMenu);
        }
        if keyval == *kc::p {
            return Some(KeyAction::PinTab);
        }
        if keyval == *kc::b {
            return Some(KeyAction::ToggleSidebar);
        }
        if keyval == *kc::s {
            return Some(KeyAction::ToggleSplit);
        }
        if keyval == *kc::k {
            return Some(KeyAction::ShowPasswords);
        }
    }
    if keyval == *kc::F5 {
        return Some(KeyAction::Reload);
    }
    if keyval == *kc::F11 {
        return Some(KeyAction::ToggleFullscreen);
    }
    if keyval == *kc::F12 {
        return Some(KeyAction::ToggleDevTools);
    }
    if keyval == *kc::Escape {
        return Some(if m.contains(MT::SHIFT_MASK) {
            KeyAction::TaskManager
        } else {
            KeyAction::HideUrlBar
        });
    }
    None
}

#[cfg(test)]
mod keymap_tests {
    use super::{KeyAction, map_key};
    use gtk::gdk::ModifierType as MT;
    use gtk::gdk::keys::constants as kc;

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
        assert_eq!(map_key(*kc::r, ctrl()), Some(KeyAction::Reload));
        assert_eq!(map_key(*kc::b, ctrl()), Some(KeyAction::ToggleSidebar));
        assert_eq!(map_key(*kc::f, ctrl()), Some(KeyAction::FindInPage));
        assert_eq!(map_key(*kc::d, ctrl()), Some(KeyAction::ToggleBookmark));
        assert_eq!(map_key(*kc::h, ctrl()), Some(KeyAction::ShowHistory));
        assert_eq!(map_key(*kc::j, ctrl()), Some(KeyAction::ShowDownloads));
        assert_eq!(map_key(*kc::p, ctrl()), Some(KeyAction::Print));
        assert_eq!(map_key(*kc::comma, ctrl()), Some(KeyAction::ShowSettings));
    }

    #[test]
    fn phase8_shift_and_function_keys() {
        assert_eq!(
            map_key(*kc::T, ctrl_shift()),
            Some(KeyAction::ReopenClosedTab)
        );
        assert_eq!(
            map_key(*kc::I, ctrl_shift()),
            Some(KeyAction::ToggleDevTools)
        );
        assert_eq!(map_key(*kc::A, ctrl_shift()), Some(KeyAction::SearchTabs));
        assert_eq!(map_key(*kc::F11, 0), Some(KeyAction::ToggleFullscreen));
        assert_eq!(map_key(*kc::F12, 0), Some(KeyAction::ToggleDevTools));
        assert_eq!(map_key(*kc::k, alt()), Some(KeyAction::ShowPasswords));
    }

    #[test]
    fn alt_letters_map_to_actions() {
        assert_eq!(map_key(*kc::m, alt()), Some(KeyAction::BurgerMenu));
        assert_eq!(map_key(*kc::b, alt()), Some(KeyAction::ToggleSidebar));
        assert_eq!(map_key(*kc::p, alt()), Some(KeyAction::PinTab));
        assert_eq!(map_key(*kc::s, alt()), Some(KeyAction::ToggleSplit));
    }

    #[test]
    fn ctrl_tab_cycles_forward_and_shift_backward() {
        assert_eq!(map_key(*kc::Tab, ctrl()), Some(KeyAction::Cycle(1)));
        assert_eq!(
            map_key(*kc::ISO_Left_Tab, ctrl_shift()),
            Some(KeyAction::Cycle(-1))
        );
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
    fn shift_escape_opens_task_manager() {
        assert_eq!(
            map_key(*kc::Escape, MT::SHIFT_MASK.bits()),
            Some(KeyAction::TaskManager)
        );
    }

    #[test]
    fn unbound_keys_are_none() {
        assert_eq!(map_key(*kc::a, 0), None);
        assert_eq!(map_key(*kc::_1, 0), None);
        assert_eq!(map_key(*kc::_0, alt()), None);
        assert_eq!(map_key(*kc::t, 0), None);
    }
}
