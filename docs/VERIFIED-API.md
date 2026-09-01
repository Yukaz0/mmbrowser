# VERIFIED-API — header facts, grep-proven on this machine (2026-09-01)

Source of truth: `/usr/include/webkitgtk-4.1/` from **webkit2gtk-4.1 2.52.6-1**
(CachyOS). Every agent MUST trust this file over its own memory. Re-verify
with the given commands if system packages were upgraded.

## APIs that EXIST (safe to use)

| API | Location (line) | Purpose in our app |
|---|---|---|
| `webkit_web_view_new()` | webkit/WebKitWebView.h:331 | create view |
| `webkit_web_view_new_with_context()` | webkit/WebKitWebView.h:337 | create view with our WebContext |
| `webkit_web_view_load_uri()` | webkit/WebKitWebView.h:365 | navigate / resume reload |
| `webkit_web_view_get_snapshot()` + `_finish()` | webkit/WebKitWebView.h:617,624 | async snapshot → cairo surface, for thumbnail + resume illusion |
| `WebKitSnapshotOptions` = NONE / INCLUDE_SELECTION_HIGHLIGHTING / TRANSPARENT_BACKGROUND | webkit/WebKitWebView.h:169-183 | snapshot flags |
| `webkit_web_view_run_javascript()` + `_finish()` | webkit/WebKitWebView.h:529,535 | read/write `window.scrollY`, form values |
| `webkit_web_context_set_process_model()` | webkit/WebKitWebContext.h:315 | choose process model at startup |
| `WEBKIT_PROCESS_MODEL_MULTIPLE_SECONDARY_PROCESSES` | webkit/WebKitWebContext.h:111 | one web process per view (crash isolation) |
| `WebKitUserContentManager`, `WebKitUserContentFilterStore` | webkit/WebKitUserContentManager.h, WebKitUserContentFilterStore.h | CSS/JS injection + adblock filters (no extension process!) |

## APIs that DO NOT EXIST (hallucination traps — never call these)

| Fake API | Reality |
|---|---|
| `webkit_web_view_suspend()` / `webkit_web_view_resume()` | **absent** — grep over all `webkit/*.h` returns nothing. Suspend = destroy the view. |
| `webkit_web_view_freeze()` / `thaw()` | absent |
| `WebKitNetworkSession` (6.0-only API) | header not present in 4.1 |
| `WEBKIT_WEB_PROCESS_TERMINATION_*` enums | not present in 4.1 headers |
| `WEBKIT_PROCESS_MODEL_SHARED_SECONDARY_PROCESS` | EXISTS but **deprecated since 2.26** (header line 92). Do not use. |

## System facts (verified same day)

- gtk+-3.0 dev: **3.24.52** present. gtk4 dev: **absent**. webkitgtk-6.0: **absent**.
- libsoup-3.0: 3.6.6 present (4.1 API uses soup3).
- zram0: 15.3G zstd active, swappiness=150. 16G swapfile idle.
- Rust toolchain: **not installed** (rustc/cargo/rustup absent). Install pending owner consent.
- Crate versions on crates.io at verify time: webkit2gtk 2.0.2, gtk 0.18.2,
  rusqlite 0.40.2, wry 0.56.1, tao 0.37.0, gtk4 0.11.4.

## Consequences for architecture (read IMPLEMENTATION.md §Suspend)

Because there is no suspend API, our memory model is:
**live tab = WebKitWebView widget alive; suspended tab = widget destroyed,
state (URL/scroll/snapshot) persisted.** WebKitGTK's web process exits when
its last view is destroyed (MULTIPLE_SECONDARY_PROCESSES), which is how RAM
actually returns to the OS — verified behavior to re-confirm in Phase 1
spike (ROADMAP task 1.4).
