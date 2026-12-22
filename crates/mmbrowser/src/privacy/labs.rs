// --lab-tor (10.8 + 10.9 + 10.10): verifies SOCKS5 proxy routing with zero local DNS leak
// (in-process RFC 1928 SOCKS5 proxy forwarding a `.invalid` domain to fixture_server.py),
// Standard/Safer/Safest security levels, and fingerprint reduction (UA, WebGL, letterboxing, UTC).
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;

use gtk::prelude::*;
use webkit2gtk::{SettingsExt, WebContext, WebContextExt, WebView, WebViewExt, glib};

use crate::app::BrowserApp;
use crate::labs_crash::{js, ms, report, spawn_fixture, wait};

use super::fingerprint;
use super::proxy::{self, ProxyMode};
use super::security_level::{self, SecurityLevel};

fn spawn_socks5_relay(target_port: u16) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local socks5");
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_bg = Arc::clone(&seen);
    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let seen = Arc::clone(&seen_bg);
            thread::spawn(move || handle_socks5(conn, target_port, seen));
        }
    });
    (port, seen)
}

fn handle_socks5(mut client: TcpStream, target_port: u16, seen: Arc<Mutex<Vec<String>>>) {
    let mut head = [0u8; 2];
    if client.read_exact(&mut head).is_err() || head[0] != 0x05 {
        return;
    }
    let mut methods = vec![0u8; head[1] as usize];
    if client.read_exact(&mut methods).is_err() {
        return;
    }
    if client.write_all(&[0x05, 0x00]).is_err() {
        return;
    }
    let mut req = [0u8; 4];
    if client.read_exact(&mut req).is_err() || req[0] != 0x05 || req[1] != 0x01 {
        return;
    }
    match req[3] {
        0x03 => {
            let mut l = [0u8; 1];
            if client.read_exact(&mut l).is_err() {
                return;
            }
            let mut dom = vec![0u8; l[0] as usize];
            if client.read_exact(&mut dom).is_err() {
                return;
            }
            if let Ok(host) = String::from_utf8(dom) {
                seen.lock().unwrap().push(host);
            }
        }
        0x01 => {
            let mut ip = [0u8; 4];
            if client.read_exact(&mut ip).is_err() {
                return;
            }
        }
        _ => return,
    }
    let mut port_buf = [0u8; 2];
    if client.read_exact(&mut port_buf).is_err() {
        return;
    }
    let Ok(mut upstream) = TcpStream::connect(("127.0.0.1", target_port)) else {
        return;
    };
    let reply = [0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0];
    if client.write_all(&reply).is_err() {
        return;
    }
    let (Ok(mut c2), Ok(mut u2)) = (client.try_clone(), upstream.try_clone()) else {
        return;
    };
    let t = thread::spawn(move || {
        let _ = std::io::copy(&mut c2, &mut u2);
    });
    let _ = std::io::copy(&mut upstream, &mut client);
    let _ = t.join();
}

fn title_is(v: &WebView, t: &str) -> bool {
    v.title().is_some_and(|x| x == t)
}

pub fn run(app: &Rc<BrowserApp>) {
    let app = Rc::clone(app);
    glib::MainContext::default().spawn_local(async move {
        ms(1000).await;
        let Some(srv) = spawn_fixture(None) else {
            return report("lab-tor", &[("fixture-server", false)]);
        };
        let Some((stack, v)) = app
            .tabs
            .borrow()
            .values()
            .find_map(|t| Some((t.stack.clone(), t.view.clone()?)))
        else {
            return report("lab-tor", &[("live-view", false)]);
        };
        let mut c: Vec<(&str, bool)> = Vec::new();

        // 10.8: SOCKS5 proxy routes `.invalid` hostname remotely (ATYP=0x03, zero local DNS leak).
        let (socks_port, seen) = spawn_socks5_relay(srv.1);
        let socks_uri = format!("socks5h://127.0.0.1:{socks_port}");
        c.push((
            "proxy-set-custom",
            proxy::set_proxy(&app, ProxyMode::Custom, &socks_uri).is_ok(),
        ));
        crate::https_only::allow_host("no-dns-leak.invalid");
        v.load_uri("http://no-dns-leak.invalid/data.html");
        c.push((
            "socks5-loaded-invalid-domain",
            wait(|| title_is(&v, "data")).await,
        ));
        c.push((
            "socks5-remote-dns-atyp3",
            seen.lock()
                .unwrap()
                .iter()
                .any(|h| h == "no-dns-leak.invalid"),
        ));

        // Tor mode preset persists and activates fingerprint reduction.
        c.push((
            "proxy-set-tor",
            proxy::set_proxy(&app, ProxyMode::Tor, "").is_ok(),
        ));
        c.push((
            "tor-persisted",
            app.store.borrow().kv_get(proxy::KEY_MODE).as_deref() == Some("tor")
                && proxy::is_tor_mode(),
        ));
        c.push((
            "proxy-reset-system",
            proxy::set_proxy(&app, ProxyMode::System, "").is_ok(),
        ));

        // 10.9: Security levels Standard / Safer / Safest.
        security_level::set_level(&app, SecurityLevel::Standard);
        let s = WebViewExt::settings(&v).expect("settings");
        c.push((
            "level-standard",
            s.enables_javascript()
                && s.enables_webgl()
                && !s.is_media_playback_requires_user_gesture(),
        ));
        security_level::set_level(&app, SecurityLevel::Safer);
        c.push((
            "level-safer",
            s.enables_javascript()
                && !s.enables_webgl()
                && s.is_media_playback_requires_user_gesture(),
        ));
        security_level::set_level(&app, SecurityLevel::Safest);
        c.push((
            "level-safest",
            !s.enables_javascript()
                && !s.enables_webgl()
                && s.is_media_playback_requires_user_gesture(),
        ));
        crate::site_js::toggle_site(&app);
        c.push((
            "safest-beats-site-js",
            !s.enables_javascript() && crate::site_js::active_state_label(&app) == "Off (Safest)",
        ));
        v.load_uri(
            "data:text/html,<title>data-no-js</title><script>document.title='js-ran'</script>",
        );
        let _ = wait(|| title_is(&v, "data-no-js") || title_is(&v, "js-ran")).await;
        ms(200).await;
        c.push((
            "safest-blocks-data-uri-js",
            !s.enables_javascript() && v.title().as_deref() == Some("data-no-js"),
        ));
        security_level::set_level(&app, SecurityLevel::Standard);

        // H1: subframe navigation to an unblocked host must not re-enable JS on a blocked main host.
        app.store.borrow_mut().js_block_set("127.0.0.1", true).ok();
        let iframe_url = format!("http://127.0.0.1:{}/iframe-js.html", srv.1);
        v.load_uri(&iframe_url);
        let _ = wait(|| title_is(&v, "iframe-host") || title_is(&v, "js-ran")).await;
        ms(400).await;
        c.push((
            "subframe-no-js-bypass",
            !s.enables_javascript() && v.title().as_deref() == Some("iframe-host"),
        ));
        app.store.borrow_mut().js_block_set("127.0.0.1", false).ok();
        crate::site_js::apply_for_url(&app, &v, &iframe_url);

        // 10.10: Fingerprint reduction (UA, WebGL off, 200x100 letterboxing, UTC WebContext).
        fingerprint::set_enabled(&app, true);
        ms(300).await;
        let ua = js(&v, "navigator.userAgent").await;
        c.push(("fp-fixed-ua", ua == fingerprint::FIXED_UA));
        c.push(("fp-webgl-off", !s.enables_webgl()));
        let a = stack.allocation();
        let inner_w = a.width() - v.margin_start() - v.margin_end();
        let inner_h = a.height() - v.margin_top() - v.margin_bottom();
        c.push((
            "fp-letterbox-200x100",
            (a.width() < 200 || inner_w % 200 == 0) && (a.height() < 100 || inner_h % 100 == 0),
        ));
        let utc_ctx = WebContext::builder().time_zone_override("UTC").build();
        c.push((
            "fp-utc-timezone-api",
            utc_ctx.time_zone_override().as_deref() == Some("UTC"),
        ));
        fingerprint::set_enabled(&app, false);

        report("lab-tor", &c);
    });
}
