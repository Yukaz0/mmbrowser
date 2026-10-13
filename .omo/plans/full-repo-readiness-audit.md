# full-repo-readiness-audit - Work Plan

## TL;DR (For humans)
<!-- Filled after the detailed plan so it summarizes the real work. -->
<!-- Plain language: no file paths, task numbers, wave names, or agent names. -->

**What you'll get:** A browser that builds, launches, survives tab crashes/restarts, keeps tab state, and has its scheduler, downloads, history, adblock, keyboard controls, and dark UI verified. You also get measured memory results and a repeatable local run/test guide.

**Why this approach:** Fix compilation first, lock every behavior with regression tests, then prove GTK/WebKit behavior with real isolated runs. Memory success is accepted only from a real sustained workload, never from old logs or estimates.

**What it will NOT do:** It will not add extensions, sync, password management, private mode, PDF support, multiple windows, a new rendering engine, or GTK4 migration. It will not claim readiness if the measured memory target fails.

**Effort:** XL
**Risk:** High - the current build is broken, the main UI module is oversized, and the core memory target has not been proven at scale.
**Decisions I made for you:** Preserve the current dirty work; target local daily-driver readiness, not distro packaging; keep startup independent of network; retain the newest 5,000 history entries; require five live tabs for the memory gate; use real GTK/WebKit labs and scoped RSS/PSS evidence.

Your next move: after review approval, run `$start-work full-repo-readiness-audit` in a worker session.

---

> TL;DR (machine): XL/high-risk readiness repair: compile, regression tests, lifecycle/security hardening, real GTK/WebKit labs, D0 memory evidence, and truthful local operator docs.

## Scope
### Must have
- A compilable, formatted, clippy-clean Rust crate from `crates/mmbrowser/` without changing the pinned GTK3/WebKitGTK/rusqlite stack.
- Regression-locked tab lifecycle, scheduler, persistence, snapshot, config, navigation, keyboard, toolbar, zoom, crash, download, adblock, and CLI behavior.
- Real GTK/WebKit acceptance runs, crash/recovery checks, script checks, and measured 10-tab memory evidence.
- Truthful README, roadmap, changelog, implementation/API/dependency documentation and a reproducible local build/run path.
- All existing dirty work preserved; no destructive git cleanup.
### Must NOT have (guardrails, anti-slop, scope boundaries)
- No reset, clean, stash, overwrite of unrelated owner changes, or edits outside this repository and `.omo/` plan/evidence artifacts.
- No GTK4/WebKitGTK 6 migration, dependency upgrade, engine rewrite, Servo, extensions, sync, password manager, private mode, PDF viewer, multi-window, or Phase 5 stretch work.
- No startup-only network fetch requirement for adblock and no readiness claim based only on historical logs, grep, unit tests, or subagent output.

## Verification strategy
> Zero human intervention - all verification is agent-executed.
- Test decision: TDD for every behavior fix; Rust `#[cfg(test)]` unit/integration coverage, deterministic Python/bash fixture tests, and real GTK/WebKit CLI labs for lifecycle behavior.
- Rust gate from `crates/mmbrowser/`: `cargo fmt --check`, `cargo build`, `cargo build --release`, `cargo test --all-targets`, and `cargo clippy --all-targets --all-features -- -D warnings`.
- Runtime gate: isolated `XDG_CONFIG_HOME`/`XDG_DATA_HOME`, local HTTP fixtures where possible, `timeout`-bounded launches, lab PASS/FAIL assertions, process-count checks, and raw RSS/PSS artifacts.
- FFI gate: local header/vendor source verification in `docs/VERIFIED-API.md`; run nightly Miri only for pure Rust seams and ASan/Valgrind or real GTK labs for GTK/WebKit FFI paths when supported by the installed toolchain.
- Evidence: `.omo/evidence/full-repo-readiness-audit/task-<N>-full-repo-readiness-audit.txt`; every task records exact command, exit status, raw output, and failure-path result. Todo 1 creates the directory before any other task writes evidence.

## Execution strategy
### Parallel execution waves
> Target 5-8 todos per wave. Fewer than 3 (except the final) means you under-split.

- Wave 0: Todo 1 establishes a non-destructive baseline and restores compilation.
- Wave 1: Todos 2-6 repair independent policy, state, boundary, and FFI seams; shared `app.rs` work is executed sequentially when files overlap. These todos use pure tests; runtime labs are added by Todo 8 and executed by Todo 9.
- Wave 2: Todo 7 performs behavior-preserving module extraction after regression tests exist; Todo 8 adds deterministic automation, fixtures, and acceptance surfaces.
- Wave 3: Todos 9-11 run sequentially because Todo 9 produces runtime evidence, Todo 10 consumes the stable harness for D0, and Todo 11 documents the final results.
- Final wave: F1-F4 run in parallel only after every implementation todo is green.

### Dependency matrix
| Todo | Depends on | Blocks | Can parallelize with |
| --- | --- | --- | --- |
| 1 | none | 2-11 | none |
| 2 | 1 | 8-10 | 4, 5, 6 after shared-file coordination |
| 3 | 1 | 8-10 | 4, 5, 6 after shared-file coordination |
| 4 | 1 | 8-10 | 2, 5, 6 |
| 5 | 1 | 8-10 | 2, 4, 6 |
| 6 | 1 | 8-10 | 2, 3, 4, 5 |
| 7 | 2-6 | 9-11 | 8 only if module boundaries are frozen |
| 8 | 1-6 | 9-10 | 7 after public seams are stable |
| 9 | 2-8 | 11 | 10 only for disjoint harness files |
| 10 | 2, 8, 9 | 11 | none |
| 11 | 1-10 | F1-F4 | none |

## Todos
> Implementation + Test = ONE todo. Never separate.
<!-- APPEND TASK BATCHES BELOW THIS LINE WITH edit/apply_patch - never rewrite the headers above. -->
- [ ] 1. Restore a trustworthy build baseline without destroying dirty work
  What to do / Must NOT do: First create `.omo/evidence/full-repo-readiness-audit/` and record `git status --short --branch`, `git diff --stat`, and `git diff --check`. Treat the known dirty set (`.gitignore`, `AGENTS.md`, `crates/mmbrowser/src/app.rs`, `config.rs`, `store.rs`, `docs/ROADMAP.md`, `docs/VERIFIED-API.md`, plus git-ignored `.omo/` and untracked `scripts/__pycache__/`) as intentional current work; removing only the stale `header` initializer at `app.rs:197` is an authorized repair of that incomplete work, not an overwrite. Apply formatter-only changes required by the gate; do not reset, clean, stash, upgrade dependencies, or rewrite unrelated behavior.
  Parallelization: Wave 0 | Blocked by: none | Blocks: 2-11
  References (executor has NO interview context - be exhaustive): `AGENTS.md:39-57`; `crates/mmbrowser/Cargo.toml:1-19`; `crates/mmbrowser/src/app.rs:77-112,127-215`; reproducible baseline command `cd crates/mmbrowser && cargo build 2>&1`; `.gitignore:1-3`.
  Acceptance criteria (agent-executable): From `crates/mmbrowser/`, `cargo build`, `cargo build --release`, `cargo test --all-targets --no-run`, `cargo fmt --check`, and `cargo clippy --all-targets --all-features -- -D warnings` all exit 0. `git status --porcelain` contains no path outside the enumerated baseline set plus intentional task files; untracked files are included in the check. Save raw commands/output and the pre-edit status in `.omo/evidence/full-repo-readiness-audit/task-1-full-repo-readiness-audit.txt`.
  QA scenarios (name the exact tool + invocation): Happy: shell runner executes the five gates and records exit 0. Failure: rerun `git diff --check` and `git status --porcelain` allowlist validation; any unexpected path, compiler error, or surfaced clippy warning fails the task and stops downstream work. Evidence `.omo/evidence/full-repo-readiness-audit/task-1-full-repo-readiness-audit.txt`.
  Commit: Y | `fix(build): restore compilable browser`

- [ ] 2. Enforce scheduler and live-tab invariants at the runtime seam
  What to do / Must NOT do: Define a pure admission/eviction seam in `scheduler.rs` for I1 before `WebView::new()` and a concrete runtime state representation (`Loading`, `Suspending`, `Live`, `Sus`, plus an in-flight guard) so TDD can exercise it without GTK. Load persisted keep-alive into `TabMeta`, expose the advertised per-tab keep-alive control as a text-labeled GTK toggle for the focused tab, update activity on actual focus/navigation/load events, and prevent overlapping suspend futures for one tab. Keep I2/I3 precedence over the cap and keep suspension as view destruction; do not add a new engine or process-kill API.
  Parallelization: Wave 1 | Blocked by: 1 | Blocks: 8-10
  References (executor has NO interview context - be exhaustive): `docs/IMPLEMENTATION.md:26-93,133-155`; `crates/mmbrowser/src/scheduler.rs:8-86,118-194`; `crates/mmbrowser/src/app.rs:62-75,654-717,827-860,863-935,1090-1121`; `crates/mmbrowser/src/store.rs:194-218`; `docs/VERIFIED-API.md:7-19,66-78`.
  Acceptance criteria (agent-executable): Add failing pure tests first for cap-before-view admission, keep-alive protection, focused/loading protection, and duplicate-suspend suppression; then make them pass. `cargo test scheduler::`, `cargo test app::`, and `cargo test --all-targets` pass. Runtime lab coverage is deferred to Todo 9 after Todo 8 supplies fixtures; this todo must leave a pure seam and deterministic state transitions for that lab. Record exact red and green output.
  QA scenarios (name the exact tool + invocation): Happy: `cargo test scheduler:: -- --nocapture` and `cargo test app:: -- --nocapture` return expected cap/keep-alive/loading results. Failure: pure input with all tabs keep-alive must intentionally bust the cap and suspend none; a duplicate command for an in-flight ID must be rejected. Evidence `.omo/evidence/full-repo-readiness-audit/task-2-full-repo-readiness-audit.txt`.
  Commit: Y | `fix(scheduler): enforce tab lifecycle invariants`

- [ ] 3. Make tab close, page mapping, and snapshot cleanup consistent
  What to do / Must NOT do: Reindex every remaining `page_to_id` entry after removing a notebook page, preserve a valid focused tab or clear focus deterministically, replace the direct delete path with the existing snapshot-path-returning close transition, unlink only the generated snapshot belonging to that tab, and surface/log store failures instead of silently resurrecting phantom tabs. Do not delete arbitrary paths from a tampered database and do not change the SQLite schema unnecessarily.
  Parallelization: Wave 1 | Blocked by: 1 | Blocks: 8-10
  References (executor has NO interview context - be exhaustive): `crates/mmbrowser/src/app.rs:312-407,654-717,1032-1064`; `crates/mmbrowser/src/store.rs:186-247`; `docs/IMPLEMENTATION.md:40-50`; `docs/ROADMAP.md:86-151`.
  Acceptance criteria (agent-executable): Add red pure tests for closing the middle of three page mappings and for safe snapshot-path eligibility, plus store tests for suspended/live/no-snapshot close cases; then make them pass. Green state: no stale mapping, no orphan generated PNG, no panic, and DB/UI state agree. `cargo test --all-targets` passes. The real close-middle lab is executed later by Todo 9 after Todo 8 creates it.
  QA scenarios (name the exact tool + invocation): Happy: run the new pure mapping/store tests and inspect generated snapshot contents. Failure: execute `sqlite3 <isolated-db> "UPDATE tabs SET snapshot_path='/etc/passwd' WHERE id=<id>"`, close the tab, and assert `/etc/passwd` unchanged; remove the generated PNG before close and assert the tab is removed with a controlled warning. Evidence `.omo/evidence/full-repo-readiness-audit/task-3-full-repo-readiness-audit.txt`.
  Commit: Y | `fix(tabs): close pages without stale state`

- [ ] 4. Harden SQLite history, migrations, XDG state, and config layering
  What to do / Must NOT do: Make migration handling fail loudly for errors other than the known already-applied-column case, add an indexed history policy retaining the adopted 5,000 newest rows, pass one parsed Config through startup instead of re-reading it for downloads, reject unsafe world-readable `/tmp` state fallback or create a randomized private mode-0700 fallback, and warn deterministically on invalid CLI overrides. The 5,000-row bound is an adopted reversible default: it bounds disk/index cost while retaining far more than the 50-row completion window. Preserve WAL and bundled rusqlite; do not add a dependency.
  Parallelization: Wave 1 | Blocked by: 1 | Blocks: 8-10
  References (executor has NO interview context - be exhaustive): `crates/mmbrowser/src/store.rs:42-120,249-315,318-515`; `crates/mmbrowser/src/config.rs:27-185,188-281`; `crates/mmbrowser/src/main.rs:43-60,99`; `crates/mmbrowser/src/app.rs:114-125,303-308,656,1327-1347`; `crates/mmbrowser/src/adblock.rs:202-217`; `docs/IMPLEMENTATION.md:95-131`; `docs/DECISIONS.md:11-15`.
  Acceptance criteria (agent-executable): Add red tests for legacy migration, non-duplicate migration failure, history retention/index behavior, invalid CLI values, isolated XDG paths, and fallback permissions; then make them pass. `cargo test config::`, `cargo test store::`, and `cargo test --all-targets` pass. A two-launch isolated-XDG run shows the same DB/snapshot roots and no second config warning caused by duplicate reads.
  QA scenarios (name the exact tool + invocation): Happy: execute unit tests plus `XDG_CONFIG_HOME=$(mktemp -d) XDG_DATA_HOME=$(mktemp -d) cargo run --release -- --tabs 1 --url http://127.0.0.1:<fixture-port>/ --run-for 3` and inspect created modes/paths. Failure: unreadable/invalid config and forced migration/storage failure must return controlled errors/warnings without silently switching to shared `/tmp`. Evidence `.omo/evidence/full-repo-readiness-audit/task-4-full-repo-readiness-audit.txt`.
  Commit: Y | `fix(state): harden persistence and config boundaries`

- [ ] 5. Harden user-controlled output, error pages, URLs, and downloads
  What to do / Must NOT do: Implement complete JSON string escaping for control characters, HTML-escape dynamic crash-page text while preserving the static reload action, sanitize server-suggested download names to a single safe filename within the configured directory, and make URL/search normalization deterministic for spaces and special characters. Verify any newly used GTK/WebKit symbol against local headers and record it before use; do not add a serialization crate just for escaping. The download server fixture itself is added by Todo 8 and executed by Todo 9; this todo owns the pure sanitizer seam.
  Parallelization: Wave 1 | Blocked by: 1 | Blocks: 8-10
  References (executor has NO interview context - be exhaustive): `crates/mmbrowser/src/app.rs:492-510,512-548,748-825,1205-1219,1349-1361`; `docs/VERIFIED-API.md:108-124`; `AGENTS.md:9-23`.
  Acceptance criteria (agent-executable): Add red unit tests for quotes, backslashes, newline/tab/control characters, malicious URL text, traversal/absolute/NUL download names, and search strings with `&`/Unicode; green tests produce valid JSON/HTML and a destination whose parent is exactly the configured download directory. `cargo test --all-targets` passes.
  QA scenarios (name the exact tool + invocation): Happy: run the Rust unit fixture that inserts a title containing quotes/newline/control characters into an isolated SQLite DB, then pipe each `--tab-list 1` line through `jq -e .`; the static HTML assertion confirms the reload link remains present. Failure: sanitizer unit input `../../outside`, `/etc/passwd`, and NUL-containing names must remain within the configured directory; HTML fixture containing `<script>` must appear as escaped text. Evidence `.omo/evidence/full-repo-readiness-audit/task-5-full-repo-readiness-audit.txt`.
  Commit: Y | `fix(security): sanitize browser boundaries`

- [ ] 6. Make the adblock FFI boundary panic-safe and ownership-correct
  What to do / Must NOT do: Re-verify every filter-store signature, transfer annotation, and boxed-filter ref/unref pair against `/usr/include/webkitgtk-4.1/webkit/*.h` and the pinned `webkit2gtk-sys` sources, eliminate `assert!`/`expect` from `extern "C"` callback paths (`adblock.rs:185-199,222-253`), guarantee callback user-data is consumed exactly once, remove `unsafe impl Send/Sync` unless a concrete local contract proves it is needed, and keep manager detach-before-destroy ordering. Update `docs/VERIFIED-API.md` with the proof. Do not invent high-level crate APIs or move GTK objects across threads.
  Parallelization: Wave 1 | Blocked by: 1 | Blocks: 8-10
  References (executor has NO interview context - be exhaustive): `crates/mmbrowser/src/adblock.rs:23-56,62-174,178-318`; `crates/mmbrowser/src/app.rs:658-663,967-980,917-923,1050-1055`; `docs/VERIFIED-API.md:93-106`; `docs/DEPENDENCIES.md:16`; load the `programming` skill and its `rust-ub` reference.
  Acceptance criteria (agent-executable): Header grep commands and vendor-source references for every raw call are recorded. No callback path can panic or unwind across C; null/error paths return controlled state; missing rules reaches a terminal failure/disabled state instead of waiting forever; `_finish` transfer-full ownership is paired exactly once; and `is_ready()` is bounded by the lab timeout. `cargo test --all-targets` and the full adblock control/block lab pass. Stable-only/no-Miri/no-Valgrind limitations are recorded; if nightly tooling becomes available, run sanitizer proof, otherwise rely on header proof plus real GTK lab.
  QA scenarios (name the exact tool + invocation): Happy: start `python3 scripts/serve_adblock_lab.py <ephemeral-port>`, generate an isolated rules file, then run `MM_RULES=<rules> XDG_CONFIG_HOME=<cfg> XDG_DATA_HOME=<data> cargo run --release -- --tabs 3 --url http://127.0.0.1:<port>/t1.html --url2 http://127.0.0.1:<port>/t2.html --lab-adblock 1`; repeat with `MM_LAB_BLOCK=none`; expect blocked/control PASS lines. Failure: missing rules JSON, filter-store error, and early view destroy must exit without abort, dangling-manager access, or indefinite wait. Evidence `.omo/evidence/full-repo-readiness-audit/task-6-full-repo-readiness-audit.txt`.
  Commit: Y | `fix(adblock): harden filter FFI lifecycle`

- [ ] 7. Split oversized production modules without changing behavior
  What to do / Must NOT do: After Tasks 2-6 are green, extract cohesive responsibilities from the 1,438-line `app.rs` into the documented `tabs`, `snapshot`, and `capture` modules, and extract `main.rs` lab-driver code into a focused `labs` module if it remains over the production LOC ceiling. Preserve public behavior, API verification comments, signal ordering, and GTK main-thread ownership. Remove dead clones and stale comments only when behavior is locked. Do not introduce speculative abstractions or dependencies.
  Parallelization: Wave 2 | Blocked by: 2-6 | Blocks: 9-11
  References (executor has NO interview context - be exhaustive): `crates/mmbrowser/src/app.rs:1-1438`; `docs/IMPLEMENTATION.md:133-155`; `docs/VERIFIED-API.md:49-78`; load the `refactor` and `programming` skills; `AGENTS.md:73-78`.
  Acceptance criteria (agent-executable): Each changed production module has one responsibility. Measure production LOC with `awk '/^#[[]cfg(test)[]]/{exit} NF && $0 !~ /^[[:space:]]*(\/\/|#)/ {n++} END{print n}' <file>`; every changed production module, including `app.rs`, `main.rs`, and each extracted module, is at or below 250, with no exception loophole. Existing `store.rs`/`config.rs`/`scheduler.rs` test blocks are excluded by this metric and their production sections remain unchanged unless a cited bug requires them. All `Rc<Self>` receiver call sites and `pub(crate)` visibility changes compile, and `cargo fmt --check`, `cargo test --all-targets`, and `cargo clippy --all-targets --all-features -- -D warnings` remain green after each extraction checkpoint. No WebKit/GTK API is newly used without a verified-api entry.
  QA scenarios (name the exact tool + invocation): Happy: run the full unit suite after every extraction checkpoint and compare Todo 9's keys, URL bar, resume, crash, and adblock commands. Failure: force the extracted capture helper timeout fixture and verify the same controlled fallback; abort if any existing behavior changes without a cited requirement. Evidence `.omo/evidence/full-repo-readiness-audit/task-7-full-repo-readiness-audit.txt`.
  Commit: Y | `refactor(app): separate browser lifecycle modules`

- [ ] 8. Add deterministic CLI/script acceptance infrastructure
  What to do / Must NOT do: Add truthful `--help`/usage output for `--max-live`, `--suspend-after`, `--tabs`, `--url`, `--url2`, `--run-for`, `--tab-list`, `--lab-keys`, `--lab-urlbar`, `--lab-resume`, and `--lab-adblock`; add `--url3` for the third adblock fixture page; add deterministic `--lab-10tab` and `--lab-close-middle` drivers; add `scripts/verify.sh` with per-step exit statuses/evidence paths; add stdlib `unittest` coverage for `easylist_convert.py`; and add a local fixture server with long-page, download, and adblock endpoints. Keep labs isolated with ephemeral XDG roots/ports; do not hardcode `DISPLAY=:1` or fixed shared temp paths.
  Parallelization: Wave 2 | Blocked by: 2-6 | Blocks: 9-10
  References (executor has NO interview context - be exhaustive): `crates/mmbrowser/src/main.rs:16-331`; `scripts/mem_probe.sh:1-14`; `scripts/ab_mem_42.sh:1-42`; `scripts/fetch-filters.sh:1-30`; `scripts/easylist_convert.py:1-131`; `scripts/serve_adblock_lab.py:1-64`; `docs/ROADMAP.md:211-224`.
  Acceptance criteria (agent-executable): `mmbrowser --help` exits 0 and documents the enumerated flags; `python3 -m unittest discover -s scripts -p 'test_easylist_convert.py'` covers comments, blocks, exceptions, unsupported options, malformed rules, and JSON validity; `bash -n scripts/*.sh`, `python3 -m py_compile scripts/*.py`, and `scripts/verify.sh` static gates pass. Fix `scripts/ab_mem_42.sh:16` to `suspend_after_secs = 90`; no helper assumes `DISPLAY=:1`, fixed port 8099, or shared XDG state. Add `__pycache__/` to `.gitignore`.
  QA scenarios (name the exact tool + invocation): Happy: run the wrapper from repo root and from `crates/mmbrowser/`; it emits per-step exit statuses and writes evidence. Failure: invoke an unknown flag, occupied/ephemeral port, missing filter input, and no display; each returns a useful controlled message and nonzero status without corrupting the user's profile. Evidence `.omo/evidence/full-repo-readiness-audit/task-8-full-repo-readiness-audit.txt`.
  Commit: Y | `test(labs): make acceptance checks reproducible`

- [ ] 9. Execute the complete GTK/WebKit behavior matrix
  What to do / Must NOT do: Run release and debug binaries against isolated local fixtures and the existing labs: startup restore with zero network, new/close/middle tab mapping, keyboard/toolbar, URL bar/history, suspend/resume/scroll/fragment, zoom persistence, download success/failure, crash isolation, adblock block/control, invalid config, and SIGKILL recovery. Inherit the available `DISPLAY`/`WAYLAND_DISPLAY`; never hardcode `:1`. Use external terminal process control only; `kill` is harness-only, never application code.
  Parallelization: Wave 3 | Blocked by: 2-8 | Blocks: 10-11
  References (executor has NO interview context - be exhaustive): `docs/ROADMAP.md:35-151,154-190`; `docs/IMPLEMENTATION.md:26-131`; `crates/mmbrowser/src/main.rs:101-321`; `crates/mmbrowser/src/bin/spike.rs:103-195`; `scripts/serve_adblock_lab.py`.
  Acceptance criteria (agent-executable): Every applicable lab prints PASS and exits 0; startup restore proves no WebKit process/network request before a user-equivalent focus action; crash test proves UI and unaffected tabs survive; SIGKILL loop preserves all URLs; download/error/config failure paths do not panic. Store raw stderr/stdout, process counts, DB queries, snapshot listings, and exit codes.
  QA scenarios (name the exact tool + invocation): Happy: run `cargo run --release -- --tabs 1 --url http://127.0.0.1:<port>/ --lab-keys 1`, `cargo run --release -- --tabs 1 --url http://127.0.0.1:<port>/ --lab-urlbar 1`, `cargo run --release -- --tabs 2 --url http://127.0.0.1:<port>/long.html --url2 about:blank --suspend-after 3 --lab-resume 1`, and `cargo run --release -- --tabs 3 --url http://127.0.0.1:<port>/t1.html --url2 http://127.0.0.1:<port>/t2.html --url3 http://127.0.0.1:<port>/t3.html --lab-adblock 1`; run `MM_LAB_BLOCK=none` as control. Run `cargo run --release --bin spike -- --tabs 3 --url http://127.0.0.1:<port>/long.html` with an isolated snapshot path if supported. Failure: externally kill one WebKit process, remove a snapshot before restore, provide malformed TOML, serve a traversal download name, and SIGKILL during suspend; each must produce the documented fallback rather than UI-process death. Evidence `.omo/evidence/full-repo-readiness-audit/task-9-full-repo-readiness-audit.txt`.
  Commit: Y | `test(runtime): verify browser behavior matrix`

- [ ] 10. Prove the D0 memory and process-budget target with raw measurements
  What to do / Must NOT do: Add or use a repeatable 10-tab/5-live harness with explicit `--max-live 5`, make `mem_probe.sh` accept a launched root PID and report only that process tree's RSS plus PSS/process evidence, and run the same controlled workload long enough to satisfy the documented 30-minute gate. Do not substitute estimates, a single short sample, global unrelated processes, or historical numbers.
  Parallelization: Wave 3 | Blocked by: 2, 8, 9 | Blocks: 11
  References (executor has NO interview context - be exhaustive): `docs/DECISIONS.md:48-51`; `docs/ROADMAP.md:72-97`; `docs/VERIFIED-API.md:79-90`; `scripts/mem_probe.sh:1-14`; `crates/mmbrowser/src/procstat.rs:22-65`; `crates/mmbrowser/src/main.rs:115-145`.
  Acceptance criteria (agent-executable): In a fresh isolated profile, run `cargo run --release -- --tabs 10 --max-live 5 --url http://127.0.0.1:<port>/long.html --url2 http://127.0.0.1:<port>/long2.html --run-for 1800`, sample the launched PID tree exactly 60 times with `for i in $(seq 1 60); do date --iso-8601=seconds; scripts/mem_probe.sh --root-pid <pid>; sleep 30; done`, and save raw samples. Every sample satisfies `TOTAL RSS <= 500 MB` and process count is consistent with five live WebViews; report PSS beside RSS. If any sample fails, mark D0 NOT MET and retain evidence instead of weakening the threshold. Run the spike regression against the local fixture before/after and record real numbers.
  QA scenarios (name the exact tool + invocation): Happy: release binary plus scoped `scripts/mem_probe.sh --root-pid <pid>` under the inherited display produces a timestamped series and final `LAB-PASS`. Failure: force `--max-live 1`, slow/local pages, and a missing `/proc` field; the harness must report controlled nonzero/unknown measurements, never fabricate zero memory or claim success. Report separate `D0 RSS` and `PSS` verdicts; never silently replace the literal RSS gate with PSS. Evidence `.omo/evidence/full-repo-readiness-audit/task-10-full-repo-readiness-audit.txt`.
  Commit: Y | `test(perf): prove tab memory budget`

- [ ] 11. Reconcile documentation and deliver a truthful local operator path
  What to do / Must NOT do: Update README quick start, prerequisites, build/run commands, XDG/profile isolation, adblock setup, lab commands, known limitations, current phase/status, ROADMAP checkboxes, CHANGELOG entries, IMPLEMENTATION file layout, VERIFIED-API toolchain facts, and dependency notes. Explicitly flip Phase 4.3-4.6 checkboxes only when Todo 9 evidence exists; map every changed checkbox to an evidence filename. Correct README's Phase 0-1 status and VERIFIED-API's obsolete Rust-not-installed claim. Keep commit messages English and UI/comments free of emoji; do not claim distro packaging or D0 success without Todo 10 evidence.
  Parallelization: Wave 3 | Blocked by: 1-10 | Blocks: F1-F4
  References (executor has NO interview context - be exhaustive): `README.md:1-16`; `AGENTS.md:18-45,73-78`; `docs/ROADMAP.md:1-224`; `docs/CHANGELOG.md:1-140`; `docs/IMPLEMENTATION.md:133-165`; `docs/VERIFIED-API.md:31-127`; `docs/DEPENDENCIES.md:1-27`; `docs/DECISIONS.md:1-51`.
  Acceptance criteria (agent-executable): A fresh operator can follow README commands from repo root, build from the documented crate directory, launch a local fixture page, find all required system packages/tools, and reproduce the verification wrapper. Every roadmap checkbox matches an actual passing evidence artifact; changelog entries cite measured output; stale nonexistent module/toolchain claims are removed; `git diff --check` passes.
  QA scenarios (name the exact tool + invocation): Happy: run the documented quick start in a temporary XDG profile and run the documented smoke/lab command; compare each command with its recorded evidence. Failure: run the docs audit script/grep for stale paths, missing commands, forbidden features, and unsupported API names; any mismatch fails the task. Evidence `.omo/evidence/full-repo-readiness-audit/task-11-full-repo-readiness-audit.txt`.
  Commit: Y | `docs(release): document ready-to-use workflow`

## Final verification wave
> Runs in parallel after ALL todos. ALL must APPROVE. Surface results and wait for the user's explicit okay before declaring complete.
- [ ] F1. Plan compliance audit: inspect every changed path and every Task 1-11 acceptance artifact; rerun `git diff --check`, the Rust gates, script syntax checks, and the structural row grammar `^- \[ \] ([0-9]+|F[0-9]+)\. .+$` in the intended sections. Approve only if no todo is skipped and no historical/unverified output is used. Evidence `.omo/evidence/full-repo-readiness-audit/final-F1-plan-compliance.txt`.
- [ ] F2. Code quality and safety review: run clippy with warnings denied, inspect unsafe/FFI changes against verified headers, run the defined pure-LOC awk command, check no new dependency or >250 pure-LOC module slipped through, and confirm every behavior fix has a regression test. Record stable-only/no-Miri/no-Valgrind limitations as evidence, not as a hidden skip. Approve only with clean diagnostics. Evidence `.omo/evidence/full-repo-readiness-audit/final-F2-code-quality.txt`.
- [ ] F3. Agent-executed end-to-end QA: launch the release binary under an isolated profile, run the exact Todo 9 commands, restore after SIGKILL, and execute the Todo 10 measurement artifact. Approve only when all required user-visible scenarios pass and raw output exists; no human visual confirmation. Evidence `.omo/evidence/full-repo-readiness-audit/final-F3-real-qa.txt`.
- [ ] F4. Scope fidelity audit: compare `git status --porcelain` plus the explicit baseline allowlist and dependency changes against Scope IN/OUT, verify no reset/clean/foreign path/forbidden feature, and verify README/ROADMAP/CHANGELOG/IMPLEMENTATION/VERIFIED-API are truthful. Evidence `.omo/evidence/full-repo-readiness-audit/final-F4-scope.txt`.

## Commit strategy
Use English conventional commits. First capture the dirty baseline, then commit the known in-scope dirty 4.3-4.6 work plus the compile/format repair as the explicit baseline checkpoint; afterward commit runtime invariants, state/cleanup, security/FFI, refactor, labs/performance, and docs separately. Never commit with a failing Rust gate or hide unknown dirty files. For scheduler-touching commits, satisfy `AGENTS.md:43-44` with the real scoped RSS/PSS artifact from Todo 10; Todo 2's commit body explicitly cross-references the deferred measurement artifact rather than fabricating a runtime number before the harness exists. No force-push, reset, clean, or dependency upgrade.

## Success criteria
The browser builds and launches from the documented command; all Rust/script gates pass; all regression and GTK/WebKit labs pass; tab/scheduler/persistence/security/FFI invariants are covered; D0 has raw 10-tab/5-live/30-minute evidence or is explicitly reported NOT MET; docs match source; final F1-F4 all approve; no scope violation exists.
