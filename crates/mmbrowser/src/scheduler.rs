// Scheduler — pure decision core (docs/IMPLEMENTATION.md §4).
//
// `decide(&[TabMeta], now_ms, &cfg) -> Vec<Cmd>` has NO side effects, no
// clock, no SQLite, no GTK: the UI layer executes the returned commands.
// That makes every policy choice unit-testable, which is the whole point
// of keeping this file pure.
//
// Invariants (ROADMAP 2.2):
//   I1  live_count must not exceed cfg.max_live — excess suspended LRU-first.
//   I2  keep_alive tabs are NEVER auto-suspended.
//   I3  the focused tab is NEVER suspended (user is looking at it).
// Precedence when they conflict (I2/I3 vs I1): I2/I3 win — we never kill a
// tab the user pinned or is reading, even if that busts the cap; the cap is
// a budget, not a suicide pact. Documented here and tested below.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabMeta {
    pub id: i64,
    pub live: bool,
    pub keep_alive: bool,
    pub focused: bool,
    pub last_focus_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedCfg {
    /// Live tab loses focus for this long -> suspend (default 90s, §4).
    pub suspend_after_ms: i64,
    /// I1 budget.
    pub max_live: usize,
}

impl Default for SchedCfg {
    fn default() -> Self {
        Self {
            suspend_after_ms: 90_000,
            max_live: 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Suspend(i64),
    /// Resume is UI-driven (user clicks a tab), never scheduler-driven —
    /// variant exists so the executor can share one command type later.
    #[allow(dead_code)]
    Resume(i64),
}

/// Decide what to suspend. Order of returned commands is LRU-first, so a
/// UI that executes them one per tick degrades gracefully under load.
pub fn decide(tabs: &[TabMeta], now_ms: i64, cfg: &SchedCfg) -> Vec<Cmd> {
    let mut doomed: Vec<TabMeta> = Vec::new();

    // Pass 1 — idle timeout (I2, I3 guard here).
    for t in tabs
        .iter()
        .filter(|t| t.live && !t.focused && !t.keep_alive)
    {
        // Clock skew guard: last_focus in the future (suspend/resume across
        // hibernate, NTP jump) => elapsed treated as 0, never negative.
        let idle = now_ms.saturating_sub(t.last_focus_ms);
        if idle >= cfg.suspend_after_ms {
            doomed.push(*t);
        }
    }

    // Pass 2 — cap enforcement (I1), LRU-first, among still-live tabs that
    // are neither focused nor keep-alive (I2/I3 precedence, see header).
    let live_after_timeout = tabs.iter().filter(|t| t.live).count() - doomed.len();
    if live_after_timeout > cfg.max_live {
        let excess = live_after_timeout - cfg.max_live;
        let mut rest: Vec<TabMeta> = tabs
            .iter()
            .filter(|t| t.live && !t.focused && !t.keep_alive && !doomed.contains(t))
            .copied()
            .collect();
        rest.sort_by_key(|t| t.last_focus_ms);
        doomed.extend(rest.into_iter().take(excess));
    }

    // Emit LRU-first.
    doomed.sort_by_key(|t| t.last_focus_ms);
    doomed.into_iter().map(|t| Cmd::Suspend(t.id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: i64, live: bool, keep: bool, focused: bool, last: i64) -> TabMeta {
        TabMeta {
            id,
            live,
            keep_alive: keep,
            focused,
            last_focus_ms: last,
        }
    }

    fn cfg(after: i64, max_live: usize) -> SchedCfg {
        SchedCfg {
            suspend_after_ms: after,
            max_live,
        }
    }

    fn suspended(cmds: &[Cmd]) -> Vec<i64> {
        cmds.iter()
            .map(|c| match c {
                Cmd::Suspend(i) => *i,
                Cmd::Resume(i) => panic!("unexpected Resume({i})"),
            })
            .collect()
    }

    #[test]
    fn idle_tab_gets_suspended_after_timeout() {
        let tabs = [tab(1, true, false, false, 0)];
        let c = cfg(90_000, 5);
        assert_eq!(suspended(&decide(&tabs, 89_999, &c)), Vec::<i64>::new());
        assert_eq!(suspended(&decide(&tabs, 90_000, &c)), vec![1]); // boundary inclusive
    }

    #[test]
    fn i3_focused_tab_never_dies_even_after_hours() {
        let tabs = [tab(1, true, false, true, 0)];
        assert!(decide(&tabs, 10_000_000, &cfg(90_000, 5)).is_empty());
    }

    #[test]
    fn i2_keep_alive_never_dies_even_over_cap() {
        // 3 live keep-alive tabs, cap 1, all ancient: nothing may die (I2 > I1).
        let tabs = [
            tab(1, true, true, false, 0),
            tab(2, true, true, false, 1),
            tab(3, true, true, false, 2),
        ];
        assert!(decide(&tabs, 1_000_000, &cfg(90_000, 1)).is_empty());
    }

    #[test]
    fn i1_cap_excess_suspended_lru_first() {
        // All fresh (under timeout) but 4 live vs cap 2 -> 2 oldest die.
        let tabs = [
            tab(10, true, false, false, 100),
            tab(11, true, false, false, 400),
            tab(12, true, false, false, 300),
            tab(13, true, false, true, 200), // focused: protected, counts live
        ];
        // live=4, cap=2, focused excluded from candidates, so excess=2 from {10,11,12}
        let got = suspended(&decide(&tabs, 500, &cfg(100_000, 2)));
        assert_eq!(got, vec![10, 12]); // oldest two, LRU order
    }

    #[test]
    fn cap_one_keeps_only_focused() {
        let tabs = [
            tab(1, true, false, true, 900),
            tab(2, true, false, false, 100),
        ];
        assert_eq!(suspended(&decide(&tabs, 950, &cfg(100_000, 1))), vec![2]);
    }

    #[test]
    fn clock_skew_future_last_focus_never_suspends() {
        let tabs = [tab(1, true, false, false, 5_000_000)];
        assert!(decide(&tabs, 0, &cfg(90_000, 5)).is_empty());
    }

    #[test]
    fn timeout_and_cap_compose_without_duplicates() {
        // tab1 dies by timeout; cap then forces one more of the remaining.
        let tabs = [
            tab(1, true, false, false, 0),
            tab(2, true, false, false, 10_000),
            tab(3, true, false, false, 20_000),
        ];
        let got = suspended(&decide(&tabs, 100_000, &cfg(90_000, 1)));
        assert_eq!(got, vec![1, 2]); // 1 by timeout, 2 by cap; no dupes
    }

    #[test]
    fn suspended_tabs_are_not_candidates_again() {
        let tabs = [tab(1, false, false, false, 0)];
        assert!(decide(&tabs, 10_000_000, &cfg(90_000, 5)).is_empty());
    }

    #[test]
    fn empty_input_empty_output() {
        assert!(decide(&[], 0, &SchedCfg::default()).is_empty());
    }
}
