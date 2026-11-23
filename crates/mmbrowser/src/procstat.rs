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
    parse_override(
        std::env::var("MM_SIMULATE_MEM_AVAILABLE_KB")
            .ok()
            .as_deref(),
    )
    .unwrap_or_else(|| kb_field("/proc/meminfo", "MemAvailable:"))
}

fn parse_override(v: Option<&str>) -> Option<u64> {
    v?.trim().parse().ok()
}

pub fn mem_total_kb() -> u64 {
    static TOTAL: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *TOTAL.get_or_init(|| kb_field("/proc/meminfo", "MemTotal:"))
}

/// Default backpressure threshold: 10% of RAM, capped at 1500 MB so big machines
/// do not evict early and 4-8 GB machines are not permanently "under pressure".
pub fn auto_backpressure_kb(total_kb: u64) -> u64 {
    (total_kb / 10).min(1500 * 1024)
}

/// True when MemAvailable is known (>0) and below a non-zero threshold.
pub fn under_pressure(avail_kb: u64, threshold_kb: u64) -> bool {
    threshold_kb > 0 && avail_kb > 0 && avail_kb < threshold_kb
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
        if std::path::Path::new("/proc/meminfo").exists() {
            assert!(mem_available_kb() > 0);
            assert!(mem_total_kb() > 0);
        }
        assert_eq!(parse_override(Some(" 1048576\n")), Some(1048576));
        assert_eq!(parse_override(Some("junk")), None);
        assert_eq!(parse_override(None), None);
    }

    #[test]
    fn auto_threshold_scales_and_caps() {
        assert_eq!(auto_backpressure_kb(8 * 1024 * 1024), 838860); // 8 GB -> ~819 MB
        assert_eq!(auto_backpressure_kb(32 * 1024 * 1024), 1500 * 1024); // capped
        assert_eq!(auto_backpressure_kb(0), 0); // unreadable -> disabled
    }

    #[test]
    fn under_pressure_boundaries() {
        assert!(!under_pressure(1000, 0)); // disabled
        assert!(!under_pressure(0, 1000)); // unknown avail
        assert!(!under_pressure(1000, 1000)); // equal is not under
        assert!(under_pressure(999, 1000));
    }
}
