// Windows a page opens itself. The engine gets our new view for them, so window.opener, postMessage
// and window.close work; "Sign in with ..." windows need all three.
use std::cell::RefCell;
use std::collections::VecDeque;

use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Deferral, ICoreWebView2NewWindowRequestedEventArgs,
    },
    NewWindowRequestedEventHandler, WindowCloseRequestedEventHandler, take_pwstr,
};
use windows::core::{BOOL, PWSTR, Result};
use wry::{WebView, WebViewExtWindows};

use crate::view::{Ev, Proxy};

/// A page is waiting for its window. Dropping this lets it go on, with or without one.
pub struct Request {
    pub opener: i64,
    pub url: String,
    /// It asked for a size, so it is a real popup and not just a new tab.
    pub sized: bool,
    args: ICoreWebView2NewWindowRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
}

impl Request {
    pub fn give(&self, v: &WebView) -> Result<()> {
        unsafe { self.args.SetNewWindow(&v.webview()) }
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        let _ = unsafe { self.deferral.Complete() };
    }
}

thread_local! {
    // The engine's objects cannot travel in an Ev, which other threads send too.
    static WAITING: RefCell<VecDeque<Request>> = const { RefCell::new(VecDeque::new()) };
}

/// The oldest request, one for each Ev::Popup.
pub fn next() -> Option<Request> {
    WAITING.with_borrow_mut(VecDeque::pop_front)
}

fn allowed(url: &str) -> bool {
    url.is_empty()
        || url == "about:blank"
        || url.starts_with("http://")
        || url.starts_with("https://")
}

pub fn listen(v: &WebView, proxy: &Proxy, id: i64) -> Result<()> {
    let p = proxy.clone();
    let open = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut url, mut sized) = (PWSTR::null(), BOOL::default());
        unsafe {
            args.SetHandled(true)?;
            args.Uri(&mut url)?;
            args.WindowFeatures()?.HasSize(&mut sized)?;
        }
        let url = take_pwstr(url);
        if allowed(&url) {
            let request = Request {
                opener: id,
                url,
                sized: sized.as_bool(),
                deferral: unsafe { args.GetDeferral() }?,
                args,
            };
            WAITING.with_borrow_mut(|w| w.push_back(request));
            let _ = p.send_event(Ev::Popup);
        }
        Ok(())
    }));
    let p = proxy.clone();
    let close = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
        let _ = p.send_event(Ev::Closed(id));
        Ok(())
    }));
    let (wv, mut token) = (v.webview(), 0);
    unsafe {
        wv.add_NewWindowRequested(&open, &mut token)?;
        wv.add_WindowCloseRequested(&close, &mut token)
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn a_page_opens_only_web_addresses() {
        assert!(allowed("https://a.test/") && allowed("about:blank") && allowed(""));
        assert!(
            !allowed("file:///C:/x") && !allowed("chrome-extension://x/") && !allowed("data:,x")
        );
    }
}
