<p>
  <img src="packaging/mmbrowser.svg" width="64" height="64" alt="mmbrowser logo">
</p>

# mmbrowser

Minimal-memory web browser for Linux and Windows. Same engine discipline as any browser,
one different idea: **a tab you are not reading costs zero RAM.**

Target (docs/DECISIONS.md D0): 10 tabs open, ≤5 active → ≤500MB sustained,
vs >1GB in Brave with memory-saver on.
On a Windows PC, 4 minutes after opening 10 pages: **272 to 322 MB, Brave 1506 to 1528 MB** ([how it was measured](#measure-the-memory-on-windows)).

On Windows, with the sleeping tabs dimmed:

![A Wikipedia page in mmbrowser on Windows, with ten tabs in the sidebar](docs/images/windows.png)

On Linux:

![A Wikipedia page in mmbrowser on Linux, with the tabs in the sidebar](docs/images/tabs.png)

The new tab page shows how much memory the browser uses and which tabs are asleep:

![The new tab page on Linux with the memory in use and one sleeping tab](docs/images/new-tab.png)

## Install

**Linux** (Ubuntu 24.04 or newer, Fedora, Arch):

```sh
curl -fsSL https://raw.githubusercontent.com/Yukaz0/mmbrowser/master/install.sh | sh
```

**Windows 10 / 11** (early version, see below): download and open
[mmbrowser-setup.exe](https://github.com/Yukaz0/mmbrowser/releases/latest/download/mmbrowser-setup.exe).
It is not signed, so Windows may show a warning: choose *More info*, then *Run anyway*. Or in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Yukaz0/mmbrowser/master/install.ps1 | iex
```

Neither needs administrator rights. mmbrowser then updates itself: shortly after each start, and then once a day, it asks GitHub for a new
version and installs it for the next start. Settings has a switch for this. Installing again also updates. Or download a package from
[Releases](https://github.com/Yukaz0/mmbrowser/releases/latest).

The Windows version has tabs, tab sleep, session restore, search, pinned sites, bookmarks (with import from Brave, Chrome and Edge), history, extensions from the Chrome Web Store, Settings and an ad blocker.
It can save passwords, and has private tabs (Ctrl+Shift+N) and a list of sites that never go to sleep.

**Ad blocking** is stronger on Windows than on Linux:

- Windows uses Brave's [adblock-rust](https://github.com/brave/adblock-rust) (MPL-2.0) with the EasyList, uBlock Origin and Brave lists. It also hides ad boxes and removes YouTube's ads.
- Linux blocks addresses from EasyList and EasyPrivacy through WebKit. It does not hide ad boxes or remove YouTube's ads, and it skips the rules that WebKit cannot take over as they are, about 1 in 20. It needs `python3` to prepare the lists.

While the blocker is on, the browser downloads the lists every 4 days from easylist.to, and on Windows also from ublockorigin.github.io and raw.githubusercontent.com.
Linux uses new lists from the next start.

**Telemetry:** mmbrowser adds no telemetry of its own. On Windows, the Microsoft WebView2 engine may send data to Microsoft.

**Uninstall:** Linux: `rm -rf ~/.local/bin/mmbrowser ~/.local/lib/mmbrowser ~/.local/share/applications/mmbrowser.desktop`.
Windows: Settings > Apps, or after the PowerShell line delete `%LOCALAPPDATA%\Programs\mmbrowser` and the Start menu shortcut. Your tabs and settings stay.

## Measure the memory on Windows

[scripts/measure-ram.ps1](scripts/measure-ram.ps1) adds up all processes of a browser. Download it, open PowerShell in that folder, and run
it once for each browser you want to compare. It lists the pages to open and saves the results in `mmbrowser-ram.csv` in your user folder.

```powershell
powershell -ExecutionPolicy Bypass -File measure-ram.ps1
powershell -ExecutionPolicy Bypass -File measure-ram.ps1 -Browser brave
```

Two runs of each browser on the same PC (Windows 11, 16 GB), 2026-12-24, with the 10 pages the script lists and the last one in view:

| | mmbrowser | Brave |
|---|---|---|
| Private memory, first minute | 507 and 477 MB | 1635 and 1533 MB |
| Private memory, after 4 minutes | 272 and 322 MB | 1528 and 1506 MB |
| Committed memory, after 4 minutes | 456 and 547 MB | 2166 and 2001 MB |
| Processes, after 4 minutes | 8 and 8 | 32 and 32 |

Both use the Chromium engine. The difference comes mostly from sleep: mmbrowser keeps at most 6 tabs awake and puts a tab to sleep after
90 seconds out of view, while Brave kept all pages loaded. The price is that a sleeping tab loads again when you open it.
The versions, and Brave's extensions and settings, were not recorded. Your numbers will differ with the pages and their ads.

## Documentation

- Read first: `AGENTS.md` (rules) → `docs/ROADMAP.md` (what/when/verify)
- How it works: `docs/IMPLEMENTATION.md`
- Facts the code may rely on: `docs/VERIFIED-API.md` (grep-proven, not remembered)
- Architecture decisions: `docs/DECISIONS.md`
- Verification suite: `./scripts/verify.sh`; concurrency rules: `docs/RACE-AUDIT.md`

Status: Production-ready baseline (Phases 1-4 complete and verified); Zen-style UI (Phases 6-7): vertical sidebar, workspaces, split view.
D0 Budget Verified: 10 tabs open, steady-state RSS 377 MB (PSS 224 MB) ≤ 500 MB budget.
Engine: WebKitGTK 4.1 (system). GUI: GTK 3.24. Language: Rust.

## Build from source

```bash
# Build
cargo build --release --manifest-path crates/mmbrowser/Cargo.toml

# Run browser
./crates/mmbrowser/target/release/mmbrowser

# Pack the release files (Windows needs zig, cargo-zigbuild, target x86_64-pc-windows-gnu)
./scripts/package-linux.sh
./scripts/build-windows.sh

# Run verification gates (7/7 checks)
./scripts/verify.sh

# Run complete behavior matrix (14/14 scenarios)
./scripts/run_task9_matrix.sh

# Verify D0 memory budget
./scripts/record_task10_d0_budget.sh
```

## Install from source (no root)

```bash
# Build + install binary, icon, and app-menu launcher into ~/.local
./scripts/install.sh

# Optional: download the EasyList/EasyPrivacy filter lists now instead of after the first start
./scripts/install.sh --with-filters

# System-wide install (needs write access to the prefix)
sudo ./scripts/install.sh --prefix /usr/local

# Remove the launcher and binary
./scripts/uninstall.sh
./scripts/uninstall.sh --purge   # also delete tabs, snapshots, filters, and config
```

After install, launch `mmbrowser` from the application menu, or run
`~/.local/bin/mmbrowser` from a terminal. The desktop launcher groups processes
under `app-mmbrowser.slice` (`systemctl --user status app-mmbrowser.slice`),
without a cgroup memory cap, and falls back to launching directly when systemd
user sessions are unavailable or `MMB_NO_SYSTEMD_SCOPE=1` is set.

## CLI Flags

- `--tabs N`: Seed N tabs at launch (defaults to 1). Since 7.7 only the first tab is
  loaded immediately; the rest are zero-RAM placeholders until you click them. That is
  what keeps a 6-tab start at ~0.6 GB instead of ~1.9 GB.
- `--max-live N`: Override maximum active WebKit processes (default: 6).
- `--suspend-after N`: Override inactivity timeout in seconds (default: 90).
- `--url <URL>`, `--url2 <URL>`, `--url3 <URL>`: Initial URLs.
- `--tab-list [1]`: Print machine-readable JSON lines `{id,page,title,url,live}` on stdout and exit.
- `--run-for N`: Run for N seconds then cleanly exit (for tests/automation).
- `--verify`: Run internal GTK/WebKit link and initialization smoke check.
- `--lab-idle`: Idle-scheduler regression (a self-reloading background tab must suspend).
  The other `--lab-*` acceptance drivers are listed by `--help`.
- `--version`, `--help`: Print version and help info.

## UI: sidebar, workspaces, split view

- **Sidebar** (Alt+B toggles): Essentials grid (first 6 pinned sites), vertical tab list,
  `+ New Tab`, workspace switcher at the bottom.
- **Workspaces**: `+` adds one; right-click a workspace button for Rename / Delete
  (its tabs move to the first space); right-click a tab row for Move to <workspace>.
  The last workspace is restored on start. The live-tab cap is global across workspaces.
- **Split view** (Alt+S or the header-bar button): shows the next tab of the same
  workspace beside the current one; drag the divider to resize. Both panes count as
  focused, so neither is suspended. URL bar, Ctrl+W, reload, zoom and pin act on the
  pane you last clicked. The split pair is restored on start.

## Keyboard shortcuts

| Key | Action |
|---|---|
| Ctrl+T / Ctrl+W | New / close tab (active pane) |
| Ctrl+L | URL bar |
| Ctrl+R, F5 | Reload |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab |
| Alt+1..9 | Jump to tab |
| Ctrl++ / Ctrl+- / Ctrl+0 | Zoom |
| Alt+Left / Alt+Right | Back / Forward |
| Alt+B | Toggle sidebar |
| Alt+S | Toggle split view |
| Alt+P | Pin tab (keep alive) |
| Alt+M | Menu |
| Esc | Hide URL bar |

## Memory policy and long-run soak

A tab has three memory states:

- **live** — a `WebKitWebView` exists, so a web process is resident (the only state
  that costs real RAM);
- **suspended** — the view was destroyed; URL/scroll/snapshot live in SQLite;
- **lazy** (7.7) — a row and a sidebar entry exist but the tab was never loaded, so
  there is no web process and no network request.

Since 7.7 a startup seed admits exactly **one** live tab; every other seeded tab is
lazy until you click it (or press Reload on it). Idle means "not touched by the
user": load events no longer refresh the idle clock, and a background tab that is
still loading is suspended after `suspend_after` too. Focused, pinned and
media-playing tabs are never suspended.

```bash
cargo build --release --manifest-path crates/mmbrowser/Cargo.toml
./scripts/soak.sh -d 1800 -i 60 -t 6 -s 1   # 30 min, 6 tabs, split on (needs Hyprland)
./scripts/soak.sh -d 240 -i 15 -t 6 -s 0    # split off, works anywhere
./scripts/lab_idle.sh                       # self-reloading background tab must suspend
./scripts/lab_latency.sh 3                  # first-open / resume load times
```

`soak.sh` isolates XDG data/config/cache and samples RSS+PSS of the process tree.
`MMB_BIN=/path/to/binary` measures another build; `SOAK_URL1/2/3` override the
seeded pages. Each sample records the tab count, and a changed count is printed as
`WARNING: tab count changed`, so a human clicking around cannot silently skew a
run. PSS is the honest number (shared WebKit pages are counted once).

**7.5 history (pre-7.7)** — 30 min, 6 tabs (example.org/.com/iana.org), split on,
release, 31 samples: start 1486 MB RSS / 542 PSS, peak 2041/1324 at ~6 min,
steady 717-730/548-562 from min 8; flat for 22 min, 0 panics. The peak/delay
cause was unknown then; 7.7 explains it in `docs/DECISIONS.md` D10.

**7.7 before/after** — 6 tabs, split on, release, same command (`-i 15`); the
"before" binary is the pre-7.7 release build, "after" is this commit:

| run | t+0 RSS/PSS | peak RSS/PSS | steady RSS/PSS |
|---|---|---|---|
| before, all tabs iana.org (5 min) | 1824 / 819 | 1876 / 855 | 955 / 579 (t 121-288 s) |
| after, all tabs iana.org (5 min) | 631 / 425 | 926 / 558 | 856 / 530 (t 45-287 s) |
| before, 7.5 URL mix (11 min) | 1904 / 860 | 1916 / 868 @23 s | 959 / 574 (t 99-287 s) |
| after, 7.5 URL mix (valid 5 min) | 582 / 372 | 722 / 439 @15 s | 610 / 401 (t 45-287 s) |

The after peak includes the split resume at t+8 s; the pure startup value is the
t+0 column. After runs record no `[suspend]` events: the other tabs are lazy, not
suspended. Steady is higher when two iana.org tabs are visible because split panes
stay live by design (I3). With split off and one live tab, six tabs present:
**567 MB RSS / 375 PSS**, flat for 4 min (the UI process alone is ~200 MB of it).
That is above the D0 RSS budget of 500 MB; PSS (375) is inside the 350-500 MB
target from D9.

Speed check (7.7): local fixture pages, 8 runs per build — first open avg
241 → 242 ms, resume (suspend → view) avg 134 → 135 ms. Within noise.

## License

[MIT](LICENSE)
