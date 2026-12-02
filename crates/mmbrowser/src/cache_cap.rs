// 10.20: WebKit has no disk cache size API, so the cap is enforced at startup: when the cache
// directory is over the limit, the whole DISK_CACHE is cleared through the data manager (which
// also keeps WebKit's own index consistent, unlike deleting files behind its back).
// The directory is `$XDG_CACHE_HOME/mmbrowser/WebKitCache` (the manager's disk_cache_directory).
use std::cell::Cell;
use std::path::Path;

use webkit2gtk::{WebsiteDataManagerExt, WebsiteDataTypes};

use crate::app::BrowserApp;
use crate::clear_data::{clear_web, manager, Range};

pub(crate) const KEY: &str = "disk_cache_mb";
pub(crate) const DEFAULT_MB: u32 = 200;
pub(crate) const RANGE: std::ops::RangeInclusive<u32> = 16..=10240;
#[cfg(feature = "labs")]
const LAB_LIMIT_MB: u32 = 1;

thread_local! {
    static LIMIT_MB: Cell<u32> = const { Cell::new(DEFAULT_MB) };
    #[cfg(feature = "labs")]
    static LAST: Cell<Option<(u64, u64)>> = const { Cell::new(None) };
}

pub(crate) fn limit_mb() -> u32 {
    LIMIT_MB.get()
}

/// Reads the saved limit before the first prune; an unset or out-of-range value means 200 MB.
pub(crate) fn load(s: &crate::store::Store) {
    let saved = s
        .kv_get(KEY)
        .and_then(|v| v.trim().parse().ok())
        .filter(|m| RANGE.contains(m))
        .unwrap_or(DEFAULT_MB);
    #[cfg(feature = "labs")]
    let limit = if crate::util::flag("--lab-cache-cap") {
        LAB_LIMIT_MB
    } else {
        saved
    };
    #[cfg(not(feature = "labs"))]
    let limit = saved;
    LIMIT_MB.set(limit);
}

/// Takes effect at the next start (the prune runs once, at startup).
pub(crate) fn set_limit_mb(app: &BrowserApp, mb: u32) {
    app.store.borrow_mut().kv_set(KEY, &mb.to_string()).ok();
}

/// Total size in bytes of the regular files under `p`. std::fs only; symlinks are not followed
/// and unreadable entries count as 0 (the cap is best effort).
pub(crate) fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else {
        return 0;
    };
    rd.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) if m.is_file() => m.len(),
            _ => 0,
        })
        .sum()
}

/// Strictly over the limit; a cache exactly at the limit is kept.
pub(crate) fn over_limit(size_bytes: u64, limit_mb: u32) -> bool {
    size_bytes > u64::from(limit_mb) * 1024 * 1024
}

/// (size before, size after) of the last startup prune; None until it has run.
#[cfg(feature = "labs")]
pub(crate) fn last_prune() -> Option<(u64, u64)> {
    LAST.get()
}

/// Startup prune. Returns true when the cache was cleared.
// disk_cache_directory is deprecated since 2.40 but is the only way to ask WebKit for the path.
#[allow(deprecated)]
pub(crate) async fn prune_at_startup() -> bool {
    // The property is unset unless the app configured it; WebKit then uses
    // $XDG_CACHE_HOME/<program name>/WebKitCache (verified, docs/VERIFIED-API.md).
    let Some(dir) = manager()
        .and_then(|m| m.disk_cache_directory())
        .map(|d| Path::new(d.as_str()).to_path_buf())
        .or_else(|| dirs::cache_dir().map(|c| c.join("mmbrowser").join("WebKitCache")))
    else {
        eprintln!("[cache-cap] no disk cache directory; skipped");
        #[cfg(feature = "labs")]
        LAST.set(Some((0, 0)));
        return false;
    };
    let before = dir_size(&dir);
    let limit = limit_mb();
    let over = over_limit(before, limit);
    let mut cleared = false;
    if over {
        match clear_web(WebsiteDataTypes::DISK_CACHE, Range::All).await {
            Ok(()) => cleared = true,
            Err(e) => eprintln!("[cache-cap] clear failed: {e}"),
        }
    }
    let after = dir_size(&dir);
    eprintln!(
        "[cache-cap] dir={} before={before} limit_mb={limit} over={over} cleared={cleared} after={after}",
        dir.display()
    );
    #[cfg(feature = "labs")]
    LAST.set(Some((before, after)));
    cleared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_size_sums_nested_files_and_ignores_missing() {
        let d = std::env::temp_dir().join(format!("mmb-cap-test-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("x"), vec![0u8; 100]).unwrap();
        std::fs::write(d.join("a/y"), vec![0u8; 250]).unwrap();
        std::fs::write(d.join("a/b/z"), vec![0u8; 650]).unwrap();
        assert_eq!(dir_size(&d), 1000);
        assert_eq!(dir_size(&d.join("nope")), 0);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn over_limit_is_strict() {
        let mb = 1024 * 1024;
        assert!(!over_limit(0, 200));
        assert!(!over_limit(200 * mb, 200));
        assert!(over_limit(200 * mb + 1, 200));
        assert!(over_limit(mb + 1, 1));
    }

    #[test]
    fn default_is_200_mb_and_inside_the_settings_range() {
        assert_eq!(DEFAULT_MB, 200);
        assert!(RANGE.contains(&DEFAULT_MB));
    }
}
