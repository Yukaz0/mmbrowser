// /proc readers for the memory report (same math as bin/spike.rs, which is
// left untouched as the frozen Phase-1 regression probe).
use std::fs;

fn kb_field(file: &str, prefix: &str) -> u64 {
    let Ok(status) = fs::read_to_string(file) else {
        return 0;
    };
    for line in status.lines() {
        if let Some(v) = line.strip_prefix(prefix) {
            return v.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
        }
    }
    0
}

pub fn rss_kb_self() -> u64 {
    kb_field("/proc/self/status", "VmRSS:")
}
/// Read MemAvailable from /proc/meminfo in KB.
/// Supports MM_SIMULATE_MEM_AVAILABLE_KB environment override for deterministic testing.
pub fn mem_available_kb() -> u64 {
    if let Ok(sim) = std::env::var("MM_SIMULATE_MEM_AVAILABLE_KB") {
        if let Ok(val) = sim.trim().parse::<u64>() {
            return val;
        }
    }
    kb_field("/proc/meminfo", "MemAvailable:")
}

/// (count, total_rss_kb, total_pss_kb) of live WebKit web processes.
/// PSS splits shared pages fairly between sharers — honest marginal per-tab
/// cost; RSS is what the process maps, not what it owns (VERIFIED-API.md).
pub fn web_processes() -> (usize, u64, u64) {
    let mut count = 0usize;
    let mut rss = 0u64;
    let mut pss = 0u64;
    let Ok(entries) = fs::read_dir("/proc") else {
        return (0, 0, 0);
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(pid) = name
            .to_str()
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
        else {
            continue;
        };
        let Ok(comm) = fs::read_to_string(format!("/proc/{pid}/comm")) else {
            continue;
        };
        if !comm.trim().starts_with("WebKitWebProces") {
            continue;
        }
        count += 1;
        rss += kb_field(&format!("/proc/{pid}/status"), "VmRSS:");
        pss += kb_field(&format!("/proc/{pid}/smaps_rollup"), "Pss:");
    }
    (count, rss, pss)
}

pub fn report(tag: &str) {
    let (n, web_rss, web_pss) = web_processes();
    println!(
        "[{tag}] web_processes={n} web_rss={} MB web_pss={} MB ui_rss={} MB",
        web_rss / 1024,
        web_pss / 1024,
        rss_kb_self() / 1024
    );
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mem_available_kb_read_and_override() {
        let real = mem_available_kb();
        if std::path::Path::new("/proc/meminfo").exists() {
            assert!(real > 0);
        }
        std::env::set_var("MM_SIMULATE_MEM_AVAILABLE_KB", "1048576");
        let simulated = mem_available_kb();
        std::env::remove_var("MM_SIMULATE_MEM_AVAILABLE_KB");
        assert_eq!(simulated, 1048576);
    }
}
