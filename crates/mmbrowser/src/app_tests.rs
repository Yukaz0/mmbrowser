use crate::scheduler::{self, InFlightGuard, SchedCfg, TabMeta, TabState};

#[test]
fn cap_admission_evicts_lru_and_protects_loading() {
    let metas = vec![
        TabMeta::new(1, TabState::Loading, false, false, 100, false),
        TabMeta::new(2, TabState::Live, false, true, 200, false),
        TabMeta::new(3, TabState::Live, false, false, 300, false),
    ];
    let cfg = SchedCfg {
        suspend_after_ms: 90_000,
        max_live: 2,
        aggressive: false,
    };
    let evictions = scheduler::decide_admission(&metas, None, &cfg);
    assert_eq!(evictions, vec![scheduler::Cmd::Suspend(3)]);
}

#[test]
fn keep_alive_protection_busts_cap_when_all_pinned() {
    let metas = vec![
        TabMeta::new(1, TabState::Live, true, false, 100, false),
        TabMeta::new(2, TabState::Live, true, true, 200, false),
    ];
    let cfg = SchedCfg {
        suspend_after_ms: 90_000,
        max_live: 1,
        aggressive: false,
    };
    let evictions = scheduler::decide_admission(&metas, None, &cfg);
    assert_eq!(evictions, vec![]);
}

#[test]
fn in_flight_duplicate_suspend_suppression() {
    let mut guard = InFlightGuard::new();
    let token = guard.try_start_suspend(42).unwrap();
    assert!(guard.is_suspending(42));
    assert!(guard.try_start_suspend(42).is_err());
    guard.finish_suspend(42, token);
    assert!(!guard.is_suspending(42));
}
