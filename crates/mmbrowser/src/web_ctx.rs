// 10.1 / 10.3 / 10.23: the one shared WebContext every view, download and data call uses.
// PSON and the memory-pressure settings are construct-only, so the default context cannot
// carry them. The context reuses the default context's WebsiteDataManager object, which is
// how the data dir (~/.local/share/mmbrowser) and cache dir (~/.cache/mmbrowser) stay
// identical to the pre-10.1 profile by construction. Escape hatch: MMB_NO_SANDBOX=1.
use std::cell::{Cell, OnceCell};

use webkit2gtk::{
    CookieAcceptPolicy, CookieManagerExt, CookiePersistentStorage, MemoryPressureSettings,
    TLSErrorsPolicy, WebContext, WebContextExt, WebView, WebsiteDataManager, WebsiteDataManagerExt,
};

use crate::app::BrowserApp;

pub(crate) const KEY_DEV: &str = "dev_tools";
pub(crate) const KEY_3P: &str = "block_3p";
pub(crate) const KEY_MEM: &str = "web_mem_mb";
pub(crate) const KEY_SPELL: &str = "spellcheck";
pub(crate) const SPELL_LANGS: &[&str] = &["id_ID", "id", "en_US", "en"];
pub(crate) const MEM_RANGE: std::ops::RangeInclusive<u32> = 128..=16384;
#[cfg(feature = "labs")]
const LAB_LIMIT_MB: u32 = 128;

thread_local! {
    static CTX: OnceCell<WebContext> = const { OnceCell::new() };
    static DEV: Cell<bool> = const { Cell::new(false) };
    static BLOCK_3P: Cell<bool> = const { Cell::new(true) };
    static SPELL: Cell<bool> = const { Cell::new(true) };
    // 0 = use the computed default.
    static LIMIT_MB: Cell<u32> = const { Cell::new(0) };
}

pub(crate) const CONSERVATIVE_THRESHOLD: f64 = 0.25;
pub(crate) const STRICT_THRESHOLD: f64 = 0.35;

/// Default per-web-process cap: MemTotal / 8, clamped to 512..2048 MB.
pub(crate) fn default_limit_mb(mem_total_kb: u64) -> u32 {
    (mem_total_kb / 1024 / 8).clamp(512, 2048) as u32
}

fn memory_pressure(limit: u32) -> MemoryPressureSettings {
    let mut mem = MemoryPressureSettings::new();
    mem.set_memory_limit(limit);
    mem.set_conservative_threshold(CONSERVATIVE_THRESHOLD);
    mem.set_strict_threshold(STRICT_THRESHOLD);
    // Default kill threshold is 0 (never kill); 1.0 kills at the limit -> ExceededMemoryLimit.
    mem.set_kill_threshold(1.0);
    mem.set_poll_interval(5.0);
    mem
}

pub(crate) fn limit_mb() -> u32 {
    match LIMIT_MB.get() {
        0 => default_limit_mb(crate::procstat::mem_total_kb()),
        n => n,
    }
}

pub(crate) fn dev_tools() -> bool {
    DEV.get()
}

pub(crate) fn block_3p() -> bool {
    BLOCK_3P.get()
}

pub(crate) fn spellcheck() -> bool {
    SPELL.get()
}

/// Reads the saved options before the context exists. A profile whose state.db is created
/// in this run is new: HTTPS-only is switched on for it. Existing profiles keep whatever
/// they have (a missing key stays off), so an upgrade never changes browsing behaviour.
pub(crate) fn boot() {
    let db = crate::ui::resolve_data_dir().join("state.db");
    let fresh = !db.exists();
    let Ok(mut s) = crate::store::Store::open(&db) else {
        return;
    };
    if fresh {
        s.kv_set(crate::https_only::KEY, "1").ok();
    }
    crate::cache_cap::load(&s);
    crate::privacy::boot(&s);
    DEV.set(s.kv_get(KEY_DEV).as_deref() == Some("1"));
    BLOCK_3P.set(s.kv_get(KEY_3P).as_deref() != Some("0"));
    SPELL.set(s.kv_get(KEY_SPELL).as_deref() != Some("0"));
    let saved = s
        .kv_get(KEY_MEM)
        .and_then(|v| v.trim().parse().ok())
        .filter(|m| MEM_RANGE.contains(m))
        .unwrap_or(0);
    #[cfg(feature = "labs")]
    let limit = if crate::util::flag("--lab-memlimit") {
        LAB_LIMIT_MB
    } else {
        saved
    };
    #[cfg(not(feature = "labs"))]
    let limit = saved;
    LIMIT_MB.set(limit);
}

pub(crate) fn apply_cookie_policy_to(mgr: &WebsiteDataManager) {
    if let Some(cm) = mgr.cookie_manager() {
        cm.set_accept_policy(if block_3p() {
            CookieAcceptPolicy::NoThirdParty
        } else {
            CookieAcceptPolicy::Always
        });
    }
}

fn apply_cookie_policy(mgr: &WebsiteDataManager) {
    apply_cookie_policy_to(mgr);
}

/// 10.4: separate ephemeral WebContext with the same sandbox/PSON/memory/TLS/ITP/spellcheck
/// settings, but NO persistent cookie store and NO favicon DB on disk.
pub(crate) fn build_ephemeral() -> WebContext {
    let mgr = WebsiteDataManager::new_ephemeral();
    let mem = memory_pressure(limit_mb());
    let mut builder = WebContext::builder()
        .website_data_manager(&mgr)
        .process_swap_on_cross_site_navigation_enabled(true)
        .memory_pressure_settings(&mem);
    if crate::privacy::fingerprint::active() {
        builder = builder.time_zone_override("UTC");
    }
    let ctx = builder.build();
    if std::env::var("MMB_NO_SANDBOX").as_deref() != Ok("1") {
        ctx.set_sandbox_enabled(true);
    }
    mgr.set_tls_errors_policy(TLSErrorsPolicy::Fail);
    mgr.set_itp_enabled(true);
    apply_cookie_policy(&mgr);
    crate::privacy::proxy::apply_to_manager(&mgr);
    ctx.set_spell_checking_languages(SPELL_LANGS);
    ctx.set_spell_checking_enabled(spellcheck());
    setup_web_extension(&ctx);
    ctx
}

/// File name cargo gives the mmb-webext cdylib (10.22).
const WEBEXT_LIB: &str = "libmmb_webext.so";

/// First directory in `candidates` that holds the web extension library.
fn pick_webext_dir(candidates: &[std::path::PathBuf]) -> Option<std::path::PathBuf> {
    candidates
        .iter()
        .find(|d| d.join(WEBEXT_LIB).is_file())
        .cloned()
}

/// Where the web extension lives: MMB_WEBEXT_DIR, next to the executable (dev builds: the
/// cargo target dir), then `<exe>/../lib/mmbrowser/webext` (scripts/install.sh).
fn webext_dir() -> Option<std::path::PathBuf> {
    let mut c = Vec::new();
    if let Some(d) = std::env::var_os("MMB_WEBEXT_DIR") {
        c.push(std::path::PathBuf::from(d));
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        c.push(dir.join("../lib/mmbrowser/webext"));
        c.push(dir);
    }
    pick_webext_dir(&c).and_then(|d| d.canonicalize().ok())
}

/// 10.22: point the context at the extension that renames web processes to `mmb-web`. A missing
/// extension only costs the nicer name: processes stay `WebKitWebProces` and everything works.
fn setup_web_extension(ctx: &WebContext) {
    match webext_dir() {
        Some(d) => {
            let s = d.to_string_lossy();
            // The sandbox may not expose the directory to the web process otherwise.
            ctx.add_path_to_sandbox(&*s, true);
            ctx.set_web_extensions_directory(&s);
        }
        None => eprintln!("[webext] {WEBEXT_LIB} not found; web processes keep WebKit's name"),
    }
}

fn build() -> WebContext {
    let mgr = WebContext::default()
        .and_then(|c| c.website_data_manager())
        .expect("WebKit always provides a default web context and data manager");
    let mem = memory_pressure(limit_mb());
    let mut builder = WebContext::builder()
        .website_data_manager(&mgr)
        .process_swap_on_cross_site_navigation_enabled(true)
        .memory_pressure_settings(&mem);
    if crate::privacy::fingerprint::active() {
        builder = builder.time_zone_override("UTC");
    }
    let ctx = builder.build();
    if std::env::var("MMB_NO_SANDBOX").as_deref() != Ok("1") {
        ctx.set_sandbox_enabled(true);
    }
    let fav_dir = dirs::cache_dir()
        .map(|c| c.join("mmbrowser").join("favicons"))
        .unwrap_or_else(|| crate::ui::resolve_data_dir().join("favicons"));
    let _ = std::fs::create_dir_all(&fav_dir);
    ctx.set_favicon_database_directory(Some(&fav_dir.to_string_lossy()));
    mgr.set_tls_errors_policy(TLSErrorsPolicy::Fail);
    mgr.set_itp_enabled(true);
    // HEAD never persisted cookies (no cookie store in the profile): sessions died at exit.
    if let Some(cm) = mgr.cookie_manager() {
        let file = crate::ui::resolve_data_dir().join("cookies.sqlite");
        cm.set_persistent_storage(&file.to_string_lossy(), CookiePersistentStorage::Sqlite);
    }
    apply_cookie_policy(&mgr);
    crate::privacy::proxy::apply_to_manager(&mgr);
    ctx.set_spell_checking_languages(SPELL_LANGS);
    ctx.set_spell_checking_enabled(spellcheck());
    setup_web_extension(&ctx);
    ctx
}

pub(crate) fn get() -> WebContext {
    CTX.with(|c| c.get_or_init(build).clone())
}

pub(crate) fn new_view() -> WebView {
    let ctx = get();
    // The policy is lost if it is set before the network process exists; set it per view.
    if let Some(m) = ctx.website_data_manager() {
        apply_cookie_policy(&m);
    }
    WebView::builder().web_context(&ctx).build()
}

fn save(app: &BrowserApp, key: &str, val: &str) {
    app.store.borrow_mut().kv_set(key, val).ok();
}

pub(crate) fn set_dev_tools(app: &BrowserApp, on: bool) {
    DEV.set(on);
    save(app, KEY_DEV, if on { "1" } else { "0" });
}

pub(crate) fn set_block_3p(app: &BrowserApp, on: bool) {
    BLOCK_3P.set(on);
    save(app, KEY_3P, if on { "1" } else { "0" });
    if let Some(m) = get().website_data_manager() {
        apply_cookie_policy(&m);
    }
    if let Some(m) = crate::private::active_context().and_then(|c| c.website_data_manager()) {
        apply_cookie_policy(&m);
    }
}

pub(crate) fn set_spellcheck(app: &BrowserApp, on: bool) {
    SPELL.set(on);
    save(app, KEY_SPELL, if on { "1" } else { "0" });
    let ctx = get();
    ctx.set_spell_checking_languages(SPELL_LANGS);
    ctx.set_spell_checking_enabled(on);
    if let Some(eph) = crate::private::active_context() {
        eph.set_spell_checking_languages(SPELL_LANGS);
        eph.set_spell_checking_enabled(on);
    }
}

/// Takes effect at the next start (the setting is construct-only).
pub(crate) fn set_limit_mb(app: &BrowserApp, mb: u32) {
    save(app, KEY_MEM, &mb.to_string());
}

#[cfg(test)]
mod tests {
    use super::{CONSERVATIVE_THRESHOLD, STRICT_THRESHOLD, default_limit_mb};

    #[test]
    fn default_limit_is_an_eighth_of_ram_clamped() {
        let gb = 1024 * 1024;
        assert_eq!(default_limit_mb(0), 512);
        assert_eq!(default_limit_mb(2 * gb), 512);
        assert_eq!(default_limit_mb(8 * gb), 1024);
        assert_eq!(default_limit_mb(16 * gb), 2048);
        assert_eq!(default_limit_mb(64 * gb), 2048);
        const {
            assert!(0.0 < CONSERVATIVE_THRESHOLD && CONSERVATIVE_THRESHOLD < STRICT_THRESHOLD);
            assert!(STRICT_THRESHOLD < 1.0);
        }
    }
}
