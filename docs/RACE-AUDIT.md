# RACE-AUDIT — async / lifecycle concurrency review (Phase 7.6)

Scope: every `async fn` and `spawn_local` in `lifecycle.rs`, `navigation.rs`,
`split.rs`, `urlbar.rs`, `tabs.rs`, `capture.rs`, `snapshot.rs`, `signals.rs`.
All GTK/WebKit state is owned by the main context (single-threaded); the races
here are *interleavings at `await` points*, not data races. Method: enumerate
each spawn site, mark what it holds across an `await`, then fix and test.

Verification: `--lab-close-suspend` (deterministic), `--lab-stress` (30 tabs,
200 randomized ops, deterministic LCG), scheduler unit tests, and the full
`scripts/run_task9_matrix.sh`.

## Spawn sites inventory

| Site | Holds across await | Hazard |
|---|---|---|
| `lifecycle::tick` → one `suspend()` per `Cmd` | tab id, `Rc<BrowserApp>` | command can be stale by the time it runs; two commands for the same id |
| `lifecycle::suspend` | `WebView` clone + tab id | tab can be closed/focused/pinned during the 2s+1s+2s captures |
| `lifecycle::resume` (call from `switch_page`, split, urlbar) | none (body has no `.await`) | deferred call after close → entry state check rejects |
| `open_tab`/`resume` admission evictions → `suspend()` | as tick | same as tick |
| `tick` media probe | `WebView` clone, `Rc<Cell<bool>>` | view can be destroyed before the eval finishes |
| `split::enter` → `resume()` | none | tab can be closed before the resume runs |
| `urlbar::navigate_focused` → `resume()` | none | same |

## Findings

### F1 — close during suspend: panic + double destroy (FIXED)
`suspend()` awaited scroll/form/snapshot captures, then did
`app.tabs.borrow().get(&id).unwrap()`. `close_tab()` removes the map entry and
destroys the view; a close inside the capture window therefore panicked in the
UI process (and the later `view.destroy()` was a second destroy).
Fix: RAII `SuspendGuard` (in-flight entry always released), `still_present()`
re-check after **every** await, `let-else` instead of `unwrap`, and
`close_tab()` uses `cancel_suspend()`.
Test: `--lab-close-suspend` (busy page blocks the JS thread, so the suspend is
provably in `Suspending` when the lab closes the tab).

### F2 — stale in-flight token (FIXED)
SQLite `INTEGER PRIMARY KEY` can reuse a deleted rowid. A suspend future that
outlived its tab could wake up and call `finish_suspend(id)`, clearing the entry
of a **new** suspend for the reused id (duplicate suspend possible).
Fix: `InFlightGuard` stores `id -> SuspendToken`; `finish_suspend(id, token)`
only removes its own token. Test: `stale_token_does_not_clear_new_suspend`.

### F3 — decide→execute staleness (FIXED)
`decide()`/`decide_admission()` run on a snapshot; the user can focus, pin, start
media, or close the tab before the spawned `suspend()` executes — and can focus
it again while the captures are running.
Fix: `suspendable_view()` re-checks state/keep-alive/media/focus at execution
time; `suspend_still_wanted()` re-checks I2/I3/I4 at the commit point (the last
await) and restores the previous state if the user came back.
Test: stress lab churns focus/pin/split while the tick suspends.

### F4 — orphan snapshot PNG (FIXED)
`write_png()` ran before the DB write; a row that vanished in between left a
stray `snapshots/<id>.png`.
Fix: write only after the final presence/focus check, and unlink it if
`mark_suspended` fails. `close_tab()` still unlinks the row's snapshot.

### F5 — close during Loading / deferred resume (AUDITED, no change)
`resume()` has no `.await` in its body, so it cannot be interleaved; its entry
check (`state == Sus`) rejects a closed tab. Load/finish handlers use
`get_mut(&id)` and are no-ops after close. `close_tab()` destroys the view and
cancels any in-flight suspend.

### F6 — split reparenting during suspend (AUDITED, covered)
`split::enter` only accepts `Live | Sus` (refuses Suspending/Loading).
`split::exit`/`close` re-append the stack; if the pane becomes focused the
commit check F3 aborts the suspend. The stress lab toggles split while the tick
runs.

### F7 — RefCell borrow across await (AUDITED, none left)
Reviewed all borrows in the suspend/resume/tick paths: each `borrow()` is scoped
to a statement/block and dropped before the next `.await`. The stress lab would
panic on a double borrow; it stays clean.

### F8 — media probe after view destruction (ACCEPTED)
The probe future holds a `WebView` clone; GObject refcounting keeps the object
alive, WebKit cancels the JS evaluation on destroy, and errors map to `false`.
The `media_playing` cell it writes belongs to the tab and is harmless if the tab
is gone.

## Duplicate suspend commands are expected

The tick and admission can both propose the same tab in one pass. That is not a
bug: `try_start_suspend` rejects the second command (`[suspend] tab N already
in-flight suspending`) and the state stays consistent. The stress lab produces
this regularly by design.

## How to re-run

```bash
python3 scripts/fixture_server.py 0      # keep the printed port
BIN=crates/mmbrowser/target/release/mmbrowser
$BIN --tabs 2 --url http://127.0.0.1:PORT/busy.html --url2 about:home \
     --suspend-after 1 --lab-close-suspend
$BIN --tabs 30 --suspend-after 1 --url http://127.0.0.1:PORT/ --lab-stress
./scripts/run_task9_matrix.sh            # 14/14 including both labs
```
