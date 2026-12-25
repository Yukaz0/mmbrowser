// Installing an extension from a Chrome Web Store page: check, download, ask, add.
use webview2_com::{
    BrowserExtensionEnableCompletedHandler, ProfileAddBrowserExtensionCompletedHandler,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONQUESTION, MB_YESNO};

use super::extensions::{ExtEv, root};
use super::*;
use crate::crx::{self, Package};

impl App {
    /// The button on a store page was pressed. Any page can ask, so only the tab's address counts.
    pub(super) fn install_extension(&mut self, tab: i64) {
        let at = self.tab(tab).and_then(|t| t.view.as_ref()?.url().ok());
        let Some(id) = at.as_deref().and_then(crx::store_id).map(str::to_string) else {
            return;
        };
        let (Some(root), Ok(engine)) = (root(), wry::webview_version()) else {
            return;
        };
        if std::mem::replace(&mut self.installing, true) {
            return;
        }
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let got = crx::fetch(&id, &engine, &root.join(".download"));
            let _ = proxy.send_event(Ev::Ext(ExtEv::Fetched(got)));
        });
    }

    /// True once the engine was asked to add it; the answer comes as `Added`.
    pub(super) fn confirm_and_add(&self, p: &Package) -> Result<bool, String> {
        let access: String = p.access.chars().take(900).collect();
        let name: String = p.name.chars().take(100).collect();
        let mut question = format!("Add \"{name}\" {}?\n\n", p.version);
        if !p.warning.is_empty() {
            question += &format!("{}\n\n", p.warning);
        }
        question += &format!("It can:\n{access}");
        if !self.ask(&question, MB_YESNO | MB_ICONQUESTION) {
            return Ok(false);
        }
        let home = root().ok_or("no data folder")?.join(&p.id);
        let dir = home.join(&p.version);
        let io = |e: std::io::Error| format!("Cannot save it: {e}");
        // The same version again repairs a damaged copy.
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(io)?;
        }
        std::fs::create_dir_all(&home).map_err(io)?;
        std::fs::rename(&p.dir, &dir).map_err(io)?;

        let (proxy, at) = (self.proxy.clone(), dir.clone());
        let added = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, x| {
            let done = match r {
                Ok(()) => {
                    // The engine can remember that an earlier copy was turned off.
                    let on = BrowserExtensionEnableCompletedHandler::create(Box::new(|_| Ok(())));
                    if let Some(x) = x {
                        let _ = unsafe { x.Enable(true, &on) };
                    }
                    // The engine runs the new version now; older ones are not needed.
                    for old in std::fs::read_dir(&home).into_iter().flatten().flatten() {
                        if old.path() != at {
                            let _ = std::fs::remove_dir_all(old.path());
                        }
                    }
                    Ok(name)
                }
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&at);
                    let _ = std::fs::remove_dir(&home);
                    Err(format!("The web engine refused it: {e}"))
                }
            };
            let _ = proxy.send_event(Ev::Ext(ExtEv::Added(done)));
            Ok(())
        }));
        self.profile()
            .and_then(|e| unsafe { e.AddBrowserExtension(&HSTRING::from(dir.as_path()), &added) })
            .map_err(|e| format!("This WebView2 version has no extensions: {e}"))?;
        Ok(true)
    }
}
