// 9.8 Clear browsing data (Settings section) and the per-site data list.
// Acts on the default WebContext's WebsiteDataManager, the one every tab's WebView uses
// (WebView::new()). Saved passwords (keyring), bookmarks and site permissions are never
// touched: the dialog offers no option for them.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk::prelude::*;
use std::rc::Rc;
use webkit2gtk::{
    glib, WebContextExt, WebsiteData, WebsiteDataManager, WebsiteDataManagerExt,
    WebsiteDataManagerExtManual, WebsiteDataTypes as T,
};

use crate::app::BrowserApp;

/// "Cookies and site data".
pub(crate) fn site_types() -> T {
    T::COOKIES
        | T::LOCAL_STORAGE
        | T::SESSION_STORAGE
        | T::INDEXEDDB_DATABASES
        | T::WEBSQL_DATABASES
        | T::SERVICE_WORKER_REGISTRATIONS
        | T::DOM_CACHE
        | T::OFFLINE_APPLICATION_CACHE
}

pub(crate) fn cache_types() -> T {
    T::MEMORY_CACHE | T::DISK_CACHE
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Range {
    Hour,
    Day,
    All,
}

impl Range {
    fn id(self) -> &'static str {
        match self {
            Range::Hour => "hour",
            Range::Day => "day",
            Range::All => "all",
        }
    }
    fn from_id(id: &str) -> Range {
        [Range::Hour, Range::Day]
            .into_iter()
            .find(|r| r.id() == id)
            .unwrap_or(Range::All)
    }
    /// GTimeSpan in microseconds; 0 means all time (WebKitWebsiteDataManager.h).
    fn span(self) -> glib::TimeSpan {
        glib::TimeSpan(match self {
            Range::Hour => 3_600_000_000,
            Range::Day => 86_400_000_000,
            Range::All => 0,
        })
    }
    fn since_ms(self, now_ms: i64) -> i64 {
        now_ms - self.span().0 / 1000
    }
}

pub(crate) fn manager() -> Option<WebsiteDataManager> {
    crate::web_ctx::get().website_data_manager()
}

/// Waits for a Send callback result; the manual `clear`/`remove` bindings have no future form.
async fn await_slot(slot: Arc<Mutex<Option<Result<(), String>>>>) -> Result<(), String> {
    loop {
        if let Some(r) = slot.lock().ok().and_then(|mut s| s.take()) {
            return r;
        }
        glib::timeout_future(Duration::from_millis(30)).await;
    }
}

pub(crate) async fn clear_web(types: T, range: Range) -> Result<(), String> {
    let mgr = manager().ok_or("no website data manager")?;
    let slot = Arc::new(Mutex::new(None));
    let s = Arc::clone(&slot);
    mgr.clear(types, range.span(), gio::Cancellable::NONE, move |r| {
        *s.lock().unwrap() = Some(r.map_err(|e| e.to_string()));
    });
    await_slot(slot).await
}

pub(crate) async fn list_sites() -> Vec<WebsiteData> {
    let Some(mgr) = manager() else {
        return Vec::new();
    };
    let mut v = mgr.fetch_future(site_types()).await.unwrap_or_default();
    v.sort_by_key(|d| d.name().map(|n| n.to_string()));
    v
}

pub(crate) async fn remove_site(d: &WebsiteData) -> Result<(), String> {
    let mgr = manager().ok_or("no website data manager")?;
    let slot = Arc::new(Mutex::new(None));
    let s = Arc::clone(&slot);
    mgr.remove(d.types(), &[d], gio::Cancellable::NONE, move |r| {
        *s.lock().unwrap() = Some(r.map_err(|e| e.to_string()));
    });
    await_slot(slot).await
}

pub(crate) fn clear_favicon_db() {
    if let Some(db) = crate::web_ctx::get().favicon_database() {
        webkit2gtk::FaviconDatabaseExt::clear(&db);
    }
}

pub(crate) async fn clear_picked(
    app: &BrowserApp,
    site: bool,
    cache: bool,
    history: bool,
    range: Range,
) -> Result<(), String> {
    let mut types = T::empty();
    if site {
        types |= site_types();
    }
    if cache {
        types |= cache_types();
    }
    if !types.is_empty() {
        clear_web(types, range).await?;
    }
    if history {
        let mut s = app.store.borrow_mut();
        let r = if range == Range::All {
            s.clear_history()
        } else {
            s.clear_history_since(range.since_ms(crate::ui::now_ms()))
        };
        drop(s);
        r.map_err(|e| e.to_string())?;
        clear_favicon_db();
    }
    Ok(())
}

/// Settings rows: https-only is elsewhere; this adds the "Clear browsing data" section.
pub(crate) fn attach(app: &Rc<BrowserApp>, area: &gtk::Box) {
    let head = gtk::Label::new(Some("Clear browsing data"));
    head.set_xalign(0.0);
    area.pack_start(&head, false, false, 0);
    let checks: Vec<gtk::CheckButton> = [
        "Cookies and site data",
        "Cached images and files",
        "Browsing history",
    ]
    .iter()
    .map(|t| {
        let c = gtk::CheckButton::with_label(t);
        area.pack_start(&c, false, false, 0);
        c
    })
    .collect();
    let range = gtk::ComboBoxText::new();
    for (r, t) in [
        (Range::Hour, "Last hour"),
        (Range::Day, "Last 24 hours"),
        (Range::All, "All time"),
    ] {
        range.append(Some(r.id()), t);
    }
    range.set_active_id(Some(Range::All.id()));
    let btn = gtk::Button::with_label("Clear");
    let sites = gtk::Button::with_label("Manage site data\u{2026}");
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.pack_start(&range, false, false, 0);
    row.pack_start(&btn, false, false, 0);
    row.pack_start(&sites, false, false, 0);
    area.pack_start(&row, false, false, 0);
    area.pack_start(&status, false, false, 0);

    let (a, st) = (Rc::clone(app), status.clone());
    btn.connect_clicked(move |b| {
        let on: Vec<bool> = checks.iter().map(|c| c.is_active()).collect();
        if !on.contains(&true) {
            st.set_text("Nothing selected");
            return;
        }
        let r = Range::from_id(range.active_id().as_deref().unwrap_or(""));
        let (a, st, b) = (Rc::clone(&a), st.clone(), b.clone());
        b.set_sensitive(false);
        glib::MainContext::default().spawn_local(async move {
            let res = clear_picked(&a, on[0], on[1], on[2], r).await;
            st.set_text(&res.map_or_else(|e| format!("Failed: {e}"), |_| "Cleared".into()));
            b.set_sensitive(true);
        });
    });
    let a = Rc::clone(app);
    sites.connect_clicked(move |_| show_sites(&a));
}

fn fill(list: gtk::ListBox) {
    glib::MainContext::default().spawn_local(async move {
        let items = list_sites().await;
        for c in list.children() {
            list.remove(&c);
        }
        for d in items {
            let name = d.name().map(|n| n.to_string()).unwrap_or_default();
            let text = format!("{name} \u{2014} {} KB", d.size(d.types()) / 1024);
            let hb = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let lbl = gtk::Label::new(Some(&text));
            lbl.set_xalign(0.0);
            let del = gtk::Button::with_label("Remove");
            let l2 = list.clone();
            del.connect_clicked(move |_| {
                let (d, l) = (d.clone(), l2.clone());
                glib::MainContext::default().spawn_local(async move {
                    let _ = remove_site(&d).await;
                    fill(l);
                });
            });
            hb.pack_start(&lbl, true, true, 0);
            hb.pack_end(&del, false, false, 0);
            let lr = gtk::ListBoxRow::new();
            lr.add(&hb);
            list.add(&lr);
        }
        list.show_all();
    });
}

fn show_sites(app: &Rc<BrowserApp>) {
    let (dialog, area) = crate::dialogs::make_dialog(&app.window, "Site data", 560, 400);
    let (scroll, list) = crate::dialogs::make_list();
    area.pack_start(&scroll, true, true, 0);
    fill(list);
    crate::dialogs::run_dialog(&dialog);
}
