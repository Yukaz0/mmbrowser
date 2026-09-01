# DECISIONS — architecture decision records (newest first)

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

## D0 — Project exists to fix ONE measurable failure of Brave
**Goal metric:** 10 tabs open, ≤5 active at once → total browser RSS
≤500MB sustained (measured by scripts/mem_probe.sh). Baseline today:
>1GB. If we cannot beat 700MB by end of Phase 2, stop and revisit scope.
