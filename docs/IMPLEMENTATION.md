# IMPLEMENTATION — architecture of mmbrowser

All APIs referenced here are proven present/absent in `docs/VERIFIED-API.md`.
If a line number or symbol there is stale, fix that file FIRST, then this one.

## 1. Process model

```
mmbrowser (UI process, ~60MB target)
├── GtkApplicationWindow
│   ├── HeaderBar: tab strip + URL entry + keep-alive toggle
│   ├── Stack<WebKitWebView>   ← only LIVE tabs have a view here
│   └── Overlay: SnapshotPane  ← suspended tabs render as <img> here
├── Scheduler (glib timeout, 5s tick)
└── StateStore (rusqlite, WAL mode)

WebKit web process  ← one per live view (DEFAULT since WebKitGTK 2.40;
                      do NOT call set_process_model — deprecated. Our 2.52
                      gives this for free.)
                      dies when its view is destroyed. This IS our suspend.
```

We never spawn/kill processes manually. WebKit owns that lifecycle; we own
the *view* lifecycle, which transitively controls it.

## 2. Tab state machine

```
LIVE ──idle > suspend_after_secs──▶ SUSPENDING ──snapshot+state saved──▶ SUSPENDED
  ▲                                    │ (failure: go straight to          │
  │                                    │  SUSPENDED, log warning)           │
  └────────── user clicks tab ──────────────────────────────────────────────┘
             (show snapshot PNG immediately → load_uri in background →
              on load-changed=FINISHED: run_javascript restore scrollY)
```

States: `Live`, `Suspending`, `Suspended`, `Loading`. One tab may be
`Loading` while others are `Live`; since 7.7 a background `Loading` tab is
idle-eligible (see §4) — the focused/pinned/media-playing ones never are.

### Invariants (test these, they are where bugs live)
- I1: `live_count <= max_live_tabs` (config, default 6). Enforced BEFORE
  creating any new view: if at cap, evict LRU non-keep-alive tab first.
- I2: keep-alive tabs are NEVER suspended (user checkbox per tab).
- I3: the focused tab is NEVER suspended, even past idle timeout.
- I4: a tab has a view widget XOR a snapshot row in DB — never both, never
  neither (Suspending is transient; crash mid-Suspending → on next launch,
  row with URL but no snapshot is still restorable as plain reload).
- I5: destroying a view must detach all signal handlers first (gtk-rs
  `connect_*` returns `SignalHandlerId`; leak here = use-after-free panic).

## 3. Suspend path (the Brave-differentiating code)

```rust
fn suspend(tab: &mut Tab) -> Result<()> {
    // 1. capture scroll + form state BEFORE teardown (view still alive)
    let js = "JSON.stringify({y: window.scrollY, t: document.title})";
    view.run_javascript(js, /* callback → parse, store in tab */);
    // 2. snapshot (async, WEBKIT_SNAPSHOT_OPTIONS_NONE) → cairo ImageSurface
    //    → PNG bytes → save to $XDG_DATA_HOME/mmbrowser/snapshots/<tab_id>.png
    view.get_snapshot(WEBKIT_SNAPSHOT_OPTIONS_NONE, cb);
    // 3. write row: tabs(url, scroll_y, snapshot_path, suspended_at, keep_alive)
    // 4. stack.remove(&view); view.destroy();  → web process exits → RAM back
    // 5. show SnapshotPane with the PNG + "reload" affordance
}
```

Order matters: state capture must complete before destroy (steps 1-2 are
async → Suspending state exists precisely to serialize them). Timeout each
capture at 2s; on timeout suspend anyway (losing scroll is acceptable,
leaking a process is not).

Shipped implementation note: the steps above run as
`evaluate_javascript_future` and `snapshot_future` awaited on the GTK main
context behind a 2s `futures_util::select` timeout (see `capture.rs` and
`snapshot.rs`). The C entry points named in the sketch are the underlying
calls, not a second code path.

### Form Field Snapshot & Security Policy (Phase 5.3)
Before destroying a view on suspend, non-sensitive text inputs and textareas are captured
(`FORM_CAPTURE_JS`) with strict security invariants:
- `input[type="password"]`, `input[type="hidden"]`, `input[type="file"]`, and inputs with
  `autocomplete` containing `password`, `cc-`, or `credit-card` are **strictly excluded**.
- Values are truncated at 10KB per field to avoid bloat.
- Serialized JSON is stored in SQLite column `tabs.form_data` inside `$XDG_DATA_HOME/mmbrowser`
  (mode 0700 permissions).
- On resume, upon `LoadEvent::Finished`, `restore_form_fields` re-populates values, triggers
  `input` and `change` events, and immediately clears `form_data` from SQLite.

### Resume path
1. Swap SnapshotPane PNG in (instant, <16ms).
2. `webkit_web_view_load_uri(saved_url)` on a fresh view.
3. On `load-changed == FINISHED`: `run_javascript("window.scrollTo(0, Y)")`.
   (Was COMMITTED in the first draft — wrong: a big cold page is still
   growing at COMMITTED, so scrollTo clamps to the partial height. Measured
   2026-09-01: 1500 -> 577 on cold Wikipedia; FINISHED restores exactly.)
4. Fade out overlay. If URL had a `#fragment`, WebKit restores it itself —
   do NOT double-scroll (guard: skip JS restore when fragment present).

## 4. Scheduler

- glib `timeout_add_seconds(5, tick)` (2s under memory pressure, Phase 5.1).
- `last_focus` per tab is written ONLY by user intent: opening a tab,
  switching to it, closing the focused tab (promote next), entering/exiting
  the split pane, or committing the URL bar. Since 7.7 `load-changed` events
  no longer refresh it — otherwise a background page that reloads or
  navigates on its own keeps its own idle clock alive forever.
- Tick: for each Live **or Loading** tab, non-focused, non-keep-alive, not
  playing media, with `now - last_focus >= suspend_after_secs` (default 90s)
  → suspend, LRU-first. Loading was added in 7.7 so a background load that
  never reaches FINISHED cannot pin its web process; I2/I3/I4 still win.
- If `live_count > max_live_tabs` after load-restore at startup → suspend
  excess immediately (oldest focus first).
- Startup admission (7.7): a seed of N tabs admits exactly ONE live tab
  (`startup::STARTUP_LIVE_TABS`); the rest are persisted placeholders
  (row `live=0`, sidebar row, "click to open" pane, no WebView). The same
  policy already governed session restore (3.1); 7.7 extends it to CLI
  seeding/first run so the window never admits a batch of web processes.
- Backpressure hook (Phase 5): read total
  available from `/proc/meminfo`; if `MemAvailable < 1.5GB`, halve timeout.
  zram already handles swap pressure; we only avoid OOM-shark-fin.

## 5. Persistence schema (rusqlite, bundled, WAL)

```sql
CREATE TABLE tabs (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL,
  title TEXT,
  scroll_y INTEGER DEFAULT 0,
  snapshot_path TEXT,
  keep_alive INTEGER DEFAULT 0,
  last_focus_ms INTEGER,
  created_ms INTEGER,
  suspended_ms INTEGER,
  live INTEGER DEFAULT 0        -- restored as suspended; never persist live=1
);
CREATE TABLE history (url TEXT, title TEXT, visited_ms INTEGER);
```

Startup: load rows → render tab strip with snapshots (instant paint, no
network) → user clicks what they need. We deliberately do NOT restore all
tabs live (that is Chrome/Brave's 1GB habit).

## 6. Config (`$XDG_CONFIG_HOME/mmbrowser/config.toml`)

```toml
max_live_tabs = 6
suspend_after_secs = 90
restore_mode = "snapshots"   # snapshots | last-session | empty
adblock = true
```

Loading (Phase 3.2): missing file = silent defaults (first run). Unknown
key, wrong type, out-of-range value, or invalid TOML = `[config]` warning
on stderr and the default for that key — a bad config never takes the
browser down. Layering: file < CLI flag (`--max-live` / `--suspend-after`
override the file; labs depend on this). Unknown keys are reported, not
dropped silently, so typos surface.

## 7. Crate layout

```
crates/mmbrowser/
  src/main.rs          -- bootstrap, CLI flags (--help/--verify/--tab-list/labs)
  src/app.rs           -- BrowserApp state root and shared accessors
  src/builder.rs       -- window, HeaderBar, notebook, overlay construction
  src/signals.rs       -- GTK signal wiring (switch_page, tick, keys, buttons)
  src/navigation.rs    -- open/close/focus/reload/cycle/jump/zoom tab actions
  src/lifecycle.rs     -- scheduler tick + resume state machine (I1-I5)
  src/suspend.rs       -- 7.6 suspend path: token guard, revalidation, destroy
  src/tabs.rs          -- Tab struct, page_to_id mapping, tab-list JSON
  src/startup.rs       -- 7.7 startup admission: one live tab, rest placeholders
  src/reload.rs        -- reload for the active tab (resumes lazy/suspended tabs)
  src/scheduler.rs     -- pure admission + eviction policy (unit-testable)
  src/snapshot.rs      -- snapshot -> PNG io + safe snapshot path eligibility
  src/capture.rs       -- scroll/title JS capture helpers
  src/urlbar.rs        -- Ctrl+L overlay bar + header URL entry navigation
  src/keymap.rs        -- pure keyval -> KeyAction mapping
  src/sanitize.rs      -- HTML escaping + URL input normalization
  src/download.rs      -- WebKitDownload wiring + filename sanitization
  src/ui.rs            -- dark theme CSS, XDG data dir, history wiring
  src/config.rs        -- TOML config + CLI override layering
  src/store.rs         -- rusqlite schema, migrations, tabs/history queries
  src/adblock/mod.rs   -- Adblock state, filter lifecycle, manager attach/detach
  src/adblock/engine.rs-- UserContentFilterStore raw FFI driver
  src/adblock/rules.rs -- content-blocker JSON generation and escaping
  src/procstat.rs      -- /proc RSS/PSS readers for the memory log
  src/labs.rs          -- deterministic --lab-* acceptance harness (resume, urlbar,
                          keys, zoom, 10-tab cap, close-middle, adblock, spike)
  src/labs_idle.rs     -- 7.7 --lab-idle: self-reloading background tab must suspend
  src/labs_cap.rs      -- --lab-10tab: admission cap through the user focus path
  src/labs_race.rs     -- 7.6 --lab-close-suspend: close inside an in-flight suspend
  src/labs_stress.rs   -- 7.6 --lab-stress: 200 randomized lifecycle operations
  src/app_tests.rs     -- integration tests (admission, keep-alive, suspend guard)
  src/bin/spike.rs     -- Phase 1 regression probe (destroy-view returns RAM)
scripts/
  verify.sh                    -- 7-gate quality + CLI smoke verification
  run_task9_matrix.sh          -- 14-scenario GTK/WebKit behavior matrix
  soak.sh                      -- long-run RSS/PSS sampler (7.5, cache-isolated 7.7)
  lab_idle.sh                  -- 7.7 idle-accounting regression (self-reloading tab)
  lab_latency.sh               -- 7.7 first-open / resume load-time sampler
  record_task10_d0_budget.sh   -- 10-tab/5-live D0 memory sampling
  mem_probe.sh                 -- scoped RSS/PSS sampler
  ab_mem_42.sh                 -- A/B adblock memory probe (legacy, manual)
  fetch-filters.sh             -- EasyList+EasyPrivacy -> content-blocker JSON; an installed copy runs it every 4 days
  easylist_convert.py          -- ABP rules -> WebKit content-blocker JSON
  test_easylist_convert.py     -- stdlib unittest coverage for the converter
  serve_adblock_lab.py         -- local pages for the --lab-adblock lab
  fixture_server.py            -- local pages/fixtures for the runtime matrix
  install.sh                   -- per-user install: binary, icon, .desktop entry
  uninstall.sh                 -- remove launcher/binary (--purge removes state)
packaging/
  mmbrowser.desktop.in         -- launcher template (@EXEC@ substituted on install)
  mmbrowser.svg                -- hicolor app icon (flat colors, square corners)
```

`scheduler.rs` holds policy as pure functions over `&[TabMeta] -> Vec<Cmd>`
(`decide` for idle timeout + cap eviction, `decide_admission` for cap-before-view
admission) so eviction logic is unit-tested without any GTK/WebKit runtime.

## 8. Async discipline (Phase 7.6)

All UI/WebKit state is owned by the main context; the races are interleavings at
`await` points, not data races. Rules enforced in review: no RefCell borrow is
held across an `await`; a tab is re-validated after every `await` (it can be
closed, refocused, pinned or start media); in-flight suspend entries are
tokenized so a stale future cannot clear a younger one; the last `await` is the
commit point and re-checks I2/I3/I4 before the DB write and view destroy.
Inventory, findings and residual risks: `docs/RACE-AUDIT.md`.

## 9. Known risks (tracked, not hidden)

| Risk | Mitigation |
|---|---|
| ~~Web process may linger after last view destroyed~~ | **RESOLVED by spike 1.4 (D6): process dies, -231MB measured.** spike.rs kept as regression probe for WebKit upgrades. |
| Snapshot of very tall pages = huge PNG | Cap snapshot to viewport size (default options already do viewport-only). |
| run_javascript on hung page blocks suspend | 2s timeout, suspend anyway (§3). |
| Sites that detect reload (session loss) | keep-alive checkbox per tab; user decides. |
| gtk-rs signal-handler leaks | I5 + `glib::clone!` discipline; clippy `use_self` etc. |
