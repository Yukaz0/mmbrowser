// Where a download goes, and the bar that says it is there.
use std::path::{Path, PathBuf};

use tao::window::UserAttentionType;
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetSaveFileNameW, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, PWSTR};

use super::*;
use crate::download::{self, End};

/// The folder last picked, for the next file dialog.
const KEY: &str = "download_folder";
/// Height of the bar in shell.html.
const BAR_H: f64 = 44.0;

#[derive(Default)]
pub(super) struct Downloads {
    /// Tabs with a running download, once for each.
    pub(super) running: Vec<i64>,
    /// The file the bar is about, while it shows.
    ended: Option<PathBuf>,
}

impl App {
    /// The height the bar takes from the page.
    pub(super) fn notice(&self) -> f64 {
        self.downloads.ended.as_ref().map_or(0.0, |_| BAR_H)
    }

    pub(super) fn start_download(&mut self) {
        let Some(d) = download::next() else { return };
        let to = match self.pick_file(&d.path) {
            Ok(Some(file)) => file,
            Ok(None) => {
                let _ = d.cancel();
                return self.close_blank(d.tab);
            }
            Err(e) => {
                eprintln!("[download] no file dialog: {e}");
                d.path.clone()
            }
        };
        if let Err(e) = d.save_to(&to).and_then(|()| d.watch(&self.proxy)) {
            eprintln!("[download] {e}");
        }
        self.downloads.running.push(d.tab);
    }

    /// The Windows "Save as" dialog. None when the user cancels.
    fn pick_file(&mut self, suggested: &Path) -> Result<Option<PathBuf>, String> {
        let folder = self
            .store
            .kv_get(KEY)
            .map(PathBuf::from)
            .filter(|f| f.is_dir())
            .or_else(|| suggested.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        let mut file: Vec<u16> = suggested
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .encode_utf16()
            .collect();
        file.resize(32768, 0);
        let folder = HSTRING::from(folder.as_path());
        let mut ask = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: HWND(self.window.hwnd() as _),
            lpstrFilter: w!("All files\0*.*\0"),
            lpstrFile: PWSTR(file.as_mut_ptr()),
            nMaxFile: file.len() as u32,
            lpstrInitialDir: PCWSTR(folder.as_ptr()),
            Flags: OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY,
            ..Default::default()
        };
        if !unsafe { GetSaveFileNameW(&mut ask) }.as_bool() {
            return match unsafe { CommDlgExtendedError() }.0 {
                0 => Ok(None),
                e => Err(format!("error {e:#x}")),
            };
        }
        let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
        let picked = PathBuf::from(String::from_utf16_lossy(&file[..end]));
        if let Some(folder) = picked.parent() {
            let _ = self.store.kv_set(KEY, &folder.to_string_lossy());
        }
        Ok(Some(picked))
    }

    pub(super) fn downloaded(&mut self, tab: i64, file: PathBuf, end: End) {
        if let Some(i) = self.downloads.running.iter().position(|t| *t == tab) {
            self.downloads.running.remove(i);
        }
        self.close_blank(tab);
        if end == End::Cancelled {
            return;
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let text = match end {
            End::Saved => format!("{name} is downloaded."),
            _ => format!("{name} could not be downloaded."),
        };
        self.js(&format!("saved({},{})", js_str(&text), end == End::Saved));
        self.downloads.ended = Some(file);
        self.layout();
        // Flashes the taskbar button; does nothing when the window is in front.
        if !self.window.is_focused() {
            self.window
                .request_user_attention(Some(UserAttentionType::Informational));
        }
    }

    /// A link that opened a new tab only to download leaves it empty.
    fn close_blank(&mut self, tab: i64) {
        let blank = self.tab(tab).is_some_and(|t| {
            let url = t.view.as_ref().and_then(|v| v.url().ok());
            t.opener.is_some() && url.is_some_and(|u| u.is_empty() || u == "about:blank")
        });
        if blank && !self.downloads.running.contains(&tab) {
            self.close(tab);
        }
    }

    /// The buttons on the bar: open the file, show its folder, or just close.
    pub(super) fn saved_command(&mut self, what: &str) {
        self.js("saved('')");
        let ended = self.downloads.ended.take();
        self.layout();
        let Some(file) = ended else { return };
        let (program, args) = match what {
            "open" => (HSTRING::from(file.as_path()), HSTRING::new()),
            "folder" => (
                HSTRING::from("explorer.exe"),
                HSTRING::from(format!("/select,\"{}\"", file.display())),
            ),
            _ => return,
        };
        unsafe {
            ShellExecuteW(
                Some(HWND(self.window.hwnd() as _)),
                w!("open"),
                &program,
                &args,
                None,
                SW_SHOWNORMAL,
            )
        };
    }
}
