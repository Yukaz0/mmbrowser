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
`Loading` while others are `Live`; scheduler never suspends `Loading`.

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

- glib `timeout_add_seconds(5, tick)`.
- `last_focus` per tab updated on: focus-in, keypress inside view,
  `load-changed` events, audio playing (Phase 5; not MVP).
- Tick: for each Live, non-focused, non-keep-alive tab with
  `now - last_focus > suspend_after_secs` (default 90s) → suspend, LRU-first.
- If `live_count > max_live_tabs` after load-restore at startup → suspend
  excess immediately (oldest focus first).
- Backpressure hook (Phase 5): read `/proc/self/... ` no — read total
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
  src/main.rs        -- GtkApplication bootstrap
  src/app.rs         -- window, headerbar, stack wiring
  src/tabs.rs        -- Tab struct, state machine (I1-I5 live here)
  src/scheduler.rs   -- tick + eviction policy (pure logic, unit-testable)
  src/store.rs       -- rusqlite schema + queries
  src/snapshot.rs    -- cairo surface -> PNG io
  src/capture.rs     -- run_javascript state extraction
  src/config.rs      -- TOML
  src/adblock.rs     -- UserContentFilterStore FFI driver (Phase 4.2);
                        rules JSON via scripts/fetch-filters.sh ->
                        $XDG_DATA_HOME/mmbrowser/filters/
scripts/mem_probe.sh -- RSS sampler for acceptance numbers
scripts/fetch-filters.sh -- EasyList+EasyPrivacy -> content-blocker JSON
scripts/easylist_convert.py -- ABP rules -> WebKit content-blocker JSON
scripts/serve_adblock_lab.py -- local pages for the --lab-adblock lab
```

`scheduler.rs` holds policy as pure functions over `&[TabMeta] -> Vec<Suspend>`
so eviction logic is unit-tested without any GTK/WebKit runtime.

## 8. Known risks (tracked, not hidden)

| Risk | Mitigation |
|---|---|
| ~~Web process may linger after last view destroyed~~ | **RESOLVED by spike 1.4 (D6): process dies, -231MB measured.** spike.rs kept as regression probe for WebKit upgrades. |
| Snapshot of very tall pages = huge PNG | Cap snapshot to viewport size (default options already do viewport-only). |
| run_javascript on hung page blocks suspend | 2s timeout, suspend anyway (§3). |
| Sites that detect reload (session loss) | keep-alive checkbox per tab; user decides. |
| gtk-rs signal-handler leaks | I5 + `glib::clone!` discipline; clippy `use_self` etc. |
