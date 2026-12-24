# DEPENDENCIES — allowlist. Adding a crate requires a row here + reason.

## Rust crates (pinned at verify time 2026-09-01, versions from crates.io)

| Crate | Version | Why | Rejected alternative |
|---|---|---|---|
| gtk | 0.18 | GTK3 bindings; system has 3.24.52 | gtk4 0.11 — no dev headers installed (D2) |
| webkit2gtk | 2.0 | Engine bindings ↔ webkit2gtk-4.1 2.52 | wry 0.56 — hides process/view lifecycle we own |
| rusqlite | 0.40 (feature bundled) | tab/history store | json files — corruption risk |
| dirs | 6 | XDG paths | manual env parsing |
| toml + serde | 0.9 / 1 | config | — |
| serde_json | 1 (Windows build only) | read the bookmarks file of Brave, Chrome and Edge | own JSON parser — strings and escapes are easy to get wrong |
| NSIS (build tool) | 3 | `mmbrowser-setup.exe`, built on Linux | WiX/MSI — needs Windows; own installer — more code |
| tao | 0.38 (Windows build only, D14) | window and event loop | winit — wry is tested against tao |
| wry | 0.58 (Windows build only, D14) | WebView2 host; the process and view life we need is exposed there | raw webview2-com — much more unsafe code |
| webview2-com, windows | 0.39 / 0.62 (Windows build only, D14) | events wry does not pass on (address, audio, full screen, engine failure, shortcuts), memory, message box; same versions as wry uses | — |
| adblock | 0.14 (Windows build only, D19; MPL-2.0) | Brave's filter engine: reads EasyList and uBlock rules with paths, types and exceptions | own matcher — it only knew whole hosts; WebView2 has no content blocker of its own |
| thiserror | 2 | error plumbing | anyhow — library-style error needed in store/scheduler |
| cairo-rs | 0.18 (feature png) | snapshot Surface -> PNG file (Phase 1 spike 1.5); version MUST equal gtk 0.18's transitive cairo (0.18.5) so cargo unifies to one crate | write own FFI to cairo_surface_write_to_png — pointless |
| javascriptcore-rs | 1.1 (alias `javascriptcore`) | read the value returned by `evaluate_javascript`/`run_javascript` (Phase 2.3 scroll capture via `window.scrollY`). BOTH async callbacks hand back a `javascriptcore::Value`; `to_double`/`to_str` are `ValueExt` trait methods, unreachable without the crate. Already a transitive dep of webkit2gtk 2.0.2 (unified to 1.1.2) so adds no new compiled code. | "use run_javascript strings instead" (old DEPENDENCIES line) — WRONG: run_javascript also returns javascriptcore::ValueRef (javascript_result.rs:41), so it needs the crate too. |
| futures-util | 0.3 | `FutureExt::timeout()` to bound the per-capture 2s timeout in the suspend path (IMPLEMENTATION.md §3: timeout capture, never leak a process). `glib::timeout_future` only sleeps — it cannot race a future. Already a transitive dep of glib/gio (unified to 0.3.34) so no new compiled code. | `tokio::time::timeout` — tokio on a GTK main loop is a known footgun (D). |
| gio | 0.18 | GFile for `webkit_user_content_filter_store_save_from_file` (task 4.2 adblock) + `GAsyncReadyCallback`/`GAsyncResult` types for the filter-store FFI. Already a transitive dep of webkit2gtk 2.0.2 (unified 0.18.x), so adds no new compiled code. | raw libc file read + GBytes path — duplicates what gio already links |

## System packages (already present — do NOT reinstall/upgrade casually)

- webkit2gtk-4.1 2.52.6-1, gtk3 3.24.52, libsoup-3.0 3.6.6
- (installed by Phase 0 with owner consent: rustup stable minimal)

## Deliberately absent

- any async runtime (tokio etc.) — glib main loop is the runtime; adding
  tokio to a GTK app is a known footgun (thread-safety violations).
- chromium/CEF — 300MB+ baseline, defeats D0.
