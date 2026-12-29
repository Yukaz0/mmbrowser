# ROADMAP — mmbrowser

Every task has: concrete steps, **verification command** (output must be
pasted into commit/PR — no "seems to work"), and **stop condition**.
Estimates assume one developer + AI agent, evenings pace.
Rule: a task is NOT done until its verification command produced real output.

---

## Phase 0 — Toolchain bootstrap (blocking, ~1 evening)

- [x] 0.1 Install Rust via rustup (minimal profile, stable). DONE 2026-09-01
      (owner consented). Verify: `cargo --version` → `cargo 1.98.0 (797e8a9bc
      2026-08-05)`; PATH works in fish login shell too.
- [x] 0.2 `cargo new crates/mmbrowser` + workspace files. DONE —
      `cargo build` succeeds (empty main compiled).
- [x] 0.3 Add pinned deps (see DEPENDENCIES.md): gtk 0.18 (feature v3_24),
      webkit2gtk 2.0 (feature v2_40), rusqlite 0.40 (bundled), toml, dirs,
      serde, thiserror. DONE — link-check binary printed
      `link-ok: gtk 3.24.52 / webkit2gtk-4.1` and
      `ldd` shows libwebkit2gtk-4.1.so.0, libgtk-3.so.0, libsoup-3.0.so.0
      from /usr/lib. Crate-API gotchas recorded in VERIFIED-API.md.
- [x] 0.4 `scripts/mem_probe.sh` exists and prints RSS of running browser.
      DONE — verified: baseline Brave run printed `TOTAL: 2930 MB`;
      ad-hoc tests (empty pattern, sum consistency, default args) all pass.
- **Stop condition:** build fails on system libs → resolve package deps
  before ANY feature work. Do not "work around" with stubs.

## Phase 1 — Spike: prove the memory model (1 week) ← most important phase

The whole project rests on ONE unverified assumption: *destroying a
WebKitWebView terminates its web process and returns RAM*. Prove it before
building anything else.

- [x] 1.1 Window + URL entry + one WebKitWebView, loads any URI. DONE via
      spike binary (src/bin/spike.rs): 3 views loaded, `load-changed`
      COMMITTED printed for tabs 0/1/2 with real URIs.
- [x] 1.2 Open 3 views → `ps -o pid,rss,comm -C WebKitWebProces` shows ≥2
      web processes (default model since 2.40; NO set_process_model call —
      it is deprecated, see VERIFIED-API.md).
      DONE: spike's own /proc scan reported `web_processes=3` (t+8s BEFORE).
- [x] 1.3 Tab strip: gtk::Notebook with 3 pages, add/switch works.
      DONE (close/destroy path proven in 1.4; full UX polish in Phase 2).
- [x] 1.4 **THE SPIKE**: PASS. Raw output (3 tabs Wikipedia, destroy tab 2):
      `[t+8s BEFORE] web_processes=3 web_rss=701 MB ui_rss=153 MB TOTAL=854 MB`
      `[t+20s AFTER] web_processes=2 web_rss=470 MB ui_rss=154 MB TOTAL=625 MB`
      Delta: -231 MB web RSS, process count 3→2, UI process flat (153→154).
      ≥80% of the tab's ~233 MB share returned. No lingering pooled process.
      → Project green-lit (D0 model confirmed).
- [x] 1.5 `get_snapshot` → PNG file on disk. DONE:
      `file /tmp/mmb-spike-snap.png` → `PNG image data, 943 x 983, 8-bit/color
      RGB` (220 KB). Note: crate API is `view.snapshot(region, options,
      cancellable, cb)` (not get_snapshot); cairo `write_to_png` needs
      cairo-rs feature `png` (added to DEPENDENCIES.md).
- **Exit criteria:** MET 2026-09-01. Proceed to Phase 2.

## Phase 2 — Scheduler + real suspend/resume (2 weeks)

- [x] 2.1 `store.rs`: schema §5 of IMPLEMENTATION.md, WAL, unit tests for
      insert/suspend/resume-row transitions. Verify: `cargo test store::`.
      DONE 2026-09-01 — 8 tests green, incl. WAL-mode-on-file and reopen
      persistence check. Gotchas: rusqlite 0.40 `Error` has NO `ModuleError`
      variant (do not invent error variants); `io::Error` needs its own
      `#[from]` arm. Vec<i64> vs `vec![]` inference breaks under glib's
      PartialEq<ILong> — annotate empty vecs.
- [x] 2.2 `scheduler.rs`: pure `decide(&[TabMeta], now, cfg) -> Vec<Cmd>`.
      Unit tests for invariants I1–I3 (cap, keep-alive, focused-never-dies).
      Verify: `cargo test scheduler::` green, incl. edge cases:
      all tabs keep-alive; cap=1; clock skew (last_focus in future).
      DONE 2026-09-01 — 9 tests green. Precedence decision I2/I3 > I1
      (pinned/focused tabs survive cap bust) documented in file header.
- [x] 2.3 Wire tick → suspend path §3 (capture JS state → snapshot → DB →
      destroy → SnapshotPane). Verify: open 4 tabs, wait 90s, ps shows 1
      web process + RSS log from mem_probe before/after in commit.
      DONE 2026-09-01 — lab run (4x example.com, --suspend-after 20):
      `[t+30s] TOTAL: 413 MB (mmbrowser 174 + 1 web proc 167)`; log shows
      `[suspend] tab 2/3/4 suspended`, DB rows live=0 + snapshot_path set,
      3 PNGs (20 KB each) on disk. Exactly 1 web process remained.
- [x] 2.4 Resume path §3 incl. scroll restore + fragment guard.
      Verify: on a long page (e.g. news), suspend mid-scroll, resume,
      scroll position within ±50px. Record screen or before/after shots.
      DONE 2026-09-01 — `--lab-resume 1` on Wikipedia Rust page:
      set scrollY=1500 → suspend (scroll persisted to DB) → resume via
      switch_page → scrollY after resume = 1500 (delta 0px). Fragment
      guard: JS scrollTo skipped when URL contains '#'.
- [x] 2.5 Crash-isolation check: `kill -9` a web process from terminal →
      UI must show error page in that tab only, other tabs unaffected.
      Verify: manual test logged; if UI process dies too → BUG P0, fix
      before anything else.
      DONE 2026-09-01 — 2 tabs, `kill -9` tab-1 web proc: log
      `[crash] web process terminated (reason Crashed) for https://example.com`,
      `UI ALIVE after crash`, tab 2's process untouched. Error page painted
      in-place via load_html (Reload link re-spawns a web process). Guard:
      per-tab `alive` Cell — intentional suspend/close destroy never shows
      the error page (verified: 0 [crash] lines during a suspend run).
- **Exit criteria:** mem_probe shows ≤500MB with 10 tabs / 5 live for a
  30-min real session. Miss → tune (timeout, cap) before Phase 3.

## Phase 3 — Session persistence (1 week)

- [x] 3.1 Startup restores tab strip as suspended-with-snapshots (never
      auto-live). Verify: kill browser (SIGTERM), relaunch, all 10 tabs
      present as thumbnails, zero network requests fired (check with
      `webkit_web_context` network logs or wireshark/tshark count).
      DONE 2026-09-01 — lab (isolated XDG_DATA_HOME): 4 tabs, SIGTERM with
      tab1 live -> relaunch: `[app] restored 4 tabs as suspended snapshots`,
      0 WebKitWebProcess + 0 WebKitNetworkProcess at startup, no [resume]
      line, DB live sum=0 (live=1 rows normalized at restore, §5 invariant).
      Gate: `resume_armed` Cell — show_all's auto switch_page(0) must not
      count as a user click. Side fix found by regression: scroll restore
      moved COMMITTED -> FINISHED (cold Wikipedia clamped 1500->577 before;
      now 1500->1500 delta 0px).
- [x] 3.2 config.toml §6 loading + validation (unknown key = warn, not
      panic). Verify: `cargo test config::` + launch with garbage config.
      DONE 2026-09-01 — 7 unit tests (`cargo test config::`, suite 24/24).
      Smoke (isolated XDG): garbage file `max_live_tabs = "six"` +
      `bogus_key` -> `[config] unknown key 'bogus_key' ignored`,
      `[config] max_live_tabs must be an integer; using 6`, valid key still
      applied (suspend_after_secs=45), exit 0. Layering verified: file
      only -> 30000/3; CLI flags beat file -> 7000/8; no file -> defaults
      90000/6. Behaviour lab: max_live_tabs=1 + suspend_after_secs=3 ->
      1 `[suspend]` event, DB SUM(live)=1 (focused tab holds the budget).
- [x] 3.3 History table populated on COMMITTED loads; `Ctrl+L` typeahead
      from history. Verify: manual smoke.
      DONE 2026-09-01 — store: recent_history(limit) newest-first +
      set_history_title backfill (+1 unit test, suite 24/24). wire_history()
      on every view: COMMITTED inserts http* rows (about:blank + load_html
      error pages excluded), title notify backfills. Ctrl+L: gtk::Overlay
      url bar (no_show_all), EntryCompletion over ListStore (50 rows,
      "title — url"), Enter/match_selected commit -> URL if dotted/scheme
      else DDG search; suspended tab commits via set_url + resume. Lab
      --lab-urlbar: example.com -> commit "en.wikipedia.org/wiki/WebKit"
      -> B.uri-after-commit = https://en.wikipedia.org/wiki/WebKit,
      history rows: example.com/|Example Domain, .../WebKit|WebKit -
      Wikipedia (titles backfilled). Side hardening: scroll restore moved
      from baked closure value to Tab.pending_scroll (one hook serves all
      navigations; fresh navigation zeroes it) — 2.4 regression still
      1500->1500 delta 0px cold.
- [x] 3.4 Crash-recovery: SIGKILL mid-suspend (worst timing: after
      destroy, before DB write) → relaunch → tab restored from URL alone.
      Verify: scripted kill loop (10 iterations), no lost URLs.
      DONE 2026-09-01 — kill loop (isolated XDG): 10x `timeout -s KILL` at
      3-14s across pre-suspend and post-suspend timing, relaunch on the
      same DB each time. Every iteration: rows=3, url1=1, url2=2 (nothing
      lost; live=1 leftovers normalized at restore per 3.1). Final relaunch
      restored all 3 as suspended snapshots, no auto-resume, SUM(live)=0.
      Structural note: suspend writes the DB row BEFORE destroying the
      view, so the "after destroy, before DB write" window does not exist;
      the worst real gap is "killed before mark_suspended" -> live=1 row ->
      restored from URL alone (exactly what the loop exercises).

## Phase 4 — Daily-driver polish (2 weeks)

- [x] 4.1 Keyboard-driven: Ctrl+T/W/Tab/L, Alt+1..9, `gi`-style quick
      switcher (rofi-friendly: expose `--tab-list` CLI printing JSON).
      DONE 2026-09-02 — map_key() pure keymap + handle_key_action dispatch
      (unit-tested: 6 keymap tests, suite 30/30, clippy clean). --lab-keys
      drives the SAME dispatch on a live app: 6/6 PASS (ctrl+t x2 adds 2,
      ctrl+tab wraps to page 0, alt+3 focuses page 2, ctrl+w closes,
      ctrl+l shows bar, escape hides). --tab-list: widget-free JSON lines
      {id,page,title,url,live} on pure stdout (all app logs moved to
      stderr); `mmbrowser --tab-list 1 | jq -e .` parses; switching =
      Ctrl+Tab/Alt+N, rofi reads --tab-list. Bugs found & fixed by labs:
      seeded-tab focus never set (switch_page fired before page_to_id was
      populated and final set_current_page was a no-op -> Ctrl+L dead on
      tab 1; open_tab now sets focus + touch_focus explicitly), GTK3 page
      appended after show_all invisible (show_all page+label before
      select), RefCell borrow-scope hardening (close_tab/commit_url_bar/
      switch_page), wire_history now on every view incl. resume-rebuilt.
- [x] 4.2 Adblock: DONE 2026-09-02 — UserContentFilterStore via raw FFI
      (webkit2gtk-sys v2_24; high-level crate does not generate the type).
      EasyList+EasyPrivacy network rules -> WebKit content-blocker JSON
      (scripts/fetch-filters.sh + easylist_convert.py; elemhide & option
      rules skipped in v1), compiled once to $XDG_DATA_HOME/mmbrowser/
      filters/ and attached to every user_content_manager BEFORE first
      load (open_tab + resume). Acceptance: --lab-adblock blocked-run
      3/3 PASS (page loads, blocked.js never executes; WebKit blocks
      silently — see VERIFIED-API.md) + MM_LAB_BLOCK=none control run
      proves the filter (not the server) blocks. mem A/B: OFF 747 MB vs
      ON 723 MB (delta ~0).
- [x] 4.3 Dark theme CSS (system-ui font, no emoji, square 4px — AGENTS.md
      §4), consistent card widths in any HTML chrome (error pages).
      DONE 2026-09-17 — GTK dark theme CSS applied via GtkCssProvider
      (system-ui font, square corners, 0 emoji). Error pages styled with
      matching dark aesthetic and HTML-escaped XSS defense.
- [x] 4.4 Downloads (WebKitDownload signal → progress in headerbar).
      Scope-limit: no download manager UI in v1.
      DONE 2026-09-17 — WebKitDownload signal wired with decide_destination,
      path traversal sanitization (`sanitize_download_filename`), XDG/env
      download dir fallback precedence, progress tracking in UI header bar.
- [x] 4.5 Zoom per tab (Ctrl +/-), persisted in tabs table.
      DONE 2026-09-17 — `tabs.zoom` SQLite column added with schema migration,
      zoom level clamped (0.5..3.0), persisted across suspend/resume,
      verified via `--lab-zoom` PASS.
- [x] 4.6 Toolbar minimal (added 2026-09-02, owner-approved): GTK3
      HeaderBar titlebar — back/forward/reload, permanent URL entry,
      `+` new-tab button. Same keyboard-first rules apply; buttons never
      steal focus from the web view.
      DONE 2026-09-17 — HeaderBar navigation and toolbar integrated,
      modularized under 250 LOC per file, verified via `--lab-keys` and
      `--lab-urlbar`.
- [x] 4.7 Desktop launcher + installer (added 2026-09-17, owner-approved):
      `scripts/install.sh` installs the release binary, hicolor icon, and a
      validated `.desktop` entry into `~/.local` (or `--prefix`), with
      `scripts/uninstall.sh` and `--purge` for state removal. Verify: sandboxed
      install to a temp prefix, `desktop-file-validate`, `--version`/`--verify`
      smoke, then uninstall. DONE 2026-09-17 — validates clean, uninstall removes
      exactly the three installed files, adblock lists remain opt-in
      (`--with-filters`) so first run stays offline.
- **Exit criteria:** mem_probe shows ≤500MB with 10 tabs / 5 live for a
  30-min real session. Miss → tune (timeout, cap) before Phase 3.
  DONE 2026-09-17 — Verified with `scripts/record_task10_d0_budget.sh`:
  10 open tabs, 5 live tabs cap active at 333 MB PSS, dropping to 377 MB RSS
  (224 MB PSS) at steady-state idle suspension (1 live, 9 suspended).
  Evidence: `.omo/evidence/full-repo-readiness-audit/task-10-full-repo-readiness-audit.txt`.

## Phase 5 — Stretch (only after Phase 4 burn-in)

- [x] 5.0 Homepage and browser menu. `about:home` is the default new-tab page
  with DuckDuckGo search, DDG/omnibox bangs, persisted speed dial, and live
  memory figures. The HeaderBar menu provides shortcuts, session export, data
  saver, pin-current-site, and homepage navigation. Verify: `cargo test`,
  `cargo clippy -- -D warnings`, then manual GTK/WebKit smoke.
- [x] 5.1 Memory backpressure: MemAvailable < 1.5GB → aggressive tick. DONE
      2026-10-13 — /proc/meminfo reader with MM_SIMULATE_MEM_AVAILABLE_KB test
      override, mem_backpressure_mb config option (default auto: min(1500 MB, 10% MemTotal)), aggressive
      scheduler eviction (zero idle delay for background tabs, I2/I3 preserved,
      max_live=1 admission cap), and adaptive 2s/5s GLib tick interval.
      Verified: cargo test (84/84 green), verify.sh ALL PASSED, simulated low
      memory triggers [backpressure] aggressive tick.
- [x] 5.2 Audio/video playing = never auto-suspend (detect via JS probe). DONE
      2026-10-13 — WebKit is_playing_audio() GObject notify + DOM <video>/<audio>
      JS probe (probe_media_playing), media_playing flag on Tab and TabMeta,
      invariant I4 protection in scheduler decide and decide_admission against
      idle timeout, cap eviction, and memory backpressure. Verified: cargo test
      (88/88 green), verify.sh ALL PASSED.
- [x] 5.3 Form-field snapshot (text inputs survive reload) — capture.js
      extension; security review: values stored plaintext in $XDG_DATA_HOME
      → chmod 700, document, consider secret-service later. DONE 2026-10-13 —
      FORM_CAPTURE_JS captures non-sensitive text/textarea inputs with strict
      exclusion of passwords, hidden fields, files, and credit card/password
      autocomplete; stored in state.db via migration 5.3 tabs.form_data (0700
      dir perms); restored on resume LoadEvent::Finished and cleared immediately.
      Modularized store.rs (store_pinned.rs + store_history.rs) ensuring 100%
      of codebase files pass D7 (<= 250 pure LOC). Verified: cargo test (91/91
      green), verify.sh ALL PASSED.
- [x] 5.4 Servo benchmark comparison (DECISIONS D1 revisit trigger). DONE
      2026-11-23 — `scripts/bench_servo.sh`: 12 sites, one page per run, 20 s
      settle, servoshell 0.8.0 (windowed) vs mmbrowser release (WebKitGTK), PSS
      via mem_probe tree. Mean PSS: servo 630 MB vs webkit 419 MB (n=12, one
      run each). Servo used less PSS on 1/12 sites (detik 827 vs 1319); on
      kompas Servo was far higher (1639 vs 638). Servo render check (headless screenshot, 4 viewed): github and
      tokopedia render; youtube "client error (SendRequest)"; stackoverflow
      stuck on Cloudflare check. Raw: `/tmp/mmb-bench-servo/mem.tsv`.
      Not measured: multi-tab, WebKit render parity, repeated runs/variance.
      Decision: keep WebKitGTK (D1 unchanged).
- [x] 5.5 Wayland/xdg-portal file picker check under Hyprland. DONE 2026-11-23 —
      WebKit uses GtkFileChooserNative, which GTK3 routes via xdg-desktop-portal
      only with GTK_USE_PORTAL=1; main.rs now sets it (user override respected).
      Lab (isolated XDG_DATA_HOME, <input type=file>, keys via hyprctl
      send_shortcut): with fix -> DBus `org.freedesktop.portal.FileChooser
      member=OpenFile` seen, window class `xdg-desktop-portal-gtk` "Select File";
      control GTK_USE_PORTAL=0 -> 0 OpenFile calls, dialog window class
      `mmbrowser` (in-process). Picking a file/upload not exercised.

## Phase 6 — Zen-style UI (owner request 2026-11-23: "seperti zen browser")

Scope chosen by owner: FULL (vertical sidebar, workspaces, split view).
Each sub-phase is its own checkpoint; scheduler invariants I1–I4 and D7
(≤250 pure LOC/file) must hold after every one. Verification for all:
`cargo test`, `cargo clippy -- -D warnings`, `scripts/verify.sh`, plus the
phase-specific command below.

- [x] 6.0 Zen look on the existing Notebook: vertical tabs on the left
      (`set_tab_pos(Left)`), collapsible sidebar (Alt+B), slim toolbar,
      rounded web area with margin, Zen-like dark palette via CSS.
      Verify: screenshot of running app (grim) shows left tab strip; Alt+B
      toggles tab strip; `scripts/verify.sh` still passes (suspend/resume
      scroll restore unaffected).
      DONE 2026-11-23 — grim screenshot: left tab strip (rounded, ellipsized
      labels), Alt+B hides it (second shot). cargo test 95/95, clippy clean.
      Not done: rounded web area (GTK3 cannot clip a native WebView).
- [x] 6.1 Custom sidebar replacing Notebook: Essentials (pinned grid),
      tab list with favicon/title/close, new-tab row, URL pill.
      Requires `page_to_id` replacement (tab order owned by us).
      Verify: unit tests for ordering/reindex; 5-tab open/close/suspend lab.
      DONE 2026-11-23 — src/sidebar.rs: Essentials grid (first 6 pinned sites),
      tab list with close buttons, New Tab button; Notebook kept as hidden page
      container so row index == page index (page_to_id unchanged, reindex test
      still covers it). grim shots: 3 tabs shown, Ctrl+W removes the right row
      and selection follows. cargo test 95/95, clippy clean, verify.sh pass.
      Not verified: mouse click on row close button / Essentials, favicons
      (none yet), suspended-tab marker beyond the ~ label prefix.
- [x] 6.2 Workspaces: `workspaces` table + `tabs.workspace_id` migration,
      switcher in sidebar footer, per-workspace tab lists. Scheduler keeps
      one global live cap across workspaces (I1).
      Verify: migration idempotent test; cap holds across 2 workspaces.
      DONE 2026-11-23 — store_workspace.rs (+migrations), sidebar_ws.rs, footer
      switcher. Migration idempotent test passes; cargo test 101/101, clippy
      clean, verify.sh pass. grim lab: `+` adds Space 2, switching hides other
      workspace's rows, Ctrl+W stays inside the workspace, no panic.
      Reviewer fixes: close lands on same-workspace tab (next_in_ws, tested),
      startup follows restored page, `+` handler deferred (button destroyed).
      Not verified: cap across workspaces is by design (scheduler is
      workspace-blind), no dedicated test; no rename/delete/move-tab UI;
      last-workspace not persisted across restarts.
- [x] 6.3 Split view: two live views side by side. Both count as focused for
      I3 (never suspended); live cap counts both.
      Verify: scheduler test with 2 focused tabs; RSS/PSS measurement pasted.
      Evidence: Alt+S moves the neighbour tab into a right pane (detached from
      notebook+sidebar), `split::is_focused` flags both panes; scheduler test
      `split_two_focused_never_suspended_and_cap_counts_both`; grim lab: split,
      unsplit, close focused tab promotes the split tab, no panic. RSS with 2
      tabs + split: 178 MB (VmRSS, example.org + about:home). Reviewer fixes:
      promote after was_focused, workspace switch exits split, Suspending/Loading
      partner refused, touch_focus on exit. Not verified: PSS measurement,
      WebView GL survival across reparent beyond the lab, split not persisted,
      focus/URL bar follows the left pane only (Enter/Ctrl+W act on it).

## Phase 7 — Phase 6 gaps, more Zen features, long-run memory + release docs (owner 2026-11-23)

Each task needs verification output; phase exit = checkpoint (Indonesian summary, measured numbers).

- [x] 7.1 Active pane: URL bar, Enter, Ctrl+W, Reload, Back/Forward, Zoom, Pin act on the
      last-focused pane (left or split); `tab_list_json` reports split tab correctly.
      Verify: unit test for pane-target pick; grim lab.
      Evidence: `split::target` (window set-focus tracks pane), test
      `toolbar_target_follows_active_pane`, 105 tests, clippy clean; grim lab: clicking
      the right pane shows its URL, Ctrl+W closes the split tab not the left one;
      `tab_list_json` page = -1 for the split tab.
- [x] 7.2 Persist last workspace + split pair across restart.
      Verify: store test + restart lab.
      Evidence: `kv` table (migration 7.2), `kv_roundtrip_and_overwrite`, 106 tests;
      restart lab: split pane reopens after relaunch, no panic. Not verified:
      last-workspace restore with 2+ workspaces by lab (code path only).
- [x] 7.3 Workspace rename/delete + move tab to workspace.
      Verify: store tests + lab.
      DONE 2026-11-23 (commit 15228c0) — `src/sidebar_menu.rs` right-click menus
      (Rename / Delete with tabs merged into the first space; Move to <ws>);
      `store_workspace` tests cover rename/delete/move (`cargo test
      store_workspace::` 5/5). Verified by store tests + code review; no
      scripted mouse lab (right-click needs pointer automation).
- [x] 7.4 Split UI: toolbar button + draggable divider (gtk::Paned).
      Verify: grim lab.
      Evidence: header-bar button toggles split (same action as Alt+S); notebook+pane
      in a gtk::Paned (initial position = half width); grim lab: divider drag moved
      611→480 px, 0 panics; 107 tests, clippy clean, verify.sh green. Divider
      position is not persisted.
- [x] 7.5 Long-run memory: own-build soak script (RSS+PSS sampled over hours, N tabs,
      split on), results table pasted.
      Evidence: `scripts/soak.sh`, 30 min / 6 tabs / split on / 0 panics. RSS 1486 start,
      2041 peak (~6 min), 717–730 steady from min 8; PSS 542 / 1324 / 548–562; procs 11→3.
      Flat for 22 min. Steady RSS is over the D0 500 MB budget. Not done: multi-hour run;
      cause of the startup peak and of the ~8 min suspend delay (suspend-after is 90 s).
- [x] 7.6 Concurrency/race audit under heavy use (many tabs, rapid open/close, split
      toggling, workspace switches, resume/suspend overlapping). Review every async
      path in lifecycle/navigation/split for: stale tab id after await, RefCell
      borrow across await, double resume/suspend, close during Suspending/Loading,
      in_flight guard leaks. Each found race gets a regression test or a scripted lab.
      Verify: stress lab (e.g. 30 tabs, 200 random open/close/split/switch ops, 0 panics,
      tab/page/row counts consistent at the end).
      DONE 2026-11-24 — inventory + findings in `docs/RACE-AUDIT.md`.
      F1 close-during-suspend (panic on tabs.get(&id).unwrap() + double view.destroy
      + orphan PNG) fixed: RAII SuspendGuard, presence re-check after every await,
      close_tab -> cancel_suspend. F2 in-flight entries tokenized (SQLite id reuse;
      stale future cannot clear a new suspend; unit test). F3 decide->execute
      staleness fixed: state/keep-alive/media/focus re-checked at entry and at the
      commit point (I2/I3/I4 hold if the user returns mid-capture). F5-F8 audited.
      Regression: `--lab-close-suspend` PASS (busy page forces a 2 s capture window),
      `--lab-stress` 200 ops / 30 tabs PASS with pages==map==rows and in-flight clear,
      no panics. Tests 111/111, clippy clean, matrix 14/14 including both labs.
- [x] 7.7 Own smart-memory policy, speed kept: explain and cut the 2 GB startup peak
      (admit/resume tabs staggered, not all at once) and the ~8 min suspend delay
      (suspend-after is 90 s). Scheduler stays pure + tested (I1–I4, D7). Candidates:
      stagger restore, pressure-aware cap, cheaper suspend order by idle time and cost.
      Verify: re-run `scripts/soak.sh`; peak and steady RSS table before/after; first
      paint / tab switch latency not worse (measured).
      DONE 2026-11-24 — causes measured, not guessed: (a) main.rs admitted every
      seeded tab live before the loop (6 tabs = 1904 MB RSS / 860 MB PSS at t+8 s),
      so I1 could only trim afterwards; (b) every load event refreshed last_focus,
      so "idle" meant "since last load" — a self-reloading background tab never
      suspends, and slow parallel loads delay suspension by their duration.
      Fix: `startup::seed` admits 1 live tab, rest are zero-RAM placeholders;
      last_focus moves only on user intent; `scheduler::can_timeout` makes Loading
      idle-eligible (I2/I3/I4 preserved); `reload.rs` opens lazy/suspended tabs.
      Soak (6 tabs, split on, same command, release): mixed URLs before 1904/860
      t0, peak 1916/868 @23 s, steady 959/574 (t 99–287 s); after 582/372 t0, peak
      722/439 @15 s, steady 610/401 (t 45–287 s, later samples excluded: user
      interaction). Like-for-like all-iana control: before 1824/819 t0, peak
      1876/855, steady 955/579; after 631/425 t0, peak 926/558, steady 856/530.
      Delay: the old build suspended at t+96 s in this re-run (the 7.5 8-min figure
      was load-event clock + slow loads, not reproduced when pages finish fast);
      the mechanism is now a deterministic regression: `scripts/lab_idle.sh` before
      = 16 self-reloads / 0 suspends / FAIL, after = suspended / `tabs.live=0` / PASS.
      Speed (`scripts/lab_latency.sh`, 8 runs each): first open 241→242 ms avg,
      resume 134→135 ms avg — not worse. Tests 110/110, clippy clean, D7 holds,
      `scripts/verify.sh` 7/7, `scripts/run_task9_matrix.sh` 14/14 (7.6 labs included).
      Evidence: `.omo/evidence/phase-7.7/`. Not done: pressure-aware cap,
      sequential eviction; split panes stay live by design (I3).
- [x] 7.8 Release docs: README install/usage, keybindings, memory numbers from 7.5,
      CHANGELOG, packaging check.
      Done: README UI/shortcuts/soak/memory sections, CHANGELOG Phase 7 entry,
      packaging check (`install.sh --no-build --prefix <tmp>`: binary, icon,
      desktop entry installed; `--version` and `--verify` ok), unused `serde`
      dep removed (clippy clean).
      Open: code review of Phase 7 diff (reviewer agent), phase checkpoint,
      repo rename decision.

## Phase 8 — Hideable Sidebar, Browser Parity & OS-Keyring Password Manager

- [x] 8.1 Hideable left sidebar: `Icon::Sidebar` toggle button in HeaderBar
      (left of Back/Forward/Reload), `Ctrl+B` / `Alt+B`, persisted via `kv`
      `"sidebar_visible"`, `set_no_show_all(true)` so `window.show_all()` never
      unhides a hidden sidebar.
- [x] 8.2 Standard browser parity: loading progress on `url_entry`, Stop/Reload
      toggle & Back/Forward sensitivity (`page_state.rs`); bottom-right
      `FindBar` (`Ctrl+F`, `findbar.rs`); Reopen Closed Tab (`Ctrl+Shift+T`,
      cap 20); Bookmarks store + star button + dialog (`Ctrl+D`,
      `store_bookmarks.rs`, `dialogs.rs`); History viewer/search/clear (`Ctrl+H`);
      Downloads manager dialog (`Ctrl+J`); DevTools (`F12` / `Ctrl+Shift+I`),
      Fullscreen (`F11`), updated Burger menu & Shortcuts cheatsheet.
- [x] 8.3 Built-in Password Manager (D11): metadata-only `credentials` SQLite
      table (`store_passwords.rs`, zero plaintext passwords), `/usr/bin/secret-tool`
      keyring backend via stdin (`passwords.rs`), login submit capture + Save &
      Autofill `PasswordBar`, and modal Password Manager UI (`Alt+K`,
      `passwords_ui.rs`).

## Phase 9 — Site Permissions

- [x] 9.1 Site permissions: `permission-request` handled once per view
      (`signals::configure_web_view` -> `permissions.rs`) for camera, microphone,
      screen share, geolocation, notifications; DeviceInfo auto-answered from
      stored camera/mic grants; `PermBar` (Allow/Block/Remember), Esc/navigation/
      view-destroy deny, `site_permissions` table (`store_permissions.rs`), burger
      "Site permissions" manager (`dialogs.rs`), stored notification decisions fed
      via `initialize-notification-permissions`, `show-notification` -> `notify-send`.
      Screen share always prompts and is never stored. `MMB_MOCK_CAPTURE=1` +
      `--lab-perms` (fixture `/perms.html`).

- [x] 9.2 Download cancel + retry: Cancel on in-progress rows
      (`Download::cancel`, `failed` with CancelledByUser -> "Cancelled", partial file
      removed), Retry on failed/cancelled rows (`WebContext::download_uri`, full
      restart), live-refreshing dialog (`download::populate_downloads`), collision-safe
      destination `name (1).ext` (`unique_path`). `--lab-downloads`
      (fixture `/slow/<name>`).

- [x] 9.3 Print / Save as PDF: `Ctrl+P` and burger "Print…" run
      `PrintOperation::run_dialog` on the focused live view (`printing.rs`); PDF via
      the GTK dialog's "Print to File". `--lab-print` prints to PDF without a dialog.

- [x] 9.4 Settings dialog (`Ctrl+,`, burger "Settings", `settings_ui.rs`) + search
      engine choice (`search.rs`, kv `search_engine`/`search_custom`, custom `%s`
      template). Suspension/download folder remain config.toml (restart). `--lab-settings`.

- [x] 9.5 Default browser: desktop entry `Exec=... %u` + `MimeType` (http/https/html/xhtml);
      single instance per profile (`single_instance.rs`: Unix socket, a later normal
      launch forwards its URL, primary opens a tab and presents, second exits 0);
      Settings "Make default browser" button + status (gio `set_as_default_for_type`).
      `--lab-single-instance`.

- [x] 9.6 Auto-reload crashed tab: `web-process-terminated` with Crashed or
      ExceededMemoryLimit reloads the view's current `uri()` (not the creation URL);
      a second crash within 10 s of an auto-reload stops and shows the crash page for
      the real URL (Reload link). TerminatedByApi never reloads. `crash_tls.rs`,
      `--lab-crash` (SIGKILLs the WebKitWebProcess found via /proc).

- [x] 9.7 Certificate error page: `load-failed-with-tls-errors` shows the host, a list of
      the TLS error flags and a secondary "Proceed anyway (unsafe)" link. The link is
      `mmbrowser-tls://proceed/<128-bit random token>/<host>`, honored only by the
      navigation policy handler for a live token with the matching host; then
      `allow_tls_certificate_for_host(cert, host)` + reload (in-memory, session only).
      `--lab-tls` (openssl self-signed cert + `fixture_server.py --tls`).

- [x] 9.8 Clear site data: Settings "Clear browsing data" (cookies and site data, cache,
      history; last hour / 24 h / all time) via `WebsiteDataManager::clear` on the default
      WebContext's manager + `Store::clear_history_since`; "Manage site data..." lists origins
      (`fetch`) with per-site Remove (`remove`). Passwords, bookmarks and site permissions are
      never offered and never touched. `clear_data.rs`, `--lab-clear-data` (fixture `/data.html`).

- [x] 9.9 HTTPS-only mode: Settings toggle (kv `https_only`, off by default). Top-level http://
      is upgraded (URL bar/new tab/resume before the request; links and redirects on load-changed
      Started/Redirected). No upgrade for localhost, *.localhost, *.local, 127.0.0.0/8, ::1.
      Connection/TLS failure or 10 s without commit shows "This site doesn't support a secure
      connection" with "Continue to HTTP site" (same single-use token as 9.7; allows http for the
      host for the session, in memory). Upgraded-load TLS errors show this page, not the 9.7 cert
      page. `https_only.rs`, `--lab-https-only`.

- [x] 9.10 Tab search: `Ctrl+Shift+A` / burger "Search Tabs" (`KeyAction::SearchTabs`, `tab_search.rs`)
      opens a dialog with an entry and every open tab across workspaces (title, URL, "suspended"
      marker). Live case-insensitive substring filter on title or URL (`tab_search::filter`, pure);
      Up/Down move the selection, Enter or row click focuses the tab through `focus_tab`, whose
      switch-page handler follows the tab into its workspace (a split tab is un-split first).
      Esc closes. Covered by `--lab-tabs`.

- [x] 9.11 Drag to reorder tabs: sidebar rows are GTK drag sources and destinations (internal
      target `application/x-mmb-tab`); notebook pages are `set_tab_reorderable`. Dropping a row on
      another reorders within one workspace only (cross-workspace drops are ignored; use the row
      menu "Move to"). `notebook.page-reordered` is the single sync point (`tab_order.rs`): it moves
      the sidebar row, `row_ws` and `page_to_id`, and persists the order in new column
      `tabs.sort_order` (migration "9.11 tabs.sort_order"; new tabs get MAX+1; restore orders by
      `sort_order, id`). `--lab-tabs` (restart check via a second `--tab-list` process).

- [x] 9.12 Per-site zoom: zoom is keyed by host (no scheme/port, so `127.0.0.1` and `localhost`
      differ) in new table `site_zoom(host PRIMARY KEY, zoom REAL)` (migration "9.12 site_zoom",
      `store_zoom.rs`). `Ctrl+=` / `Ctrl+-` / `Ctrl+0` set it for the active host and every live tab
      on that host follows; `Ctrl+0` deletes the row. `site_zoom::wire` applies the stored zoom (or
      1.0) on `LoadEvent::Committed`. `tabs.zoom` is kept and still written for the acting tab but no
      longer read (resume uses the site zoom). A header button beside the URL entry shows "NNN%"
      only when zoom is not 100%; click resets. Settings "Zoom levels..." lists hosts with Remove.
      `--lab-site-zoom`.

- [x] 9.13 View source: `Ctrl+U` / burger "View Source" opens a new tab with the main resource
      (`main_resource().data_future()`, falling back to live `outerHTML` if unavailable) as an
      escaped `<pre>` via `load_html`, title "Source of <url>", `script-src 'none'` CSP, capped at
      5 MB with a notice. Typed `view-source:<url>` is NOT handled by WebKitGTK ("The URL can't be
      shown"), so the URL bar routes it to the same viewer (`view_source::open_url`).
      `view_source.rs`, `--lab-view-source` (asserts the page script does not run).

- [x] 9.14 Reader mode: `Ctrl+Alt+R` (checked free; handled before `Ctrl+R` Reload) / burger
      "Reader Mode" (`KeyAction::Reader`, `reader.rs`). A JS heuristic (largest `<article>`/`<main>`,
      else the parent with the most `<p>` text, >= 200 chars) returns `kind<TAB>text` lines; Rust
      rebuilds the page with `escape_html` (h1-h6, p, li, http(s) img only), dark, ~65ch, CSP
      `script-src 'none'`, loaded via `load_html` in the same tab. Pressing the key again on the reader
      page reloads the original URL (toggle; no history entry is relied on). No article: page
      untouched, notice popover under the URL entry. `--lab-reader` (13 checks).
- [x] 9.15 Page dark mode: Settings "Dark mode for web pages" (kv `dark_pages`, off by default),
      burger "Dark mode on this site" flips a per-host exception (table `dark_exceptions`, migration
      "9.15 dark_exceptions", `store_dark.rs`). Every view has a user stylesheet matching only
      `html.mmb-dark` (invert + hue-rotate 180; img/video/picture/canvas/`[style*=background-image]`
      re-inverted, nested media reset). `dark_mode.rs` toggles the class via one
      `evaluate_javascript` on load committed/finished and on every toggle, so open tabs update with
      no reload. Skipped: internal pages (about:home, error, reader, view-source), excepted hosts,
      pages declaring `color-scheme: dark` (without `light`) and pages whose body/html background has
      luminance < 0.4. WebKitGTK 2.54.3 has no `prefers-color-scheme` override setting (see
      VERIFIED-API.md), so none is set. `--lab-dark` (15 checks).
- [x] 9.16 Bookmark import/export: "Import..." / "Export..." buttons in the Bookmarks dialog
      (`bookmarks_io.rs`, `gtk::FileChooserNative`). Export writes the Netscape bookmark HTML
      (`ADD_DATE` in seconds, `escape_html` on title and URL). Import is a tolerant hand-written
      scanner (no new crate): decodes entities, accepts only http/https/file/about URLs (skips
      `javascript:`, `data:`, `place:`), dedupes by URL in one transaction
      (`Store::bookmark_import`, existing rows untouched), caps 20 MB / 50,000 entries, and shows
      "N imported, M skipped". The store has no folders, so folders are flattened and the count is
      reported. `--lab-bookmarks` (18 checks; the GTK chooser itself is not driven).

## Phase 10 — Hardening, privacy and anonymity (owner 2026-11-29: "agar aman seperti tor browser")

Honest limit: mmbrowser cannot match Tor Browser. Tor Browser is a patched Gecko
whose whole point is that every user looks identical (same UA, window size,
fonts, timezone, canvas output) on top of the Tor network. WebKitGTK exposes no
canvas/font/audio fingerprint controls, so a WebKit browser over Tor is still
distinguishable, and the Tor Project advises against using other browsers over
Tor for anonymity. Goal here: strongest practical hardening + an opt-in Tor
proxy mode, clearly labelled "not Tor Browser". Every API below must be checked
in the installed headers and added to VERIFIED-API.md before use.

Security baseline:
- [x] 10.1 Web process sandbox + PSON: one shared custom `WebContext` (`web_ctx.rs`,
      built by `web_ctx::get()`, every view via `new_view()`) with
      `set_sandbox_enabled(true)` before the first web process and
      `process_swap_on_cross_site_navigation_enabled(true)`. It reuses the default
      context's `WebsiteDataManager` object, so the data dir and cache dir are identical
      to before. No `add_path_to_sandbox` was needed (file://, downloads and the lab
      pages work). Escape hatch: `MMB_NO_SANDBOX=1`. `--lab-sandbox` (12 checks): web
      process in its own mnt+user namespace, new web process on 127.0.0.1 -> localhost,
      file:// loads, cookie + localStorage survive a restart. Not verified: portal
      file chooser upload, real video sites.
- [x] 10.2 Security audit of the codebase at 1bc3a82 (read-only). Fixes are
      10.12–10.19 below. Found OK: SQL (all values via `params!`), `escape_html` on
      error/TLS/HTTPS-only/view-source/reader pages, bookmark import bounds and scheme
      allowlist, password `js_string_escape` + secret-tool stdin, download filename
      sanitising against traversal, permission origin re-check, intent
      `browser_fallback_url` http(s) only. Not reviewed: adblock rule parsing,
      snapshot.rs, suspend.rs.
- [x] 10.3 Secure defaults: developer extras off unless Settings "Developer tools"
      (kv `dev_tools`) is on; Settings "Block third-party cookies" (kv `block_3p`,
      default on, applied live) = `NoThirdParty` else `Always`, plus ITP on; TLS errors
      policy explicitly `fail` (9.7 cert page unchanged); DNS prefetch off; WebRTC stays
      off (9.1 camera/mic use `media-stream`, unaffected); clipboard JS access off.
      Hyperlink auditing: the 2.54 setter is a no-op (the ping still went out), so a
      capture-phase user script strips `ping` from clicked links (lab checks it).
      HTTPS-only rule: on only when `state.db` is created in this run (new profile);
      existing profiles keep their stored value, a missing key stays off. Cookies are now
      persisted in `cookies.sqlite` in the data dir (before, they died at exit). Lab
      `--lab-sandbox` covers these.

Privacy features:
- [x] 10.4 Private tabs/window: separate ephemeral `WebsiteDataManager`/`WebContext`;
      no history, session, cookies, cache, downloads list or zoom written; closing
      the last private tab wipes it. (Was a v1 non-goal; owner asked for it.) DONE:
      `private.rs` + `web_ctx::build_ephemeral()` (`WebsiteDataManager::new_ephemeral()`,
      sandbox + PSON + memory limit + TLS Fail + ITP + spellcheck, no cookies.sqlite
      or favicon DB); negative in-memory tab IDs (`< 0`), `[P]` sidebar badge,
      `Ctrl+Shift+N` + burger "New Private Tab"; popups/links opened from private
      tabs stay private; skips session DB, history, closed-tabs stack, password
      capture, downloads list, disk snapshots (never suspended to disk), and
      `site_zoom` persistence; closing the last private tab clears and drops the
      ephemeral context (`private::maybe_wipe`). Unit tests + `--lab-private`
      (14/14 PASS: ephemeral isolation, zero leaks, full wipe verified on fresh
      private session).
- [x] 10.5 Tab mute: speaker indicator on audible tabs (`is-playing-audio`), click to
      toggle `set_is_muted`. DONE: `tab_mute.rs` + `menu_icons.rs` (`Icon::Volume` /
      `Icon::Muted`, cairo-drawn); sidebar tab rows show the speaker button whenever
      `is_playing_audio() || is_muted()`, clicking toggles `set_is_muted`, preserved across
      split-view detach/reattach and hidden on suspend. Unit test (`tab_mute::tests`) +
      `--lab-settings` mute checks (5/5) + `--lab-split` (10 rounds) PASS.
- [x] 10.6 Spellcheck: `WebContext` spell checking with id/en languages, Settings toggle.
      DONE: `web_ctx.rs` sets `SPELL_LANGS = &["id_ID", "id", "en_US", "en"]` and
      `set_spell_checking_enabled` at startup and live from Settings "Spellcheck
      (Indonesian / English)" (kv `spellcheck`, default on). `--lab-settings` spellcheck
      checks (4/4: default on, live off, persisted, live on) PASS. Note: libenchant
      prints missing optional provider warnings if hunspell dicts are not installed.
- [x] 10.7 Clear data on exit (Settings: cookies/cache/history) and a per-site
      JavaScript on/off toggle. DONE: `clear_on_exit.rs` adds "Clear on exit"
      checkboxes in Settings (kv `exit_clear_site`, `exit_clear_cache`,
      `exit_clear_history`, default off) and runs synchronously in `BrowserApp::run`
      right after `gtk::main()` before WAL checkpoint (pumps `MainContext` up to 3 s
      for WebKit data clear). `site_js.rs` adds table `js_blocked`, burger menu
      "JavaScript on this site" (`On`/`Off` live state, reloads active view), and
      enforces `set_enable_javascript` before commit (`decide-policy` + `Started`/
      `Redirected`). Unit tests (`clear_on_exit::tests`, `site_js::tests`) +
      `--lab-clear-data` (19/19 PASS) + `--lab-https-only` (17/17 PASS).

Tor-like mode (opt-in, needs a local `tor` daemon on 127.0.0.1:9050):
- [x] 10.8 Proxy settings: none / system / custom SOCKS5 / "Tor (127.0.0.1:9050)",
      via the WebContext network proxy API; DNS must go through the proxy (no
      local DNS leak), check against a fixture and real `check.torproject.org`.
      DONE: `privacy/proxy.rs` + `privacy/ui.rs`: Settings Proxy selector
      (`system` / `none` / `custom` / `tor`, kv `proxy_mode` & `proxy_custom`),
      applied live via `WebsiteDataManagerExt::set_network_proxy_settings` to
      both persistent and ephemeral contexts; normalizes `socks5h://` -> `socks5://`
      for GLib `GSocks5Proxy` remote DNS (`ATYP=0x03`). `--lab-tor` proves an
      in-process RFC 1928 SOCKS5 proxy receives `no-dns-leak.invalid` via
      `ATYP=0x03` and loads `/data.html` with zero local DNS. Not checked live:
      real `check.torproject.org` (no local `tor` daemon in test env).
- [x] 10.9 Security levels like Tor Browser: Standard / Safer (no JIT, no WebGL,
      no autoplay, media click-to-play) / Safest (JavaScript off, WebGL off).
      DONE: `privacy/security_level.rs`: Settings Security level selector
      (kv `security_level`), applies `set_enable_webgl`,
      `set_media_playback_requires_user_gesture`, and `set_enable_javascript`
      live across views (coordinating with per-site JS); sets `JSC_useJIT=0` at
      startup before the first web process spawns for Safer/Safest. Unit-tested
      + `--lab-tor` checks (`level-standard`, `level-safer`, `level-safest`) PASS.
- [x] 10.10 Fingerprint reduction: fixed common UA, letterboxing (round the web
      view size to 200x100 steps), UTC timezone for the web process in Tor mode,
      WebGL off. Canvas/font/audio fingerprinting cannot be fixed on WebKitGTK;
      document that in Settings. DONE: `privacy/fingerprint.rs` + `web_ctx.rs`:
      active when Settings checkbox (`kv fingerprint_reduce`) OR Tor proxy mode
      is enabled; applies `FIXED_UA`, `set_enable_webgl(false)`, 200×100
      letterboxing margins via `stack.connect_size_allocate`, and
      `WebContext::builder().time_zone_override("UTC")` at next start; Settings
      displays the "Not Tor Browser" canvas/font/audio disclaimer. Unit-tested +
      `--lab-tor` (`fp-fixed-ua`, `fp-webgl-off`, `fp-letterbox-200x100`,
      `fp-utc-timezone-api`) PASS.

Audit fixes (10.2), most severe first:
- [x] 10.12 Medium: page-initiated loads of `file:`/`data:`/any scheme. DONE: new
      `scheme_guard.rs`. window.open, `target=_blank`, ctrl/middle click and `connect_create`
      go through `open_from_page`: only http/https/`about:blank` open (case-insensitive,
      whitespace/tab-stripped scheme); `file:`/`data:`/`javascript:`/`view-source:`/`intent:`
      leftovers are dropped. `resolve_intent_url` honours `scheme=` only for http/https.
      Typed input (URL bar, bookmarks, restore) is unchanged. A main-frame
      `load-changed` backstop stops a page-started `file:`/`data:`/`javascript:` load from an
      http(s) page (app loads mark themselves via `https_only::load`). WebKit 2.54.3 already
      refuses the top-level `data:`/`file:` navigations itself (lab: page stays put, backstop
      never fired), so the real hole was the `open_tab` path. `--lab-scheme-guard`.
      Original finding: window.open,
      `target=_blank` and `connect_create` pass page URLs to `open_tab` ->
      `normalize_url_input` -> app-initiated `load_uri` (signals.rs:179-188, 236-244);
      `intent:...;scheme=file;end` becomes `file://` (`resolve_intent_url`,
      sanitize.rs:60-83). Fix: page-initiated URLs allow only http/https/about:blank;
      intent `scheme=` only http/https; `file:`/`data:`/`view-source:` only from typed
      input. First confirm with a lab whether WebKit already blocks it.
- [x] 10.13 Medium: mailto/tel handoff. DONE: `scheme_guard::handoff` (NavigationAction,
      NewWindowAction and `connect_create`): case-insensitive scheme, needs
      `is_user_gesture()` (WebKitNavigationAction has no main-frame flag, so the click
      is the frame check), rejects `attach=`/`attachment=` in the URL, max one launch per
      3 s per view. Script `location='mailto:'` without a gesture is ignored. Lab mode
      stubs the launch. Unit-tested decision table. Original finding: (signals.rs:220-228) has no user-gesture or
      main-frame check, so any iframe can launch the mail client (some honour
      `attach=` local paths) or spam launches; prefix match is case-sensitive.
      Fix: require `is_user_gesture()` + main frame, case-insensitive scheme, reject
      `attach`/`attachment` params.
- [x] 10.14 Medium: TLS and HTTPS-only interstitials. DONE: loaded with the opaque base
      `about:blank#mmbrowser-interstitial` (`sanitize::INTERSTITIAL_BASE_URI`, counted as an
      internal page) via `crash_tls::show_interstitial`; the URL bar keeps the typed URL and
      Reload re-requests the failing URI (`interstitial_target`). Tokens are single-use,
      expire after 5 min, are pruned on insert and bound to the issuing view's
      `page_id`; a wrong-view or wrong-host attempt is refused without burning the token.
      Not done: exception scope stays host-wide (`allow_tls_certificate_for_host` takes
      only a host). Labs lab-tls/lab-https-only extended. Original finding: TLS and HTTPS-only interstitials are loaded with the failing URL as
      base (crash_tls.rs:173, https_only.rs:127), so same-origin script can read the
      proceed token. Tokens never expire, are not bound to a view, and the exception is
      host-wide (all ports). Fix: opaque base or CSP `sandbox`, bind token to view +
      short TTL, prune on insert, scope to host:port where the API allows.
- [x] 10.15 Low-medium: downloads start with no prompt or gesture check
      (download.rs:104-130); bidi override (U+202E) not filtered from names;
      `unique_path` exists()-then-write race and `/tmp` fallback dir. DONE:
      `download.rs` + `download_ui.rs`: strips Unicode bidi override/isolate
      chars (`U+061C`, `U+200E..U+200F`, `U+202A..U+202E`, `U+2066..U+2069`,
      `U+FEFF`); removed `/tmp` fallback (falls back to 0700
      `data_dir/downloads`); `reserve_unique_path` atomically reserves via
      `O_CREAT|O_EXCL` (capped attempts, skips symlinks) + `set_allow_overwrite(true)`;
      page-initiated downloads (`download.web_view().is_some()`) pause
      asynchronously in `decide-destination` behind a Confirm download dialog
      (`reserved` guards cancel unlink). Unit tests (`download_tests.rs`) +
      `--lab-downloads` PASS (incl. page-download prompt & cancel check).
- [x] 10.16 Low: single-instance socket falls back to predictable
      `/tmp/mmbrowser-<hash>.sock` without `XDG_RUNTIME_DIR`; chmod after bind;
      no peer uid check; a stalled client blocks the UI 500 ms. DONE:
      `single_instance.rs`: uses `$XDG_RUNTIME_DIR/mmbrowser` or
      `resolve_data_dir()` (no `/tmp` fallback), verifies real non-symlink
      `0700` dir owned by `getuid()` (disables single-instance if unsafe),
      sets `umask(0o077)` around `UnixListener::bind` + `0600` perms, checks
      `SO_PEERCRED` uid == `getuid()`, and reads accepted clients non-blocking
      via `unix_fd_add_local` + 500 ms timeout guard (0 ms UI stall). Unit
      tests (`single_instance_tests.rs`) + `--lab-single-instance` 6/6 PASS
      (incl. stalled-client non-blocking check).
- [x] 10.17 Low: password capture/autofill JS runs in the page world
      (passwords.rs:12-22, 151-215); page can disable capture via `__mmbAuthWired`,
      fake save prompts for its own origin, or hook `querySelector`; origin
      checked before async fill. DONE: `passwords.rs` + `passwords_keyring.rs`:
      capture user script, `mmbAuth` message handler, password-field probe, and
      autofill evaluation all run in isolated world `mmb_auth_world`
      (`UserScript::for_world`, `register_script_message_handler_in_world`,
      `evaluate_javascript_future(..., Some("mmb_auth_world"), None)`);
      `build_autofill_js` re-checks `window.location.origin` inside the script
      against canonical origin. Unit-tested (`autofill_js_rechecks_canonical_origin`).
      Not exercised in a live GUI password lab (OS keyring dependency).
- [x] 10.18 Low: homepage.rs inserts `initials` unescaped (render_dial),
      `escape_attr` lacks `'`, pinned `javascript:` URLs allowed. DONE:
      `homepage.rs` escapes `initials` via `escape_html`, `escape_attr` escapes
      `'` -> `&#39;`, `is_allowed_pin_url` allows only `http://`/`https://`
      without control chars (enforced in `render_dial`, `Store::pin_add`, and
      `burger::pin_current_site`). Unit tests in `homepage_tests.rs` and
      `store.rs` PASS.
- [x] 10.19 Info: test hooks in normal builds: `MMB_MOCK_CAPTURE`, `MM_RULES`,
      `MM_LAB_BLOCK`, `MM_DOWNLOAD_DIR`, `--lab-*`. DONE: Cargo feature `labs`
      (off by default in `Cargo.toml`) gates all 19 `labs*` modules, `--lab-*`
      CLI flags/help lines, `MMB_MOCK_CAPTURE`, `MM_RULES`, `MM_LAB_BLOCK`,
      `MM_DOWNLOAD_DIR`, `MM_SIMULATE_MEM_AVAILABLE_KB` (`any(test, feature = "labs")`),
      `lab_age_tokens`, `lab_loopback_is_remote`, and lab cache/mem overrides.
      `scripts/verify.sh` builds/tests/lints both default and `--features labs`
      and asserts release `--help` omits `--lab-*`; `scripts/runlabs.sh`
      checks the binary was built with `--features labs`. (10.3 defaults already
      done and verified in 10.3.)

Disk and process hygiene (owner 2026-11-29):
- [x] 10.20 Disk cache cap: measured 612 MB in `~/.cache/mmbrowser/WebKitCache`.
      No size API exists in 4.1, so `cache_cap.rs` prunes at startup: if the dir
      (`$XDG_CACHE_HOME/mmbrowser/WebKitCache`, measured with std::fs) is over the limit it
      calls `website_data_manager.clear(DISK_CACHE)`. Settings "Disk cache limit (MB)"
      (kv `disk_cache_mb`, 16..10240, default 200, takes effect at next start). Unit tests for
      size and the strict over-limit decision. `--lab-cache-cap` (1 MB lab limit, 3 MB
      pre-filled cache, child launch): cleared to 8 bytes (the salt file) and a page loads.
- [x] 10.21 SQLite WAL checkpoint: `state.db-wal` measured 4 MB vs 44 KB db.
      `Store::checkpoint` runs `PRAGMA wal_checkpoint(TRUNCATE)` after the main loop ends
      (`BrowserApp::run`, which now also quits the loop when the window is destroyed; before,
      closing the window left the process running). Unit test: WAL > 0 before, 0 after.
      `verify.sh` asserts `state.db-wal` is empty after `--run-for 1`. Not done: idle checkpoint.
- [x] 10.22 Recognisable web processes: (a) `crates/mmb-webext` (cdylib, no deps) exports
      `webkit_web_extension_initialize` and calls `prctl(PR_SET_NAME, "mmb-web")`;
      `web_ctx::build` points `set_web_extensions_directory` at it (MMB_WEBEXT_DIR, next to
      the exe for dev builds, `<exe>/../lib/mmbrowser/webext` for `install.sh`). Works with the
      sandbox; a missing library only logs and keeps `WebKitWebProces`. The network process
      stays `WebKitNetworkProcess`. (b) Task Manager: Shift+Esc or burger menu, lists UI,
      network and web processes with PID, PSS and RSS in MB plus total PSS, refresh every 2 s
      (`task_manager.rs`, data in `procstat::task_rows`). No per-tab column (no pid API).
      `--lab-procnames`. Shift+Esc used to be HideUrlBar (same as Esc).
  - [x] (c) Optional `systemd-run --user --scope` desktop launcher (D12): DONE
        2026-12-21. `packaging/mmbrowser-launch.sh.in` installed to
        `<prefix>/lib/mmbrowser/mmbrowser-launch` (`desktop` uses `TryExec=@EXEC@`,
        `Exec=@LAUNCHER@ %u`) runs with `--user --scope --collect --quiet
        --slice=app-mmbrowser.slice --description=mmbrowser` (no fixed `--unit=`
        so second launches forward cleanly; grouping only, no cgroup `MemoryHigh`/
        `MemoryMax`; automatic fallback without systemd or `MMB_NO_SYSTEMD_SCOPE=1`).
        Verified: `desktop-file-validate` clean; cgroup path
        `.../app.slice/app-mmbrowser.slice/run-p339772-i8745579.scope` grouped
        `mmbrowser` + `WebKitNetworkProcess` + `bwrap` + `WebKitWebProcess`
        (190.6M peak, exit 0); single-instance second launch `https://example.com`
        exited 0 with empty stderr and persisted in `--tab-list`; fallback tests
        (`MMB_NO_SYSTEMD_SCOPE=1` and missing `XDG_RUNTIME_DIR`) exited 0;
        sandboxed `uninstall.sh` removed all 5 installed files (only
        `update-desktop-database` caches remained); 0 failed transient scopes.

- [x] 10.23 Per web process memory limit: `MemoryPressureSettings` on the shared
      WebContext (`set_memory_limit`, `set_kill_threshold(1.0)` because the default 0 never
      kills, poll 5 s). Default `clamp(MemTotal/8, 512, 2048)` MB (unit-tested), Settings
      "Web page memory limit (MB)" (kv `web_mem_mb`, 128..16384, applied at next start).
      A killed process reports `ExceededMemoryLimit` and takes the 9.6 auto-reload path.
      `--lab-memlimit` (limit forced to 128 MB, page allocates until killed, reloaded).

- [x] 10.24 YouTube live uses 1 GB+ RAM in one tab (owner 2026-12-02). Investigated and
      measured (2026-12-03): NOT a VA-API, CacheModel, or bmalloc bug — ~700 MB is YouTube's
      Desktop Polymer SPA alone (even with zero video); `/embed/` (video+MSE+VA without Polymer)
      uses only 319.7 MB RSS / 255.4 MB PSS.
  - [x] (a) Measure per process with YouTube live open (`https://www.youtube.com/watch?v=jfKfPfyJRdk`,
        isolated release profile, 16 GB host):
        - Peak (t=30s): `mmb-web` 1099.8 MB RSS / 1028.2 MB PSS (+20.4 MB swap), `mmbrowser`
          134.5 / 70.3 MB, `WebKitNetworkPr` 83.5 / 48.6 MB, `bwrap`+`xdg-dbus-proxy` ~14 MB;
          **TOTAL 1331.7 MB RSS / 1147.8 MB PSS**.
        - Steady (t=60–75s, after strict memory-pressure GC): `mmb-web` 871.9–891.4 MB RSS /
          820.5–839.5 MB PSS, `mmbrowser` 93.6–98.5 MB, `WebKitNetworkPr` 65.6 MB;
          **TOTAL 1044.8–1069.1 MB RSS / 910.6–932.1 MB PSS**.
        - Inside `mmb-web` (`smaps` at t=60s): `[anon:WKFastMalloc]` **566.8 MB** (64% of RSS,
          6434 VMAs), `<anon>` 65.4 MB, glibc `[heap]` (GStreamer) only 39.6 MB, JSC heaps+JIT
          43.6 MB, WebKit/JSC `.so` 57.7 MB, `WebKitCache/Blobs` ~20.4 MB.
        - A/B isolation (t=30s): YT Embed VOD (video+MSE+VA, no Polymer) = **319.7 MB RSS / 255.4 MB PSS**
          (`WKFastMalloc` 87.7 MB); YT Home (Polymer SPA, zero video) = **700.4 MB RSS / 634.2 MB PSS**
          (`WKFastMalloc` 326.4 MB + `JSJITCode` 71.9 MB); YT VOD `/watch` (no live chat) =
          **841.4 MB RSS / 773.4 MB PSS** (`WKFastMalloc` 457.9 MB).
  - [x] (b) Check hardware decode: **VA-API IS WORKING inside bwrap sandbox (disproven as cause)**.
        Intel Alder Lake-UP3 GT2 + `intel-media-driver 26.3.5` (`/usr/lib/dri/iHD_drv_video.so`) +
        `gst-plugin-va 1.28.9` (`vavp9dec`, `vaav1dec`, `vah264dec`, `vah265dec` all Rank 257 >
        SW `vp9dec` 256 / `av1dec` 128). `mmb-web` holds 6 `/dev/dri/renderD128` fds, 50 `dmabuf`
        fds, loads `iHD_drv_video.so` + `libgstva.so`, and uses `vadmabufallocator0/1`.
  - [x] (c) Check whether 10.23 limit covers the growing process: **YES**, covers `mmb-web`
        including `WKFastMalloc`. On 16 GB host, default `clamp(MemTotal/8, 512, 2048)` = **1951 MB**
        (default `conservative_threshold` 0.33 ≈ 644 MB, `strict_threshold` 0.50 ≈ 975 MB — visible
        as the t=30s→45s drop 1100→868 MB — `kill_threshold` 1.0 = 1951 MB). Testing `web_mem_mb=640`
        killed `mmb-web` with `ExceededMemoryLimit` at t=14s/24s/34s (crash loop), proving YouTube's
        working set exceeds 640 MB.
        Tuned `web_ctx.rs`: set `conservative_threshold = 0.25` / `strict_threshold = 0.35` (shared
        for persistent + ephemeral contexts, keeping `kill_threshold = 1.0`) so WebKit fires
        non-lethal GC/scavenge earlier (~488 / ~683 MB on 16 GB host): YT Live t=15s→30s dropped
        1100.2→937.6 MB with zero crashes; `m.youtube.com` (desktop UA) = 880.6–927.2 MB; YT Live
        with compiled EasyList adblock = 696.6 MB at t=15s (load 4969 ms vs 6468 ms), steady
        903.4 MB RSS / 831.4 MB PSS.
  - [x] (d) Check `CacheModel` and `web_ctx.rs`: **0 MB difference (disproven as cause)**.
        `spike --tabs 1` on YT Live: `CacheModel::DocumentViewer` = 719.5 MB RSS / 643.0 MB PSS vs
        `CacheModel::WebBrowser` = 719.4 MB RSS / 642.9 MB PSS. Bypassing bmalloc (`Malloc=1`) made
        RSS worse (1270.3 MB, `[heap]` 723.6 MB). Root cause is YouTube Desktop Polymer SPA (~700 MB
        with zero video) + `/watch` MSE (~140 MB) + live chat (~30–250 MB).
  - Not a fix: moving to Tauri. It uses the same webkit2gtk on Linux (`webkit2gtk = "3"`,
    we use 2.0), so RAM would be identical.

- [x] 10.25 Old web processes stay after leaving a page (owner 2026-12-22: ~1 GB PSS with one tab).
      DONE: (a) reference cycle in `passwords.rs` leaked the view and process of every closed or
      suspended tab; (b) `proc_release.rs` drops the pages WebKit retains, 5 s after a cross-site
      navigation, close or suspend (D13). `--lab-procrelease` 8/8. Same phase: adblock recompiles
      when the rules JSON is newer than the compiled cache (4.1 s, pages opened meanwhile are
      unfiltered; broken JSON falls back to the old cache), and a `GError` double free is fixed.
- [x] 10.26 Homepage, button and icon redesign, copper accent (owner 2026-12-22).
      Verify: `cargo test homepage` and `cargo test menu_icons`, plus `scripts/verify.sh`.
- [x] 10.27 Settings and the other dialogs as in-window pages; URL click selects all (owner 2026-12-22).
      Verify: `scripts/runlabs.sh BIN OUT pages`, plus `scripts/verify.sh`.
- [x] 10.28 Interface redesign with the Hallmark skill, `DESIGN.md` (owner 2026-12-22).
      Verify: `cargo test homepage`, `scripts/runlabs.sh BIN OUT pages settings`, `scripts/verify.sh`.
- [x] 10.29 Windows build, first version (owner 2026-12-22, D14): tabs, address field, new tab page,
      pinned sites, tab sleep, session restore. DONE: `crates/mmbrowser-win`,
      `scripts/build-windows.sh`. Function-tested under Wine 11 with WebView2 159. Wine does not
      paint WebView2. Checked by the owner on a real Windows PC 2026-12-25.

Organisation:
- [x] 10.11 Bookmark folders (store column + tree in the dialog); import keeps
      Firefox/Chrome folders instead of flattening. DONE: `store_bookmarks.rs`
      adds migration `10.11 bookmarks.folder` (`TEXT NOT NULL DEFAULT ''`),
      `clean_folder`, `bookmark_set_folder`, and folder-aware `bookmark_import`;
      `bookmarks_io.rs` preserves nested `<H3>`/`<DL>` folder hierarchy on both
      import and export (`to_netscape`/`parse_netscape`); `bookmarks_tree.rs`
      replaces the flat list with an expandable `gtk::TreeView`/`gtk::TreeStore`
      dialog with search (title/URL/folder), Open, Move to Folder…, Delete,
      Import…, Export… (shrinking `dialogs.rs` to 217 pure LOC). Unit tests +
      `--lab-bookmarks` (20/20 PASS incl. `ff-folders-preserved` and
      `folders-export-roundtrip`).

- [x] 10.30 One-line install and release packages (owner 2026-12-22).
      Verify: `MMB_URL=file://$PWD/dist/mmbrowser-linux-x64.tar.gz sh install.sh` with a temporary HOME.
- [x] 10.31 Windows: ad blocker and no page cache, to cut web processes (owner 2026-12-22). DONE.
      Checked by the owner on a real Windows PC 2026-12-28: memory with and without the ad blocker is fine (no figures noted).
- [x] 10.32 Windows: menu, Settings page, toolbar as title bar (owner 2026-12-22). DONE.
      Checked by the owner on a real Windows PC 2026-12-25. Still missing against Linux:
      workspaces, split view, per-site settings.
- [x] 10.33 Automatic update with a switch in Settings (owner 2026-12-22, D15).
      Verify: `cargo test update::`, then an installed copy with `MMB_UPDATE_URL` set to a local copy
      of the releases folder.
- [x] 10.34 Windows: bookmarks and history (owner 2026-12-22), with folders, import from Brave, Chrome
      and Edge, and suggestions in the address field. Not there: import and export as an HTML file.
- [x] 10.35 Windows: `mmbrowser-setup.exe` in the release (owner 2026-12-22). DONE.
      Checked by the owner on a real Windows PC 2026-12-25.
- [ ] 10.36 Sound in a Discord window share, Linux and Windows (owner 2026-12-23). DONE except: hear it in
      a real Discord share on both. Verify: `pactl list clients` while a page plays sound shows
      `application.process.id` = the PID of `mmbrowser`; on Windows no process has
      `audio.mojom.AudioService` in its command line.

- [x] 10.37 Windows: install extensions from the Chrome Web Store (owner 2026-12-23, D16). DONE.
      Checked by the owner on a real Windows PC 2026-12-28: memory with and without an
      extension is fine (no figures noted). Owner check there 2026-12-25: Dark Reader works,
      Volume Master 2.4.0 installs but does nothing. Its popup opens as a tab here, so the "active tab" it
      acts on is itself; it also needs `tabCapture`, which Chrome allows only after a toolbar button click. Function-tested under Wine 11 with
      Dark Reader: install, survives a restart and a crash, settings page, off, remove.

- [x] 10.38 Sign-in popups on both systems, saved passwords on Windows (owner 2026-12-23, D17). DONE.
      Checked by the owner 2026-12-28: Google sign-in on both, saving a password on a real Windows PC. Verify:
      `scripts/runlabs.sh BIN OUT scheme-guard`; on Windows function-tested under Wine 11.

- [x] 10.39 Downloads: pick the place, notice at the end (owner 2026-12-23). DONE.
      Checked by the owner on a real Windows PC 2026-12-25. Verify: `scripts/runlabs.sh BIN OUT downloads`; Windows function-tested under Wine 11.

- [x] 10.40 Windows: site icons, "Your sites", motion for changes (owner 2026-12-23). DONE.
      Checked by the owner on a real Windows PC 2026-12-28. Verify: `cargo test` in crates/mmbrowser-win under Wine; function-tested under Wine 11.

- [x] 10.41 Windows: private tabs (owner 2026-12-24, D18), and `LICENSE`. DONE.
      Checked by the owner on a real Windows PC 2026-12-25. Function-tested under Wine 11 with WebView2 159: cookies apart both ways, popup and link stay
      private, awake past the sleep time, empty session after the last one closes, nothing in `state.db`
      or the data folder, nothing after a restart.
- [x] 10.42 Windows: sites that never go to sleep (owner 2026-12-24). DONE.
      Checked by the owner on a real Windows PC 2026-12-28.
      Verify: `cargo test awake` in crates/mmbrowser-win under Wine; function-tested under Wine 11.
- [x] 10.43 Windows: YouTube's own ads (owner 2026-12-24, D19). DONE.
      Checked by the owner on a real Windows PC 2026-12-28, after several days of use. Verify: `node scripts/test_youtube_ads.js`; on the live site under Wine 11 ads played with the
      blocker off and none with it on, also after choosing four other videos (each began after about 5 s).
- [x] 10.44 Windows: Brave's filter engine (owner 2026-12-24, D19). DONE.
      Checked by the owner on a real Windows PC 2026-12-25.
      Verify: `cargo test adblock` in crates/mmbrowser-win under Wine;
      function-tested under Wine 11: lists downloaded and parsed in 8 s, script by path, frame and element
      gone with the switch on and back with it off.

- [x] 10.45 Linux: working exceptions and renewed lists for the ad blocker; tests on GitHub (owner 2026-12-28). DONE.
      Verify: `python3 -m unittest discover -s scripts -p "*test*.py"`, `cargo test refresh`; then an installed
      copy with `easylist-rules.json` dated 10 days back logs "new lists" within a minute and compiles them at the
      next start.

- [ ] 10.46 Windows: links from other programs open in the running window (owner 2026-12-29).
      Function-tested on a real Windows PC with a separate copy: during start, open, minimized, maximized.
      Verify: `cargo test instance` in crates/mmbrowser-win. Open: the setup does not register mmbrowser as a browser yet.

## Explicit non-goals (v1)

~~Extensions/add-on system~~ (Windows only, moved to 10.37, D16; WebKitGTK has no such API). Sync. ~~Password manager~~ (moved to Phase 8 via OS
Secret Service per D11). PDF viewer (open in external). Multi-window.
~~Windows~~ (moved to 10.29, D14). macOS. JS API for tabs. ~~Private mode~~ (moved to Phase 10.4).

## Anti-hallucination protocol (applies to every task, every agent)

1. Before using ANY webkit/gtk symbol: check `docs/VERIFIED-API.md`.
   Not listed? grep the header, add the line there, only then code it.
2. Before claiming a number (RSS, ms, %): run the measurement, paste raw
   output. "Estimated ~300MB" in a commit body = automatic rejection.
3. Before "it works now": run the task's verification command. No command
   defined? Write the command into this file first — the gap is a roadmap
   bug, fix it visibly.
4. Crate API drift: gtk-rs 0.18 signal-closure signatures differ from
   0.17 tutorials found online. When a tutorial's code won't compile,
   read the pinned crate's docs.rs page, not another tutorial.
5. Every phase exit is a checkpoint with the owner (Indonesian-language
   summary + measured numbers). No silent multi-phase runs.
