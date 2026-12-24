// Site icons as the engine reports them.
use webview2_com::{
    FaviconChangedEventHandler, GetFaviconCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, ICoreWebView2, ICoreWebView2_15,
    },
    take_pwstr,
};
use windows::Win32::System::Com::IStream;
use windows::core::{Interface, PWSTR, Result};
use wry::{WebView, WebViewExtWindows};

use crate::view::{Ev, Proxy};

/// A larger icon is left out: every icon is kept in the store and in the shell page.
const MAX: usize = 64 * 1024;

/// The name icons are kept under: the host without "www.", so a pin on youtube.com finds the
/// icon of www.youtube.com. shell.html does the same in site().
pub fn site_of(url: &str) -> Option<String> {
    let host = crate::store_zoom::host_of(url)?;
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

/// Reports each icon as Ev::Icon.
pub fn listen(v: &WebView, proxy: &Proxy) -> Result<()> {
    // An older runtime has no icons; the shell shows a letter then.
    let Ok(wv) = v.webview().cast::<ICoreWebView2_15>() else {
        return Ok(());
    };
    let p = proxy.clone();
    let changed = FaviconChangedEventHandler::create(Box::new(move |wv, _| {
        let Some(wv) = wv else { return Ok(()) };
        // Asked now: the page may have moved on when the icon arrives.
        let Some(site) = site_of(&source(&wv)?) else {
            return Ok(());
        };
        let p = p.clone();
        let got = GetFaviconCompletedHandler::create(Box::new(move |done, png| {
            done?;
            if let Some(png) = png.and_then(|s| read(&s)) {
                let _ = p.send_event(Ev::Icon(site, base64(&png)));
            }
            Ok(())
        }));
        unsafe {
            wv.cast::<ICoreWebView2_15>()?
                .GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &got)
        }
    }));
    unsafe { wv.add_FaviconChanged(&changed, &mut 0) }
}

fn source(wv: &ICoreWebView2) -> Result<String> {
    let mut s = PWSTR::null();
    unsafe { wv.Source(&mut s) }?;
    Ok(take_pwstr(s))
}

/// None for no icon, a broken one or one over MAX.
fn read(s: &IStream) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut part = [0u8; 4096];
    loop {
        let mut n = 0;
        let read = unsafe { s.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut n)) };
        read.ok().ok()?;
        if n == 0 {
            return out.starts_with(b"\x89PNG").then_some(out);
        }
        out.extend_from_slice(&part[..n as usize]);
        if out.len() > MAX {
            return None;
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (0..3).fold(0, |n, i| n << 8 | u32::from(*c.get(i).unwrap_or(&0)));
        for i in 0..4 {
            out.push(match i <= c.len() {
                true => ABC[(n >> (18 - 6 * i) & 63) as usize] as char,
                false => '=',
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads_the_end() {
        let of = |s: &str| base64(s.as_bytes());
        assert_eq!(
            [of(""), of("f"), of("fo"), of("foo"), of("foob")],
            ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]
        );
    }

    #[test]
    fn www_is_the_same_site() {
        assert_eq!(site_of("https://www.A.test/x").as_deref(), Some("a.test"));
        assert_eq!(site_of("https://a.test:81/").as_deref(), Some("a.test"));
        assert_eq!(site_of("about:home"), None);
    }
}
