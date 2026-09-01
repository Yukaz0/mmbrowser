# DEPENDENCIES — allowlist. Adding a crate requires a row here + reason.

## Rust crates (pinned at verify time 2026-09-01, versions from crates.io)

| Crate | Version | Why | Rejected alternative |
|---|---|---|---|
| gtk | 0.18 | GTK3 bindings; system has 3.24.52 | gtk4 0.11 — no dev headers installed (D2) |
| webkit2gtk | 2.0 | Engine bindings ↔ webkit2gtk-4.1 2.52 | wry 0.56 — hides process/view lifecycle we own |
| rusqlite | 0.40 (feature bundled) | tab/history store | json files — corruption risk |
| dirs | 6 | XDG paths | manual env parsing |
| toml + serde | 0.9 / 1 | config | — |
| thiserror | 2 | error plumbing | anyhow — library-style error needed in store/scheduler |
| cairo-rs | 0.18 (feature png) | snapshot Surface -> PNG file (Phase 1 spike 1.5); version MUST equal gtk 0.18's transitive cairo (0.18.5) so cargo unifies to one crate | write own FFI to cairo_surface_write_to_png — pointless |

## System packages (already present — do NOT reinstall/upgrade casually)

- webkit2gtk-4.1 2.52.6-1, gtk3 3.24.52, libsoup-3.0 3.6.6
- (installed by Phase 0 with owner consent: rustup stable minimal)

## Deliberately absent

- JavaScriptCore crate (use run_javascript strings instead)
- any async runtime (tokio etc.) — glib main loop is the runtime; adding
  tokio to a GTK app is a known footgun (thread-safety violations).
- chromium/CEF — 300MB+ baseline, defeats D0.
