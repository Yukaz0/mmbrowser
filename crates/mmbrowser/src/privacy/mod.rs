// Phase 10.8 (proxy/Tor), 10.9 (security levels), 10.10 (fingerprint reduction).
pub mod fingerprint;
#[cfg(feature = "labs")]
pub mod labs;
pub mod proxy;
pub mod security_level;
pub mod ui;

use crate::store::Store;

/// Load persisted 10.8–10.10 settings before WebContext is constructed.
/// Sets JSC_useJIT=0 for Safer/Safest before the first web process spawns.
pub(crate) fn boot(s: &Store) {
    proxy::boot(s);
    security_level::boot(s);
    fingerprint::boot(s);
    if security_level::current() != security_level::SecurityLevel::Standard {
        // SAFETY: runs at startup, before this program starts a thread of its own.
        unsafe { std::env::set_var("JSC_useJIT", "0") };
    }
}
