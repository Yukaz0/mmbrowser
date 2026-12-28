# DECISIONS — architecture decision records (newest first)

## D19 — Brave's filter engine on Windows, without list scripts (owner 2026-12-24, ROADMAP 10.43-10.44)
**Why:** owner asked to block ads the way Brave does. The old matcher only knew whole hosts.
**Resolution:** the `adblock` crate (MPL-2.0) judges scripts and frames, and names the elements to hide on
a site. The app downloads ten public lists with the system `curl` and keeps the parsed form in
`filters/engine.dat`; parsing runs in the background. The lists are never part of our packages
(uBlock's are GPL). `youtube.js` is our own code and handles YouTube.
**Rejected:** the lists' scripts (`+js`): a list could then run code in every page, and YouTube's need
uBlock's GPL scripts. Brave's fix for the YouTube wait: slower in our test, and off in Brave's own list.
Judging images and fetch calls: each request would wait for the window's thread, video parts included.
Hiding by class name for all sites: needs a channel from the page to the app (D14).
**Cost:** 8.4 MB more private memory (28.3 to 36.7 MB for the main process under Wine 11), 2.1 MB more
program, about 6 MB of downloads every 4 days. It pays back on pages full of ads: detik.com
took 636 MB with it on and 1124 MB with it off (8 and 17 WebView2 processes), a YouTube video 666 and 692
(one run each under Wine, PSS, without the copy of the engine Wine gives each process). Blocked scripts get no stand-in, so a site that insists
on one can break; the switch in Settings turns everything off.

## D18 — Private tabs on Windows stay awake (owner 2026-12-24, ROADMAP 10.41)
**Why:** sleep closes the view, and WebView2 forgets an InPrivate session with its last view. A private
tab that slept would come back signed out, without a word.
**Resolution:** private tabs have an id below zero, as on Linux, are never written to the store, and count
as `keep_alive` for the scheduler. In the background they get the low memory level.
**Cost:** RAM: each private tab keeps its process until it is closed, and takes a place in
`max_live_tabs`, so other tabs sleep earlier.
**Rejected:** a hidden private view that holds the session (a process for nothing most of the time).

## D17 — Popups keep their opener; Windows passwords stay in WebView2 (owner 2026-12-23)
**Why:** sign-in windows answer through `window.opener`. Only popups with a size keep their opener
awake: plain new tabs would otherwise hold two tabs in memory each (D0).
**Passwords:** WebView2 already stores them encrypted for the Windows user, asks, and fills in. On by
default because it asks each time. Linux keeps its own (D11).
**Rejected:** a fake browser identity to get past Google's check of embedded engines: it can stop
working any day, and it hides what the browser is.
**Cost:** WebView2 has no API to list saved passwords, so Settings can only delete all of them.

## D16 — Extensions on Windows, from the Chrome Web Store (owner request 2026-12-23, ROADMAP 10.37)

**Why:** owner asked for extensions with an existing store and one-click install.

**Resolution:** WebView2 runs unpacked extensions (`ICoreWebView2Profile7`). `store.js` adds a button to
store pages; it only navigates to `mmb-install.invalid`, because tabs have no command channel (D14).
The id comes from the tab's own address, never from the page. `crx.rs` downloads with the system `curl`
over HTTPS, accepts the package only if it carries the key that makes that id, and unpacks with the
system `tar`. Nothing is added before the user agrees to a native question that lists its access.

**Cost:** RAM. With Dark Reader two more WebView2 processes were seen under Wine, still there after 45 s.
Wine's MB figures are not valid for Windows, so the cost there is not measured yet. Without an
extension there is none. The download address is Chromium's own but undocumented, so Google can close
it. The key is matched, but the package signature is not verified; HTTPS is what protects the content.
**Rejected:** using the store's own button (needs an API only Chrome has), `with_extensions_path` of wry
(adds everything again for each tab), extensions on Linux (WebKitGTK 2.54 has no public API).

## D15 — Automatic update from GitHub releases (owner request 2026-12-22, ROADMAP 10.33)

**Why:** owner asked for automatic updates that can be turned off.

**Resolution:** `update.rs`, shortly after each start and then once a day, with the system's own `curl` and `tar`,
so no HTTP, TLS or archive crate is added. HTTPS only. The package must match `SHA256SUMS`.
On by default, `auto_update` = `0` in the state database turns it off.

**Cost:** GitHub sees one request per start and per day (IP address and curl version). Packages are not signed:
the checksum comes from the same release, so it catches a damaged download, not a stolen GitHub account.
**Rejected:** running the install script from `master` (any push would reach every user at once).

## D14 — A Windows build on WebView2 (owner request 2026-12-22, ROADMAP 10.29)

**Why:** owner asked for a Windows `.exe`. WebKitGTK does not ship for Windows.

**Resolution:** `crates/mmbrowser-win`, its own workspace and lock file, so the Linux build is
unchanged. Engine: WebView2 (part of Windows 11, a free runtime on Windows 10) through wry + tao.
The tab policy, storage, config, search and new tab page are the Linux files, included with
`#[path]`. Code in them that needs GTK is behind `cfg(target_os = "linux")`.

One shell view draws the toolbar, the sidebar and the new tab page; each awake tab has its own view
on top. Only the shell view has an IPC handler, and it refuses to navigate, so no web page can send
a command.

**Kept on against wry's defaults:** SmartScreen, and the engine's rule against sound without a click.

**Cost:** two engines behave differently. The Windows build has no private tabs or passwords yet.
**Rejected:** a WebKit port for Windows (no maintained packages), CEF (ships its own Chromium).

## D13 — Drop retained pages 5 s after leaving them (2026-12-22, ROADMAP 10.25)

**Why:** WebKit keeps the web process of a page after a cross-site navigation, and of a destroyed
view, for a fast Back or reuse. One tab was measured with three web processes (428 + 267 + 194 MB
PSS). Idle pages must not cost RAM.

**Resolution:** `proc_release.rs` clears `WebsiteDataTypes::MEMORY_CACHE` on the view's own data
manager, once, 5 s after the event. That is the only public API found that ends these processes.

**Cost:** after 5 s, Back to a previous site is a reload, so unsent form text on that page is lost.
Other live tabs also lose their in-memory resource cache (the disk cache is untouched).
**Rejected (measured, processes stayed):** `enable-page-cache=false`, `CacheModel`
`DocumentViewer`/`DocumentBrowser`, process swap off. Replacing the WebView on every site change
would lose the back/forward list.

## D12 — Desktop launcher systemd user scope grouping (2026-12-21, ROADMAP 10.22c)

**Why:** Grouping `mmbrowser` and its WebKit/bwrap child processes under one
systemd user slice makes resource inspection and cleanup cleaner via
`systemctl --user status app-mmbrowser.slice`.

**Resolution:**
- `packaging/mmbrowser-launch.sh.in` (installed to `<prefix>/lib/mmbrowser/mmbrowser-launch`)
  wraps the binary with:
  `systemd-run --user --scope --collect --quiet --slice=app-mmbrowser.slice --description=mmbrowser -- "$BIN" "$@"`.
- `packaging/mmbrowser.desktop.in` sets `TryExec=@EXEC@` and `Exec=@LAUNCHER@ %u`.
- **No fixed `--unit=mmbrowser`:** a fixed unit name fails on second launches /
  URL handoffs (`already exists`), breaking `single_instance::forward`. Using
  `--slice=app-mmbrowser.slice` with transient scopes avoids collisions while
  grouping every launch in one slice, and `--collect` removes transient scopes
  after exit or crash.
- **No cgroup `MemoryHigh`/`MemoryMax`:** grouping only. Heavy pages like
  YouTube Live reach 1.1–1.3 GB (10.24), so a low cgroup cap would OOM-kill the
  browser; runaway web processes are bounded per process by 10.23
  `MemoryPressureSettings`.
- **Fallback:** checks `systemd-run` plus `[ -S "$XDG_RUNTIME_DIR/systemd/private" ]`
  and falls back to direct `exec "$BIN" "$@"` when systemd user session is absent
  or `MMB_NO_SYSTEMD_SCOPE=1` is set.

## D11 — Built-in Password Manager via OS Secret Service (owner override 2026-11-27)

**Why:** Password management was originally listed under v1 non-goals to avoid
shipping custom crypto, vault formats, or background daemons. Owner requested
built-in save/autofill/manage UX for everyday browser parity while preserving
D0 (minimal memory) and zero new crate bloat.

**Resolution:**
- Split storage cleanly: SQLite `credentials` table stores **only metadata**
  (`id`, `origin`, `username`, `created_ms`, `updated_ms` — zero plaintext
  passwords ever written to SQLite).
- Secrets are stored/retrieved/cleared in the OS Freedesktop Secret Service
  keyring via system `/usr/bin/secret-tool` (`libsecret-1`), passing passwords
  strictly over `stdin` (never argv, never logged to stderr).
- Zero new Rust crates in `Cargo.toml`; zero background processes; ~0 MB
  steady-state RAM cost (process spawns on explicit user save/fill/copy/delete).
- Phase 5.3 `FORM_CAPTURE_JS` remains strictly untouched and excludes
  `input[type="password"]`; login capture uses a dedicated top-frame submit
  listener bridged via `WebKitUserContentManager` (`mmbAuth`) with an explicit
  non-blocking Save / Autofill overlay bar (`PasswordBar`).

## D10 — Smart startup admission + honest idle clock (2026-11-24, ROADMAP 7.7)

**Why:** 7.5 reported a 2 GB startup peak and a steady state only after ~8 min
with `suspend_after = 90 s`. Re-measured on the pre-7.7 build (6 seeded tabs,
split on): **6 web processes, 1904 MB RSS / 860 MB PSS at t+8 s**; peak
1916/868 at t+23 s; the four background tabs suspended at t+96 s (≈96 s, not
8 min in this run). Two policy causes, neither in WebKit:
1. `main.rs` called `open_tab()` for every seeded tab before the GTK loop ran,
   so N WebViews and N web processes were admitted in one batch. The I1 cap
   never had a chance to act, because the cap only trims *after* admission.
2. Every `load-changed` Committed/Finished called `touch_focus()`. So
   `last_focus` meant "last load event", not "last user intent": a background
   tab that reloads or navigates on its own postpones its own suspension
   indefinitely, and slow loads stretch the 90 s window by their duration.
   The 7.5 eight-minute figure was the second effect under slow parallel
   loads; it is not reproducible when the pages finish fast, which is why the
   regression is a deterministic lab (`scripts/lab_idle.sh`) rather than a
   timing coincidence.

**Resolution:**
- `startup::seed()` admits exactly `STARTUP_LIVE_TABS = 1` tab live; the other
  seeded tabs become persisted placeholders (row `live=0`, sidebar row,
  click-to-open pane, no WebView/process/network). A click resumes them
  through the normal §3 path. Session restore already worked this way (3.1);
  7.7 applies the same rule to CLI seeding / first run. `reload.rs` also
  resumes a placeholder when the user hits Reload on it.
- `last_focus` is written only by user intent: open, switch, close-promote,
  split enter/exit, URL commit. Load events now only move `TabState`.
- `scheduler::decide()` treats `Loading` like `Live` for idle timeout
  (`can_timeout`), so a background load that never reaches FINISHED cannot pin
  a web process. I2/I3/I4 still win; `decide_admission` still refuses to evict
  a Loading tab.

**Measured (same command unless stated, 6 tabs, split on, release build):**

| Run | t+0 RSS/PSS | peak RSS/PSS | steady RSS/PSS | first suspend |
|---|---|---|---|---|
| before, mixed URLs (11 min) | 1904 / 860 | 1916 / 868 @23 s | 959 / 574 (t 99–287 s) | 96 s |
| after, mixed URLs (5 min window) | 582 / 372 | 722 / 439 @15 s | 610 / 401 (t 45–287 s) | none (rest are lazy) |
| before, all iana.org (5 min) | 1824 / 819 | 1876 / 855 | 955 / 579 (t 121–288 s) | ~90 s |
| after, all iana.org (5 min) | 631 / 425 | 926 / 558 @15 s | 856 / 530 (t 45–287 s) | none (rest are lazy) |

Tab-switch / first-open latency (local fixture pages, `scripts/lab_latency.sh`,
8 runs per build): first open avg 241 → 242 ms (before → after); resume
(suspend→view) avg 134 → 135 ms. Same code path, no regression.
Idle-accounting regression (`scripts/lab_idle.sh`): before 16 self-reloads, 0
suspends, `tabs.live=1` → FAIL; after 4 reloads then suspended,
`tabs.live=0` → PASS.
Raw evidence: `.omo/evidence/phase-7.7/` (local, not in the repository).

**Cost:** no extra steady-state memory; one lazy DB row per seeded tab.
**Rejected:** staggering N loads with a delay (all N still end resident, so the
peak returns); lowering `suspend_after` (hurts real users and does not fix the
clock semantics); raising the live cap (opposite of D0).
**Not done:** pressure-aware cap, sequential eviction order, split panes remain
live by design (I3) so split-on steady memory stays ~0.5–0.9 GB.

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
