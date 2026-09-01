# AGENTS.md — Rules for AI agents and contributors working on this repo

Project: **minimal-memory web browser for Linux** (working name: `mmbrowser`).
Goal: 10+ open tabs while active RAM stays ~350–500MB by treating tabs as
*persistent state*, not *live processes*.

## Non-negotiable ground rules

1. **Never invent APIs.** Every WebKit/GTK function used must be verified
   against the installed headers at `/usr/include/webkitgtk-4.1/webkit/*.h`
   or the `webkit2gtk` crate docs for the exact pinned version. If unsure,
   grep the header first and record the finding in `docs/VERIFIED-API.md`.
2. **No engine rewrite.** We embed WebKitGTK. We do NOT write a rendering
   engine, and we do NOT switch to Servo without a decision record in
   `docs/DECISIONS.md`.
3. **Memory is the product.** Any feature that adds >50MB steady-state cost
   needs a `DECISIONS.md` entry justifying it.
4. **UI constraints (owner preference):** no emoji anywhere in UI or code
   comments; icons are text or CSS; font `system-ui`; no glassmorphism or
   gradients; dark theme; square corners (4px max radius).
5. **Commit messages in English.** Conversation with owner in Indonesian.
6. **SELECT-only on anything production.** This project touches no
   production DB; local SQLite state file only, under `$XDG_DATA_HOME`.

## Stack (pinned — do not upgrade casually)

| Component | Choice | Verified on this machine |
|---|---|---|
| Language | Rust (stable, minimal profile) | NOT yet installed — needs owner consent |
| GUI | `gtk` crate 0.18.x (GTK3) | gtk+-3.0 3.24.52 present |
| Engine | `webkit2gtk` crate 2.0.x ↔ system webkit2gtk-4.1 | 2.52.6 installed |
| State | `rusqlite` 0.40.x (bundled) | n/a |
| Config | TOML at `$XDG_CONFIG_HOME/mmbrowser/config.toml` | n/a |

GTK4/`webkitgtk-6.0` is NOT installed (only webkit2gtk-4.1 = GTK3 ABI).
Using gtk4 crate would require installing new system packages — that is an
owner decision, logged in DECISIONS.md, not an agent's casual choice.

## Definition of done for every task

- `cargo build` clean, `cargo clippy` with no new warnings.
- Manual smoke: browser launches, opens a tab, loads a page.
- If the task touches the scheduler: run `scripts/mem_probe.sh` and paste
  RSS numbers into the PR/commit body. Numbers must come from real output.
- Update `docs/ROADMAP.md` checkbox + `docs/CHANGELOG.md`.

## Forbidden actions

- `cargo add` of any crate not listed in `docs/DEPENDENCIES.md` (add there
  first, with reason).
- Killing web processes via `kill`/signals from app code — we have no such
  API; suspension is done by destroying the WebKitWebView widget (see
  IMPLEMENTATION.md §Suspend).
- Enabling "just this once" aggressive flags (e.g. single-process model)
  without a DECISIONS entry — `SHARED_SECONDARY_PROCESS` is deprecated
  since 2.26 and kills crash isolation.
- Editing files outside this repo (system configs, other projects).

## Where to look before coding

- `docs/IMPLEMENTATION.md` — architecture & exact verified APIs.
- `docs/ROADMAP.md` — task list, acceptance criteria per task.
- `docs/DECISIONS.md` — why things are the way they are.
- `docs/VERIFIED-API.md` — grep-proven header facts; trust this over memory.
