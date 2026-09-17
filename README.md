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

Status: Production-ready baseline (Phases 1-4 complete and verified).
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
