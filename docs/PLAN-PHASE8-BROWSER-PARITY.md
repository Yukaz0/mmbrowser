# Phase 8 Plan — Collapsible Sidebar, Standard Browser Parity, and Password Manager

Owner request (2026-11-27):
1. Left sidebar must be hideable cleanly (visible button + shortcut + persisted state).
2. Add missing everyday browser features (Find in page, Reopen closed tab, Loading progress + Stop/Reload + Back/Forward sensitivity, Bookmarks UI, History viewer/clear, Downloads list UI, DevTools `F12`, Fullscreen `F11`, updated shortcuts dialog).
3. Built-in Password Manager (save prompt, autofill on click, manager UI, OS keyring storage via `secret-tool`, zero plaintext passwords in SQLite, zero new Rust crates).

**Execution mode (owner instruction):**
- Directly implement/edit the code according to this plan.
- **Do NOT run heavy trial/error loops, GUI labs, `soak.sh`, `verify.sh`, or `run_task9_matrix.sh`** (saves tokens per owner request).
- Only run a minimal `cargo check` (and optionally `cargo test --lib` once at the end) to verify the code compiles cleanly with zero errors/warnings.

---

## Non-Negotiable Constraints

- **No new crates in `Cargo.toml`** — everything uses already-pinned `gtk 0.18`, `webkit2gtk 2.0`, `rusqlite 0.40`, `javascriptcore 1.1`, `gio 0.18`, and system `/usr/bin/secret-tool` (`libsecret-1 0.21.8.2` verified installed).
- **D7 modularization (≤250 pure LOC per production file)** — `app.rs`, `signals.rs`, `burger.rs`, `sidebar.rs`, `navigation.rs`, `store.rs` are close to the 250 LOC limit. Place new logic in dedicated modules (`src/findbar.rs`, `src/passwords.rs`, `src/passwords_ui.rs`, `src/store_passwords.rs`, `src/store_bookmarks.rs`, `src/dialogs.rs`, `src/page_state.rs`).
- **D0 memory & I1–I5 invariants untouched** — zero background processes added; suspended tabs remain destroyed WebViews; password manager adds ~0 MB steady-state RAM.
- **Phase 5.3 form capture untouched** — `FORM_CAPTURE_JS` continues strictly excluding `input[type="password"]`.
- **UI constraints (`AGENTS.md` §4)** — dark theme (`#1b1b20` / `#22222a` / `#2a2a32`), `system-ui`, no glassmorphism/gradients, cairo-drawn icons in `src/menu_icons.rs` (no emoji).

---

## Verified APIs (Already Checked Against `webkit2gtk-2.0.2` & Headers)

Add these entries to `docs/VERIFIED-API.md` when implementing:

- `WebViewExt::can_go_back(&self) -> bool` (`auto/web_view.rs:751`)
- `WebViewExt::can_go_forward(&self) -> bool` (`auto/web_view.rs:760`)
- `WebViewExt::estimated_load_progress(&self) -> f64` (`auto/web_view.rs:1003`)
- `WebViewExt::is_loading(&self) -> bool` (`auto/web_view.rs:1341`)
- `WebViewExt::stop_loading(&self)` (`auto/web_view.rs:1987`)
- `WebViewExt::connect_estimated_load_progress_notify<F: Fn(&Self) + 'static>` (`auto/web_view.rs:2966`)
- `WebViewExt::connect_is_loading_notify<F: Fn(&Self) + 'static>` (`auto/web_view.rs:3018`)
- `WebViewExt::find_controller(&self) -> Option<FindController>` (`auto/web_view.rs:1019`)
- `FindControllerExt::search(&self, text, options: u32, max_matches: u32)`, `search_next()`, `search_previous()`, `search_finish()`, `count_matches(...)` (`auto/find_controller.rs:71-141`)
- `FindControllerExt::connect_found_text<F: Fn(&Self, u32)>`, `connect_failed_to_find_text<F: Fn(&Self)>` (`auto/find_controller.rs:181,206`)
- `webkit2gtk::FindOptions` (convert to `u32` via `glib::translate::IntoGlib::into_glib(FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND)`) (`auto/flags.rs:119-141`)
- `WebViewExt::inspector(&self) -> Option<WebInspector>` (`auto/web_view.rs:1041`); `WebInspectorExt::show(&self)` (`auto/web_inspector.rs:101`)
- `SettingsExt::set_enable_developer_extras(&self, bool)` (`auto/settings.rs:1475`)
- `UserContentManagerExt::add_script(&self, &UserScript)` (`auto/user_content_manager.rs:58`)
- `UserContentManagerExt::register_script_message_handler(&self, name: &str) -> bool` (`auto/user_content_manager.rs:80`)
- `UserContentManagerExt::connect_script_message_received<F: Fn(&Self, &JavascriptResult)>` (`auto/user_content_manager.rs:215`)
- `JavascriptResult::js_value(&self) -> Option<javascriptcore::Value>` (`src/javascript_result.rs:30`)
- `gtk::EntryExt::set_progress_fraction(&self, f64)` (GTK3 `Entry` built-in loading progress bar)
- `gtk::WindowExt::fullscreen(&self)` / `unfullscreen(&self)` (GTK3 `Window`)
- System CLI: `/usr/bin/secret-tool` (`libsecret-1` 0.21.8.2 installed)

---

## Step-by-Step Implementation Plan

### Step 1 — Hideable Left Sidebar (Button + Shortcut + Persistence)
Files: `src/menu_icons.rs`, `src/builder.rs`, `src/keymap.rs`, `src/sidebar.rs`, `src/app.rs`, `src/signals.rs`

1. **`src/menu_icons.rs`**: Add `Icon::Sidebar` (rectangle with vertical left-pane divider), `Icon::Star` (bookmarks), `Icon::Key` (passwords), `Icon::Search` (find), `Icon::History` (clock), `Icon::Download` (tray/arrow, or reuse `Save`).
2. **`src/builder.rs`**:
   - Add `btn_sidebar: gtk::ToggleButton` packed FIRST at `header.pack_start(&btn_sidebar)` (left of Back/Forward/Reload), icon `Icon::Sidebar`, tooltip `"Toggle sidebar (Ctrl+B / Alt+B)"`, `set_focus_on_click(false)`.
   - Add `btn_bookmark: gtk::Button` (icon `Icon::Star`, tooltip `"Bookmark page (Ctrl+D)"`) and `btn_passwords: gtk::Button` (icon `Icon::Key`, tooltip `"Passwords (Alt+K)"`) to `header.pack_end(...)` alongside existing buttons.
   - To keep `app.rs` under D7, group new HeaderBar buttons and extra UI widgets into a small `pub struct BrowserExtras` (e.g. in `src/page_state.rs` or `src/builder.rs`) held as a single field on `BrowserApp`.
3. **`src/keymap.rs`**:
   - Add `Ctrl+B` → `KeyAction::ToggleSidebar` (keep `Alt+B` working too).
   - Add actions for Step 2 & 3:
     - `Ctrl+F` → `KeyAction::FindInPage`
     - `Ctrl+Shift+T` → `KeyAction::ReopenClosedTab`
     - `Ctrl+D` → `KeyAction::ToggleBookmark`
     - `Ctrl+H` → `KeyAction::ShowHistory`
     - `Ctrl+J` → `KeyAction::ShowDownloads`
     - `Alt+K` → `KeyAction::ShowPasswords`
     - `F11` → `KeyAction::ToggleFullscreen`
     - `F12` / `Ctrl+Shift+I` → `KeyAction::ToggleDevTools`
   - Update unit tests in `keymap.rs`.
4. **Sidebar hide/show & persistence**:
   - In `sidebar.rs`: add `pub fn set_sidebar_visible(app: &BrowserApp, visible: bool)` that sets `app.sidebar.root.set_visible(visible)`, syncs `btn_sidebar.set_active(visible)` (guarded against re-entrant toggle loop), and saves `kv_set("sidebar_visible", if visible { "1" } else { "0" })`.
   - Set `sidebar.root.set_no_show_all(true)` (and explicitly `sidebar.root.show_all()` before setting `no_show_all` or apply saved visibility right after `self.window.show_all()` in `BrowserApp::run()` so `show_all()` never unhides a hidden sidebar on startup).
   - Wire `btn_sidebar.connect_toggled` to call `set_sidebar_visible`.

---

### Step 2 — Standard Everyday Browser Features

#### 2A. Loading Progress, Stop/Reload Toggle, Back/Forward Sensitivity (`src/page_state.rs`)
- New module `src/page_state.rs` (≤150 LOC):
  - `pub fn sync_nav_chrome(app: &BrowserApp, view: &webkit2gtk::WebView)`:
    - `app.btn_back.set_sensitive(view.can_go_back());`
    - `app.btn_fwd.set_sensitive(view.can_go_forward());`
    - Update `btn_reload` icon (`Icon::Close` while `view.is_loading()`, `Icon::Reload` when idle) and tooltip (`"Stop (Esc)"` vs `"Reload (Ctrl+R / F5)"`).
    - Update `app.url_entry.set_progress_fraction(if p > 0.0 && p < 1.0 { p } else { 0.0 })`.
  - `pub fn wire_view_chrome(app: &Rc<BrowserApp>, view: &webkit2gtk::WebView, tab_id: i64)`:
    - Connect `connect_estimated_load_progress_notify` and `connect_is_loading_notify` and `connect_load_changed` — only update HeaderBar if `crate::split::target(&app) == Some(tab_id)`.
  - Update `KeyAction::Reload` / `btn_reload`: if target view `is_loading()`, call `view.stop_loading()`, else `reload_tab(id)`.
  - Call `sync_nav_chrome` on tab switch (`signals.rs`) and on `configure_web_view` / `open_tab` / `lifecycle::resume`.

#### 2B. Find in Page Bar (`src/findbar.rs`)
- New module `src/findbar.rs` (≤200 LOC):
  - `pub struct FindBar { pub root: gtk::Box, entry: gtk::Entry, status: gtk::Label, btn_prev: gtk::Button, btn_next: gtk::Button, btn_close: gtk::Button }`.
  - Placed as bottom-right overlay inside `overlay` in `builder.rs` (`set_halign(Align::End)`, `set_valign(Align::End)`, `set_no_show_all(true)`), dark style class `.find-bar`.
  - `open(app)`: show bar, focus entry, select text.
  - `close(app)`: call `find_controller().search_finish()` on active view, hide bar.
  - Entry `connect_changed`: run `fc.search(&text, opts, 1000)` where `opts = IntoGlib::into_glib(FindOptions::CASE_INSENSITIVE | FindOptions::WRAP_AROUND)`; if empty, `search_finish()` and clear status.
  - `Enter` = `search_next()`, `Shift+Enter` = `search_previous()`, `Esc` (via `KeyAction::HideUrlBar` chain) = close find bar if visible before falling through.
  - Wire `connect_found_text` (`"{n} matches"`) and `connect_failed_to_find_text` (`"0 matches"`) on active controller.

#### 2C. Reopen Closed Tab (`Ctrl+Shift+T`)
- Store `closed_tabs: RefCell<Vec<(String, String)>>` (cap 20) inside `BrowserExtras`.
- In `navigation.rs::close_tab`: before destroying tab, push `(url, title)` if not `about:home` and non-empty.
- On `KeyAction::ReopenClosedTab`: pop last URL and `self.open_tab(&url)`.

#### 2D. Bookmarks Store + UI (`src/store_bookmarks.rs`, `src/dialogs.rs`)
- **`src/store_bookmarks.rs`** (≤150 LOC):
  - Migration `8.0 bookmarks`:
    ```sql
    CREATE TABLE IF NOT EXISTS bookmarks (
      id INTEGER PRIMARY KEY,
      url TEXT NOT NULL UNIQUE,
      title TEXT NOT NULL,
      created_ms INTEGER NOT NULL
    );
    ```
  - Chain `crate::store_bookmarks::MIGRATIONS` in `store.rs::init`.
  - Methods on `Store`: `bookmark_add(&mut self, url, title, now_ms)`, `bookmark_remove(&mut self, url)`, `bookmark_exists(&self, url) -> bool`, `bookmark_list(&self) -> Result<Vec<BookmarkRow>, StoreError>`.
  - Unit tests: add/exists/list/remove/duplicate upsert.
- **Toolbar & Dialog**:
  - `Ctrl+D` / `btn_bookmark`: toggles bookmark for current active tab URL (ignores `about:*`), refreshes star button active/tooltip state.
  - In `src/dialogs.rs`: `show_bookmarks(app)` — modal GTK Dialog with search `Entry`, `ScrolledWindow` + `ListBox` of bookmarks (title + dimmed URL), click row to open tab, delete button per row.

#### 2E. History Viewer & Clear (`src/dialogs.rs`, `src/store_history.rs`)
- In `src/store_history.rs`: add `clear_history(&mut self) -> Result<(), StoreError>` (`DELETE FROM history`) and `search_history(&self, query: &str, limit: usize)`.
- In `src/dialogs.rs`: `show_history(app)` (`Ctrl+H` + burger menu) — modal GTK Dialog with search `Entry`, list of recent history rows (click opens in new tab), and "Clear History" button.

#### 2F. Downloads Manager UI (`src/download.rs`, `src/dialogs.rs`)
- In `src/download.rs`:
  - Add `pub struct DownloadItem { pub filename: String, pub path: PathBuf, pub progress: f64, pub done: bool, pub failed: bool }` stored in `downloads: Rc<RefCell<Vec<DownloadItem>>>` on `BrowserExtras`.
  - Update item progress/done/failed inside existing `connect_downloads` callbacks.
- In `src/dialogs.rs`: `show_downloads(app)` (`Ctrl+J` + burger menu) — modal GTK Dialog listing session downloads with filename, `%` or `"Done"`/`"Failed"`, "Open" (`gio::AppInfo::launch_default_for_uri`) and "Open Folder" button (`file://<download_dir>`).

#### 2G. DevTools (`F12` / `Ctrl+Shift+I`), Fullscreen (`F11`), Burger Menu Cleanup
- In `signals.rs::setup_web_view_settings`: call `s.set_enable_developer_extras(true);`.
- `KeyAction::ToggleDevTools`: on active view, `if let Some(insp) = v.inspector() { insp.show(); }`.
- `KeyAction::ToggleFullscreen`: track `is_fullscreen: Cell<bool>` in `BrowserExtras`; call `window.fullscreen()` / `window.unfullscreen()`.
- **`src/burger.rs`**:
  - Move `show_cheatsheet` into `src/dialogs.rs` (keeps `burger.rs` well under 250 LOC) and update shortcuts table to include all new shortcuts (`Ctrl+B/Alt+B`, `Alt+S`, `Ctrl+F`, `Ctrl+Shift+T`, `Ctrl+D`, `Ctrl+H`, `Ctrl+J`, `Alt+K`, `F11`, `F12`).
  - Add burger menu entries: **Bookmarks (`Ctrl+D`)**, **History (`Ctrl+H`)**, **Downloads (`Ctrl+J`)**, **Passwords (`Alt+K`)**, **Reopen Closed Tab (`Ctrl+Shift+T`)**, **Toggle Sidebar (`Ctrl+B`)**.

---

### Step 3 — Built-in Password Manager (OS Keyring + Zero Plaintext)

#### 3A. Metadata Store (`src/store_passwords.rs`, ≤140 LOC)
- Migration `8.0 credentials`:
  ```sql
  CREATE TABLE IF NOT EXISTS credentials (
    id INTEGER PRIMARY KEY,
    origin TEXT NOT NULL,
    username TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    UNIQUE(origin, username)
  );
  ```
- Chain `crate::store_passwords::MIGRATIONS` in `store.rs::init`.
- Methods on `Store`: `cred_upsert(&mut self, origin, username, now_ms)`, `cred_list(&self) -> Result<Vec<CredentialRow>, StoreError>`, `cred_for_origin(&self, origin) -> Result<Vec<CredentialRow>, StoreError>`, `cred_delete(&mut self, origin, username)`.
- Pure helper `pub fn extract_origin(url: &str) -> Option<String>` returning `scheme://host[:port]` only for `http://` and `https://` (unit-tested).

#### 3B. Keyring Backend & Form Bridge (`src/passwords.rs`, ≤230 LOC)
- **Keyring wrapper (using `/usr/bin/secret-tool`)**:
  - `keyring_store(origin, username, password) -> Result<(), String>`: spawns `secret-tool store --label "mmbrowser: {origin}" service mmbrowser origin {origin} username {username}`, writes `password` to `stdin` (NEVER argv!), checks exit status.
  - `keyring_lookup(origin, username) -> Result<Option<String>, String>`: spawns `secret-tool lookup service mmbrowser origin {origin} username {username}`, trims trailing newline from stdout.
  - `keyring_delete(origin, username) -> Result<(), String>`: spawns `secret-tool clear service mmbrowser origin {origin} username {username}`.
  - Never log passwords to stderr. Never store passwords in SQLite.
- **WebView Login Detection (`wire_password_capture`)**:
  - On each live WebView's `user_content_manager()`:
    - Register script message handler `"mmbAuth"` (`register_script_message_handler("mmbAuth")`).
    - Add `UserScript` (`UserContentInjectedFrames::TopFrame`, `UserScriptInjectionTime::End`) that attaches a `submit` listener on `document`: when a form containing `input[type="password"]` with non-empty `.value` submits, find best username input (`input[type="email"]`, `input[autocomplete="username"]`, or preceding visible `input[type="text"]`), and post `JSON.stringify({u: username, p: password})` to `window.webkit.messageHandlers.mmbAuth.postMessage(...)`.
    - In `connect_script_message_received`: read origin from `view.uri()` via `extract_origin`, parse JSON `{u, p}` (simple safe extractor without needing serde, since `serde` was dropped in `Cargo.toml`), ignore empty password or non-http(s), and show the **Save Password Banner** (`PasswordBar`).
- **Save / Autofill Banner (`PasswordBar`)**:
  - Non-blocking top-right overlay bar (`gtk::Box` with `.pw-bar`, `set_no_show_all(true)`), two modes:
    1. **Save prompt**: `"Save password for <username> on <origin>?"` + **Save** button (calls `keyring_store` + `cred_upsert`) + **Dismiss** button.
    2. **Autofill prompt** (shown on `LoadEvent::Finished` when `cred_for_origin(origin)` is non-empty AND page has a password input, or triggered via clicking `btn_passwords` / Fill button): `"Fill saved login (<username>)?"` + **Fill** button + **Dismiss** button.
  - **Autofill JS**: on explicit user click of **Fill**, fetch password via `keyring_lookup(origin, username)`, JSON-escape both strings safely (`json_escape` + escape `\n`/`\r`/`\u{2028}`/`\u{2029}`), and run `view.evaluate_javascript_future(...)` that fills the visible username + `input[type="password"]` fields and dispatches `input` + `change` events.

#### 3C. Password Manager Dialog (`src/passwords_ui.rs`, ≤220 LOC)
- `pub fn show_passwords_dialog(app: &Rc<BrowserApp>)`:
  - Modal GTK Dialog (`600x420`), search `Entry` filtering by origin/username, `ScrolledWindow` + `ListBox` of saved `CredentialRow`s.
  - Each row shows `origin`, `username`, and buttons:
    - **Fill** (if active tab origin matches, fills directly into active tab)
    - **Copy** (calls `keyring_lookup`, copies to `gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD)`)
    - **Delete** (calls `keyring_delete` + `cred_delete` + refreshes list)
  - Bottom **"Add Credential"** row/expander (Origin, Username, Password with `set_visibility(false)`, Save button) so user can also add/update credentials manually.
  - Status label at bottom to surface clear error messages (e.g., if Freedesktop Secret Service keyring is locked/unavailable).

---

### Step 4 — Docs & Minimal Verification
1. **`docs/DECISIONS.md`**: Add `D11 — Built-in Password Manager via OS Secret Service (owner override 2026-11-27)` documenting why it moved out of non-goals, zero new crates, zero plaintext in SQLite, zero steady-state RAM cost.
2. **`docs/VERIFIED-API.md`**: Append newly used `webkit2gtk-2.0.2` / `gtk 0.18` APIs listed above.
3. **`docs/ROADMAP.md`** + **`docs/CHANGELOG.md`**: Add Phase 8 entries & changelog summary.
4. **`src/ui.rs`**: Add concise CSS rules for `.find-bar`, `.pw-bar`, dialog lists (matching existing dark theme `#1b1b20` / `#22222a` / `#34343e`, `system-ui`, no gradients/glassmorphism).
5. **Verification (token-efficient, per owner request)**:
   - Run `cargo check` (fix any compiler errors).
   - Run `cargo test --lib` once to verify all existing + new unit tests pass.
   - Run `cargo clippy -- -D warnings` once to verify zero warnings.
   - Check D7 pure LOC counts on touched/created files.
   - **Do NOT run GUI labs / `verify.sh` / `soak.sh` / `run_task9_matrix.sh`**.
