// 10.22: WebKit loads this library into every web process and calls the initialize symbol
// on the process main thread. prctl(PR_SET_NAME) there renames the process (its comm), so
// btop/top/ps show `mmb-web` instead of `WebKitWebProces`. WebKit passes a WebKitWebExtension
// pointer that is not needed here.
use std::ffi::{c_char, c_int, c_void};

const PR_SET_NAME: c_int = 15;
const NAME: &[u8] = b"mmb-web\0";

unsafe extern "C" {
    fn prctl(option: c_int, ...) -> c_int;
}

/// Renames the calling thread; returns true on success.
pub fn set_process_name() -> bool {
    // SAFETY: NAME is a NUL-terminated string shorter than the 16-byte comm limit.
    unsafe { prctl(PR_SET_NAME, NAME.as_ptr() as *const c_char) == 0 }
}

/// # Safety
/// Called by WebKit with a valid (and here unused) WebKitWebExtension pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn webkit_web_extension_initialize(_extension: *mut c_void) {
    set_process_name();
}

#[cfg(test)]
mod tests {
    #[test]
    fn renames_the_calling_thread() {
        let t = std::thread::spawn(|| {
            assert!(super::set_process_name());
            std::fs::read_to_string("/proc/thread-self/comm").unwrap()
        });
        assert_eq!(t.join().unwrap().trim(), "mmb-web");
    }
}
