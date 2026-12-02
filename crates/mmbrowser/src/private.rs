// 10.4 Private tabs: separate ephemeral WebsiteDataManager/WebContext.
// Private tabs use negative in-memory IDs (< 0) and write nothing to SQLite, history,
// snapshots, cookies, disk cache, favicons, downloads list, or site_zoom.
// Closing the last private tab clears and drops the ephemeral WebContext.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};

use webkit2gtk::{
    glib, WebContext, WebContextExt, WebView, WebsiteDataManagerExtManual, WebsiteDataTypes,
};

use crate::app::BrowserApp;

static NEXT_PRIVATE_ID: AtomicI64 = AtomicI64::new(-1);

thread_local! {
    static EPHEMERAL_CTX: RefCell<Option<WebContext>> = const { RefCell::new(None) };
}

pub(crate) fn is_private_id(id: i64) -> bool {
    id < 0
}

pub(crate) fn next_id() -> i64 {
    NEXT_PRIVATE_ID.fetch_sub(1, Ordering::Relaxed)
}

pub(crate) fn format_title(title: &str) -> String {
    format!("[P] {title}")
}

fn ensure_context(app: &Rc<BrowserApp>) -> WebContext {
    EPHEMERAL_CTX.with(|slot| {
        if let Some(ctx) = slot.borrow().as_ref() {
            return ctx.clone();
        }
        let ctx = crate::web_ctx::build_ephemeral();
        crate::download_ui::connect_ephemeral_downloads(app, &ctx);
        *slot.borrow_mut() = Some(ctx.clone());
        ctx
    })
}

pub(crate) fn new_view(app: &Rc<BrowserApp>) -> WebView {
    let ctx = ensure_context(app);
    if let Some(m) = ctx.website_data_manager() {
        crate::web_ctx::apply_cookie_policy_to(&m);
    }
    WebView::builder().web_context(&ctx).build()
}

#[cfg(feature = "labs")]
pub(crate) fn has_active_context() -> bool {
    EPHEMERAL_CTX.with(|slot| slot.borrow().is_some())
}

pub(crate) fn active_context() -> Option<WebContext> {
    EPHEMERAL_CTX.with(|slot| slot.borrow().clone())
}

pub(crate) fn count_private_tabs(app: &BrowserApp) -> usize {
    app.tabs
        .borrow()
        .keys()
        .filter(|&&id| is_private_id(id))
        .count()
}

/// Drops the ephemeral WebContext and clears its data once the last private tab closes.
pub(crate) fn maybe_wipe(app: &BrowserApp) {
    if count_private_tabs(app) > 0 {
        return;
    }
    crate::site_js::clear_private();
    let ctx = EPHEMERAL_CTX.with(|slot| slot.borrow_mut().take());
    if let Some(ctx) = ctx {
        if let Some(mgr) = ctx.website_data_manager() {
            mgr.clear(
                WebsiteDataTypes::ALL,
                glib::TimeSpan(0),
                gio::Cancellable::NONE,
                |_| {},
            );
        }
        eprintln!("[private] last private tab closed; ephemeral context wiped");
    }
}

pub(crate) fn open_private_tab(app: &Rc<BrowserApp>, raw_url: &str) -> i64 {
    crate::navigation::open_tab_ex(app, raw_url, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ids_are_negative_and_unique() {
        let a = next_id();
        let b = next_id();
        assert!(is_private_id(a));
        assert!(is_private_id(b));
        assert_ne!(a, b);
        assert!(!is_private_id(0));
        assert!(!is_private_id(1));
    }

    #[test]
    fn private_title_prefixed() {
        assert_eq!(format_title("Example"), "[P] Example");
    }
}
