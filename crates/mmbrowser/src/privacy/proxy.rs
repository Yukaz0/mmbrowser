// 10.8 Network proxy settings (system / none / custom SOCKS5 / Tor 127.0.0.1:9050).
// GLib GIO's GSocks5Proxy resolves DNS remotely over `socks5://` (and does not recognize
// `socks5h://`), so `socks5h://` inputs are normalized to `socks5://`.
use std::cell::{Cell, RefCell};

use webkit2gtk::{
    NetworkProxyMode, NetworkProxySettings, WebContextExt, WebsiteDataManager,
    WebsiteDataManagerExt,
};

use crate::app::BrowserApp;
use crate::store::Store;

pub(crate) const KEY_MODE: &str = "proxy_mode";
pub(crate) const KEY_CUSTOM: &str = "proxy_custom";
pub(crate) const TOR_PROXY_URI: &str = "socks5://127.0.0.1:9050";
pub(crate) const FAIL_CLOSED_URI: &str = "socks5://127.0.0.1:0";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProxyMode {
    System,
    None,
    Custom,
    Tor,
}

impl ProxyMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::None => "none",
            Self::Custom => "custom",
            Self::Tor => "tor",
        }
    }

    pub(crate) fn from_str(s: &str) -> Self {
        match s {
            "none" => Self::None,
            "custom" => Self::Custom,
            "tor" => Self::Tor,
            _ => Self::System,
        }
    }
}

thread_local! {
    static MODE: Cell<ProxyMode> = const { Cell::new(ProxyMode::System) };
    static CUSTOM: RefCell<String> = const { RefCell::new(String::new()) };
}

pub(crate) fn current_mode() -> ProxyMode {
    MODE.get()
}

pub(crate) fn custom_uri() -> String {
    CUSTOM.with(|c| c.borrow().clone())
}

pub(crate) fn is_tor_mode() -> bool {
    MODE.get() == ProxyMode::Tor
}

pub(crate) fn normalize_proxy_uri(raw: &str) -> Result<String, String> {
    if raw.chars().any(char::is_control) {
        return Err("Proxy URI cannot contain control characters".into());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a proxy URI (e.g. socks5://127.0.0.1:1080)".into());
    }
    let normalized = if let Some(rest) = trimmed
        .get(..10)
        .filter(|s| s.eq_ignore_ascii_case("socks5h://"))
        .and(trimmed.get(10..))
    {
        format!("socks5://{rest}")
    } else {
        trimmed.to_string()
    };
    let Some((scheme, rest)) = normalized.split_once("://") else {
        return Err("Proxy must start with socks5://, socks4a://, http://, or https://".into());
    };
    let scheme_lc = scheme.to_ascii_lowercase();
    if !matches!(scheme_lc.as_str(), "socks5" | "socks4a" | "http" | "https") {
        return Err("Supported schemes: socks5://, socks4a://, http://, https://".into());
    }
    let host_port = rest.split('/').next().unwrap_or("");
    if host_port.is_empty() || host_port.chars().any(char::is_whitespace) {
        return Err("Proxy host cannot be empty or contain spaces".into());
    }
    Ok(format!("{scheme_lc}://{rest}"))
}

pub(crate) fn boot(s: &Store) {
    let m = s
        .kv_get(KEY_MODE)
        .map(|v| ProxyMode::from_str(&v))
        .unwrap_or(ProxyMode::System);
    let c = s
        .kv_get(KEY_CUSTOM)
        .and_then(|v| normalize_proxy_uri(&v).ok())
        .unwrap_or_default();
    MODE.set(m);
    CUSTOM.with(|slot| *slot.borrow_mut() = c);
}

pub(crate) fn effective_custom_uri(saved: &str) -> &str {
    if saved.is_empty() {
        FAIL_CLOSED_URI
    } else {
        saved
    }
}

pub(crate) fn apply_to_manager(mgr: &WebsiteDataManager) {
    match MODE.get() {
        ProxyMode::System => mgr.set_network_proxy_settings(NetworkProxyMode::Default, None),
        ProxyMode::None => mgr.set_network_proxy_settings(NetworkProxyMode::NoProxy, None),
        ProxyMode::Tor => {
            let mut ps = NetworkProxySettings::new(Some(TOR_PROXY_URI), &[]);
            mgr.set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut ps));
        }
        ProxyMode::Custom => {
            let uri = custom_uri();
            let target = effective_custom_uri(&uri);
            if uri.is_empty() {
                eprintln!(
                    "[proxy] custom proxy URI missing or invalid; failing closed via {target}"
                );
            }
            let mut ps = NetworkProxySettings::new(Some(target), &[]);
            mgr.set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut ps));
        }
    }
}

pub(crate) fn apply_live() {
    if let Some(m) = crate::web_ctx::get().website_data_manager() {
        apply_to_manager(&m);
    }
    if let Some(m) = crate::private::active_context().and_then(|c| c.website_data_manager()) {
        apply_to_manager(&m);
    }
}

pub(crate) fn set_proxy(app: &BrowserApp, mode: ProxyMode, raw_custom: &str) -> Result<(), String> {
    let custom = if mode == ProxyMode::Custom {
        normalize_proxy_uri(raw_custom)?
    } else {
        custom_uri()
    };
    MODE.set(mode);
    CUSTOM.with(|slot| *slot.borrow_mut() = custom.clone());
    {
        let mut s = app.store.borrow_mut();
        s.kv_set(KEY_MODE, mode.as_str()).ok();
        if mode == ProxyMode::Custom {
            s.kv_set(KEY_CUSTOM, &custom).ok();
        }
    }
    apply_live();
    super::fingerprint::apply_all(app);
    super::security_level::apply_all(app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_socks5h_to_gio_socks5() {
        assert_eq!(
            normalize_proxy_uri("socks5h://127.0.0.1:9050").unwrap(),
            "socks5://127.0.0.1:9050"
        );
        assert_eq!(
            normalize_proxy_uri("  SOCKS5://127.0.0.1:1080  ").unwrap(),
            "socks5://127.0.0.1:1080"
        );
        assert!(normalize_proxy_uri("ftp://127.0.0.1:21").is_err());
        assert!(normalize_proxy_uri("socks5://").is_err());
        assert!(normalize_proxy_uri("socks5://a.test\n").is_err());
        assert_eq!(effective_custom_uri(""), FAIL_CLOSED_URI);
        assert_eq!(
            effective_custom_uri("socks5://127.0.0.1:1080"),
            "socks5://127.0.0.1:1080"
        );
    }
}
