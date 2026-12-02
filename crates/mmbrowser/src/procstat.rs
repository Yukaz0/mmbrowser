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
    #[cfg(any(test, feature = "labs"))]
    if let Some(kb) = parse_override(
        std::env::var("MM_SIMULATE_MEM_AVAILABLE_KB")
            .ok()
            .as_deref(),
    ) {
        return kb;
    }
    kb_field("/proc/meminfo", "MemAvailable:")
}

#[cfg(any(test, feature = "labs"))]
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

/// A web process is `WebKitWebProces` (comm, 15-char truncation) until the 10.22 web extension
/// renames it to `mmb-web`; both count, so the memory report works with or without the extension.
pub fn is_web_comm(comm: &str) -> bool {
    let c = comm.trim();
    c == WEB_COMM || c.starts_with("WebKitWebProces")
}

/// comm the web extension gives every web process.
pub const WEB_COMM: &str = "mmb-web";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Ui,
    Network,
    Web,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Ui => "mmbrowser (UI)",
            Kind::Network => "WebKitNetworkProcess",
            Kind::Web => "Web process",
        }
    }
}

/// One row of the Task Manager (10.22). Memory is in kB as /proc reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcRow {
    pub pid: u32,
    pub kind: Kind,
    pub rss_kb: u64,
    pub pss_kb: u64,
}

fn classify(comm: &str) -> Option<Kind> {
    let c = comm.trim();
    if is_web_comm(c) {
        Some(Kind::Web)
    } else if c.starts_with("WebKitNetworkPr") {
        Some(Kind::Network)
    } else {
        None
    }
}

/// Pure part of `task_rows`: `procs` is (pid, ppid, comm) for every process. Returns `me` as
/// the UI row plus every descendant of `me` (the sandbox puts bwrap in between, so not only
/// direct children) whose comm is a web or network process, sorted by pid after the UI row.
fn pick_rows(me: u32, procs: &[(u32, u32, String)]) -> Vec<(u32, Kind)> {
    let parent: std::collections::HashMap<u32, u32> =
        procs.iter().map(|(p, pp, _)| (*p, *pp)).collect();
    let descends = |mut p: u32| {
        // The hop bound only guards against a malformed /proc snapshot looping.
        for _ in 0..64 {
            match parent.get(&p) {
                Some(&pp) if pp == me => return true,
                Some(&pp) if pp > 1 => p = pp,
                _ => return false,
            }
        }
        false
    };
    let mut out: Vec<(u32, Kind)> = procs
        .iter()
        .filter(|(p, _, _)| *p != me && descends(*p))
        .filter_map(|(p, _, c)| classify(c).map(|k| (*p, k)))
        .collect();
    out.sort_by_key(|(p, _)| *p);
    out.insert(0, (me, Kind::Ui));
    out
}

fn ppid_of(pid: u32) -> Option<u32> {
    let s = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    s.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

/// Task Manager data: the UI process, the network process and every web process of this
/// browser, with RSS and PSS. WebKit has no pid-per-tab API, so there is no tab mapping.
pub fn task_rows() -> Vec<ProcRow> {
    let procs: Vec<(u32, u32, String)> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let pid: u32 = e.file_name().to_str()?.parse().ok()?;
            let comm = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
            Some((pid, ppid_of(pid)?, comm))
        })
        .collect();
    pick_rows(std::process::id(), &procs)
        .into_iter()
        .map(|(pid, kind)| ProcRow {
            pid,
            kind,
            rss_kb: kb_field(&format!("/proc/{pid}/status"), "VmRSS:"),
            pss_kb: kb_field(&format!("/proc/{pid}/smaps_rollup"), "Pss:"),
        })
        .collect()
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
        if !is_web_comm(&comm) {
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

    #[test]
    fn comm_classification() {
        assert!(is_web_comm("mmb-web\n"));
        assert!(is_web_comm("WebKitWebProces"));
        assert!(!is_web_comm("WebKitNetworkPr"));
        assert_eq!(classify("WebKitNetworkPr\n"), Some(Kind::Network));
        assert_eq!(classify("mmbrowser"), None);
    }

    #[test]
    fn pick_rows_takes_descendants_only() {
        let p = |a: u32, b: u32, c: &str| (a, b, c.to_string());
        let procs = vec![
            p(1, 0, "systemd"),
            p(100, 1, "mmbrowser"),
            p(110, 100, "WebKitNetworkPr"),
            p(120, 100, "bwrap"),
            p(121, 120, "mmb-web"), // sandboxed: grandchild of the UI process
            p(130, 100, "WebKitWebProces"),
            p(200, 1, "mmb-web"), // somebody else's browser
            p(210, 100, "xdg-dbus-proxy"),
        ];
        assert_eq!(
            pick_rows(100, &procs),
            vec![
                (100, Kind::Ui),
                (110, Kind::Network),
                (121, Kind::Web),
                (130, Kind::Web)
            ]
        );
    }

    #[test]
    fn task_rows_sees_this_process_with_pss() {
        let rows = task_rows();
        assert_eq!(rows[0].pid, std::process::id());
        assert_eq!(rows[0].kind, Kind::Ui);
        assert!(rows[0].rss_kb > 0 && rows[0].pss_kb > 0);
    }
}
