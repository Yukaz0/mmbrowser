// 9.15 page dark mode. Every view carries a user stylesheet that only matches `html.mmb-dark`
// (invert + hue-rotate, media re-inverted). Whether a page gets the class is decided in Rust and
// pushed with one evaluate_javascript on load-committed/finished and on every toggle, so
// switching applies live with no reload. Heuristic: skip internal pages, hosts on the exception
// list, and pages that already look dark (declared color-scheme without "light", or a body/html
// background with luminance < 0.4). No app-state borrow is held across WebKit calls.
use std::rc::Rc;
use webkit2gtk::{
    LoadEvent, UserContentInjectedFrames, UserContentManagerExt, UserStyleLevel, UserStyleSheet,
    WebView, WebViewExt, glib,
};

use crate::app::BrowserApp;
use crate::store_zoom::host_of;

pub(crate) const KEY: &str = "dark_pages";
const INV: &str = "filter:invert(1) hue-rotate(180deg)";
const MEDIA: &str = "img,video,picture,canvas,[style*=background-image]";

pub(crate) fn enabled(app: &BrowserApp) -> bool {
    app.store.borrow().kv_get(KEY).as_deref() == Some("1")
}

pub(crate) fn set_enabled(app: &BrowserApp, on: bool) {
    app.store
        .borrow_mut()
        .kv_set(KEY, if on { "1" } else { "0" })
        .ok();
    apply_all(app);
}

fn css() -> String {
    format!(
        "html.mmb-dark{{{INV}}}html.mmb-dark :is({MEDIA}){{{INV}}}\
         html.mmb-dark :is({MEDIA}) :is({MEDIA}){{filter:none}}"
    )
}

/// Only http(s) pages with a host can be darkened (internal pages are already dark).
fn wanted(app: &BrowserApp, url: &str) -> bool {
    let Some(host) = host_of(url) else {
        return false;
    };
    enabled(app) && !app.store.borrow().dark_excepted(&host)
}

fn script(on: bool) -> String {
    format!(
        "(function(on){{var h=document.documentElement;if(!h)return;\
         if(on){{var m=document.querySelector('meta[name=color-scheme]');\
         var d=((getComputedStyle(h).colorScheme||'')+' '+((m&&m.content)||'')).toLowerCase();\
         on=!(/dark/.test(d)&&!/light/.test(d));\
         var b=document.body,c=[b&&getComputedStyle(b).backgroundColor,getComputedStyle(h).backgroundColor];\
         for(var i=0;on&&i<2;i++){{var r=/rgba?\\((\\d+), (\\d+), (\\d+)(?:, ([\\d.]+))?/.exec(c[i]||'');\
         if(r&&(r[4]===undefined||+r[4]>0)){{on=(.2126*r[1]+.7152*r[2]+.0722*r[3])/255>=.4;break}}}}}}\
         h.classList.toggle('mmb-dark',on)}})({on})"
    )
}

fn apply(app: &BrowserApp, v: &WebView) {
    let on = v.uri().is_some_and(|u| wanted(app, u.as_str()));
    let v = v.clone();
    glib::MainContext::default().spawn_local(async move {
        let _ = v.evaluate_javascript_future(&script(on), None, None).await;
    });
}

pub fn apply_all(app: &BrowserApp) {
    let views: Vec<WebView> = app
        .tabs
        .borrow()
        .values()
        .filter_map(|t| t.view.clone())
        .collect();
    for v in views {
        apply(app, &v);
    }
}

/// Burger "Dark mode on this site": flip the exception for the active host.
pub fn toggle_site(app: &BrowserApp) {
    let host = crate::page_state::active_view(app)
        .and_then(|v| v.uri())
        .and_then(|u| host_of(u.as_str()));
    if let Some(host) = host {
        let mut s = app.store.borrow_mut();
        let now = s.dark_excepted(&host);
        s.dark_except_set(&host, !now).ok();
        drop(s);
        apply_all(app);
    }
}

/// Per-view wiring; called from `signals::configure_web_view`.
pub fn wire(app: &Rc<BrowserApp>, view: &WebView) {
    if let Some(mgr) = view.user_content_manager() {
        mgr.add_style_sheet(&UserStyleSheet::new(
            &css(),
            UserContentInjectedFrames::TopFrame,
            UserStyleLevel::User,
            &[],
            &[],
        ));
    }
    let me = Rc::clone(app);
    view.connect_load_changed(move |v, ev| {
        if matches!(ev, LoadEvent::Committed | LoadEvent::Finished) {
            apply(&me, v);
        }
    });
}
