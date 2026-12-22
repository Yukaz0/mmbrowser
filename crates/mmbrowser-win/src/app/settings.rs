// The menu behind the toolbar button, and the Settings page the shell shows in place of a web page.
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, SetForegroundWindow, TrackPopupMenu, IDYES,
    MB_ICONWARNING, MB_YESNO, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_RETURNCMD, TPM_RIGHTALIGN,
};

use super::*;

/// Command, label, and whether it needs a web page. An empty command is a divider.
const MENU: [(&str, &str, bool); 13] = [
    ("newtab", "New Tab\tCtrl+T", false),
    ("", "", false),
    ("zoomin", "Zoom In\tCtrl++", true),
    ("zoomout", "Zoom Out\tCtrl+-", true),
    ("zoomreset", "Actual Size\tCtrl+0", true),
    ("print", "Print…\tCtrl+P", true),
    ("downloads", "Downloads\tCtrl+J", true),
    ("", "", false),
    ("pin", "Pin or Unpin This Site", true),
    ("sidebar", "Toggle Sidebar\tCtrl+B", false),
    ("settings", "Settings\tCtrl+,", false),
    ("", "", false),
    ("quit", "Exit", false),
];

/// config.toml with `key` set, everything else kept. Refuses a file that is not valid.
fn with_key(text: &str, key: &str, value: &str) -> Result<String, String> {
    let mut out = format!("{key} = {value}\n");
    for line in text.lines() {
        if line.split_once('=').is_none_or(|(k, _)| k.trim() != key) {
            out += line;
            out.push('\n');
        }
    }
    match toml::from_str::<toml::Table>(&out) {
        Ok(_) => Ok(out),
        Err(e) => Err(format!(
            "config.toml has an error, so nothing was saved: {e}"
        )),
    }
}

fn save_config(key: &str, value: &str) -> Result<(), String> {
    let dir = dirs::config_dir()
        .ok_or("Windows gave no settings folder.")?
        .join("mmbrowser");
    let file = dir.join("config.toml");
    let old = match std::fs::read_to_string(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        r => r.map_err(|e| format!("Cannot read config.toml: {e}"))?,
    };
    let new = with_key(&old, key, value)?;
    let part = dir.join("config.toml.new");
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&part, new))
        .and_then(|()| std::fs::rename(&part, &file))
        .map_err(|e| format!("Cannot save config.toml: {e}"))
}

impl App {
    /// Shows the menu with its top right corner at `at` ("x,y" in the shell page) and runs the choice.
    pub(super) fn menu(&mut self, at: &str) {
        let Some((x, y)) = at
            .split_once(',')
            .and_then(|(x, y)| Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?)))
        else {
            return;
        };
        let (scale, hwnd) = (self.window.scale_factor(), HWND(self.window.hwnd() as _));
        let mut p = POINT {
            x: (x * scale) as i32,
            y: (y * scale) as i32,
        };
        let page = self.active_view().is_some();
        let picked = unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (i, (cmd, label, needs_page)) in MENU.iter().enumerate() {
                let kind = match (cmd.is_empty(), *needs_page && !page) {
                    (true, _) => MF_SEPARATOR,
                    (_, true) => MF_STRING | MF_GRAYED,
                    _ => MF_STRING,
                };
                let _ = AppendMenuW(menu, kind, i + 1, &HSTRING::from(*label));
            }
            let _ = ClientToScreen(hwnd, &mut p);
            // Without this the menu stays open when the user clicks elsewhere.
            let _ = SetForegroundWindow(hwnd);
            let n = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTALIGN,
                p.x,
                p.y,
                None,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            n.0 as usize
        };
        let _ = self.active_view().unwrap_or(&self.shell).focus();
        if let Some((cmd, ..)) = picked.checked_sub(1).and_then(|i| MENU.get(i)) {
            self.command(cmd, "");
        }
    }

    /// Opens Settings over the current page, or goes back to the page.
    pub(super) fn toggle_settings(&mut self) {
        if self.settings {
            return self.activate(self.active);
        }
        self.settings = true;
        if let Some(v) = self.active_view() {
            let _ = v.set_visible(false);
        }
        self.show_home();
    }

    pub(super) fn settings_js(&self) -> String {
        let engine = self.store.kv_get(search::KEY_ENGINE);
        let custom = self.store.kv_get(search::KEY_CUSTOM);
        let version = match update::waiting() {
            Some(v) => format!("{v} is installed. Restart mmbrowser to use it."),
            None => env!("CARGO_PKG_VERSION").to_string(),
        };
        let engines: Vec<String> = search::ENGINES.iter().map(|(n, _)| js_str(n)).collect();
        format!(
            "settings({{engines:[{}],engine:{},custom:{},sleep:{},live:{},adblock:{},lists:{},update:{},version:{}}})",
            engines.join(","),
            js_str(engine.as_deref().unwrap_or(search::DEFAULT_ENGINE)),
            js_str(custom.as_deref().unwrap_or("")),
            self.cfg.suspend_after_secs,
            self.cfg.max_live_tabs,
            self.cfg.adblock,
            !self.ads.is_empty(),
            update::enabled(self.store.kv_get(update::KEY).as_deref()),
            js_str(&version),
        )
    }

    /// One changed setting, "key=value". It applies at once; a problem is shown on the page.
    pub(super) fn set(&mut self, arg: &str) {
        let (key, value) = arg.split_once('=').unwrap_or((arg, ""));
        let problem = self.try_set(key, value).err().unwrap_or_default();
        self.js(&format!("settingsNote({})", js_str(&problem)));
    }

    fn try_set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let bad = || format!("Not a valid value: {value}");
        match key {
            "engine" if search::ENGINES.iter().any(|(n, _)| *n == value) => self
                .store
                .kv_set(search::KEY_ENGINE, value)
                .map_err(|e| e.to_string())?,
            "custom" if search::valid_custom(value) => self
                .store
                .kv_set(search::KEY_CUSTOM, value)
                .and_then(|()| self.store.kv_set(search::KEY_ENGINE, search::CUSTOM))
                .map_err(|e| e.to_string())?,
            "custom" => {
                return Err(
                    "The address must start with http:// or https:// and contain %s.".into(),
                );
            }
            "sleep" => {
                let n = value.parse().ok().filter(|n| *n >= 1).ok_or_else(bad)?;
                save_config("suspend_after_secs", value)?;
                self.cfg.suspend_after_secs = n;
            }
            "live" => {
                let n = value.parse().ok().filter(|n| *n >= 1).ok_or_else(bad)?;
                save_config("max_live_tabs", value)?;
                self.cfg.max_live_tabs = n;
            }
            "adblock" => {
                let on = value.parse().map_err(|_| bad())?;
                save_config("adblock", value)?;
                self.cfg.adblock = on;
                self.ads.on.set(on);
            }
            "update" => {
                let on = value.parse().map_err(|_| bad())?;
                self.store
                    .kv_set(update::KEY, if on { "1" } else { "0" })
                    .map_err(|e| e.to_string())?;
                update::set(on);
            }
            "clear" => {
                let sure = unsafe {
                    MessageBoxW(
                        Some(HWND(self.window.hwnd() as _)),
                        w!("Delete cookies, cached files and all other site data?\n\nYou will be signed out of websites. Your tabs and pinned sites stay."),
                        w!("mmbrowser"),
                        MB_YESNO | MB_ICONWARNING,
                    )
                };
                if sure == IDYES {
                    self.shell
                        .clear_all_browsing_data()
                        .map_err(|e| format!("Cannot delete the site data: {e}"))?;
                }
            }
            _ => return Err(bad()),
        }
        Ok(())
    }

    pub(super) fn zoom(&self, cmd: &str) {
        let Some(v) = self.active_view() else { return };
        let mut now = 1.0;
        let _ = unsafe { v.controller().ZoomFactor(&mut now) };
        let _ = v.zoom(match cmd {
            "zoomin" => (now + 0.1).min(5.0),
            "zoomout" => (now - 0.1).max(0.3),
            _ => 1.0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::with_key;

    #[test]
    fn saving_a_setting_keeps_the_rest_of_the_file() {
        let old = "# my notes\nadblock = true\nmax_live_tabs = 4\n";
        let new = with_key(old, "adblock", "false").unwrap();
        assert_eq!(new, "adblock = false\n# my notes\nmax_live_tabs = 4\n");
        assert!(with_key("oops = = 1", "adblock", "true").is_err());
        assert_eq!(with_key("", "adblock", "true").unwrap(), "adblock = true\n");
    }
}
