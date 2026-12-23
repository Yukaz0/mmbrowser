// Memory readings for Windows, with the names config.rs and the scheduler tick expect.

/// Same rule as the Linux build: 10% of RAM, at most 1500 MB.
pub fn auto_backpressure_kb(total_kb: u64) -> u64 {
    (total_kb / 10).min(1500 * 1024)
}

/// (total, available) physical memory in kB; zeros when unknown, which turns backpressure off.
fn memory_kb() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    match unsafe { GlobalMemoryStatusEx(&mut m) } {
        Ok(()) => (m.ullTotalPhys / 1024, m.ullAvailPhys / 1024),
        Err(_) => (0, 0),
    }
}

pub fn mem_total_kb() -> u64 {
    memory_kb().0
}

pub fn under_pressure(threshold_kb: u64) -> bool {
    let avail = memory_kb().1;
    threshold_kb > 0 && avail > 0 && avail < threshold_kb
}

/// Private memory (commit charge) of these processes in MB. Working sets would count the pages
/// that the WebView2 processes share once per process.
fn private_mb(pids: &[u32]) -> u64 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let mut sum = 0;
    for &pid in pids {
        let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
            continue;
        };
        let mut c = PROCESS_MEMORY_COUNTERS::default();
        let size = std::mem::size_of_val(&c) as u32;
        if unsafe { K32GetProcessMemoryInfo(h, &mut c, size) }.as_bool() {
            sum += c.PagefileUsage as u64;
        }
        let _ = unsafe { CloseHandle(h) };
    }
    sum / (1024 * 1024)
}

/// Memory of this program and every WebView2 process it started, in MB.
pub fn memory_mb(v: &wry::WebView) -> u64 {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment8;
    use windows::core::Interface;
    use wry::WebViewExtWindows;
    let mut pids = vec![std::process::id()];
    let mut read = || -> windows::core::Result<()> {
        let list = unsafe {
            v.environment()
                .cast::<ICoreWebView2Environment8>()?
                .GetProcessInfos()
        }?;
        let mut n = 0;
        unsafe { list.Count(&mut n) }?;
        for i in 0..n {
            let mut pid = 0;
            unsafe { list.GetValueAtIndex(i)?.ProcessId(&mut pid) }?;
            pids.push(pid as u32);
        }
        Ok(())
    };
    let _ = read();
    private_mb(&pids)
}
