# mmbrowser

Minimal-memory web browser for Linux. Same engine discipline as any browser,
one different idea: **a tab you are not reading costs zero RAM.**

Target (docs/DECISIONS.md D0): 10 tabs open, ≤5 active → ≤500MB sustained,
vs >1GB in Brave with memory-saver on.

- Read first: `AGENTS.md` (rules) → `docs/ROADMAP.md` (what/when/verify)
- How it works: `docs/IMPLEMENTATION.md`
- Facts the code may rely on: `docs/VERIFIED-API.md` (grep-proven, not remembered)
- Architecture decisions: `docs/DECISIONS.md`
- Verification suite: `./scripts/verify.sh`

Status: Production-ready baseline (Phases 1-4 complete and verified); Zen-style UI (Phases 6-7): vertical sidebar, workspaces, split view.
D0 Budget Verified: 10 tabs open, steady-state RSS 377 MB (PSS 224 MB) ≤ 500 MB budget.
Engine: WebKitGTK 4.1 (system). GUI: GTK 3.24. Language: Rust.

## Quick Start

```bash
# Build
cargo build --release --manifest-path crates/mmbrowser/Cargo.toml

# Run browser
./crates/mmbrowser/target/release/mmbrowser

# Run verification gates (7/7 checks)
./scripts/verify.sh

# Run complete behavior matrix (12/12 scenarios)
./scripts/run_task9_matrix.sh

# Verify D0 memory budget
./scripts/record_task10_d0_budget.sh
```

## Install as a desktop app (no root)

```bash
# Build + install binary, icon, and app-menu launcher into ~/.local
./scripts/install.sh

# Optional: also download the EasyList/EasyPrivacy filter lists
./scripts/install.sh --with-filters

# System-wide install (needs write access to the prefix)
sudo ./scripts/install.sh --prefix /usr/local

# Remove the launcher and binary
./scripts/uninstall.sh
./scripts/uninstall.sh --purge   # also delete tabs, snapshots, filters, and config
```

After install, launch `mmbrowser` from the application menu, or run
`~/.local/bin/mmbrowser` from a terminal.

## CLI Flags

- `--tabs N`: Seed N tabs at launch (defaults to 1).
- `--max-live N`: Override maximum active WebKit processes (default: 6).
- `--suspend-after N`: Override inactivity timeout in seconds (default: 90).
- `--url <URL>`, `--url2 <URL>`, `--url3 <URL>`: Initial URLs.
- `--tab-list [1]`: Print machine-readable JSON lines `{id,page,title,url,live}` on stdout and exit.
- `--run-for N`: Run for N seconds then cleanly exit (for tests/automation).
- `--verify`: Run internal GTK/WebKit link and initialization smoke check.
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
| Ctrl+Tab, Ctrl+1..9 | Cycle / jump tab |
| Ctrl++ / Ctrl+- / Ctrl+0 | Zoom |
| Alt+Left / Alt+Right | Back / Forward |
| Alt+B | Toggle sidebar |
| Alt+S | Toggle split view |
| Alt+P | Pin tab (keep alive) |
| Alt+M | Menu |
| Esc | Hide URL bar |

## Long-run memory (own build)

```bash
cargo build --release --manifest-path crates/mmbrowser/Cargo.toml
./scripts/soak.sh -d 1800 -i 60 -t 6 -s 1   # 30 min, 6 tabs, split on
```

Samples RSS + PSS of the whole process tree to `soak.csv` and prints a summary.
Use `-s 0` off Hyprland (the split toggle uses `hyprctl`). PSS is the honest number
(shared WebKit pages are counted once). 
30 min, 6 tabs seeded (example.org/.com/iana.org), split on, release build, `scripts/soak.sh -d 1800 -i 60 -t 6 -s 1` (31 samples, 0 panics):

| Phase | t (min) | RSS MB | PSS MB | processes |
|---|---|---|---|---|
| Start (all tabs live) | 0 | 1486 | 542 | 11 |
| Peak | ~6 | 2041 | 1324 | 10 |
| Steady (tabs suspended) | 8–30 | 717–730 | 548–562 | 3 |

Steady state is flat for 22 min (no leak seen). It is **above** the D0 budget
(≤500 MB RSS); the 377 MB figure above was 10 tabs without split view. Startup peak
and the ~8 min delay before suspension are observed, not yet explained.
