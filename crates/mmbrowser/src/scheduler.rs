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
//   I4  media-playing tabs are NEVER auto-suspended (Phase 5.2).
// Precedence when they conflict (I2/I3 vs I1): I2/I3 win — we never kill a
// tab the user pinned or is reading, even if that busts the cap; the cap is
// a budget, not a suicide pact. Documented here and tested below.
//
// 7.7: `Loading` is idle-eligible too. Before 7.7 a background load that never
// reached FINISHED could pin its web process forever, and every load event
// refreshed last_focus, stretching the 90 s idle window. last_focus now moves
// only on user intent, so a Loading tab that has been untouched for
// suspend_after_ms is suspended like any other (I2/I3/I4 still protect it).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabState {
    Live,
    Loading,
    Suspending,
    Sus,
}

impl TabState {
    pub fn is_live(self) -> bool {
        matches!(
            self,
            TabState::Live | TabState::Loading | TabState::Suspending
        )
    }

    pub fn can_suspend(self) -> bool {
        matches!(self, TabState::Live)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabMeta {
    pub id: i64,
    pub live: bool,
    pub state: TabState,
    pub keep_alive: bool,
    pub focused: bool,
    pub last_focus_ms: i64,
    /// 5.2: True when active audio or video element is playing in this tab.
    pub media_playing: bool,
}

impl TabMeta {
    pub fn new(
        id: i64,
        state: TabState,
        keep_alive: bool,
        focused: bool,
        last_focus_ms: i64,
        media_playing: bool,
    ) -> Self {
        Self {
            id,
            live: state.is_live(),
            state,
            keep_alive,
            focused,
            last_focus_ms,
            media_playing,
        }
    }
}

/// Token for one in-flight suspend of a tab id. A future may outlive the tab
/// (close during capture) and the id may be reused by SQLite for a new row, so
/// finishing with a stale token must NOT clear the new suspend's entry.
pub type SuspendToken = u64;

#[derive(Debug, Default, Clone)]
pub struct InFlightGuard {
    suspending: std::collections::HashMap<i64, SuspendToken>,
    next: SuspendToken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateSuspendError(pub i64);

impl std::fmt::Display for DuplicateSuspendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "duplicate suspend for in-flight tab {}", self.0)
    }
}

impl std::error::Error for DuplicateSuspendError {}

impl InFlightGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn try_start_suspend(&mut self, id: i64) -> Result<SuspendToken, DuplicateSuspendError> {
        if self.suspending.contains_key(&id) {
            return Err(DuplicateSuspendError(id));
        }
        self.next = self.next.wrapping_add(1);
        self.suspending.insert(id, self.next);
        Ok(self.next)
    }

    /// Release only our own entry (see SuspendToken).
    pub fn finish_suspend(&mut self, id: i64, token: SuspendToken) {
        if self.suspending.get(&id) == Some(&token) {
            self.suspending.remove(&id);
        }
    }

    /// The tab row is gone (closed): whatever is in flight for this id is dead.
    pub fn cancel_suspend(&mut self, id: i64) {
        self.suspending.remove(&id);
    }

    pub fn is_suspending(&self, id: i64) -> bool {
        self.suspending.contains_key(&id)
    }

    pub fn is_empty(&self) -> bool {
        self.suspending.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedCfg {
    /// Live tab loses focus for this long -> suspend (default 90s, §4).
    pub suspend_after_ms: i64,
    /// I1 budget.
    pub max_live: usize,
    /// 5.1: If true (memory backpressure), aggressively evicts unfocused background tabs immediately.
    pub aggressive: bool,
}

impl Default for SchedCfg {
    fn default() -> Self {
        Self {
            suspend_after_ms: 90_000,
            max_live: 5,
            aggressive: false,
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

/// Pure admission/eviction seam for I1 before `WebView::new()`.
/// Decides which tabs (if any) must be suspended before admitting a new view.
/// `incoming_id`: None if opening a brand-new tab, Some(id) if resuming an existing suspended tab.
pub fn decide_admission(tabs: &[TabMeta], incoming_id: Option<i64>, cfg: &SchedCfg) -> Vec<Cmd> {
    let already_live =
        incoming_id.is_some_and(|id| tabs.iter().any(|t| t.id == id && t.state.is_live()));
    let current_live = tabs.iter().filter(|t| t.state.is_live()).count();
    let projected_live = if already_live {
        current_live
    } else {
        current_live + 1
    };

    let max_live = if cfg.aggressive { 1 } else { cfg.max_live };
    if projected_live <= max_live {
        return Vec::new();
    }

    let excess = projected_live - max_live;
    let mut candidates: Vec<TabMeta> = tabs
        .iter()
        .filter(|t| {
            t.state == TabState::Live
                && !t.focused
                && !t.keep_alive
                && !t.media_playing
                && Some(t.id) != incoming_id
        })
        .copied()
        .collect();

    candidates.sort_by_key(|t| t.last_focus_ms);
    candidates
        .into_iter()
        .take(excess)
        .map(|t| Cmd::Suspend(t.id))
        .collect()
}

pub fn evict_for_admission(tabs: &[TabMeta], cfg: &SchedCfg) -> Vec<Cmd> {
    decide_admission(tabs, None, cfg)
}

/// A tab the idle scheduler may suspend: Live or Loading, idle, and not
/// protected by I2/I3/I4. Admission keeps its own stricter rule (it never
/// evicts a Loading tab to make room — see decide_admission).
fn can_timeout(t: &TabMeta) -> bool {
    matches!(t.state, TabState::Live | TabState::Loading)
        && !t.focused
        && !t.keep_alive
        && !t.media_playing
}

/// Decide what to suspend. Order of returned commands is LRU-first, so a
/// UI that executes them one per tick degrades gracefully under load.
pub fn decide(tabs: &[TabMeta], now_ms: i64, cfg: &SchedCfg) -> Vec<Cmd> {
    let mut doomed: Vec<TabMeta> = Vec::new();
    for t in tabs.iter().filter(|t| can_timeout(t)) {
        // Clock skew guard: last_focus in the future (suspend/resume across
        // hibernate, NTP jump) => elapsed treated as 0, never negative.
        let idle = now_ms.saturating_sub(t.last_focus_ms);
        if cfg.aggressive || idle >= cfg.suspend_after_ms {
            doomed.push(*t);
        }
    }

    // Pass 2 — cap enforcement (I1), LRU-first, among still-live tabs that
    // are neither focused nor keep-alive (I2/I3 precedence, see header).
    let max_live = if cfg.aggressive { 1 } else { cfg.max_live };
    let live_after_timeout = tabs.iter().filter(|t| t.state.is_live()).count() - doomed.len();
    if live_after_timeout > max_live {
        let excess = live_after_timeout - max_live;
        let mut rest: Vec<TabMeta> = tabs
            .iter()
            .filter(|t| can_timeout(t) && !doomed.contains(t))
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
        let state = if live { TabState::Live } else { TabState::Sus };
        TabMeta {
            id,
            live,
            state,
            keep_alive: keep,
            focused,
            last_focus_ms: last,
            media_playing: false,
        }
    }

    fn tab_media(
        id: i64,
        live: bool,
        keep: bool,
        focused: bool,
        last: i64,
        media: bool,
    ) -> TabMeta {
        let state = if live { TabState::Live } else { TabState::Sus };
        TabMeta {
            id,
            live,
            state,
            keep_alive: keep,
            focused,
            last_focus_ms: last,
            media_playing: media,
        }
    }

    fn tab_with_state(id: i64, state: TabState, keep: bool, focused: bool, last: i64) -> TabMeta {
        TabMeta {
            id,
            live: state.is_live(),
            state,
            keep_alive: keep,
            focused,
            last_focus_ms: last,
            media_playing: false,
        }
    }

    fn cfg(after: i64, max_live: usize) -> SchedCfg {
        SchedCfg {
            suspend_after_ms: after,
            max_live,
            aggressive: false,
        }
    }

    fn cfg_aggressive() -> SchedCfg {
        SchedCfg {
            suspend_after_ms: 90_000,
            max_live: 5,
            aggressive: true,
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
    fn split_two_focused_never_suspended_and_cap_counts_both() {
        // 6.3: split pane tab is flagged focused too (I3); cap=2 evicts only the third.
        let tabs = [
            tab(1, true, false, true, 100),
            tab(2, true, false, true, 100),
            tab(3, true, false, false, 900),
        ];
        assert_eq!(suspended(&decide(&tabs, 950, &cfg(100_000, 2))), vec![3]);
        // cap=1 < focused count: both focused still survive (I3 beats I1).
        assert_eq!(suspended(&decide(&tabs, 950, &cfg(100_000, 1))), vec![3]);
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

    #[test]
    fn cap_before_view_admission_evicts_lru() {
        let tabs = [
            tab_with_state(1, TabState::Live, false, false, 100),
            tab_with_state(2, TabState::Live, false, false, 200),
        ];
        let c = cfg(90_000, 2);
        let evictions = suspended(&decide_admission(&tabs, None, &c));
        assert_eq!(evictions, vec![1]);
    }

    #[test]
    fn admission_with_all_keep_alive_busts_cap_and_suspends_none() {
        let tabs = [
            tab_with_state(1, TabState::Live, true, false, 100),
            tab_with_state(2, TabState::Live, true, false, 200),
        ];
        let c = cfg(90_000, 2);
        let evictions = decide_admission(&tabs, None, &c);
        assert!(evictions.is_empty());
    }

    #[test]
    fn focused_and_loading_protected_from_admission() {
        let tabs = [
            tab_with_state(1, TabState::Loading, false, false, 100),
            tab_with_state(2, TabState::Live, false, true, 200),
            tab_with_state(3, TabState::Live, false, false, 300),
        ];
        let c = cfg(90_000, 2);
        // Admission never evicts a tab that is still loading (it may be the
        // tab the user just asked for) — only the idle Live one goes.
        let evictions = suspended(&decide_admission(&tabs, None, &c));
        assert_eq!(evictions, vec![3]);

        // The tick is stricter since 7.7: a background Loading tab whose
        // last user focus is older than the timeout is suspendable too.
        let idle = decide(&tabs, 10_000_000, &cfg(90_000, 5));
        assert_eq!(suspended(&idle), vec![1, 3]);
    }

    #[test]
    fn idle_loading_tab_suspended_after_timeout() {
        let tabs = [tab_with_state(1, TabState::Loading, false, false, 0)];
        assert!(decide(&tabs, 89_999, &cfg(90_000, 5)).is_empty());
        assert_eq!(suspended(&decide(&tabs, 90_000, &cfg(90_000, 5))), vec![1]);
    }

    #[test]
    fn protected_loading_tabs_never_suspended() {
        // I2/I3 outrank the new Loading grace: focused and pinned loads survive.
        let tabs = [
            tab_with_state(1, TabState::Loading, false, true, 0),
            tab_with_state(2, TabState::Loading, true, false, 0),
        ];
        assert!(decide(&tabs, 10_000_000, &cfg(90_000, 5)).is_empty());
    }

    #[test]
    fn duplicate_suspend_suppression() {
        let mut guard = InFlightGuard::new();
        let t1 = guard.try_start_suspend(1).unwrap();
        assert_eq!(guard.try_start_suspend(1), Err(DuplicateSuspendError(1)));
        guard.finish_suspend(1, t1);
        assert!(guard.try_start_suspend(1).is_ok());
    }

    /// 7.6: a future that outlived its tab (closed + id reused by SQLite) must
    /// not clear the in-flight entry of the NEW suspend for the same id.
    #[test]
    fn stale_token_does_not_clear_new_suspend() {
        let mut guard = InFlightGuard::new();
        let stale = guard.try_start_suspend(7).unwrap();
        guard.cancel_suspend(7); // close_tab removed the row
        let fresh = guard.try_start_suspend(7).unwrap();
        assert_ne!(stale, fresh);
        guard.finish_suspend(7, stale); // old future wakes up
        assert!(
            guard.is_suspending(7),
            "new suspend must survive a stale finish"
        );
        guard.finish_suspend(7, fresh);
        assert!(guard.is_empty());
    }

    #[test]
    fn aggressive_evicts_all_unfocused_non_keepalive_tabs_immediately() {
        let tabs = [
            tab(1, true, false, false, 500),
            tab(2, true, false, false, 200),
            tab(3, true, true, false, 100),
            tab(4, true, false, true, 300),
        ];
        let c = cfg_aggressive();
        let got = suspended(&decide(&tabs, 501, &c));
        assert_eq!(got, vec![2, 1]);
    }

    #[test]
    fn aggressive_admission_clamps_to_single_live_tab() {
        let tabs = [
            tab(1, true, false, false, 100),
            tab(2, false, false, false, 0),
        ];
        let c = cfg_aggressive();
        let evictions = suspended(&decide_admission(&tabs, Some(2), &c));
        assert_eq!(evictions, vec![1]);
    }

    #[test]
    fn media_playing_tab_never_suspended_by_idle_timeout() {
        let tabs = [tab_media(1, true, false, false, 0, true)];
        assert!(decide(&tabs, 10_000_000, &cfg(90_000, 5)).is_empty());
    }

    #[test]
    fn media_playing_tab_never_evicted_by_cap() {
        let tabs = [
            tab(10, true, false, true, 400),
            tab_media(11, true, false, false, 100, true),
            tab(12, true, false, false, 200),
        ];
        let got = suspended(&decide(&tabs, 500, &cfg(100_000, 2)));
        assert_eq!(got, vec![12]);
    }

    #[test]
    fn media_playing_tab_protected_during_backpressure() {
        let tabs = [
            tab(1, true, false, true, 300),
            tab_media(2, true, false, false, 100, true),
            tab(3, true, false, false, 200),
        ];
        let c = cfg_aggressive();
        let got = suspended(&decide(&tabs, 500, &c));
        assert_eq!(got, vec![3]);
    }
}
