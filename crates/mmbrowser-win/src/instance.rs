// One window for each user. A later start hands its address to the open window and ends, which is
// how Windows opens a link in the default browser.
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetForegroundWindow, WM_COPYDATA,
};
use windows::core::HSTRING;

pub const CLASS: &str = "mmbrowser";
/// Marks our own messages, and is the answer to one that arrived.
const OPEN: usize = 0x6d6d_6272;

type Handler = Box<dyn Fn(String)>;

/// Calls `f` with the argument of every later start; empty when it had none.
pub fn listen(hwnd: HWND, f: impl Fn(String) + 'static) {
    // Lives as long as the window, which is as long as the process.
    let f: Box<Handler> = Box::new(Box::new(f));
    let _ = unsafe { SetWindowSubclass(hwnd, Some(receive), OPEN, Box::into_raw(f) as usize) };
}

unsafe extern "system" fn receive(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    handler: usize,
) -> LRESULT {
    if msg == WM_COPYDATA
        && let Some(data) = unsafe { (lparam.0 as *const COPYDATASTRUCT).as_ref() }
        && data.dwData == OPEN
    {
        let bytes = if data.lpData.is_null() {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) }
        };
        let handler = unsafe { &*(handler as *const Handler) };
        handler(String::from_utf8_lossy(bytes).into_owned());
        return LRESULT(OPEN as isize);
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Hands `arg` to the open window. False when no window took it.
pub fn forward(class: &str, arg: &str) -> bool {
    // The first copy may still be starting: it has no window yet, or one that does not listen yet.
    let end = Instant::now() + Duration::from_secs(15);
    while Instant::now() < end {
        if let Ok(hwnd) = unsafe { FindWindowW(&HSTRING::from(class), None) }
            && send(hwnd, arg)
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn send(hwnd: HWND, arg: &str) -> bool {
    let data = COPYDATASTRUCT {
        dwData: OPEN,
        cbData: arg.len() as u32,
        lpData: arg.as_ptr() as _,
    };
    let mut answer = 0;
    unsafe {
        // Windows lets the program the user just started pass the focus on, not the open one take it.
        let _ = SetForegroundWindow(hwnd);
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&data as *const _ as isize),
            SMTO_ABORTIFHUNG,
            10_000,
            Some(&mut answer),
        );
    }
    answer == OPEN
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, MSG, WINDOW_EX_STYLE, WS_OVERLAPPED,
    };
    use windows::core::w;

    #[test]
    fn a_later_start_reaches_the_window() {
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        std::thread::spawn(move || unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("mmbrowser instance test"),
                WS_OVERLAPPED,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            listen(hwnd, move |arg| tx.send(arg).unwrap());
            ready.send(hwnd.0 as usize).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        });
        let hwnd = HWND(started.recv().unwrap() as _);
        for arg in ["https://example.com/?q=caf\u{e9}&b=1#x", ""] {
            assert!(send(hwnd, arg));
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), arg);
        }
    }
}
