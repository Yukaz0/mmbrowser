// Extensions: install from a store page, list, turn on and off, remove. docs/DECISIONS.md D16.
use std::path::PathBuf;

use webview2_com::{
    BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_13, ICoreWebView2BrowserExtension, ICoreWebView2BrowserExtensionList,
        ICoreWebView2Profile7,
    },
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
    take_pwstr,
};
use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONQUESTION, MB_YESNO};
use windows::core::{BOOL, Interface, PWSTR, Result as WinResult};

use super::library::Page;
use super::*;
use crate::crx::{self, Package};

/// What the engine or the download thread reports back.
pub enum ExtEv {
    Fetched(Result<Package, String>),
    /// The name, once the engine runs it.
    Added(Result<String, String>),
    /// Id, name, and whether it is on.
    List(Vec<(String, String, bool)>),
    Changed,
}

pub(super) fn root() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("mmbrowser").join("extensions"))
}

/// The folder an installed extension runs from. The engine's built-in ones have none.
fn folder(id: &str) -> Option<PathBuf> {
    let versions = std::fs::read_dir(root()?.join(id)).ok()?;
    versions.flatten().map(|v| v.path()).next()
}

/// The settings page, or else the popup, which has no button of its own here.
fn own_page(id: &str) -> Option<String> {
    let m = crx::manifest(&folder(id)?).ok()?;
    let page = [
        &m["options_ui"]["page"],
        &m["options_page"],
        &m["action"]["default_popup"],
    ]
    .into_iter()
    .find_map(|p| p.as_str().filter(|p| !p.is_empty()))?;
    Some(format!(
        "chrome-extension://{id}/{}",
        page.trim_start_matches('/')
    ))
}

fn text(read: impl FnOnce(*mut PWSTR) -> WinResult<()>) -> WinResult<String> {
    let mut s = PWSTR::null();
    read(&mut s)?;
    Ok(take_pwstr(s))
}

fn all(list: Option<ICoreWebView2BrowserExtensionList>) -> Vec<ICoreWebView2BrowserExtension> {
    let Some(list) = list else { return Vec::new() };
    let mut n = 0;
    let _ = unsafe { list.Count(&mut n) };
    (0..n)
        .filter_map(|i| unsafe { list.GetValueAtIndex(i) }.ok())
        .collect()
}

impl App {
    pub(super) fn profile(&self) -> WinResult<ICoreWebView2Profile7> {
        unsafe { self.shell.webview().cast::<ICoreWebView2_13>()?.Profile() }?.cast()
    }

    pub(super) fn extension_command(&mut self, cmd: &str, arg: &str) {
        match cmd {
            "extensions" => self.toggle_page(Page::Extensions),
            "extstore" => self.new_tab("https://chromewebstore.google.com/", true, false),
            "extopen" if arg.starts_with("chrome-extension://") => self.new_tab(arg, true, false),
            "extswitch" => self.switch_extension(arg),
            "extremove" => self.remove_extension(arg),
            _ => {}
        }
    }

    pub(super) fn on_extension(&mut self, e: ExtEv) {
        match e {
            ExtEv::Fetched(got) => {
                let done = got.and_then(|p| self.confirm_and_add(&p));
                if let Some(root) = root() {
                    let _ = std::fs::remove_dir_all(root.join(".download"));
                }
                match done {
                    Ok(true) => {}
                    Ok(false) => self.installing = false,
                    Err(e) => self.on_extension(ExtEv::Added(Err(e))),
                }
            }
            ExtEv::Added(done) => {
                self.installing = false;
                match done {
                    Ok(name) => {
                        if self.page != Some(Page::Extensions) {
                            self.toggle_page(Page::Extensions);
                        }
                        self.js(&format!(
                            "imported({})",
                            js_str(&format!("{name} is installed."))
                        ));
                    }
                    Err(e) => {
                        self.ask(
                            &format!("The extension was not installed.\n\n{e}"),
                            MB_ICONERROR,
                        );
                    }
                }
            }
            ExtEv::List(found) => {
                let rows: Vec<String> = found
                    .iter()
                    .map(|(id, name, on)| {
                        let page = own_page(id).unwrap_or_default();
                        format!("[{},{},{on},{}]", js_str(id), js_str(name), js_str(&page))
                    })
                    .collect();
                if self.page == Some(Page::Extensions) {
                    self.js(&format!("extensions([{}])", rows.join(",")));
                }
            }
            ExtEv::Changed => self.js("find()"),
        }
    }

    pub(super) fn ask(
        &self,
        text: &str,
        kind: windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE,
    ) -> bool {
        let owner = Some(HWND(self.window.hwnd() as _));
        unsafe { MessageBoxW(owner, &HSTRING::from(text), w!("mmbrowser"), kind) == IDYES }
    }

    /// Asks the engine for its extensions; `then` gets the ones installed here.
    fn with_extensions(&self, then: impl FnOnce(Vec<ICoreWebView2BrowserExtension>) + 'static) {
        let got = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
            let mut found = all(list);
            found.retain(|x| text(|s| unsafe { x.Id(s) }).is_ok_and(|id| folder(&id).is_some()));
            then(found);
            Ok(())
        }));
        if let Err(e) = self
            .profile()
            .and_then(|p| unsafe { p.GetBrowserExtensions(&got) })
        {
            eprintln!("[extensions] {e}");
        }
    }

    /// The engine saves its list late: after a crash it can have lost one that is still on disk.
    pub(super) fn restore_extensions(&self) {
        let Ok(profile) = self.profile() else { return };
        self.with_extensions(move |found| {
            let dirs = root().and_then(|r| std::fs::read_dir(r).ok());
            for d in dirs.into_iter().flatten().flatten() {
                let id = d.file_name().to_string_lossy().into_owned();
                if let (true, None, Some(dir)) = (crx::is_id(&id), pick(&found, &id), folder(&id)) {
                    let done = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                        move |r, _| {
                            if let Err(e) = r {
                                eprintln!("[extensions] {id}: {e}");
                            }
                            Ok(())
                        },
                    ));
                    let _ = unsafe {
                        profile.AddBrowserExtension(&HSTRING::from(dir.as_path()), &done)
                    };
                }
            }
        });
    }

    pub(super) fn find_extensions(&self, query: &str) {
        let (proxy, q) = (self.proxy.clone(), query.trim().to_lowercase());
        self.with_extensions(move |found| {
            let mut rows: Vec<_> = found
                .iter()
                .filter_map(|x| {
                    let mut on = BOOL::default();
                    unsafe { x.IsEnabled(&mut on) }.ok()?;
                    let id = text(|s| unsafe { x.Id(s) }).ok()?;
                    let name = text(|s| unsafe { x.Name(s) }).ok()?;
                    Some((id, name, on.as_bool()))
                })
                .filter(|(_, name, _)| name.to_lowercase().contains(&q))
                .collect();
            rows.sort_by_key(|(_, name, _)| name.to_lowercase());
            let _ = proxy.send_event(Ev::Ext(ExtEv::List(rows)));
        });
    }

    /// Turns an extension on or off: `arg` is its id, a line break and `true` or `false`.
    fn switch_extension(&self, arg: &str) {
        let Some((id, on)) = arg
            .split_once('\n')
            .map(|(i, on)| (i.to_string(), on == "true"))
        else {
            return;
        };
        let proxy = self.proxy.clone();
        self.with_extensions(move |found| {
            let done = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                let _ = proxy.send_event(Ev::Ext(ExtEv::Changed));
                Ok(())
            }));
            if let Some(x) = pick(&found, &id) {
                let _ = unsafe { x.Enable(on, &done) };
            }
        });
    }

    fn remove_extension(&self, id: &str) {
        let warning = "Remove this extension?\n\nIts settings are deleted too.";
        if !self.ask(warning, MB_YESNO | MB_ICONQUESTION) {
            return;
        }
        let (proxy, id) = (self.proxy.clone(), id.to_string());
        self.with_extensions(move |found| {
            let Some(x) = pick(&found, &id) else { return };
            let done = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
                if let (Ok(()), Some(root)) = (r, root()) {
                    let _ = std::fs::remove_dir_all(root.join(&id));
                }
                let _ = proxy.send_event(Ev::Ext(ExtEv::Changed));
                Ok(())
            }));
            let _ = unsafe { x.Remove(&done) };
        });
    }
}

fn pick<'a>(
    found: &'a [ICoreWebView2BrowserExtension],
    id: &str,
) -> Option<&'a ICoreWebView2BrowserExtension> {
    let is =
        |x: &&ICoreWebView2BrowserExtension| text(|s| unsafe { x.Id(s) }).is_ok_and(|i| i == id);
    found.iter().find(is)
}
