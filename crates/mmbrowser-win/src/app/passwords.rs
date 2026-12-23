// Saved passwords and the other data websites leave. The engine asks, stores and fills in; Windows
// encrypts its store for this user. It has no list we could show, only delete all.
use webview2_com::{ClearBrowsingDataCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_YESNO};

use super::*;

const KEY: &str = "save_passwords";

/// Everything "Cookies, cached files and other site data" deletes: all kinds but the passwords.
const SITE_DATA: [COREWEBVIEW2_BROWSING_DATA_KINDS; 6] = [
    COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY,
    COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
    COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
    COREWEBVIEW2_BROWSING_DATA_KINDS_SETTINGS,
];

impl App {
    pub(super) fn save_passwords(&self) -> bool {
        self.store.kv_get(KEY).as_deref() != Some("0")
    }

    /// Off only stops new ones; the engine still fills in what it has.
    pub(super) fn apply_passwords(&self) {
        let on = self.save_passwords();
        if let Err(e) = self
            .profile()
            .and_then(|p| unsafe { p.SetIsPasswordAutosaveEnabled(on) })
        {
            eprintln!("[passwords] {e}");
        }
    }

    pub(super) fn set_passwords(&mut self, on: bool) -> Result<(), String> {
        self.store
            .kv_set(KEY, if on { "1" } else { "0" })
            .map_err(|e| e.to_string())?;
        self.apply_passwords();
        Ok(())
    }

    pub(super) fn forget_passwords(&self) -> Result<(), String> {
        self.delete(
            "Delete all saved passwords?\n\nThis cannot be undone.",
            &[COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE],
        )
    }

    pub(super) fn clear_site_data(&self) -> Result<(), String> {
        self.delete(
            "Delete cookies, cached files and all other site data?\n\nYou will be signed out of websites. Your tabs, pinned sites, bookmarks, history and saved passwords stay.",
            &SITE_DATA,
        )
    }

    fn delete(
        &self,
        question: &str,
        kinds: &[COREWEBVIEW2_BROWSING_DATA_KINDS],
    ) -> Result<(), String> {
        if !self.ask(question, MB_YESNO | MB_ICONWARNING) {
            return Ok(());
        }
        let kinds = kinds.iter().fold(0, |all, k| all | k.0);
        let done = ClearBrowsingDataCompletedHandler::create(Box::new(|r| r));
        self.profile()
            .and_then(|p| unsafe {
                p.ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS(kinds), &done)
            })
            .map_err(|e| format!("Cannot delete it: {e}"))
    }
}
