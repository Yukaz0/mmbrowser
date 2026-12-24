// Downloads as the engine reports them: one waits here until the user picked a file.
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use webview2_com::{
    DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, ICoreWebView2_4, ICoreWebView2_9,
        ICoreWebView2Deferral, ICoreWebView2DownloadOperation,
        ICoreWebView2DownloadStartingEventArgs,
    },
    StateChangedEventHandler, take_pwstr,
};
use windows::core::{HSTRING, Interface, PWSTR, Result};
use wry::{WebView, WebViewExtWindows};

use crate::view::{Ev, Proxy};

/// How a download ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum End {
    Saved,
    Failed,
    Cancelled,
}

/// A download that has not started writing. Dropping this lets it go on.
pub struct Starting {
    pub tab: i64,
    /// The file the engine would write.
    pub path: PathBuf,
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: ICoreWebView2Deferral,
}

impl Starting {
    pub fn save_to(&self, file: &Path) -> Result<()> {
        unsafe { self.args.SetResultFilePath(&HSTRING::from(file)) }
    }

    pub fn cancel(&self) -> Result<()> {
        unsafe { self.args.SetCancel(true) }
    }

    /// Reports the end as Ev::Downloaded.
    pub fn watch(&self, proxy: &Proxy) -> Result<()> {
        let (p, tab) = (proxy.clone(), self.tab);
        let changed = StateChangedEventHandler::create(Box::new(move |op, _| {
            if let Some(op) = op
                && let Some(end) = end(&op)?
            {
                let _ = p.send_event(Ev::Downloaded(tab, file(&op)?, end));
            }
            Ok(())
        }));
        unsafe {
            self.args
                .DownloadOperation()?
                .add_StateChanged(&changed, &mut 0)
        }
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        let _ = unsafe { self.deferral.Complete() };
    }
}

/// None while it runs or is paused.
fn end(op: &ICoreWebView2DownloadOperation) -> Result<Option<End>> {
    let (mut state, mut why) = Default::default();
    unsafe {
        op.State(&mut state)?;
        op.InterruptReason(&mut why)?;
    }
    Ok(match (state, why) {
        (COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, _) => None,
        (COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, _) => Some(End::Saved),
        (_, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED) => None,
        (_, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED) => Some(End::Cancelled),
        _ => Some(End::Failed),
    })
}

fn file(op: &ICoreWebView2DownloadOperation) -> Result<PathBuf> {
    let mut path = PWSTR::null();
    unsafe { op.ResultFilePath(&mut path) }?;
    Ok(take_pwstr(path).into())
}

thread_local! {
    // The engine's objects cannot travel in an Ev, which other threads send too.
    static WAITING: RefCell<VecDeque<Starting>> = const { RefCell::new(VecDeque::new()) };
}

/// The oldest one, one for each Ev::Download.
pub fn next() -> Option<Starting> {
    WAITING.with_borrow_mut(VecDeque::pop_front)
}

pub fn listen(v: &WebView, proxy: &Proxy, id: i64) -> Result<()> {
    let p = proxy.clone();
    let starting = DownloadStartingEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let mut path = PWSTR::null();
        unsafe { args.ResultFilePath(&mut path) }?;
        let waiting = Starting {
            tab: id,
            path: take_pwstr(path).into(),
            deferral: unsafe { args.GetDeferral() }?,
            args,
        };
        WAITING.with_borrow_mut(|w| w.push_back(waiting));
        let _ = p.send_event(Ev::Download);
        Ok(())
    }));
    unsafe {
        v.webview()
            .cast::<ICoreWebView2_4>()?
            .add_DownloadStarting(&starting, &mut 0)
    }
}

/// WebView2's own download list, over the page.
pub fn show_downloads(v: &WebView) -> wry::Result<()> {
    unsafe {
        v.webview()
            .cast::<ICoreWebView2_9>()?
            .OpenDefaultDownloadDialog()
    }
    .map_err(Into::into)
}
