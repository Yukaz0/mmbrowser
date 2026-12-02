// 10.9 Security levels (Standard / Safer / Safest).
// - Standard: JS per-site, WebGL per fingerprint setting, normal media autoplay.
// - Safer: no JIT (JSC_useJIT=0 at next start), WebGL off, media click-to-play.
// - Safest: Safer + JavaScript globally off on web pages (internal pages keep JS).
use std::cell::Cell;

use webkit2gtk::{SettingsExt, WebView, WebViewExt};

use crate::app::BrowserApp;
use crate::store::Store;

pub(crate) const KEY: &str = "security_level";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SecurityLevel {
    Standard,
    Safer,
    Safest,
}

impl SecurityLevel {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Safer => "safer",
            Self::Safest => "safest",
        }
    }

    pub(crate) fn from_str(s: &str) -> Self {
        match s {
            "safer" => Self::Safer,
            "safest" => Self::Safest,
            _ => Self::Standard,
        }
    }

    pub(crate) fn allows_web_js(self) -> bool {
        self != Self::Safest
    }

    pub(crate) fn allows_webgl(self) -> bool {
        self == Self::Standard
    }

    pub(crate) fn requires_media_gesture(self) -> bool {
        self != Self::Standard
    }
}

thread_local! {
    static LEVEL: Cell<SecurityLevel> = const { Cell::new(SecurityLevel::Standard) };
}

pub(crate) fn current() -> SecurityLevel {
    LEVEL.get()
}

pub(crate) fn boot(s: &Store) {
    let lvl = s
        .kv_get(KEY)
        .map(|v| SecurityLevel::from_str(&v))
        .unwrap_or(SecurityLevel::Standard);
    LEVEL.set(lvl);
}

fn is_js_exempt_internal(url: &str) -> bool {
    url == "about:home" || url == crate::sanitize::HOME_BASE_URI
}

pub(crate) fn apply_to_view(app: &BrowserApp, view: &WebView, url: Option<&str>) {
    let lvl = LEVEL.get();
    let webgl = lvl.allows_webgl() && !super::fingerprint::active();
    let gesture = lvl.requires_media_gesture();
    let js = match url {
        Some(u) if is_js_exempt_internal(u) => true,
        Some(u) if crate::store_zoom::host_of(u).is_some() => {
            lvl.allows_web_js() && crate::site_js::allowed_for_view_url(app, view, u)
        }
        _ => lvl.allows_web_js(),
    };
    if let Some(s) = WebViewExt::settings(view) {
        if s.enables_webgl() != webgl {
            s.set_enable_webgl(webgl);
        }
        if s.is_media_playback_requires_user_gesture() != gesture {
            s.set_media_playback_requires_user_gesture(gesture);
        }
        if s.enables_javascript() != js {
            s.set_enable_javascript(js);
        }
    }
}

pub(crate) fn apply_all(app: &BrowserApp) {
    let views: Vec<WebView> = app
        .tabs
        .borrow()
        .values()
        .filter_map(|t| t.view.clone())
        .collect();
    for v in views {
        let u = v.uri().map(|x| x.to_string());
        apply_to_view(app, &v, u.as_deref());
    }
}

pub(crate) fn set_level(app: &BrowserApp, lvl: SecurityLevel) {
    LEVEL.set(lvl);
    app.store.borrow_mut().kv_set(KEY, lvl.as_str()).ok();
    apply_all(app);
}

#[cfg(test)]
mod tests {
    use super::SecurityLevel::*;

    #[test]
    fn level_policy_matrix() {
        assert!(
            Standard.allows_web_js()
                && Standard.allows_webgl()
                && !Standard.requires_media_gesture()
        );
        assert!(Safer.allows_web_js() && !Safer.allows_webgl() && Safer.requires_media_gesture());
        assert!(
            !Safest.allows_web_js() && !Safest.allows_webgl() && Safest.requires_media_gesture()
        );
    }
}
