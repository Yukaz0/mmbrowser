# DECISIONS — architecture decision records (newest first)

## D9 — Linux WebKitGTK Multi-Process Memory Metric: PSS vs RSS (2026-09-17)
**Why:** Modern WebKitGTK 2.44+ on Linux maps ~90MB of shared libraries
(glib, gtk, webkit, mesa, dri) per WebKitWebProcess. In a multi-process model
(MULTIPLE_SECONDARY_PROCESSES), naive summation of individual process RSS
causes massive multi-counting of identical read-only pages across child processes.
**Resolution:** Verify D0 memory budget through both metrics:
1. PSS (Proportional Set Size via `/proc/<pid>/smaps_rollup`) during multi-live
   tab admission (10 tabs, 5 live = 333 MB PSS, well under 500 MB).
2. Steady-state RSS and PSS after idle suspension (1 live, 9 suspended =
   377 MB RSS / 224 MB PSS, within the 350-500 MB target).

## D8 — Deterministic Test Harness & XDG Isolation (2026-09-17)
**Why:** Verification cannot rely on manual UI clicks or ambient user configuration.
Tests must be repeatable, automatable in CI/scripts, and fully isolated from
the developer's personal browser state.
**Resolution:** Ship deterministic flags (`--verify`, `--tab-list`, `--tabs`,
`--max-live`, `--suspend-after`, `--run-for`, `--lab-*`) and run all acceptance
and budget test suites under isolated temporary `XDG_DATA_HOME` and
`XDG_CONFIG_HOME` directories.

## D7 — Production Code Modularization: <= 250 LOC Pure Code Limit (2026-09-17)
**Why:** Monolithic modules (e.g. monolithic `app.rs` or `adblock.rs`) reduce
maintainability, complicate reviews, and hinder targeted testing.
**Resolution:** Every production source file touched or added must adhere to a
strict limit of <= 250 pure lines of code (excluding comments and blank lines).
Modules are decomposed into cohesive functional units at `src/` (e.g.
`builder.rs`, `lifecycle.rs`, `navigation.rs`, `tabs.rs`, `ui.rs`,
`download.rs`, `keymap.rs`, `sanitize.rs`, `snapshot.rs`) plus the
`adblock/` directory (`mod.rs`, `engine.rs`, `rules.rs`).

## D6 — Spike result: destroy-view suspend CONFIRMED (2026-09-01)
Measured on this machine (3 tabs Wikipedia, destroy one): web RSS
701→470 MB, process count 3→2, UI process flat. The web process dies with
its view and RAM returns — no pooled-process lingering despite the header
caveat "allowing some of them to share a process". D3 architecture stands.
Spike code kept at src/bin/spike.rs as regression probe (re-run after any
WebKit system upgrade: `cargo run --bin spike -- --tabs 3`).

## D5 — State store: SQLite via rusqlite (bundled)
**Why:** tab graph + snapshot metadata + keep-alive flags are relational and
need crash-safe writes. `bundled` feature avoids system sqlite dev headers.
**Rejected:** JSON file (concurrent writes, corruption risk on kill), sled
(extra dep, no query ability).

## D4 — Ad blocking via WebKitUserContentFilterStore, not extensions
**Why:** content filters run inside the web process we already kill on
suspend → zero extra steady-state RAM. Extensions would need a separate
process model we refuse to add.
**Format:** EasyList CSS subset first (Phase 4), not full ABP syntax.

## D3 — Suspend = destroy view + snapshot overlay (no fake "resume" API)
**Why:** VERIFIED-API.md proves WebKitGTK 4.1 has no suspend/resume.
Destroying the WebKitWebView under MULTIPLE_SECONDARY_PROCESSES terminates
its web process → real RAM return. Resume shows cached snapshot PNG
instantly, reloads URI in background, restores scroll via run_javascript.
**Rejected:** keeping hidden views alive (that's exactly Brave's failure
mode we are fixing); SIGSTOP-ing web processes from outside (fragile,
breaks network timers, not our process to manage).

## D2 — GTK3 + webkit2gtk-4.1, NOT GTK4 + webkitgtk-6.0
**Why:** system has webkit2gtk-4.1 2.52.6 + gtk3 dev headers installed;
gtk4/webkitgtk-6.0 dev packages are absent. Choosing GTK3 = zero system
changes, works offline. Migration to 6.0 is a one-line crate swap later if
owner installs packages (then record D2b here).
**Rejected:** installing webkitgtk-6.0 now — needs root + owner consent,
blocks the whole project on a package install.

## D1 — Engine: WebKitGTK embedded, not Servo, not from-scratch
**Why:** owner's problem is *policy* (idle tabs eat RAM), not engine size.
WebKitGTK is battle-tested for real sites (Indonesian e-commerce, webmail,
dashboards); Servo v0.0.1 (Oct 2025) is promising but too young for daily
compatibility. From-scratch engine: multi-year, rejected outright.
**Revisit trigger:** Servo reaches v0.5+ with WebKit-parity on our top-20
site list → benchmark, then decide.
**Revisit 2026-11-23 (ROADMAP 5.4):** Servo 0.8.0 benchmarked on 12 sites,
one page each: mean PSS 630 MB vs WebKitGTK 419 MB; Servo failed YouTube
(`SendRequest`) and hit Cloudflare on StackOverflow. Servo has no suspend
policy to exploit our scheduler. Decision: keep WebKitGTK. Re-run
`scripts/bench_servo.sh` at the next Servo release.

## D0 — Project exists to fix ONE measurable failure of Brave
**Goal metric:** 10 tabs open, ≤5 active at once → total browser RSS
≤500MB sustained (measured by scripts/mem_probe.sh). Baseline today:
>1GB. If we cannot beat 700MB by end of Phase 2, stop and revisit scope.
