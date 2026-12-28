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
| `webkit_web_context_set_process_model()` | webkit/WebKitWebContext.h:315 | **DEPRECATED since 2.40 — do not call.** One web process per WebView is the default behavior in 2.52; the API exists but is dead weight (crate marks it `deprecated` under feature v2_40, auto/web_context.rs:638). |
| `WEBKIT_PROCESS_MODEL_MULTIPLE_SECONDARY_PROCESSES` | webkit/WebKitWebContext.h:111 | default behavior now; enum kept for compat |
| `WebKitUserContentManager`, `WebKitUserContentFilterStore` | webkit/WebKitUserContentManager.h, WebKitUserContentFilterStore.h | CSS/JS injection + adblock filters (no extension process!) |
| `webkit_web_view_get_settings()` + `WebKitSettings` | webkit/WebKitWebView.h:467, webkit/WebKitSettings.h | configure media, user-agent, hardware acceleration |
| `WebKitWebView::decide-policy` + `WebKitNavigationPolicyDecision` | webkit/WebKitWebView.h:270, webkit/WebKitNavigationPolicyDecision.h | intercept target=_blank, new windows, intents, external schemes |
| `WebKitWebView::create` | webkit/WebKitWebView.h:260 | handle window.open/new window popup requests safely |
| `WebKitNetworkError` / `WebKitPolicyError` | webkit/WebKitError.h:45,73 | handle Cancelled (302), PolicyChange (102), CannotShowUri (101) |
| `webkit_web_view_is_playing_audio()` | webkit/WebKitWebView.h:399 | detect active audio output in view |
| `WebKitWebView::notify::is-playing-audio` (`connect_is_playing_audio_notify`) | webkit2gtk-2.0 auto/web_view.rs | signal callback on audio start/stop |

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
- Rust toolchain: **installed** — cargo/rustc 1.98.0, stable toolchain via rustup
  (installed 2026-09-01 with owner consent, see ROADMAP 0.1). This supersedes the
  earlier "not installed" note. Verification gates run on stable only; no nightly
  toolchain is required, so Miri is not part of the acceptance path.
- Crate versions on crates.io at verify time: webkit2gtk 2.0.2, gtk 0.18.2,
  rusqlite 0.40.2, wry 0.56.1, tao 0.37.0, gtk4 0.11.4.

## Consequences for architecture (read IMPLEMENTATION.md §Suspend)

Because there is no suspend API, our memory model is:
**live tab = WebKitWebView widget alive; suspended tab = widget destroyed,
state (URL/scroll/snapshot) persisted.** WebKitGTK's web process exits when
its last view is destroyed (MULTIPLE_SECONDARY_PROCESSES), which is how RAM
actually returns to the OS — verified behavior to re-confirm in Phase 1
spike (ROADMAP task 1.4).

## Rust crate API facts (verified by compiling, 2026-09-01)

Proven against the vendored sources in `~/.cargo/registry` + a real
`cargo build` (link-check binary printed `link-ok: gtk 3.24.52`):

| Fact | Location | Trap it avoids |
|---|---|---|
| `webkit2gtk` 2.0 has NO `prelude` module; traits re-exported at crate root: `use webkit2gtk::{WebContextExt, WebViewExt};` | webkit2gtk-2.0.2/src/lib.rs:39 | `use webkit2gtk::prelude::*` = E0603/E0432 |
| `auto` module is private — never write `webkit2gtk::auto::traits::` | lib.rs | E0603 |
| `WebView::with_context(&ctx)` exists; `WebView::builder().context()` does NOT satisfy trait bounds | auto/web_view.rs:76 | builder pattern from webkitgtk-6.0 tutorials |
| gtk 0.18 version fns are `gtk::major_version()` etc., NOT `get_major_version()` | gtk-0.18.2/src/auto/functions.rs:336 | gtk4-style names |
| gtk crate feature is `v3_24` (no `v3_22`) | gtk-0.18.2/Cargo.toml | resolver error at first build |
| webkit2gtk 2.0.2 depends on `gtk ^0.18.0` — compatible pin, no duplicate gtk | its Cargo.toml | two-gtk-versions link disaster |
| snapshot method is `view.snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE, None::<&gio::Cancellable>, cb)` — NOT `get_snapshot`; `gio`/`glib` reachable via `webkit2gtk::{gio, glib}` re-exports | auto/web_view.rs:1125, lib.rs:8-9 | C-name from header; missing-crate import error |
| cairo `Surface::write_to_png(&self, &mut W)` gated behind cairo-rs feature `png`; cairo-rs 0.18.5 unifies with gtk's transitive dep (verified `cargo tree -i cairo-rs`) | cairo-rs-0.18.5/src/surface_png.rs:117-125 | E0599 "no method write_to_png" |
| `gtk::ApplicationWindow::new` requires a real app (`new::<&Application>`); standalone spike uses `gtk::Window::new(Toplevel)` | gtk-0.18.2/src/application_window.rs:12 | E0308 with None |
| `view.evaluate_javascript_future(script, world_name, source_uri)` -> `Future<Output = Result<javascriptcore::Value, glib::Error>>` (3 args, NOT 5 like the C fn); `view.snapshot_future(region, options)` -> `Future<Result<cairo::Surface, Error>>`; both resolve to Result, so racing them with `glib::timeout_future` yields `Option<Result<..>>` — fold with `res?.ok()?` | webkit2gtk-2.0.2/src/auto/web_view.rs:849,1175 | E0599 `flatten`/`to_str` on Result (hit in 2.3) |
| `connect_load_changed(|view, LoadEvent|)` — restore scroll on `LoadEvent::Finished`, NOT `Committed`: at COMMITTED a big cold page is still growing, `scrollTo(1500)` clamps to current height (measured 577 on Wikipedia); FINISHED = subresources in, full height. `LoadEvent` variants: Started/Redirected/Committed/Finished | webkit2gtk-2.0.2/src/auto/enums.rs:1851 | 2.4 regression on cold cache |
| `glib::idle_add_local_once(f)` (glib 0.18) — one-shot post-startup hook; `glib::Idle::new_local` does NOT exist (E0433) | compile-proven | E0433 |
| gtk 0.18 EntryCompletion: `new()`, `set_model(&ListStore)`, `set_text_column(0)`, `set_minimum_key_length(1)`, `set_popup_completion(true)` (case-insensitive substring match on the text column); `connect_match_selected(|c, model, iter| -> glib::Propagation)`; `Entry::completion()` getter — must build BEFORE connect_signals reads it | gtk-0.18.2/src/auto/entry_completion.rs:26,352,392,503; entry.rs:978 | panic in connect_signals (hit in 3.3) |
| gtk 0.18 ListStore: auto `new(n_columns, ...)` is commented out — use `ListStore::new(&[glib::Type::STRING])` (manual impl) + `insert_with_values(None, &[(0u32, &val)])` (also manual, src/list_store.rs:36); read back via `TreeModel::value(iter, col).get::<String>()` | gtk-0.18.2/src/list_store.rs:14,36; auto/tree_model.rs:173 | E0599 on auto ctor |
| gtk 0.18 Overlay: `add(&child)` for main layer, `add_overlay(&w)` to float; `set_no_show_all(true)` keeps `show_all()` from revealing the overlay | gtk-0.18.2/src/auto/overlay.rs:285; widget.rs:1613 | — |
| gdk 0.18 key constants live in gdk (re-exported as `gtk::gdk::keys::constants::{w,t,l,Return,Escape}`) — e.g. `l` is gdk-0.18.2/src/keys.rs:954, NOT in gtk crate | gdk-0.18.2/src/keys.rs:954,133,141 | — |
| `view.connect_web_process_terminated(\|v, WebProcessTerminationReason\|)` fires per-view on renderer death (reason `Crashed` for kill -9); `load_html(content, base_uri)` repaints the dead view in place | web_view.rs:2853,1394; enums.rs:4360 | — |
| `WidgetExtManual::destroy` is `unsafe` in gtk 0.18 | compile-proven | E0133 |
| gtk 0.18 `NotebookExtManual` (in prelude): `n_pages() -> u32`, `current_page() -> Option<u32>`, `set_current_page(Option<u32>)` — the auto trait has NO page getters | gtk-0.18.2/src/notebook.rs:54,67,208 | E0599 "no method n_pages" |
| `gdk::test_simulate_key(&gdk::Window, x, y, keyval: u32, mods, EventType::KeyPress) -> bool` (gdk_test_simulate_key). `gdk::Event::new` CANNOT build key events — no keyval setter | gdk-0.18.2/src/auto/functions.rs:428; event.rs:313+ only screen/device setters | keyboard lab that tries Event::new fails |
| gdk digits are `keys::constants::_1.._9` (NOT Key_1); `Tab` and lowercase letters exist; `Key` derefs to u32 via `*key` | gdk-0.18.2/src/keys.rs:842-851,127,11 | wrong const names |
| `WidgetExt::window() -> Option<gdk::Window>` (needs a realized window) | gtk-0.18.2/src/auto/widget.rs:1100 | — |
| `gtk::MenuButton::new()` and `MenuButtonExt::set_popover()` exist; `set_popup()` also exists for a menu widget | gtk-0.18.2/src/auto/menu_button.rs:25,491,501 | GTK3 burger popover wiring |
| `gtk::FileChooserWidget::new(FileChooserAction::Save)` exists; use it inside `Dialog::with_buttons()` because the generated `FileChooserDialog::new(..., ...)` varargs constructor is unavailable | gtk-0.18.2/src/auto/file_chooser_widget.rs:25-42; src/file_chooser_dialog.rs:25 | unsupported Rust constructor |
| `webkit_settings_set_auto_load_images(WebKitSettings*, gboolean)` exists; Rust binding is `SettingsExt::set_auto_load_images(bool)` | webkit/WebKitSettings.h:91-94; verified by `cargo test` | data saver image toggle |
| `open-menu-symbolic.svg` is installed in the Adwaita icon theme | /usr/share/icons/Adwaita/symbolic/actions/open-menu-symbolic.svg | burger icon availability |

## Spike result (task 1.4, 2026-09-01): destroy-view returns RAM — PASS
3 Wikipedia tabs: `web_processes=3 web_rss=701MB ui_rss=153MB` → destroy
tab 2 → `web_processes=2 web_rss=470MB ui_rss=154MB`. -231MB, process died.
Re-run as regression probe: `cargo run --bin spike -- --tabs 3` (20s, auto).

## Memory-metric + knob facts (2026-09-01, release build, controlled A/B)
| Fact | Evidence | Trap avoided |
|---|---|---|
| RSS double-counts shared libs (~150MB/process); PSS is the honest marginal-tab metric | 3-tab wiki: RSS 249/220/219 vs PSS 133/104/104 MB (smaps_rollup) | quoting 250MB/tab as real cost |
| `set_cache_model(DocumentViewer)` — NO measurable memory effect on wiki workload | 4-cell A/B, readback-confirmed applied: PSS 342 (WebBrowser) vs 343 (DocumentViewer) MB | believing doc claims of cache savings without readback |
| `WEBKIT_DISABLE_COMPOSITING_MODE=1` — NO measurable effect (earlier 7% "win" was run variance; RSS spread 640-690MB across runs) | same 4-cell A/B: RSS 639/641/641/639 | single-run comparisons |
| Marginal cost tab ke-2+: ~104MB PSS heavy page, ~66MB light page; floor (empty-ish process) ~60MB | PSS samples above | promising <60MB/tab live |
| `cache_model()` getter is `WebContextExt::cache_model` (no `get_` prefix) | auto/web_context.rs:253 | E0599 |

## UserContentFilterStore facts (grep-proven 2026-09-02, task 4.2)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebKitUserContentFilterStore` type/class/fns exist in 4.1 headers but the webkit2gtk **high-level crate 2.0.2 does NOT generate it** (no `auto/user_content_filter_store.rs`; `grep -r FilterStore` over the crate = zero) | webkit/WebKitUserContentFilterStore.h:60-122 vs webkit2gtk-2.0.2/src/auto/ | assuming `webkit2gtk::UserContentFilterStore` exists (E0433) |
| Full **FFI** IS available in webkit2gtk-sys 2.0.2, gated `v2_24`: `_new(storage_path)`, `_save(store,id,bytes,cb,ud)`, `_save_from_file(store,id,file,cancel,cb,ud)`, `_load(store,id,cancel,cb,ud)`, `_load_finish(store,res,err)->*mut WebKitUserContentFilter`, `_remove`, `_fetch_identifiers`, `_get_path` | webkit2gtk-sys-2.0.2/src/lib.rs:5404-5470 | using wrong arg order (cancellable before callback) |
| `WebKitUserContentFilter` is a **boxed type with ref/unref** (`webkit_user_content_filter_ref/unref`, `G_DEFINE_AUTOPTR_CLEANUP_FUNC`), `WEBKIT_TYPE_USER_CONTENT_FILTER` GType exists | webkit/WebKitUserContent.h:139-153; WebKitAutocleanups.h:95 | treating it as GObject / never unref |
| `webkit_user_content_manager_add_filter(manager, filter)` — plain C void, no transfer of the filter; manager does NOT own/ref it | webkit/WebKitUserContentManager.h | g_boxed_copy confusion; leak if assumed owned |
| `glib::translate::FromGlibPtrNone`/`Full` + `glib::boxed::Boxed` are the supported route to wrap raw boxed types; `ffi` and `gio` are re-exported at `webkit2gtk::{ffi, gio, glib}` | webkit2gtk-2.0.2/src/lib.rs:5-9 | E0433 `webkit2gtk::sys::` |
| `Cargo.toml` already pins `features = ["v2_40"]` → all `v2_24` FFI fns compile | crates/mmbrowser/Cargo.toml:10 | "is the feature on?" |
| save_from_file params (header order): `(store, identifier, GFile*, GCancellable*, GAsyncReadyCallback, gpointer)` | webkit/WebKitUserContentFilterStore.h:79-87 | arg transposition |
| `webkit_user_content_filter_store_fetch_identifiers_finish(store, res)` — **2 args, NO GError out-param** (returns newly-allocated strv, NULL = no identifiers) | webkit2gtk-sys-2.0.2/src/lib.rs:5460-5466 | adding `&mut GError` -> E0061 |
| Content-filter blocks are **SILENT**: a blocked subresource neither fires `WebResource::failed`/`resource-load-failed` nor surfaces `WEBKIT_POLICY_ERROR_CANNOT_SHOW_URI` (empirically established by the 4.2 lab A/B: blocked-run counter stayed 0 with zero failed signals while the asset provably never executed, control-run loaded it) | lab run 2026-09-02 (scripts/serve_adblock_lab.py + MM_LAB_BLOCK=none control) | wiring a block counter via PolicyError (dead code — verified: never fired) |
| `ignore-previous-rules` cancels only the rules **before** it in the JSON, so exceptions go last | WebKitGTK 2.54.5, run 2026-12-28: `/ads/*` with exception `/ads/ok.js`: exception first, `ok.js` never requested; exception last, requested | exceptions that silently do nothing |
| Block-detection consequence: acceptance labs must read page state (flag set by asset `onload`, via `evaluate_javascript`) instead of GTK error signals | main.rs `--lab-adblock` | verdict from signals that never fire |

## Tasks 4.3-4.6 facts (grep-proven 2026-09-02)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebViewExt::set_zoom_level(f64)` / `zoom_level() -> f64` exist (NOT feature-gated in the crate) | webkit2gtk-2.0.2/src/auto/web_view.rs:1980,1279 | assuming zoom needs raw FFI |
| `WebViewExt::go_back()` / `go_forward()` / `reload()` exist (void, no args) | web_view.rs:1284,1291,1432 | reaching for history API |
| `WebViewExt::set_background_color(&gdk::RGBA)` gated only `v2_8` (active via v2_40) | web_view.rs:1871-1878 | "is 4.1 missing it?" |
| GTK3 dark theme = `gtk::Settings::default()` (Option!) + `SettingsExt::set_gtk_application_prefer_dark_theme(true)` — property `gtk-application-prefer-dark-theme` | gtk-0.18.2/src/auto/settings.rs:28,88-96 | gtk4-style `App::set_prefer_dark` (absent in gtk3 crate) |
| `WebKitDownload` is a plain object with `DownloadExt`: `connect_decide_destination(Fn(&Self,&str)->bool)`, `set_destination(&str)`, `connect_received_data(Fn(&Self,u64))`, `connect_failed`, `connect_finished`; gated `v2_6` (active) | webkit2gtk-2.0.2/src/auto/download.rs:71-280 | inventing a decide-destination FFI |
| `download-started` is emitted on **WebContext**, not WebView: `WebViewExt::web_context() -> Option<WebContext>` then `WebContextExt::connect_download_started(Fn(&Self,&Download))` | web_context.rs:794-798; web_view.rs:2012 | wiring the handler on the view and never firing |
| `webkit_web_view_download_uri(uri) -> Option<Download>` exists for programmatic downloads | web_view.rs:778-783 | |
| `gdk::RGBA::new(r,g,b,a)` (f64 0..1); `gtk::CssProvider` `load_from_data(&[u8])`; `gtk::StyleContext::add_provider_for_screen(&Screen::default()?, &css, PRIORITY)`; `Screen::default() -> Option` | gdk rgba.rs:11; gtk css_provider.rs:27,75; style_context.rs:43; screen.rs:104 | C-style init structs |
| Keymap constants live at `gtk::gdk::keys::constants as kc`: `plus`(831), `minus`(836), `equal`(858), `_0`(842, "equivalent to keypad '0'") | gdk-0.18.2/src/keys.rs | hunting a separate keys_constants module |
| `gtk::WindowExt::set_titlebar(Option<&IsA<Widget>>)` to install a HeaderBar as the window titlebar | gtk-0.18.2/src/auto/window.rs:1371 | adding the bar into the window's child vbox |
| `HeaderBarExt::pack_start/pack_end/set_custom_title/set_show_close_button` (GTK3 header bar) | gtk-0.18.2/src/auto/header_bar.rs:405-455 | Box layout assumptions |
| `dirs::download_dir() -> Option<PathBuf>` (dirs 6) exists | dirs-6.0.0/src/lib.rs:238 | hardcoding ~/Downloads |

## Phase 8 facts (verified against webkit2gtk-2.0.2 & GTK3 0.18, 2026-11-27)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebViewExt::can_go_back(&self) -> bool`, `can_go_forward(&self) -> bool` | auto/web_view.rs:751,760 | querying back-forward list manually |
| `WebViewExt::estimated_load_progress(&self) -> f64`, `is_loading(&self) -> bool`, `stop_loading(&self)` | auto/web_view.rs:1003,1341,1987 | inventing load progress state |
| `WebViewExt::connect_estimated_load_progress_notify`, `connect_is_loading_notify` | auto/web_view.rs:2966,3018 | polling load state on timers |
| `WebViewExt::find_controller(&self) -> Option<FindController>` | auto/web_view.rs:1019 | JS-based page search |
| `FindControllerExt::search(&self, text, options: u32, max_matches: u32)`, `search_next()`, `search_previous()`, `search_finish()`, `count_matches(...)` | auto/find_controller.rs:71-141 | passing `FindOptions` directly instead of `u32` via `IntoGlib::into_glib` |
| `FindControllerExt::connect_found_text<F: Fn(&Self, u32)>`, `connect_failed_to_find_text<F: Fn(&Self)>` | auto/find_controller.rs:181,206 | missing match-count feedback |
| `webkit2gtk::FindOptions` (`CASE_INSENSITIVE \| WRAP_AROUND`) converted via `glib::translate::IntoGlib::into_glib` | auto/flags.rs:119-141 | bitflags type mismatch on `search()` |
| `WebViewExt::inspector(&self) -> Option<WebInspector>`, `WebInspectorExt::show(&self)`, `SettingsExt::set_enable_developer_extras(&self, bool)` | auto/web_view.rs:1041; auto/web_inspector.rs:101; auto/settings.rs:1475 | inspector silent no-op without developer extras |
| `UserContentManagerExt::add_script(&self, &UserScript)`, `register_script_message_handler(&self, name: &str) -> bool`, `connect_script_message_received(Some(name), cb)` | auto/user_content_manager.rs:58,80,215 | missing handler detail name |
| `JavascriptResult::js_value(&self) -> Option<javascriptcore::Value>` | src/javascript_result.rs:30 | deprecated `global_context` APIs |
| `gtk::EntryExt::set_progress_fraction(&self, f64)` | gtk3 Entry | separate progress bar widget |
| `gtk::WindowExt::fullscreen(&self)` / `unfullscreen(&self)` | gtk3 Window | manual GDK window state flags |
| `/usr/bin/secret-tool` (`libsecret-1` 0.21.8.2) | system binary | adding Rust keyring crate or plaintext SQLite passwords |

## Phase 9.1 facts (site permissions, webkit2gtk-2.0.2 / webkitgtk-4.1 headers, 2026-11-28)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebViewExt::connect_permission_request<F: Fn(&Self, &PermissionRequest) -> bool>`; returning `false` leaves WebKit's default handling | auto/web_view.rs:2428; WebKitWebView.h:273 (headers carry no doc text; default-deny wording not present locally, so unhandled types are never relied on being answered by us) | handling types we do not answer |
| `PermissionRequestExt::allow(&self)`, `deny(&self)` | auto/permission_request.rs:27,34; WebKitPermissionRequest.h:47,54 | |
| `UserMediaPermissionRequestExt::is_for_audio_device/is_for_video_device` | auto/user_media_permission_request.rs:37,44 | |
| `webkit_user_media_permission_is_for_display_device(*mut WebKitUserMediaPermissionRequest) -> gboolean` is in -sys (feature v2_34, enabled by v2_40) and reachable as `webkit2gtk::ffi` (`pub use ffi`); no safe wrapper and no `extern` block needed | webkit2gtk-sys-2.0.2/src/lib.rs:6557; webkit2gtk-2.0.2/src/lib.rs:5; WebKitUserMediaPermissionRequest.h:57 | screen share treated as camera |
| `SecurityOrigin::for_uri(&str)` | auto/security_origin.rs:33 | |
| `WebContextExt::initialize_notification_permissions(&[&SecurityOrigin], &[&SecurityOrigin])`, `connect_initialize_notification_permissions` | auto/web_context.rs:485,826; WebKitWebContext.h:58,322 | |
| `SettingsExt::set_enable_mock_capture_devices(bool)` | auto/settings.rs:1637 | |
| `WebViewExt::connect_show_notification<F: Fn(&Self,&Notification)->bool>`; `NotificationExt::title/body` | auto/web_view.rs:2684; auto/notification.rs:77,49; WebKitWebView.h:308 | |

## Phase 9.2 facts (downloads, webkit2gtk-2.0.2 / webkitgtk-4.1 headers, 2026-11-28)

| Fact | Location | Trap it avoids |
|---|---|---|
| `DownloadExt::cancel(&self)`; `request() -> Option<URIRequest>` (feature v2_6); `URIRequestExt::uri() -> Option<GString>` | auto/download.rs:73,121; WebKitDownload.h:60,73 | |
| `WebContextExt::download_uri(&self, &str) -> Option<Download>`; triggers `download-started` like any download | auto/web_context.rs:242; WebKitWebContext.h:173 (`WebViewExt::download_uri` auto/web_view.rs:779 / WebKitWebView.h:615 also exists; context form needs no live view) | retry needing an active tab |
| `WEBKIT_DOWNLOAD_ERROR_CANCELLED_BY_USER` = 400 -> `webkit2gtk::DownloadError::CancelledByUser`; `glib::Error::matches(DownloadError::CancelledByUser)` in the `failed` handler (cancel emits `failed` then `finished`) | WebKitError.h:103-110; auto/enums.rs:1097-1105 | user cancel shown as failure |
| `gio::File::for_path(p).uri()` percent-encodes; `format!("file://{}")` does not | gio | Open failing on names with spaces |


## Phase 9.3 facts (print, webkit2gtk-2.0.2 / webkitgtk-4.1 + gtk-3.0 headers, 2026-11-28)

| Fact | Location | Trap it avoids |
|---|---|---|
| `PrintOperation::new(&impl IsA<WebView>)`, `PrintOperationExt::run_dialog(Option<&impl IsA<gtk::Window>>) -> PrintOperationResponse` (nested main loop), `print()`, `set_print_settings(&gtk::PrintSettings)`, `connect_failed<Fn(&Self,&glib::Error)>`, `connect_finished<Fn(&Self)>` | auto/print_operation.rs:29,124,131,151,197,226; WebKitPrintOperation.h:66,72,83,87 | RefCell borrow held across the dialog loop |
| `WebViewExt::connect_print<Fn(&Self,&PrintOperation)->bool>` (window.print()); not connected, default handler used | auto/web_view.rs:2461; WebKitWebView.h:279 | |
| `GTK_PRINT_SETTINGS_PRINTER "printer"`, `OUTPUT_FILE_FORMAT "output-file-format"`, `OUTPUT_URI "output-uri"`; `gtk::PrintSettings::set_printer(&str)`, `set(key, Option<&str>)` | gtk-3.0/gtk/gtkprintsettings.h:142,196,205; gtk-0.18 auto/print_settings.rs:428,610 | silent dialog-less print needs all three; output-uri must be a `file://` URI (`gio::File::uri()`) |


## Phase 9.4 facts (settings, gtk-0.18.2 crate sources + gtk-3.0 headers, 2026-11-28)

| Fact | Location | Trap it avoids |
|---|---|---|
| `gtk::ComboBoxText::append(Option<&str> id, &str text)`, `ComboBoxExt::active_id() -> Option<GString>`, `set_active_id(Option<&str>) -> bool`, `connect_changed` | gtk-0.18.2 auto/combo_box_text.rs, combo_box.rs; gtkcomboboxtext.h | unknown id leaves nothing selected |
| `kc::comma` (GDK_KEY_comma) for Ctrl+, | gdk keysyms | |
| `gtk::EntryExt::{text,set_text}` need `gtk::prelude::*` in scope | gtk-0.18.2 auto/entry.rs | |


## Phase 9.5 facts (default browser, gio-0.18.4 / glib-0.18.5 crate sources, 2026-11-28)

| Fact | Location | Trap it avoids |
|---|---|---|
| `gio::DesktopAppInfo::new(&str) -> Option<DesktopAppInfo>` (None when the .desktop is not installed) | gio-0.18.4 auto/desktop_app_info.rs:23 | |
| `AppInfoExt::set_as_default_for_type(&self, &str) -> Result<(), glib::Error>`; `AppInfo::default_for_type(&str, bool) -> Option<AppInfo>`; `AppInfoExt::id()` (needs `gio::prelude::*`) | auto/app_info.rs:555,61 | |
| `glib::source::unix_fd_add_local(RawFd, IOCondition, FnMut(RawFd, IOCondition)->ControlFlow) -> SourceId` | glib-0.18.5 src/source.rs:909 | listener must outlive the closure (moved into it) |


## Phase 9.6 / 9.7 facts (webkit2gtk-2.0.2, glib-0.18.5, 2026-11-28)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebProcessTerminationReason::{Crashed, ExceededMemoryLimit, TerminatedByApi}` | webkit2gtk auto/enums.rs:4359 | TerminatedByApi must not auto-reload |
| `WebViewExt::connect_load_failed_with_tls_errors<Fn(&Self,&str,&gio::TlsCertificate,gio::TlsCertificateFlags)->bool>` (feature v2_6) | auto/web_view.rs:2355 | return true to suppress the default page |
| `WebContextExt::allow_tls_certificate_for_host(&impl IsA<TlsCertificate>, &str)`; `WebViewExt::web_context() -> Option<WebContext>` | auto/web_context.rs:220 | host only, no port |
| `glib::Uri::parse(&str, UriFlags) -> Result<Uri,_>`, `Uri::host() -> Option<GString>` | glib-0.18.5 auto/uri.rs | |
| Observed: `view.uri()` after a web process crash still returns the current page URL; `load_uri` from the API goes through `decide_policy` (NavigationAction); web process comm is `WebKitWebProces` (15-char truncation) | --lab-crash / --lab-tls runs | |


## Phase 9.8 / 9.9 facts (webkit2gtk-2.0.2, feature v2_40, 2026-11-28)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebContextExt::website_data_manager() -> Option<WebsiteDataManager>`; `WebContext::default()` is what `WebView::new()` uses | auto/web_context.rs:474 | clearing a throwaway manager |
| `WebsiteDataManagerExtManual::clear(WebsiteDataTypes, glib::TimeSpan, Option<&Cancellable>, FnOnce(Result<(),Error>)+Send+'static)`; `remove(types, &[&WebsiteData], ..)` (manual, no future form) ; `timespan` 0 = all time | website_data_manager.rs:18,29; WebKitWebsiteDataManager.h:176 | callback must be Send: no Rc capture |
| `WebsiteDataManagerExt::fetch_future(types) -> Result<Vec<WebsiteData>,Error>`; `WebsiteData::{name(), types(), size(types)}`; `WebsiteDataManagerExt::is_ephemeral()` | auto/website_data_manager.rs:292,566; auto/website_data.rs:22-34 | |
| `glib::TimeSpan(pub i64)` microseconds | glib-0.18.5 src/time_span.rs:9 | |
| `clear(MEMORY_CACHE, 0)` also ends web processes retained for old pages (back/forward and process cache); measured on 2.54.5, not documented | `--lab-procrelease` | the back/forward list survives, going back reloads |
| `WebsiteDataTypes::{COOKIES, LOCAL_STORAGE, SESSION_STORAGE, INDEXEDDB_DATABASES, WEBSQL_DATABASES, SERVICE_WORKER_REGISTRATIONS, DOM_CACHE, OFFLINE_APPLICATION_CACHE, MEMORY_CACHE, DISK_CACHE}` | auto/flags.rs:513 | |
| `LoadEvent::{Started, Redirected, Committed}` from `connect_load_changed` (main frame only); `WebViewExt::{stop_loading, is_loading}`; `WebKitNavigationAction` has no is-main-frame accessor (only is_redirect, frame_name for new windows) | WebKitNavigationAction.h:68-86 | upgrading in decide-policy would hijack iframe navigations |


## Phase 9.10 / 9.11 facts (gtk-0.18.2 crate sources, 2026-11-29)

| Fact | Location | Trap it avoids |
|---|---|---|
| `NotebookExt::set_tab_reorderable(&impl IsA<Widget>, bool)`; `reorder_child(&child, Option<u32>)`; `connect_page_reordered<Fn(&Self,&Widget,u32)>` (new index). Lab-observed: `reorder_child` DOES emit `page-reordered` | auto/notebook.rs:609,971 | notebook tabs are hidden here, so GTK itself never starts a tab drag; sidebar drops drive reorder_child |
| `WidgetExt::drag_source_set(ModifierType, &[TargetEntry], DragAction)`, `drag_dest_set(DestDefaults, &[TargetEntry], DragAction)`, `connect_drag_data_get`, `connect_drag_data_received` | auto/widget.rs:2401,2441 | |
| `SelectionData::set(&Atom, i32, &[u8])` / `data() -> Vec<u8>` / `target()`; `set_text` is wrong for a custom target atom | selection_data.rs:10,59,102 | |
| `ListBoxExt::insert(&child, i32)`; `remove` + `insert` of a held row keeps its children | auto/list_box.rs:429 | `Sidebar::remove_row` strips the label, `move_row` must not use it |

## Phase 9.12 / 9.13 facts (2026-11-29, lab-observed)

| Fact | Trap it avoids |
|---|---|
| `WebViewExt::main_resource() -> Option<WebResource>`; `WebResourceExt::data_future().await -> Result<Vec<u8>, Error>` | works for http pages; fall back to JS `document.documentElement.outerHTML` (live DOM, not original bytes) |
| `load_uri("view-source:http://...")` on WebKitGTK shows "The URL can't be shown" | do not rely on native view-source; route typed `view-source:` to `view_source::open_url` |
| `WebView::zoom_level()` / `set_zoom_level(f64)`; `LoadEvent::Committed` is the point to apply per-host zoom | zoom resets on navigation otherwise |
| `Settings::set_enable_javascript(false)` on a throwaway view for fetching source | page scripts never run while fetching |

## Phase 9.14 / 9.15 facts (2026-11-29, webkit2gtk 2.54.3, crate webkit2gtk-2.0.2)

| Fact | Trap it avoids |
|---|---|
| `UserStyleSheet::new(&str, UserContentInjectedFrames, UserStyleLevel, &[&str], &[&str])`; `UserContentManagerExt::add_style_sheet` (auto/user_style_sheet.rs:21, user_content_manager.rs:68). Each `WebView::new()` owns its own manager, so the sheet is added per view in `signals::configure_web_view` | a shared manager is not needed |
| No `prefers-color-scheme` / dark override in `WebKitSettings.h` or `WebKitWebView.h` (grep for prefers/dark/color-scheme: no matches), so none is set | do not invent a setting; dark mode is the CSS filter only |
| `evaluate_javascript_future` returns the last expression; a page script's `document.title='pwned'` changes `document.title`, so reader title comes from the article h1 first | lab-observed |
| A user stylesheet matching `html.mmb-dark` re-evaluates when the class is toggled by JS on an already loaded page (lab-observed in `--lab-dark`) | no reload needed for live toggling |
| `Ctrl+Alt+R` carries both CONTROL and MOD1; `map_key` must test MOD1 before plain `Ctrl+R` | Reload would swallow it |

## Phase 9.16 facts (2026-11-29, gtk-0.18.2)

| Fact | Trap it avoids |
|---|---|
| `FileChooserNative::new(Option<&str>, Option<&impl IsA<Window>>, FileChooserAction, Option<&str>, Option<&str>)`; `run()` comes from `NativeDialogExt` (in `gtk::prelude`), returns `ResponseType::Accept`; `FileChooserExt::{filename, set_current_name, set_do_overwrite_confirmation}` | the chooser runs a nested loop: take no `store` borrow before it returns |
| `rusqlite::Connection::transaction(&mut self)`; `INSERT OR IGNORE` on the UNIQUE `url` gives dedupe, `execute` returns changed rows (0 for an ignored duplicate) | |

## Phase 10 capability survey (2026-11-29, WebKitGTK 2.54.3, webkit2gtk-rs 2.0.2, feature v2_40)

Source: `/usr/share/gir-1.0/WebKit2-4.1.gir` and `~/.cargo/registry/src/*/webkit2gtk-2.0.2/src/auto/`.

| Fact | Trap it avoids |
|---|---|
| `WebContextExt::set_sandbox_enabled` (2.26) + `add_path_to_sandbox`; must be called before the first web process starts | enabling it after a view exists has no effect |
| PSON is the construct-only property `process-swap-on-cross-site-navigation-enabled` (2.28, default FALSE); `WebContext::builder().process_swap_on_cross_site_navigation_enabled(..)`. Not settable on `WebContext::default()` | the app uses the default context + `WebView::new()` (lifecycle.rs, navigation.rs, main.rs, view_source.rs): PSON needs one shared custom context and `new_with_context`/builder everywhere |
| `MemoryPressureSettings::new()` + `set_memory_limit` / `set_conservative_threshold` / `set_strict_threshold` / `set_kill_threshold` / `set_poll_interval`; applied via construct-only `WebContext` property `memory-pressure-settings` (2.34) | per web process RAM cap, same custom-context requirement as PSON |
| `set_web_process_count_limit` and `set_process_model` are deprecated | cannot cap the number of web processes; RAM control = suspend (existing) + memory pressure |
| Disk cache: only `set_cache_model` (`document_viewer` / `web_browser` / `document_browser`), `clear_cache`, and the cache directory. No size limit API | 10.20 must prune `WebKitCache` itself or use a smaller cache model |
| `WebsiteDataManagerExt::set_itp_enabled` (2.30), `get_itp_summary` (trackers seen); `CookieManager::set_accept_policy` with `always` / `never` / `no_third_party` | |
| `WebsiteDataManagerExt::set_network_proxy_settings` (2.32; the WebContext one is deprecated) with `NetworkProxySettings::new(default_uri, ignore_hosts)` / `add_proxy_for_scheme` | Tor mode 10.8 uses the data-manager variant |
| `WebsiteDataManagerExt::set_tls_errors_policy` (2.32), values `ignore` / `fail` | WebContext variant deprecated |
| `WebContext::new_ephemeral`, `WebsiteDataManager::new_ephemeral`, `WebContext::new_with_website_data_manager` | private tabs 10.4 need their own context |
| `set_spell_checking_enabled`, `set_spell_checking_languages` on WebContext | 10.6 |
| `WebViewExt::set_is_muted` / `is_muted` / `is_playing_audio` (2.30) | 10.5 |
| Isolated JS worlds: `UserScript::new_for_world`, `UserContentManager::register_script_message_handler_in_world`, `WebView::run_javascript_in_world` | 10.17 password scripts out of the page world |
| Web extensions: `set_web_extensions_directory`, `set_web_extensions_initialization_user_data`, `send_message_to_all_extensions`; `webkit2gtk-web-extension-4.1.pc` and `webkit2/webkit-web-extension.h` installed | 10.22 process rename via a cdylib extension |
| Settings: `set_enable_hyperlink_auditing`, `set_enable_dns_prefetching`, `set_enable_webgl`, `set_enable_webrtc`, `set_webrtc_udp_ports_range`, `set_enable_javascript`, `set_javascript_can_access_clipboard`, `set_enable_page_cache`, `set_enable_site_specific_quirks`, `set_user_agent`; `WebsitePolicies` autoplay `allow` / `allow_without_sound` / `deny` and per-site custom UA | 10.3, 10.9 |
| No API for: disk cache size, `prefers-color-scheme`, DNS-over-HTTPS, canvas/font/audio fingerprint, JIT toggle (only the unverified `JSC_useJIT` env var), web process PID | do not plan features on these without a workaround |

### Verified by running 10.1 / 10.3 / 10.23 (2026-11-29, `--lab-sandbox`, `--lab-memlimit`)

| Fact | Consequence |
|---|---|
| `WebContext::builder().website_data_manager(&WebContext::default().website_data_manager())` keeps the same data/cache dirs (same object) | custom context without moving the profile |
| `MemoryPressureSettings` default kill threshold is 0 = never kill; with `set_kill_threshold(1.0)` a page past `memory_limit` MB dies with `WebProcessTerminationReason::ExceededMemoryLimit` (poll 5 s) | 9.6 auto-reload path handles it |
| `set_sandbox_enabled(true)` (bwrap, xdg-dbus-proxy installed): web process has its own mnt+user namespace; file://, downloads and fixture pages work without `add_path_to_sandbox` | no extra sandbox paths |
| PSON on: 127.0.0.1 -> localhost brings a new web process pid | |
| `CookieManager::accept_policy` getter reports `Always` after `set_accept_policy(NoThirdParty)`, but the policy works (3rd-party Set-Cookie not returned) | test behaviour, not the getter |
| `SettingsExt::set_enable_hyperlink_auditing(false)` has no effect (getter stays true, `<a ping>` still fires; deprecated since 2.50) | strip `ping` with a user script |
| Default `CookieManager` has no persistent store: cookies were session-only until `set_persistent_storage(path, Sqlite)` | persistence needs an explicit path (data dir `cookies.sqlite`) |

### Verified by running 10.20 / 10.21 / 10.22 (2026-11-29, `--lab-cache-cap`, `--lab-procnames`)

| Fact | Consequence |
|---|---|
| Cache dir is `$XDG_CACHE_HOME/mmbrowser/WebKitCache/Version 17/{salt,Blobs/<40 uppercase hex>}` (`~/.cache/mmbrowser/WebKitCache` for the real profile). `WebsiteDataManager::disk_cache_directory()` (deprecated since 2.40) returns None for the default manager | derive the path from `dirs::cache_dir()` when the property is unset |
| `clear(DISK_CACHE, 0)` removes every blob in `Blobs/` and keeps only `salt` (8 bytes): 3 MB pre-filled -> 8 bytes, a page still loads afterwards | prune = one clear call, no file deletion by hand |
| Blobs whose name is not 40 uppercase hex digits are deleted by WebKit itself at startup (lowercase names vanished with no prune) | a lab pre-fill must use WebKit-style names or it proves nothing |
| A cdylib exporting `webkit_web_extension_initialize(void*)` found in `set_web_extensions_directory(dir)` is loaded into each web process; `prctl(PR_SET_NAME, "mmb-web")` there changes `/proc/<pid>/comm` and `ps -o comm` to `mmb-web` | recognisable processes without a libc crate (`prctl` declared by hand) |
| Under `set_sandbox_enabled(true)` the extension loaded with `add_path_to_sandbox(dir, true)` set (tested only with it): `bwrap > bwrap > mmb-web`, so web processes are grandchildren of the UI process | find web processes by walking ppid up to the UI pid, not by direct children |
| The network process keeps `WebKitNetworkPr` (no extension runs there); comm is cut at 15 chars | match by prefix |
| `/proc/<pid>/smaps_rollup` Pss is readable for sandboxed web processes (PSS > 0 in the lab) | Task Manager PSS works with the sandbox |
| `PRAGMA wal_checkpoint(TRUNCATE)` through `query_row` (it returns one row) empties `state.db-wal` to 0 bytes | unit test + `verify.sh` check |

## Chrome polish / favicons / URL emphasis facts (2026-11-29, webkit2gtk 2.0.2, gtk 0.18.2, pango 0.18.3)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebsiteDataManager::set_favicons_enabled` exists in C (`WebKitWebsiteDataManager.h:87`, 2.40) and `.gir:36966`, but is NOT bound in `webkit2gtk 2.0.2` / `webkit2gtk-sys 2.0.2` | `WebKitWebsiteDataManager.h:87` vs `webkit2gtk-sys-2.0.2/src/lib.rs` | E0599 calling `mgr.set_favicons_enabled(true)` |
| `WebContextExt::set_favicon_database_directory(Option<&str>)` + `favicon_database() -> Option<FaviconDatabase>` ARE bound; `.gir:28141` confirms calling `set_favicon_database_directory` enables the favicon database | `auto/web_context.rs:273,620`; `WebKit2-4.1.gir:28132-28145` | |
| `WebViewExt::favicon() -> Option<cairo::Surface>`, `connect_favicon_notify`, `FaviconDatabaseExt::favicon_future(&str)` ARE bound | `auto/web_view.rs:1009,2995`; `auto/favicon_database.rs:89` | |
| `gtk::ImageExt::set_from_surface(Option<&cairo::Surface>)` exists in `gtk 0.18.2`; scale via `cairo::ImageSurface::create(Format::ARgb32, 16, 16)` | `gtk-0.18.2/src/auto/image.rs:238` | oversized 64px/128px favicons in sidebar |
| `gtk::EntryExt::set_attributes(&pango::AttrList)` + `pango::AttrInt::new_foreground_alpha(u16)` + `Attribute::{set_start_index,set_end_index}` | `gtk-0.18.2/src/auto/entry.rs:961`; `pango-0.18.3/src/attr_int.rs:74` | `set_attributes` takes `&AttrList` (not `Option`), pass `AttrList::new()` to clear |

## Phase 10.15–10.17 hardening facts (2026-12-02, webkit2gtk 2.0.2, Linux glibc headers)

| Fact | Location | Trap it avoids |
|---|---|---|
| `Download::decide-destination` (since 2.40) may be handled asynchronously by returning `true` without calling `set_destination()`; download pauses until `set_destination()` or `cancel()` is called | `WebKit2-4.1.gir:5448-5461` | Blocking main loop with modal `dialog.run()` inside signal handler |
| `DownloadExt::set_allow_overwrite(&self, allowed: bool)` + `DownloadExt::web_view(&self) -> Option<WebView>` are bound (`web_view()` is `None` for `WebContext::download_uri`) | `webkit2gtk-2.0.2/src/auto/download.rs:141,152` | Pre-reserved `O_EXCL` file rejected unless `set_allow_overwrite(true)` is set |
| `UserScript::for_world(source, frames, time, world_name, allow, block)` (Rust name is `for_world`, alias `webkit_user_script_new_for_world`) | `webkit2gtk-2.0.2/src/auto/user_script.rs:42-63` | Calling nonexistent `UserScript::new_for_world` |
| `UserContentManagerExt::register_script_message_handler_in_world(&self, name: &str, world_name: &str) -> bool` | `webkit2gtk-2.0.2/src/auto/user_content_manager.rs:94`; `WebKit2-4.1.gir:25357` | Registering in default page world lets page JS forge `postMessage` |
| `WebViewExt::evaluate_javascript_future(&self, script: &str, world_name: Option<&str>, source_uri: Option<&str>)` | `webkit2gtk-2.0.2/src/auto/web_view.rs:849-853` | Running password autofill/probe in default page world |
| Linux `SOL_SOCKET = 1`, `SO_PEERCRED = 17`, `struct ucred { pid: i32, uid: u32, gid: u32 }` | `/usr/include/asm-generic/socket.h:9,30`; `/usr/include/bits/socket.h:382-387` | Hardcoding wrong socket option numbers or field order |

## Phase 10.5–10.6 tab mute and spellcheck facts (2026-12-02, webkit2gtk 2.0.2)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebViewExt::{is_playing_audio, is_muted, set_is_muted, connect_is_playing_audio_notify, connect_is_muted_notify}` are bound | `webkit2gtk-2.0.2/src/auto/web_view.rs:1053,1352,1951,3043,3068` | Muting can make `is_playing_audio` false; keep indicator visible while `is_muted()` is true so user can unmute |
| `WebContextExt::{set_spell_checking_enabled, is_spell_checking_enabled, set_spell_checking_languages, spell_checking_languages}` are bound; `.gir:28355` notes `set_spell_checking_languages` must be called at least once to properly enable spellcheck | `webkit2gtk-2.0.2/src/auto/web_context.rs:404,414,666,676`; `WebKit2-4.1.gir:28343-28357` | Enabling spellcheck without setting language codes |
| `SettingsExt::{enables_javascript, set_enable_javascript}` are bound (property `enable-javascript`, default `TRUE`, controls page JS execution) | `webkit2gtk-2.0.2/src/auto/settings.rs:909,1568`; `WebKit2-4.1.gir:22305-22316` | Getter in Rust is `enables_javascript()`, not `is_enable_javascript()` |
| `WebsiteDataManager::new_ephemeral()`, `WebContext::builder().website_data_manager(&mgr)`, `WebContextExt::is_ephemeral()`, `WebViewExt::is_ephemeral()`, `WebsiteDataManagerExt::is_ephemeral()` are bound | `webkit2gtk-2.0.2/src/auto/{website_data_manager,web_context,web_view}.rs` | Ephemeral `WebContext` must be held in `RefCell<Option<WebContext>>` (not `OnceCell`) so closing the last private tab drops and wipes it |

## Phase 10.8–10.10 proxy, security level, and fingerprint facts (2026-12-02, webkit2gtk 2.0.2, libgio-2.0)

| Fact | Location | Trap it avoids |
|---|---|---|
| `WebsiteDataManagerExt::set_network_proxy_settings(NetworkProxyMode, Option<&mut NetworkProxySettings>)`; modes `Default`/`NoProxy`/`Custom`; `NetworkProxySettings::new(Option<&str>, &[&str])` | `webkit2gtk-2.0.2/src/auto/{website_data_manager,network_proxy_settings,enums}.rs` | `proxy_settings` takes `Option<&mut NetworkProxySettings>`, not `&NetworkProxySettings` |
| `libgio-2.0.so.0` supports `socks5://` / `socks4a://` / `socks4://` (NOT `socks5h://`); GLib `GSocks5Proxy` sends domain names (`ATYP=0x03`) remotely over `socks5://` | `strings /usr/lib/libgio-2.0.so.0` | Passing `socks5h://` fails GIO proxy scheme matching; normalize `socks5h://` → `socks5://` |
| `SettingsExt::{set_enable_webgl, enables_webgl, set_media_playback_requires_user_gesture, is_media_playback_requires_user_gesture, set_user_agent}` are bound | `webkit2gtk-2.0.2/src/auto/settings.rs:1098,1227,1747,1861,1928` | |
| `WebContext::builder().time_zone_override("UTC")` + `WebContextExt::time_zone_override()` are bound (construct-only IANA timezone override) | `webkit2gtk-2.0.2/src/auto/web_context.rs:157,426`; `WebKit2-4.1.gir:28582` | Must be set at `WebContext` creation; takes effect at next start |
| `gtk::TreeStore::new(&[Type])`, `TreeStoreExtManual::insert_with_values`, `gtk::TreeView::with_model`, `TreeViewExt::{expand_all, selection, connect_row_activated}` are bound | `gtk-0.18.2/src/{tree_store,auto/tree_view}.rs` | `insert_with_values` takes `&[(u32, &dyn ToValue)]` |
| `FaviconDatabaseExt::clear(&self)` is bound | `webkit2gtk-2.0.2/src/auto/favicon_database.rs:32` | Clear favicon DB when clearing browsing history so visited page URLs are not retained on disk |
| `ResponsePolicyDecisionExt::is_main_frame_main_resource(&self) -> bool` (`v2_40`) is bound; under PSON, calling `set_enable_javascript(false)` during `LoadEvent::Started` can miss the provisional WebProcess unless the load restarts (`stop_loading` + `load_uri`) or JS is applied before `load_uri` | `webkit2gtk-2.0.2/src/auto/response_policy_decision.rs:57`; `/usr/include/webkitgtk-4.1/webkit/WebKitResponsePolicyDecision.h:64`; verified by `--lab-tor` | Relying solely on `NavigationAction` lets subframes toggle JS; relying solely on `Started` without restart lets cross-site PSON loads execute initial `<script>` |

## Phase 10.29 WebView2 facts (2026-12-22, wry 0.58.2, tao 0.38.0, webview2-com 0.39.1)

| Fact | Location | Trap it avoids |
|---|---|---|
| Without `with_additional_browser_args`, wry passes `--disable-features=...msSmartScreenProtection` and an autoplay flag | `wry-0.58.2/src/webview2/mod.rs:343` | Silently turning phishing protection off |
| Child views are created with `WS_CHILD \| WS_CLIPCHILDREN` and raised to `HWND_TOP` | `wry-0.58.2/src/webview2/mod.rs:274,317` | Without `WS_CLIPSIBLINGS` the lower view may paint over the upper one |
| Views in one data folder must use equal environment options | `wry-0.58.2/src/web_context.rs:42` | A second view fails to open |
| `ICoreWebView2_8::IsDocumentPlayingAudio`, `ICoreWebView2Environment8::GetProcessInfos` | `webview2-com-sys-0.39.1/src/bindings.rs:43813,16157` | Both need `cast()` from the base interface |
| The process does not exit while a view is alive | seen under Wine 11, WebView2 159 | Drop the views, then the window, then end the process |
| Browser arguments for tests: registry `HKLM\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments`, value `mmbrowser.exe` | seen under Wine 11 | The environment variable and HKCU had no effect there |
| `ICoreWebView2Profile7::{AddBrowserExtension, GetBrowserExtensions}` through `ICoreWebView2_13::Profile`; all views need `with_browser_extensions_enabled(true)` | `webview2-com-sys-0.39.1/src/bindings.rs:32492,32510` | The list also holds built-in extensions; it is saved late, so a killed browser can lose one; a removed extension can come back turned off |
| Without `--disable-features=AudioServiceOutOfProcess` sound comes from a child of the main WebView2 process; with it, from the main process | seen under Wine 11, WebView2 159 | A window share records only near processes |
| In the WebKit sandbox `application.process.id` of a PulseAudio stream is the PID inside the namespace (2); `PULSE_PROP` overrides it and reaches the web process | seen with WebKitGTK 2.54.5, PipeWire 1.6.12 | Discord on Wayland takes sound only from descendants of PID 1 |
| `WebView::builder().related_view(v)` for the `create` signal; `WebView::with_related_view` shares the opener's scripts and settings instead | `webkit2gtk-2.0.2/src/auto/web_view.rs:90,252` | Own scripts checked by `--lab-scheme-guard`; `window_properties().geometry()` has the asked size |
| `ICoreWebView2NewWindowRequestedEventArgs::{GetDeferral, SetNewWindow}`; the new view needs the opener's environment and no address of its own | `webview2-com-sys-0.39.1/src/bindings.rs:24606,24658` | wry destroys the view's window on `window.close()`, so the tab must be closed too |
| `ICoreWebView2Profile6::SetIsPasswordAutosaveEnabled` (off by default), `ICoreWebView2Profile2::ClearBrowsingData(kinds)` | `webview2-com-sys-0.39.1/src/bindings.rs:32323,31787` | `ClearBrowsingDataAll` deletes the passwords too |
| `ICoreWebView2_4::add_DownloadStarting`; `SetResultFilePath` overwrites an existing file; `GetDeferral` holds the download while a dialog is open | `webview2-com-sys-0.39.1/src/bindings.rs` | Dialogs must not run inside the callback; the engine limits several downloads in a row without a real click |
| `ICoreWebView2_15::{add_FaviconChanged, GetFavicon}` gives the icon as a PNG `IStream`, 16 px at 100% scale even from a 32 px file | `webview2-com-sys-0.39.1/src/bindings.rs`; run under Wine | The shell page's CSP needs `img-src data:` to show it |
| `with_incognito(true)` (`SetIsInPrivateModeEnabled`) keeps the shared environment; all private views share one session, which is empty again after the last one closed | `wry-0.58.2/src/webview2/mod.rs:458`; run under Wine 11, WebView2 159 | A popup needs the same mode as its opener |
| `AddScriptToExecuteOnDocumentCreated` runs in frames too and gives an id for `RemoveScriptToExecuteOnDocumentCreated` | run under Wine 11, WebView2 159 | The id belongs to one view; wait for it before loading a page |
| `adblock::Engine::{serialize, deserialize, check_network_request, url_cosmetic_resources}`, `BlockerResult::should_block` | `adblock-0.14.0/src/engine.rs:261,352,410,424`, `src/blocker.rs:19` | Not `Send` by default; reads `!#if` as a comment; without `css-validation` the selectors can hold uBlock's own syntax |
