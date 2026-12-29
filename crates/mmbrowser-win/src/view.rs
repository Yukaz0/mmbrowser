// WebView2 pieces: the shell view, tab views and what they report.
//
// Handlers only post an event. WebView2 forbids creating or closing a view inside its callbacks.
use std::rc::Rc;

use tao::{event_loop::EventLoopProxy, window::Window};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    ContainsFullScreenElementChangedEventHandler, IsDocumentPlayingAudioChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PROCESS_FAILED_KIND,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT, ICoreWebView2, ICoreWebView2_8,
    },
    NavigationStartingEventHandler, ProcessFailedEventHandler, SourceChangedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_CLIPSIBLINGS,
};
use windows::core::{BOOL, HSTRING, Interface, PWSTR, w};
use wry::{
    NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder,
    WebViewBuilderExtWindows, WebViewExtWindows,
};

use crate::adblock::Blocklist;

pub enum Ev {
    /// `command\nargument` from the shell page or a shortcut. Never from a web page.
    Shell(String),
    /// The argument of a later start, empty when it had none: instance.rs.
    Open(String),
    Url(i64),
    Title(i64, String),
    Loading(i64, bool),
    Audio(i64, bool),
    Fullscreen(i64, bool),
    /// A page wants a window: popup::next().
    Popup,
    /// A download waits for a file name: download::next().
    Download,
    /// A download from this tab ended.
    Downloaded(i64, std::path::PathBuf, crate::download::End),
    /// The icon of a site, as PNG in base64.
    Icon(String, String),
    /// The page in this tab closed itself.
    Closed(i64),
    /// The scroll position read before a tab is put to sleep.
    Scrolled(i64, i64),
    /// The install button on a store page, in this tab.
    Install(i64),
    Ext(crate::app::extensions::ExtEv),
    /// New block lists, parsed: Blocklist::replace().
    Filters(Vec<u8>),
    /// The web engine, or the shell page's own process, is gone: the window can no longer work.
    EngineGone,
}

pub type Proxy = EventLoopProxy<Ev>;

/// Common to every view: WebView2 refuses a second view whose browser arguments differ.
///
/// wry's own arguments turn SmartScreen off and let pages start sound by themselves. Setting the
/// arguments here keeps SmartScreen on and WebView2's normal autoplay rule.
/// BackForwardCache off: it keeps the page you left in memory, with its process (D13).
/// AudioServiceOutOfProcess off: sharing the window (Discord) records this process and its direct
/// children, and the sound service is one level deeper.
fn builder(ctx: &mut WebContext, bounds: Rect) -> WebViewBuilder<'_> {
    WebViewBuilder::new_with_web_context(ctx)
        .with_browser_extensions_enabled(true)
        .with_bounds(bounds)
        .with_additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,BackForwardCache,AudioServiceOutOfProcess",
        )
}

/// The only view with an IPC handler, so it must never show anything but its own page.
pub fn shell(
    w: &Window,
    ctx: &mut WebContext,
    bounds: Rect,
    proxy: &Proxy,
) -> wry::Result<WebView> {
    let p = proxy.clone();
    let v = builder(ctx, bounds)
        .with_background_color((0x23, 0x20, 0x1d, 0xff))
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_hotkeys_zoom(false)
        .with_navigation_handler(|url| url.starts_with("data:") || url.starts_with("about:"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            let _ = p.send_event(Ev::Shell(req.into_body()));
        })
        .with_html(crate::shell::html())
        .build_as_child(w)?;
    finish(&v, proxy)?;
    let p = proxy.clone();
    let failed = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(args) = args {
            unsafe { args.ProcessFailedKind(&mut kind) }?;
        }
        if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
        {
            let _ = p.send_event(Ev::EngineGone);
        }
        Ok(())
    }));
    unsafe { v.webview().add_ProcessFailed(&failed, &mut 0) }?;
    Ok(v)
}

/// What a new tab view shows.
pub enum Show<'a> {
    Url(&'a str),
    /// A window for this page. The engine loads it, and wants it in the same environment.
    PopupOf(&'a WebView),
}

/// A tab with an id below zero is private: the engine keeps its data in memory, apart from the rest,
/// until the last private view is gone.
pub fn tab(
    w: &Window,
    ctx: &mut WebContext,
    bounds: Rect,
    proxy: &Proxy,
    id: i64,
    show: Show,
    ads: &Rc<Blocklist>,
) -> wry::Result<WebView> {
    let (title, load) = (proxy.clone(), proxy.clone());
    let install = proxy.clone();
    let mut b = builder(ctx, bounds);
    if let Show::PopupOf(opener) = &show {
        b = b.with_environment(opener.environment());
    }
    let v = b
        .with_incognito(id < 0)
        .with_devtools(true)
        .with_hotkeys_zoom(true)
        .with_initialization_script(include_str!("../assets/store.js"))
        // Tabs have no way to send a command, so the button in store.js goes to this address.
        .with_navigation_handler(move |url| {
            let ask = url.starts_with("https://mmb-install.invalid/");
            if ask {
                let _ = install.send_event(Ev::Install(id));
            }
            !ask
        })
        .with_document_title_changed_handler(move |t| {
            let _ = title.send_event(Ev::Title(id, t));
        })
        .with_on_page_load_handler(move |e, _| {
            let _ = load.send_event(Ev::Loading(id, matches!(e, PageLoadEvent::Started)));
        })
        // The address is loaded once the ad blocker is attached.
        .build_as_child(w)?;
    finish(&v, proxy)?;
    crate::popup::listen(&v, proxy, id)?;
    crate::download::listen(&v, proxy, id)?;
    // Icons are stored, and would tell which sites were open.
    if id >= 0 {
        crate::icon::listen(&v, proxy)?;
    }
    block_ads(&v, ads)?;
    // The name belongs to the view this tab had before it slept.
    ads.scripts.borrow_mut().remove(&id);
    youtube_ads(&v, id, ads)?;

    let wv = v.webview();
    let mut token = 0;
    let p = proxy.clone();
    let source = SourceChangedEventHandler::create(Box::new(move |_, _| {
        let _ = p.send_event(Ev::Url(id));
        Ok(())
    }));
    let p = proxy.clone();
    let full = ContainsFullScreenElementChangedEventHandler::create(Box::new(move |wv, _| {
        let mut on = BOOL::default();
        if let Some(wv) = wv {
            unsafe { wv.ContainsFullScreenElement(&mut on) }?;
        }
        let _ = p.send_event(Ev::Fullscreen(id, on.as_bool()));
        Ok(())
    }));
    let p = proxy.clone();
    let audio = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |wv, _| {
        let mut on = BOOL::default();
        if let Some(wv) = wv {
            unsafe {
                wv.cast::<ICoreWebView2_8>()?
                    .IsDocumentPlayingAudio(&mut on)
            }?;
        }
        let _ = p.send_event(Ev::Audio(id, on.as_bool()));
        Ok(())
    }));
    unsafe {
        wv.add_SourceChanged(&source, &mut token)?;
        wv.add_ContainsFullScreenElementChanged(&full, &mut token)?;
        wv.cast::<ICoreWebView2_8>()?
            .add_IsDocumentPlayingAudioChanged(&audio, &mut token)?;
    }
    if let Show::Url(url) = show {
        v.load_url(url)?;
    }
    Ok(v)
}

/// Puts youtube.js into a view or takes it out, as the Settings switch says. A page that is already
/// open changes when it is loaded again.
pub fn youtube_ads(v: &WebView, id: i64, ads: &Rc<Blocklist>) -> windows::core::Result<()> {
    let wv = v.webview();
    let old = ads.scripts.borrow_mut().remove(&id);
    if let Some(old) = old {
        unsafe { wv.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old)) }?;
    }
    if !ads.is_on() {
        return Ok(());
    }
    let ads = Rc::clone(ads);
    // Waits, because a page loaded before the answer would start without the script.
    AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
        Box::new(move |done| unsafe {
            let js = HSTRING::from(include_str!("../assets/youtube.js"));
            wv.AddScriptToExecuteOnDocumentCreated(&js, &done)
                .map_err(Into::into)
        }),
        Box::new(move |r, name| {
            r?;
            ads.scripts.borrow_mut().insert(id, name);
            Ok(())
        }),
    )
    .map_err(|e| match e {
        webview2_com::Error::WindowsError(e) => e,
        e => windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()),
    })
}

/// Refuses scripts and frames the lists name, so the frames never get a process.
fn block_ads(v: &WebView, ads: &Rc<Blocklist>) -> wry::Result<()> {
    let page = |wv: Option<ICoreWebView2>| -> windows::core::Result<String> {
        let mut s = PWSTR::null();
        if let Some(wv) = wv {
            unsafe { wv.Source(&mut s) }?;
        }
        Ok(take_pwstr(s))
    };
    let list = Rc::clone(ads);
    let frames = NavigationStartingEventHandler::create(Box::new(move |wv, args| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = PWSTR::null();
        unsafe { args.Uri(&mut uri) }?;
        if list.blocks(&take_pwstr(uri), &page(wv)?, "subdocument") {
            unsafe { args.SetCancel(true) }?;
        }
        Ok(())
    }));
    let list = Rc::clone(ads);
    let env = v.environment();
    let scripts = WebResourceRequestedEventHandler::create(Box::new(move |wv, args| {
        let Some(args) = args else { return Ok(()) };
        let mut uri = PWSTR::null();
        unsafe { args.Request()?.Uri(&mut uri) }?;
        if list.blocks(&take_pwstr(uri), &page(wv)?, "script") {
            let no = unsafe { env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!("")) }?;
            unsafe { args.SetResponse(&no) }?;
        }
        Ok(())
    }));
    let wv = v.webview();
    let mut token = 0;
    unsafe {
        wv.add_FrameNavigationStarting(&frames, &mut token)?;
        wv.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT)?;
        wv.add_WebResourceRequested(&scripts, &mut token)?;
    }
    Ok(())
}

/// Shared by both kinds: our shortcuts, and not painting over the view stacked on top.
fn finish(v: &WebView, proxy: &Proxy) -> wry::Result<()> {
    let p = proxy.clone();
    let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        let Some(args) = args else { return Ok(()) };
        let (mut kind, mut vk) = (COREWEBVIEW2_KEY_EVENT_KIND::default(), 0);
        unsafe {
            args.KeyEventKind(&mut kind)?;
            args.VirtualKey(&mut vk)?;
        }
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
        {
            return Ok(());
        }
        let down = |k: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| unsafe {
            GetKeyState(k.0.into()) < 0
        };
        if let Some(cmd) =
            crate::shell::shortcut(vk, down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU))
        {
            unsafe { args.SetHandled(true) }?;
            let _ = p.send_event(Ev::Shell(cmd.to_string()));
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        v.controller()
            .add_AcceleratorKeyPressed(&keys, &mut token)?;
        let style = GetWindowLongPtrW(v.hwnd(), GWL_STYLE);
        SetWindowLongPtrW(v.hwnd(), GWL_STYLE, style | WS_CLIPSIBLINGS.0 as isize);
    }
    Ok(())
}
