# CHANGELOG — mmbrowser

## Phase 10.46 — Windows: links from other programs

- Starting mmbrowser with an address while it is open opens a tab in that window and brings it to the front.
  Before, it only said "mmbrowser is already running", so it could not be the default browser.
- Starting it without an address brings the open window to the front.

## Phase 10.45 — v0.1.6

- Linux: the ad blocker now follows the lists' exceptions. They were written before the block rules, and
  WebKit cancels only what comes before an exception, so none of them worked and some pages could break.
- Linux: the browser renews its ad block lists every 4 days while `adblock` is on, and right after an update
  that changes how they are converted. Before, only the install line downloaded them. New lists are used from
  the next start; that start compiles them for about 5 seconds, and blocks nothing until then.
- Linux: the install line says so when `python3`, which the lists need, is missing.
- README and Settings: the update check also runs shortly after each start, and the README says what the ad
  blocker on Linux does not do.
- Tests run on GitHub for every push, on Linux and Windows.
- Windows: before adding an extension that captures a tab's sound or picture (volume boosters, tab
  recorders), the question warns that it will probably not work here.
- Linux: Ctrl+Shift+Tab goes to the previous tab. It moved the focus to a toolbar button instead,
  because GTK gives that key another name.

## Phase 10.44 — Windows: Brave's ad block engine

- "Block ads and trackers" now follows whole filter rules (paths, kinds, exceptions) from EasyList,
  uBlock Origin and Brave, where it only knew whole hosts. It also hides ad boxes named for a site.
- The browser downloads the lists by itself and renews them every 4 days while the switch is on, from
  easylist.to, ublockorigin.github.io and raw.githubusercontent.com. The setup and the install line no
  longer do. This reaches copies that update automatically too.
- Costs about 8 MB of memory and 2 MB on disk for the program, and 16 MB for the lists.

## Phase 10.43 — Windows: YouTube's own ads

- With "Block ads and trackers" on, YouTube plays without ads and hides the ones between the videos,
  also in videos inside other pages. It works without the block lists.
- Turning the switch off or on reaches an open YouTube page when it is loaded again.
- After choosing another video, YouTube makes the player wait about 5 seconds where the ad would be.
- YouTube changes often and works against this; it can stop working until the next version.

## Phase 10.42 — Windows: sites that never go to sleep

- Menu > "Keep This Site Awake" for music, chat or a page that has to keep running. It also counts for
  the subdomains of the site. Settings > Memory lists the sites and removes them.
- Tabs of the last session still start asleep, whatever the list says.

## Phase 10.41 — Windows: private tabs

- Menu > New Private Tab, or Ctrl+Shift+N. No history, no site icon, not brought back at the next start.
  Cookies and site data are apart from the other tabs and go when the last private tab closes.
- What a private tab opens is private too. The toolbar says "Private" and the tab has its own mark.
- Private tabs do not go to sleep, because that would sign you out (D18).
- The repository has a `LICENSE` file (MIT, as the crates already said).

## Phase 10.40 — Windows: site icons, a fuller new tab page, a little motion

- Tabs, pins, bookmarks, history and address suggestions show the site's icon, or its first letter.
  Icons are stored on the computer only, and go when the site leaves the tabs, pins, bookmarks and history.
- The new tab page has "Your sites": the pinned ones, then the ones visited most.
- The current tab has the accent bar, a loading tab a turning mark, a playing tab a speaker.
- "Open" stands out on the download bar.
- Short motion where something changes (140 ms); none when Windows' animation effects are off.

## Phase 10.39 — Downloads: pick the place, and say when it is done

- Windows: every download opens the "Save as" dialog, which starts in the folder picked last. Before,
  files went to Downloads without a word. A new tab that only held a download closes itself.
- Linux: the question before a download has a "Save as…" button; "Save" still uses the usual folder.
- Both: a bar says when a file is downloaded or failed, with buttons to open it or its folder. When the
  window is not in front, Linux also sends a desktop notification and Windows flashes the taskbar button.
- Windows: a tab with a running download does not go to sleep.

## Phase 10.38 — Sign-in windows, and saved passwords on Windows

- A window a page opens (`window.open`) is still a tab, but now connected to that page on Linux and
  Windows: "Sign in with ..." can answer it and close itself, and closing it returns to that page.
- While such a popup (one that asks for a size) is open, it and the page behind it do not go to sleep.
- Windows: the engine offers to save passwords and fills them in. Settings has the switch and
  "Delete all"; there is no list of saved passwords. Deleting site data keeps them.
- Google itself may still refuse to sign in inside an embedded engine; nothing here hides that.

## Phase 10.37 — Windows: extensions from the Chrome Web Store

- Store pages show an "Add to mmbrowser" button: it downloads the extension, asks with its name and
  what it can access, and installs it. Menu > Extensions lists them: settings, on or off, remove.
- Not there: toolbar buttons and popups (the popup opens as a tab), updates of extensions (press the
  store button again), and old extensions the engine no longer runs (Manifest V2).

## Phase 10.36 — Sound when the window is shared (Discord)

- Linux: web processes run in a PID namespace and told PulseAudio they were process 2. Discord looks
  up that number, finds a kernel thread and leaves the sound out. They now give the browser's own PID.
- Windows: the sound service was a grandchild of `mmbrowser.exe`, too deep for a window share. It now
  runs inside the main WebView2 process. A crash in an audio driver can now take the engine down.

## Phase 10.35 — Windows: setup program

- `mmbrowser-setup.exe` in the release: installs without administrator rights, with a Start menu
  shortcut, the ad block lists and an entry in Settings > Apps to uninstall. Not signed.
- Clicking the address field again selects the whole address again; the second click lost it.
- All crates use Rust edition 2024, the newest stable one.
- `.omo/` and `.serena/` (working files of tools) are no longer in the repository.

## Phase 10.34 — Windows: bookmarks and history

- Bookmark button in the toolbar (Ctrl+D), and a Bookmarks page (Ctrl+Shift+O) with search and remove.
- Pages you visit are kept in the history (newest 5000, as on Linux). History page (Ctrl+H) by day,
  with search, delete one, and Delete all. Waking or restoring a tab is not a new visit.
- Bookmark folders, and import straight from the Brave, Chrome and Edge profiles on this PC.
- The address field suggests bookmarks and visited pages while you type.

## Phase 10.33 — Automatic update

- Linux and Windows check the GitHub releases once a day, verify the checksum and install the new
  version in the background (`update.rs`). It is used from the next start.
- On by default; Settings has the switch, the version, and a note when an update waits for a restart.
- Only a copy made by the install line updates itself. Source builds outside `~/.local` do not.

## Phase 10.32 — Windows: menu, Settings and one bar

- The Windows title bar is gone: the toolbar moves the window and holds minimize, maximize and close.
- Menu button (Alt+M): new tab, zoom, print, downloads, pin, sidebar, Settings, exit.
- Settings page (Ctrl+,): search engine, tab sleep time, most tabs awake, ad blocker, delete site data.
  Sleep, tab limit and ad blocker are written to `config.toml`; other lines and comments are kept.
- `--version` and `--help` on Linux read the version from `Cargo.toml`.

## Phase 10.31 — Windows: fewer web processes

- Owner saw 22 WebView2 processes and 2.2 GB. No leak was found: closing a view ends its processes.
  Each ad frame had a process of its own, and the page just left kept one.
- New ad blocker for Windows (`adblock.rs`): scripts and frames from EasyList/EasyPrivacy hosts are
  refused. `install.ps1` downloads the lists; `adblock = false` in the config turns it off.
- WebView2's back/forward page cache is off, as on Linux (D13): Back is a reload.
- Measured under Wine, web processes for the page after 9 s: kompas.com 8 before, 3 after;
  tribunnews.com 4-5 before, 2 after. Memory in MB was not stable enough there to report.

## Phase 10.30 — One-line install and release packages

- `install.sh` (Linux) and `install.ps1` (Windows) install or update from the latest GitHub release.
- `scripts/package-linux.sh` builds `dist/mmbrowser-linux-x64.tar.gz`. Published binaries no longer
  contain the builder's home folder path.

## Phase 10.29 — Windows build, first version

- New `crates/mmbrowser-win` on WebView2, with the Linux tab policy, storage, search and new tab page
  compiled from the same files. `scripts/build-windows.sh` builds it on Linux into
  `dist/mmbrowser-windows-x64.zip` (portable, no installer).
- Has: tabs with sleep and session restore, address and search field, pinned sites, full screen,
  shortcuts (Ctrl+T, W, L, R, B, Tab). Find, print, zoom, downloads and developer tools are WebView2's.
- Does not have yet: ad blocker, private tabs, passwords, bookmarks, history and Settings pages.
- `js_blocked` storage moved from `site_js.rs` to `store_js.rs`, and design tokens to
  `assets/tokens.css`, so both builds share them.

## Phase 10.28 — Interface redesign with the Hallmark skill

- New record of the design system: `DESIGN.md`. Copper, logo, system font and 4px radius are kept.
- Warm charcoal replaces the violet grey. The frame is one step lighter than the page, so the
  divider lines between toolbar, sidebar and page are gone.
- New tab page: search across the top, memory with an awake/asleep bar on the left, sleeping tabs
  grouped by age (last hour, last 24 hours, earlier) on the right.
- Settings rows are a label on the left and a control on the right; controls no longer stretch, and
  message lines take no room while empty.
- Styles moved out of Rust into `assets/home.css` and `assets/shell.css`.
- Text fields now show the focus ring (GTK draws no outline on them).
- Fixed: tabs restored at start were not dimmed as sleeping in the sidebar.
- Fixed: a GTK theme that colours labels directly could override the sidebar text colour.
- Fixed: the URL on error, TLS and HTTPS-only pages was too faint (3.7:1, now 6.8:1).

## Phase 10.27 — Browser pages inside the window, URL select-all

- Settings, Bookmarks, History, Downloads, Passwords, Site permissions, Site data, Zoom levels,
  Search tabs, Task Manager and Keyboard shortcuts open as pages in the window (new `panel.rs`) with
  a list of all pages on the left. Before, each was a modal dialog. They are GTK widgets, not web
  tabs: no web process, and the page is destroyed on close.
- Esc, Ctrl+W, Back, the close button, switching tab and navigating all leave the page.
- Settings are grouped in sections. The wheel scrolls the page and never changes a combo box or number.
- Empty lists say why they are empty.
- The click that enters the URL field selects the whole URL. Drag still selects a part.
- Removed the close, minimise and maximise buttons from the header bar.
- Still dialogs: file choosers, print, download confirmation, folder/workspace name prompts.
- New `--lab-pages`.

## Phase 10.26 — Homepage, buttons and icons redesign

- `about:home`: search field, memory in use with awake/asleep counts and the time they were taken,
  and the sleeping tabs (most recent first; Enter or click goes to the tab). Pinned sites appear only
  when the sidebar is hidden, or past the six it shows. Removed logo, greeting, clock, submit arrow
  and the random-colour initials.
- Fixed the active count, which showed 0 with one tab open.
- Tab links use `mmb-tab:<id>`, honoured only on the homepage and only for a user gesture.
- Accent is copper `#d98e5f` instead of `#7aa2f7`.
  The logo (`packaging/mmbrowser.svg`, `.png`, `.webp`) uses it too.
- Toolbar, workspace and pinned-site buttons have no filled boxes; the on-state is a copper bar.
  The menu button moved to the right corner.
- Icons redrawn with square ends and solid blocks. Every menu item now has its own icon; tests fail
  if two icons look alike or the menu uses one twice.

## Phase 10.25 — Release web processes of old pages, closed and suspended tabs

- Fixed a reference cycle in `passwords.rs`: the `mmbAuth` message handler held a strong clone of
  its own view, so every closed or suspended non-private tab kept its view and web process alive.
- New `proc_release.rs`: 5 s after a cross-site navigation, or after a tab is closed or suspended,
  clear WebKit's `MEMORY_CACHE`, which also ends the web processes WebKit retains for old pages.
  Trade-off (D13): Back to a previous site reloads it once those 5 s have passed.
- New `--lab-procrelease`: the old page's process exits after navigate, suspend and close
  (web PSS 177 -> 54, 198 -> 96, 214 -> 96 MB on fixture pages), the current page stays alive, Back works.
- Adblock: a refreshed `easylist-rules.json` is now compiled at the next start. Before, the first
  compiled cache was used forever. A broken rules file falls back to the old cache.
- Adblock: fixed a double free of the `GError` when loading or compiling a filter fails.

## Phase 10.22(c) — Systemd user scope desktop launcher

- Added `packaging/mmbrowser-launch.sh.in` (installed to `<prefix>/lib/mmbrowser/mmbrowser-launch`)
  to launch `mmbrowser` via `systemd-run --user --scope --collect --quiet --slice=app-mmbrowser.slice`
  (grouping only, no fixed `--unit=` so single-instance forwarding works, no cgroup memory cap).
- Falls back directly to the binary when `systemd-run` or `$XDG_RUNTIME_DIR/systemd/private` is
  absent, or when `MMB_NO_SYSTEMD_SCOPE=1`.
- Updated `packaging/mmbrowser.desktop.in` (`TryExec=@EXEC@`, `Exec=@LAUNCHER@ %u`),
  `scripts/install.sh`, and `scripts/uninstall.sh`; recorded decision in `docs/DECISIONS.md` (D12).

## Branding — Monogram MM logo (SVG, PNG, WebP)

- Replaced placeholder `packaging/mmbrowser.svg` with the symmetric flat-dark Monogram MM mark
  (`#1b1b20` / `#7aa2f7` / `#e6e6ea`, max 4px radius, no gradients) and added 512×512 exports
  `packaging/mmbrowser.png` and lossless `packaging/mmbrowser.webp`.
- Embedded the Monogram MM mark in `about:home` (`crates/mmbrowser/src/homepage.rs`) and `README.md`.

## Phase 10.24 — YouTube live memory investigation & pressure threshold tuning

- Investigated YouTube Live 1 GB+ single-tab RAM usage (`ROADMAP.md` 10.24): confirmed Intel VA-API
  hardware decode (`iHD_drv_video.so` + `gst-plugin-va`) works inside bwrap sandbox, `CacheModel`
  (`DocumentViewer` vs `WebBrowser`) saves 0 MB, and ~700 MB of `mmb-web` RSS (`WKFastMalloc`) is
  YouTube's Desktop Polymer SPA alone (`/embed/` video+MSE+VA uses 319.7 MB RSS / 255.4 MB PSS).
- `web_ctx.rs`: deduplicated `MemoryPressureSettings` construction across persistent and ephemeral
  contexts and set `conservative_threshold = 0.25` / `strict_threshold = 0.35` (keeping
  `kill_threshold = 1.0`) so WebKit reclaims memory earlier without crash-looping heavy pages.

## Phase 10 Review Fixes (H1, M1–M5, L1–L8)

- **JS / Safest enforcement (`web_policy.rs`, `privacy/security_level.rs`, `site_js.rs`, `private.rs`)**:
  removed per-site JS toggle from `connect_decide_policy` so cross-origin subframes cannot bypass a
  blocked main host; restricted no-host JS exemption strictly to `about:home`/`HOME_BASE_URI` so
  `Safest` blocks `data:`/`blob:`/`file:` JS; ensured `Safest` overrides per-site JS allow; kept
  ephemeral private-tab JS toggles in thread-local memory (zero SQLite writes, wiped on last close).
- **Favicon & download hygiene (`clear_data.rs`, `clear_on_exit.rs`, `dialogs.rs`, `download_ui.rs`)**:
  clear WebKit `FaviconDatabase` whenever history is cleared; unlink failed/cancelled ephemeral
  download placeholders and handle confirm-dialog destruction safely.
- **Single-instance & proxy hardening (`single_instance.rs`, `app.rs`, `privacy/proxy.rs`)**:
  stop listener and unlink socket before exit cleanup, stop spinning on non-`WouldBlock` `accept`
  errors, reject oversized (>4096 B) IPC URLs without `\n`, and fail closed on empty/invalid custom
  proxy URI (`socks5://127.0.0.1:0`).
- **Fingerprint, homepage, and mute polish (`privacy/fingerprint.rs`, `privacy/ui.rs`, `homepage.rs`, `tabs.rs`, `suspend.rs`, `lifecycle.rs`)**:
  distinct `BASE_UA` vs `FIXED_UA` with explicit restore; clarified Settings restart note;
  percent-decoded static search-form params; preserved tab muted state across suspend/resume.
- Added regression checks to `--lab-tor`, `--lab-private`, `--lab-single-instance`, and unit tests.

## Phase 10.11 — Bookmark folders (store, tree dialog, nested import/export)

- `store_bookmarks.rs`: added migration `10.11 bookmarks.folder` (`TEXT NOT NULL DEFAULT ''`),
  `clean_folder`, `Store::bookmark_set_folder`, and folder-aware `bookmark_import`/`bookmark_list`.
- `bookmarks_io.rs`: Netscape HTML parser now tracks `<H3>`/`<DL>` folder nesting instead of
  flattening; exporter emits nested `<DT><H3>...</H3><DL><p>...</DL><p>` trees for round-trip
  compatibility with Firefox and Chrome.
- `bookmarks_tree.rs` + `dialogs.rs`: replaced the flat bookmarks list with an expandable
  `gtk::TreeView` (`gtk::TreeStore`) supporting nested folders, search across title/URL/folder,
  Open, Move to Folder..., Delete, Import..., and Export....
- Extended `--lab-bookmarks` to 20 checks verifying Firefox folder preservation and export
  round-trip.

## Phase 10.8 / 10.9 / 10.10 — Proxy/Tor mode, security levels, and fingerprint reduction

- `privacy/proxy.rs` (10.8): Settings Proxy selector (`System`, `No proxy`, `Custom SOCKS5 / HTTP`,
  `Tor (127.0.0.1:9050)`) applied live to persistent and ephemeral `WebsiteDataManager`s via
  `set_network_proxy_settings`. Normalizes `socks5h://` to GLib GIO `socks5://` (remote DNS).
- `privacy/security_level.rs` (10.9): Settings Security level (`Standard` / `Safer` / `Safest`),
  applying WebGL, media click-to-play, and global web JavaScript live, plus `JSC_useJIT=0` at
  startup for Safer/Safest.
- `privacy/fingerprint.rs` + `web_ctx.rs` + `privacy/ui.rs` (10.10): fixed common UA, 200×100
  letterboxing margins on tab `Stack` allocation, WebGL off, and `WebContext` `time_zone_override("UTC")`
  at next start (also enabled in Tor mode), with "Not Tor Browser" disclaimer in Settings.
- New `--lab-tor` (`privacy/labs.rs`, 13 checks incl. in-process SOCKS5 `ATYP=0x03` remote-DNS
  proof) added to `scripts/runlabs.sh`.

## Phase 10.4 — Private tabs (ephemeral WebContext, zero persistence)

- `private.rs` + `web_ctx::build_ephemeral()`: separate ephemeral `WebsiteDataManager`/`WebContext`
  with sandbox, PSON, memory limit, TLS Fail, ITP, cookie policy, spellcheck, and `mmb-web` naming,
  but no persistent cookie store or favicon DB.
- Private tabs use negative in-memory IDs (`< 0`), display `[P]` accent labels (`Ctrl+Shift+N` and
  burger "New Private Tab"), keep child tabs/popups private, and never write to session SQLite,
  history, closed-tabs stack, password capture, downloads list, disk snapshots, or `site_zoom`.
- Closing the last private tab clears and drops the ephemeral `WebContext` (`private::maybe_wipe`).
- New `--lab-private` (`labs_private.rs`, 14 checks) added to `scripts/runlabs.sh`.

## Phase 10.7 — Clear data on exit and per-site JavaScript toggle

- `clear_on_exit.rs` + `settings_ui.rs` + `app.rs`: added "Clear on exit" checkboxes in Settings
  (cookies/site data, cache, browsing history; kv `exit_clear_site`/`exit_clear_cache`/
  `exit_clear_history`, default off). On clean exit, `BrowserApp::run` clears selected history
  and pumps `MainContext` (up to 3 s) for WebKit `WebsiteDataManager::clear` before WAL checkpoint.
- `site_js.rs` + `web_policy.rs` + `burger.rs` + `store_workspace.rs`: added SQLite table
  `js_blocked` (migration `10.7 js_blocked`), burger menu "JavaScript on this site" showing live
  `On`/`Off` status and reloading the active view on toggle, and pre-commit `set_enable_javascript`
  enforcement in `decide-policy` + `load-changed` (`Started`/`Redirected`).
- Extended `--lab-clear-data` to 19 checks covering per-site JS blocking/re-enabling on `/data.html`
  and synchronous exit clearing.

## Phase 10.5 / 10.6 — Tab mute indicator and spellcheck toggle

- `tab_mute.rs` + `menu_icons.rs` + `sidebar.rs` (10.5): added cairo-drawn `Volume`/`Muted`
  speaker indicator button on sidebar tab rows; visible whenever `is_playing_audio() || is_muted()`,
  click toggles `WebViewExt::set_is_muted`, preserved across split-view detach/reattach and hidden
  when suspended.
- `web_ctx.rs` + `settings_ui.rs` (10.6): enabled `WebContext` spell checking for
  `["id_ID", "id", "en_US", "en"]` with live Settings toggle "Spellcheck (Indonesian / English)"
  (kv `spellcheck`, default on).
- Extended `--lab-settings` to 19 checks covering spellcheck live toggle/persistence and tab mute
  toggle/visibility. Extracted `tab_order::wire_row` so `sidebar.rs` stays within D7.

## Phase 10.19 — Gate lab flags and test hooks behind Cargo feature `labs`

- `Cargo.toml`: added optional feature `labs` (disabled by default). All 19 `labs*` modules,
  `--lab-*` CLI flags and help text, `MMB_MOCK_CAPTURE`, `MM_RULES`, `MM_LAB_BLOCK`,
  `MM_DOWNLOAD_DIR`, `MM_SIMULATE_MEM_AVAILABLE_KB` (test/labs only), `lab_age_tokens`,
  `lab_loopback_is_remote`, and lab memory/cache overrides are omitted from normal builds.
- `scripts/verify.sh` builds, tests, and runs `clippy -D warnings` for both default and
  `--features labs` builds, and asserts the release binary's `--help` contains no `--lab-*`.
- `scripts/runlabs.sh` checks for `--features labs` before running labs.

## Phase 10.15 / 10.16 / 10.17 / 10.18 — Download, socket, password-world, and homepage hardening

- `download.rs` + `download_ui.rs` (10.15): strips Unicode bidi override/isolate characters from
  suggested filenames; removes `/tmp` fallback dir (uses 0700 `data_dir/downloads`); reserves
  destinations atomically via `O_CREAT|O_EXCL` (`reserve_unique_path` + `set_allow_overwrite(true)`);
  gates page-initiated downloads (`web_view().is_some()`) with an async Confirm download dialog in
  `decide-destination`. `--lab-downloads` extended with page-download prompt/cancel checks.
- `single_instance.rs` (10.16): uses verified non-symlink `0700` dir (`$XDG_RUNTIME_DIR/mmbrowser`
  or `resolve_data_dir()`, no `/tmp` fallback), sets `umask(0o077)` around `bind`, verifies peer
  UID via Linux `SO_PEERCRED`, and reads clients non-blocking on the GLib main loop with a 500 ms
  timeout so stalled clients never stall the UI. `--lab-single-instance` extended to 6 checks.
- `passwords.rs` + `passwords_keyring.rs` (10.17): moved password capture script, `mmbAuth`
  message handler, password-field probe, and autofill JS into isolated script world
  `mmb_auth_world`; `build_autofill_js` re-checks `window.location.origin` inside the script.
- `homepage.rs` + `store_pinned.rs` + `burger.rs` (10.18): escaped speed-dial `initials`, added
  `'` -> `&#39;` to `escape_attr`, and restricted pinned URLs to `http://`/`https://` without
  control characters (`is_allowed_pin_url`) at both store and render boundaries.

## Chrome polish — tokens, favicons, URL emphasis, homepage & sidebar polish

- `ui.rs`: unified GTK CSS around `@define-color` palette tokens (`bg`/`surface`/`surface_hi`/
  `border`/`fg`/`fg_dim`/`accent`), clamped chrome border-radius to max `4px` (AGENTS.md §4),
  added visible 2px `@accent` keyboard focus outlines, URL load progress bar accent styling,
  and sidebar right border.
- `favicon.rs` + `web_ctx.rs`: enabled persistent WebKit favicon database under
  `$XDG_CACHE_HOME/mmbrowser/favicons`; added 16×16 scaled favicons to live sidebar tab rows
  (preserved across split-view detach/reattach) and sidebar Essentials buttons.
- `url_emphasis.rs`: dims scheme/userinfo/port/path/query/fragment in the unfocused URL entry
  using Pango foreground alpha so the host stands out; clears while focused.
- `homepage.rs` + `search.rs`: synced `about:home` palette to GTK tokens, switched greeting
  clock to local time (`glib::DateTime::now_local`), and wired the search box to the configured
  search engine instead of hardcoded Google.
- `builder.rs` + `sidebar.rs`: decluttered HeaderBar (removed duplicate New Tab and Passwords
  buttons), placed `+ New Tab` directly beneath the tab list inside the scroll area, and fixed
  sidebar horizontal expansion (`sidebar-width` check added to `--lab-tabs`).
- Modularized `actions.rs`, `cli_help.rs`, `web_policy.rs`, `homepage_tests.rs`, `sidebar_ws.rs`,
  and `site_zoom.rs` so all touched files stay within D7 (≤250 pure LOC). Verified APIs recorded
  in `docs/VERIFIED-API.md`.

## Phase 10.20 / 10.21 / 10.22 — Cache cap, WAL checkpoint, mmb-web processes, Task Manager

- `cache_cap.rs`: at startup the WebKit disk cache (`$XDG_CACHE_HOME/mmbrowser/WebKitCache`) is
  measured with std::fs and cleared through the data manager when over the limit (default
  200 MB, Settings "Disk cache limit (MB)", kv `disk_cache_mb`, next start).
- `Store::checkpoint` (`PRAGMA wal_checkpoint(TRUNCATE)`) runs when the main loop ends.
  Closing the window now quits the loop (it did not before).
- New workspace crate `crates/mmb-webext`: a web extension that renames each web process to
  `mmb-web`. `crates/mmbrowser` is the workspace root, so `target/` stays where it was.
  `install.sh` installs it to `<prefix>/lib/mmbrowser/webext/`, `uninstall.sh` removes it.
- Task Manager (Shift+Esc, burger menu): UI, network and web processes with PID, PSS, RSS and
  total PSS, refreshed every 2 s. Shift+Esc no longer behaves like Esc.
- `verify.sh` builds, tests, formats and lints the whole workspace and checks the WAL is empty
  after a clean run. Labs `--lab-cache-cap` (5 checks), `--lab-procnames` (7).

## Phase 10.12 / 10.13 / 10.14 — Scheme guard, handoff gate, interstitial isolation

- `scheme_guard.rs`: pages can only open http/https/about:blank in new tabs; intent `scheme=`
  only http/https; main-frame backstop against page-started file:/data:/javascript: loads;
  typed URLs unchanged. WebKit already blocked the top-level navigations itself.
- mailto:/tel: need a user gesture, no `attach=`, one launch per 3 s per view.
- TLS / HTTPS-only interstitials use base `about:blank#mmbrowser-interstitial`; proceed tokens
  are single-use, 5 min TTL, bound to the view's `page_id`. Reload on an interstitial retries
  the failing URL.
- New `--lab-scheme-guard` (14 checks, launch stubbed); lab-tls and lab-https-only gained
  opaque-base, wrong-view, expiry and fresh-token checks. Fixture `/scheme.html`.

## Phase 10.1 / 10.3 / 10.23 — Sandbox, PSON, secure defaults, memory limit

- `web_ctx.rs`: one shared custom `WebContext` for every view, download, permission and
  data call (replaces `WebContext::default()` reads). It reuses the default context's
  `WebsiteDataManager`, so data/cache dirs are unchanged. Sandbox on (`MMB_NO_SANDBOX=1`
  turns it off), PSON on, TLS errors `fail`, ITP on.
- Settings: "Developer tools" (default off), "Block third-party cookies" (default on, live),
  "Web page memory limit (MB)" (default clamp(MemTotal/8, 512, 2048), next start).
- Memory pressure kill at the limit -> `ExceededMemoryLimit` -> 9.6 auto-reload.
- HTTPS-only starts on for new profiles only (state.db created in that run).
- Cookies now persist in `<data dir>/cookies.sqlite` (they were session-only before).
- `<a ping>` blocked by a click-capture user script (the 2.54 setting does nothing).
- Labs `--lab-sandbox` (12 checks), `--lab-memlimit` (4). Fixture server is now threaded and
  has `/3p.html`, `/3p-set`, `/echo-cookie`.

## Phase 9.16 — Bookmark import/export

- `bookmarks_io.rs`: Netscape bookmark HTML export/import via Import.../Export... buttons in the
  Bookmarks dialog (`FileChooserNative`). Pure `to_netscape` / `parse_netscape` with unit tests;
  import allows only http/https/file/about, dedupes by URL (`Store::bookmark_import`, one
  transaction), caps 20 MB / 50,000 entries, flattens folders and reports counts. No new crates.
- `--lab-bookmarks` (18 checks). AGENTS.md WebKit version corrected to 2.54.3.

## Phase 9.14 / 9.15 — Reader mode + page dark mode

- Reader mode: `Ctrl+Alt+R` + burger entry, `reader.rs`. Text-only extraction in JS, page rebuilt
  in Rust with `escape_html`, CSP blocks scripts; same key restores the original URL. No article
  shows a notice and leaves the page. `--lab-reader` (13 checks).
- Page dark mode: Settings toggle (kv `dark_pages`), burger per-site exception (table
  `dark_exceptions`, `store_dark.rs`), `dark_mode.rs`; stylesheet on `html.mmb-dark`, class set live
  from Rust. `--lab-dark` (15 checks).
- Fixture server: `/reader.html`, `/noarticle.html`, `/light.html`.

## Phase 9.12 / 9.13 — Per-site zoom + view source

- Zoom keyed by host: table `site_zoom` (migration "9.12 site_zoom"), `store_zoom.rs`,
  `site_zoom.rs`. Same-host tabs follow live; load-committed applies stored or 1.0.
  `tabs.zoom` still written, no longer read. Header zoom indicator (hidden at 100%, click
  resets), Settings "Zoom levels..." dialog. `--lab-site-zoom` (17 checks).
- View source: Ctrl+U + burger entry, `view_source.rs`; escaped `<pre>`, CSP blocks scripts,
  5 MB cap. Typed `view-source:` routed to the viewer (WebKitGTK shows "The URL can't be
  shown" natively). `--lab-view-source` (10 checks).
- Fixture server: `/source.html`.

## Phase 9.10 / 9.11 — Tab search + drag to reorder

- `tab_search.rs`: `Ctrl+Shift+A` (free before; `KeyAction::SearchTabs`, also burger "Search
  Tabs" and the shortcuts cheatsheet). Dialog lists all tabs of all workspaces with a
  "suspended" marker; `filter()` is a pure case-insensitive substring match on title or URL.
  Activation reuses `focus_tab` (workspace follows via the switch-page handler).
- `tab_order.rs` + `sidebar.rs`: rows are drag source/dest (`SAME_APP` target
  `application/x-mmb-tab`, payload = tab id); notebook pages are reorderable. The drop calls
  `reorder_tab` (deferred to idle) which `reorder_child`s the notebook page; the
  `page-reordered` handler keeps sidebar row, `row_ws` and `page_to_id` in step and persists.
  Scope: within one workspace; a split tab is un-split before a reorder.
- Store: migration "9.11 tabs.sort_order" (`INTEGER NOT NULL DEFAULT 0`), `Store::set_tab_order`,
  `Store::all()` now `ORDER BY sort_order, id`, `insert` assigns MAX+1. Legacy rows keep id order.
- `--lab-tabs` (`labs_tabs.rs`): filter, activation incl. workspace switch, reorder, notebook ==
  sidebar == `page_to_id` == store order, cross-workspace rejection, restart restore via a second
  `--tab-list` process on the same profile. A real mouse drag is not simulated.

## Phase 9.8 / 9.9 — Clear site data + HTTPS-only mode

- `clear_data.rs`: Settings "Clear browsing data" (checkboxes cookies+site data / cache /
  history, range last hour / 24 h / all time). Web data: `WebsiteDataManager::clear(types,
  GTimeSpan, ..)` on `WebContext::default().website_data_manager()` (the context every
  `WebView::new()` uses; persistent, lab asserts `!is_ephemeral`). History: new
  `Store::clear_history_since`. "Manage site data..." dialog: `fetch` + per-row `remove`.
  Nothing for passwords, bookmarks or site permissions is offered or touched. Nothing is
  checked by default; Clear with no box ticked does nothing.
- `https_only.rs`: kv `https_only` ("1" on, default off), Settings checkbox. Upgrade skips
  localhost, `*.localhost`, `*.local`, 127.0.0.0/8, ::1 and hosts allowed this session.
  Interstitial on `load-failed` / `load-failed-with-tls-errors` for an upgraded URL, or 10 s
  without a commit. `crash_tls::register_proceed` now serves both 9.7 and 9.9 (Pending.cert
  Some = cert exception, None = allow http for host). Upgraded TLS failures get the HTTPS-only
  page; a user-typed https URL still gets the 9.7 cert page (only upgrades are tracked).
- Known limits: WebKit has no main-frame flag on navigation actions, so link clicks and
  redirects are upgraded on load-changed Started/Redirected, after the first http request may
  have left; the 10 s timeout path is not covered by a lab; the explicit port is kept
  (http://h:8080 -> https://h:8080).
- Labs: `--lab-clear-data`, `--lab-https-only` (`labs_privacy.rs`; the latter treats
  loopback as remote via `https_only::lab_loopback_is_remote`, a no-op without that flag).
  `scripts/fixture_server.py` gained `/data.html`.

## Phase 9.6 / 9.7 — Crash auto-reload + certificate error page

- `crash_tls.rs`: `web-process-terminated` (Crashed, ExceededMemoryLimit) reloads `view.uri()`,
  fixing the stale creation-URL bug. Internal URIs and TerminatedByApi are not reloaded (nothing
  in the app calls terminate_web_process/try_close; suspension destroys the widget and clears
  `alive`). Crash again within 10 s of an auto-reload: no retry, crash page for the real URL.
  `error_page_html` Reload is now a link to the URL (was `location.reload()`, unreliable on
  `load_html` pages). Log lines: `[crash] ... auto-reloading <uri>` / `... not reloading`.
- TLS: `load-failed-with-tls-errors` paints a dark page (host, readable flags, "Proceed anyway
  (unsafe)"). Proceed token: 16 bytes from /dev/urandom (hex), stored in a thread-local map
  token -> (host, uri, cert), present only in the error page HTML as
  `mmbrowser-tls://proceed/<token>/<host>`. `signals.rs` policy handler consumes it: token must
  exist and host must match, else it is ignored (always `decision.ignore()`). One use. No token
  (urandom failure) -> no proceed link. Exception is WebKit's in-memory per-context list; nothing
  stored in the DB.
- `scripts/fixture_server.py [PORT] [--tls CERT KEY]`.
- `--lab-crash`, `--lab-tls` (`labs_crash.rs`), temp XDG dirs required.
- Known limits: pending tokens are not purged until used (a few bytes + a cert ref per TLS
  failure); the crash lab shells out to `kill`.

## Phase 9.5 — Default browser + single instance

- `packaging/mmbrowser.desktop.in`: `Exec=@EXEC@ %u`, `MimeType=text/html;application/xhtml+xml;
  x-scheme-handler/http;x-scheme-handler/https;` (desktop-file-validate clean).
- `single_instance.rs`: socket `$XDG_RUNTIME_DIR/mmbrowser-<hash of data dir>.sock` (fallback
  temp dir, mode 0600), so each profile has its own primary and labs on temp XDG dirs never
  collide with a real browser. Only `mmbrowser` / `mmbrowser <url>` (no flags) forwards; labs,
  `--verify`, `--tab-list`, `--url ...` start their own process. Wire format: client sends one
  line (URL, newlines stripped, empty = just raise), half-waits for `ok\n`; server reads at most
  4096 bytes, runs `normalize_url_input`, `open_tab` + `focus_tab`, `window.present()`, then acks.
  No ack within 500 ms -> the second process runs as a normal primary. Stale socket: connect
  fails, so unlink and bind. Primary removes the socket on clean exit.
- Settings: "Default browser" row, status label and "Make default browser" button; sets
  http, https and text/html via `DesktopAppInfo::new("mmbrowser.desktop")`; error label when the
  desktop file is not installed.
- `--lab-single-instance`: spawns itself with a URL and with no URL; checks exit 0, one new tab
  holding the URL, and no tab for the empty launch.
- Known limit: two launches within the same few ms can both become primary (no lock file).

## Phase 9.4 — Settings dialog + search engine choice

- `Ctrl+,` (`KeyAction::ShowSettings`), burger "Settings" (`Icon::Gear`) open
  `settings_ui::show_settings`: a `gtk::Grid` of label/control rows (add future settings
  as rows). Changes apply immediately; no restart, no RefCell borrow across `run()`.
- Search engine (DuckDuckGo default, Google, Bing, Brave, Startpage, Ecosia, Custom) in
  `search.rs`: templates use `%s`; custom must be http(s) and contain `%s` (invalid is
  rejected, previous choice kept). Persisted in `kv` (`search_engine`, `search_custom`),
  like `sidebar_visible`: it is runtime-changeable state, not file config.
- `sanitize::normalize_url_input(text, search_tmpl)` stays pure; callers pass
  `search::current_template(app)`. `MM_SEARCH_URL` and the old Bing default are gone
  (default is now DuckDuckGo). Omnibox bangs unchanged.
- Not in the dialog: tab suspension and download folder. `app.cfg`/`app.download_dir`
  are plain fields fixed at startup from `config.toml`/CLI; making them live needs
  Cell-wrapping the scheduler config, so the dialog says "edit config.toml (restart required)".
- `--lab-settings`: sets Google through `search::set_engine`, commits "hello world"
  via `commit_header_url`, checks URL + `view.uri()`, invalid-template rejection,
  custom template, and persistence through a second `Store` connection.

## Phase 9.3 — Print / Save as PDF

- `Ctrl+P` (`KeyAction::Print`) and burger "Print…" open the GTK print dialog for the
  focused live view (`printing::print_active`: `PrintOperation::new` + `run_dialog`);
  its "Print to File" printer produces the PDF, so there is no custom PDF UI.
  Suspended tab = no-op. The view is cloned out of `app.tabs` before the nested
  dialog loop; no `RefCell` borrow is held. `failed` is logged, never fatal.
- New `Icon::Print`, cheatsheet entry, keymap test.
- Page `window.print()` is left to WebKit's default `print` signal handler (not
  overridden, not exercised by a lab).
- `--lab-print`: prints a live view to a PDF through preset `PrintSettings`
  (`Print to File`, `output-uri`, `pdf`) with `print()`, asserts `finished` and `%PDF`.

## Phase 9.2 — Download cancel, retry, filename collisions

- Downloads dialog rows (`download::populate_downloads`, called from
  `dialogs::show_downloads`): in-progress rows get Cancel, failed/cancelled rows get
  Retry, finished rows keep Open (now via `gio::File::uri()`, so names with spaces
  or `(1)` open correctly). Rows rebuild when an item changes state; progress labels
  update in place on a 300 ms timer. No `RefCell` borrow is held while building
  widgets or in handlers (the list is snapshotted first).
- `failed` with `DownloadError::CancelledByUser` is labelled "Cancelled" (not
  Failed) and the partial file is deleted.
- Retry = `WebContext::download_uri(original uri)`, so it goes through the normal
  `download-started` wiring and appears as a new row. No resume (WebKitGTK has none).
- `download::unique_path`: existing destination gets `name (1).ext`, `(2)`... (unit test).
- `--lab-downloads` + `scripts/fixture_server.py` `/slow/<name>` (20 MB, ~6 s).

## Phase 9.1 — Site permissions

- `permissions.rs`: one `permission-request` handler per view (wired in
  `signals::configure_web_view`, so tabs and resumed tabs both get it). Handles
  UserMedia (camera/mic/screen), Geolocation, Notification, DeviceInfo; returns
  `false` for every other request type. Every handled request ends in exactly one
  `allow()`/`deny()`; non-http(s) origins are denied unprompted; a new request denies
  the pending one; Esc, Block, navigation start and view destroy deny; Allow
  re-checks the view's origin and takes the pending request out of its `RefCell`
  before calling WebKit/GTK.
- Screen share (`webkit_user_media_permission_is_for_display_device`, via the
  re-exported `webkit2gtk::ffi`) always prompts and is never stored or auto-answered.
- `store_permissions.rs`: `site_permissions(origin, kind, allow)` table + migration.
- Burger menu "Site permissions" dialog (list + Remove).
- Stored notification decisions are supplied on `initialize-notification-permissions`;
  `show-notification` is shown with `notify-send` (no GApplication is registered).
- `MMB_MOCK_CAPTURE=1` enables WebKit mock capture devices (test only);
  `--lab-perms` + `scripts/fixture_server.py` `/perms.html`.

## Phase 8 — Hideable Sidebar, Browser Parity & OS-Keyring Password Manager (2026-11-27)

- **Hideable left sidebar**: added `Icon::Sidebar` `ToggleButton` first in
  HeaderBar (`builder.rs`), `Ctrl+B` / `Alt+B` shortcut (`keymap.rs`),
  re-entrancy-safe `set_sidebar_visible` (`sidebar.rs`) persisted in `kv`
  `"sidebar_visible"`, with `set_no_show_all(true)` so startup `show_all()`
  preserves hidden state.
- **Navigation chrome (`page_state.rs`)**: live Back/Forward sensitivity,
  Reload↔Stop icon/tooltip toggle + `stop_loading()`, and URL bar built-in
  `set_progress_fraction` synced on tab open, switch, split focus, and resume.
- **Find in page (`findbar.rs`)**: bottom-right overlay bar (`Ctrl+F`) backed
  by `WebKitFindController` with incremental search, `Enter`/`Shift+Enter`
  navigation, `Esc` dismiss, and match counter.
- **Everyday browser parity**: Reopen Closed Tab (`Ctrl+Shift+T`, stack cap 20);
  Bookmarks SQLite table + `Ctrl+D`/star toggle + modal dialog (`store_bookmarks.rs`,
  `dialogs.rs`); History search + Clear History (`Ctrl+H`, `store_history.rs`);
  session Downloads list with Open File / Open Folder (`Ctrl+J`, `download.rs`);
  DevTools (`F12`/`Ctrl+Shift+I`), Fullscreen (`F11`), refreshed burger menu
  and Shortcuts cheatsheet.
- **Built-in Password Manager (D11)**: metadata-only SQLite `credentials` table
  (`store_passwords.rs`), OS Secret Service backend via `/usr/bin/secret-tool`
  passing secrets strictly on `stdin` (`passwords.rs`), top-frame submit
  capture (`mmbAuth`) + Save/Autofill `PasswordBar`, and modal manager dialog
  (`Alt+K`, `passwords_ui.rs`) with search, Fill, Copy, Delete, and Add.
- Zero new crates in `Cargo.toml`; Phase 5.3 `FORM_CAPTURE_JS` untouched; all
  production `.rs` files kept within D7 (`<= 250` pure LOC).

## Phase 7.6 — Concurrency/race audit (2026-11-24)

- `docs/RACE-AUDIT.md`: inventory of every `async fn`/`spawn_local` site in
  lifecycle/navigation/split/urlbar plus findings and residual risks.
- **Close during suspend** (real panic): `suspend()` awaited scroll/form/snapshot
  captures and then did `tabs.get(&id).unwrap()`; `close_tab()` had already removed
  the row and destroyed the view, so closing a `Suspending` tab aborted the UI and
  double-destroyed the view (plus an orphan PNG). Fixed with a RAII `SuspendGuard`,
  a presence re-check (`still_present`, same view) after **every** await, `let-else`
  instead of `unwrap`, and `close_tab() -> cancel_suspend()`.
- **Stale in-flight token**: SQLite can reuse a closed row's id; a late suspend
  future could clear the in-flight entry of a new suspend for that id. The guard now
  stores `id -> SuspendToken` and only finishes its own token (unit test
  `stale_token_does_not_clear_new_suspend`).
- **decide→execute staleness**: the scheduler decides on a snapshot; the user can
  focus/pin/start media/close before the command runs, and can come back during the
  captures. `suspendable_view()` re-checks at entry and `suspend_still_wanted()` at
  the commit point, restoring the previous state — I2/I3/I4 hold.
- Audited without changes: close during Loading / deferred resume (resume has no
  await), split reparenting (Live|Sus only), RefCell-across-await (none left),
  media probe after destroy (refcounted, errors ignored).
- New regression labs: `--lab-close-suspend` (busy page blocks the JS thread so the
  tab is provably `Suspending` when closed) and `--lab-stress` (30 tabs, 200
  deterministic randomized lifecycle ops). Matrix is now 14/14; 111 unit tests.

## Phase 7.7 — Smart memory policy: startup peak + idle clock (2026-11-24)

- `startup.rs`: a startup seed now admits **one live tab** (`STARTUP_LIVE_TABS`);
  the other seeded tabs are persisted placeholders (row `live=0`, sidebar row,
  click-to-open pane, no WebView/web process/network). Session restore already
  behaved this way; CLI seeding and first run now match it. Measured startup
  cost with 6 seeded tabs: 1904 MB → 582 MB RSS (860 → 372 MB PSS); the pure
  startup value with all-iana tabs is 1824 → 631 MB. Peak over a 5-min run
  (split resumes a second tab): 1876 → 926 MB.
- `last_focus` no longer moves on `load-changed`; it is written only by user
  intent (open/switch/close-promote/split/URL commit). Previously a background
  page that reloaded or navigated on its own never became idle. Regression:
  `scripts/lab_idle.sh` — before: 16 self-reloads, 0 suspends → FAIL; after:
  suspended, `tabs.live=0` → PASS.
- `scheduler::decide()` treats `Loading` as idle-eligible (`can_timeout`), so a
  background load that never finishes cannot pin a web process. I2/I3/I4 still
  protect focused/pinned/media tabs; admission still never evicts Loading.
- `reload.rs`: Reload on a suspended or lazy tab opens it through the resume
  path instead of doing nothing (also keeps the adblock lab working with lazily
  seeded tabs).
- `[perf]` load-time lines + `scripts/lab_latency.sh`. Same fixture workload:
  first open 241 → 242 ms avg, resume 134 → 135 ms avg (8 runs each) — no
  regression. `scripts/soak.sh` now isolates `XDG_CACHE_HOME`/`XDG_CONFIG_HOME`,
  takes `MMB_BIN`/`SOAK_URL*` overrides, and records the tab count so human
  interaction invalidates a run instead of silently skewing it.
- Scheduler unit tests: `Loading` timeout + protected-Loading cases (110 tests
  green), clippy clean.
- Harness: `verify.sh` now isolates `XDG_DATA_HOME`/`XDG_CONFIG_HOME`/`XDG_CACHE_HOME`
  for its CLI smoke checks (a sandboxed or shared machine can no longer read/write the
  real profile there); `run_task9_matrix.sh` classifies a scenario by the lab's
  `SUMMARY:` line instead of any `FAIL` substring, so MESA's
  `VK_ERROR_INITIALIZATION_FAILED` no longer fails the spike probe. Matrix 12/12.
- `--lab-10tab` now drives admission through focus/resume (lazy seeding made the old
  sleep-and-count pass trivially): 9 resumes, 5 LRU evictions, `live=5`, PASS.

## Phase 7 — Zen gaps closed (2026-11-23)

- 7.1: URL bar, Ctrl+W, reload, zoom and pin act on the split pane last clicked
  (`split::target`).
- 7.2: last workspace and split pair persist across restarts (`kv` table, migration "7.2 kv").
- 7.3: right-click a workspace button for Rename / Delete (tabs merge into the first
  space); right-click a tab row for "Move to <workspace>".
- 7.4: header-bar split button (same action as Alt+S) and a draggable divider (`gtk::Paned`).
- 7.5: `scripts/soak.sh` long-run RSS+PSS sampler for our own release build.

## Phase 6.3 — Split view (2026-11-23)

- `split.rs`: Alt+S shows the neighbouring tab (same workspace) in a right-hand
  pane; both panes count as focused for the scheduler (I3), so neither is suspended.
- Split tab is detached from notebook + sidebar, re-appended on exit; closing the
  last neighbour or switching workspace ends the split.

## Phase 5.5 — xdg-portal file picker (2026-11-23)

- `main.rs` sets `GTK_USE_PORTAL=1` before `gtk::init` (unless already set) so
  WebKit's `<input type=file>` chooser goes through xdg-desktop-portal on
  Hyprland/Wayland instead of an in-process GTK dialog.

## Phase 5.3 — Form-field snapshot & store modularization (2026-10-13)

- Implemented non-sensitive form input capture (`capture_form_fields`) and restoration
  (`restore_form_fields`) in `capture.rs`.
- Enforced strict security invariants: `input[type="password"]`, `input[type="hidden"]`,
  `input[type="file"]`, and fields with `autocomplete` containing `password`, `cc-`, or
  `credit-card` are **NEVER captured or restored**.
- Added SQLite schema migration `"5.3 tabs.form_data"`, storing serialized field data in
  `state.db` under protected `$XDG_DATA_HOME/mmbrowser` (permissions mode 0700).
- Restored captured form fields on tab resume (`LoadEvent::Finished`) and immediately
  cleared persisted form data from SQLite.
- Modularized `store.rs` by extracting `store_pinned.rs` and `store_history.rs`, bringing
  100% of all 26 source files in `crates/mmbrowser/src/` into strict compliance with
  D7 (<= 250 pure LOC).

## Phase 5.2 — Media keep-alive guard (2026-10-13)

- Implemented media playback detection combining native WebKit `is_playing_audio()`
  notification and DOM JavaScript probe (`probe_media_playing`) for `<video>` and
  `<audio>` elements.
- Added `media_playing` state tracking to `Tab` (`tabs.rs`) and `TabMeta` (`scheduler.rs`).
- Enforced invariant I4 in `scheduler.rs`: tabs with active audio/video playback are
  never auto-suspended by idle timeout, cap enforcement, or memory backpressure.
- Wired `connect_is_playing_audio_notify` in `capture.rs` and periodic DOM media probe
  in `lifecycle::tick`.
- All modules verified within strict D7 limit (<= 250 pure LOC).

## Phase 5.1 — Memory backpressure & adaptive scheduler tick (2026-10-13)

- Added `/proc/meminfo` `MemAvailable` reader in `procstat.rs` with
  `MM_SIMULATE_MEM_AVAILABLE_KB` override for deterministic testing.
- Added `mem_backpressure_mb` setting in `config.toml` (default: auto =
  min(1500 MB, 10% of MemTotal); 0 disables).
- Implemented aggressive scheduler eviction in `scheduler.rs`: when system memory
  is below the threshold, all unfocused, non-keep-alive tabs are evicted immediately
  in LRU order while strictly preserving invariant I2 (keep-alive) and I3 (focused tab).
- Clamped admission live tab cap to 1 during memory backpressure to prevent memory
  exhaustion when opening or resuming tabs.
- Added adaptive scheduler tick in `signals.rs`: increases evaluation frequency
  from 5s to 2s under backpressure, then smoothly returns to 5s once memory
  pressure clears.
- Modularized `restore_tabs` from `app.rs` into `tabs.rs` to keep all modified
  modules strictly <= 250 pure LOC per D7.

## Phase 5.0 — Homepage and browser menu (2026-09-18)

- Added `about:home` as the default new-tab page. It renders a self-contained,
  dark HTML homepage with DuckDuckGo search, DDG bangs, persisted speed-dial
  sites, and explicit PSS/RSS memory figures.
- Added omnibox `@ddg`, `@duck`, `@yt`, `@gh`, and `@wiki` shortcuts.
- Added a HeaderBar menu with keyboard shortcuts, session export, data saver,
  current-site pinning, and in-tab homepage navigation via Alt+M.
- Added the SQLite `pinned_sites` schema migration and first-run defaults for
  GitHub, YouTube, and Docs.rs.
- Fixed the `about:home` load-failure loop: WebKit rejects `about:home` as a
  `load_html()` base URI ("The URL can't be shown"), and the load-failed
  handler re-rendered the error page with that same rejected base on every
  iteration. Internal pages now load under an accepted base, and synthetic-page
  failures are classified as ignorable instead of being painted as errors;
  reload and resume keep re-rendering the homepage, and real network failures
  still show the error page.

## Phase 4.8 — WebKit navigation policy, new-window target handling & YouTube compatibility (2026-09-18)

- **Search & Navigation Compatibility**:
  - Intercepted `decide-policy` (`PolicyDecisionType::NewWindowAction` and `NavigationAction`) and `connect_create` on `WebView` instances. Links with `target="_blank"` or new window requests now open cleanly in a new tab instead of triggering `WEBKIT_POLICY_ERROR_CANNOT_SHOW_URI` ("The URL can't be shown").
  - Implemented intent URL parsing and conversion (`resolve_intent_url`): translates `intent://...` and `vnd.youtube:...` scheme redirects into canonical HTTPS YouTube and web URLs.
  - Ignored non-fatal `NetworkError::Cancelled` and `PolicyError::FrameLoadInterruptedByPolicyChange` in `connect_load_failed` so that standard HTTP redirects (such as YouTube's `?themeRefresh=1`) do not prematurely display error pages.
  - Set default search provider to Bing (`https://www.bing.com/search?q={}`), which reliably resolves queries in Indonesia without triggering Google's bot/CAPTCHA interstitial on WebKitGTK.
  - Configured WebKit settings for modern web standards: enabled MediaSource, WebAudio, MediaStream, hardware acceleration on demand, and modern browser User-Agent.
  - Added support for positional URL CLI arguments (`mmbrowser <URL>`).

## Phase 4.7 — Desktop launcher and installer (2026-09-17)

- Added `scripts/install.sh`: installs the release binary, a scalable icon under
  the hicolor theme, and a validated `mmbrowser.desktop` entry into `~/.local`
  by default (or `--prefix /usr/local`), then refreshes the desktop database
  and icon cache and runs `--version` / `--verify` as a post-install smoke check.
  Adblock lists are never fetched implicitly; `--with-filters` is the explicit
  opt-in so a first run stays offline-safe.
- Added `scripts/uninstall.sh`; `--purge` additionally removes browser state
  (`$XDG_DATA_HOME/mmbrowser` and `$XDG_CONFIG_HOME/mmbrowser`), default keeps it.
- Added `packaging/mmbrowser.desktop.in` and `packaging/mmbrowser.svg`
  (flat colors, square corners, no emoji per AGENTS.md UI constraints).
- Verified by a sandboxed install to a temporary prefix: `desktop-file-validate`
  passes, `--version` and `--verify` succeed, uninstall removes exactly the three
  installed files, and `--help` / unknown-flag handling are correct.

## Phase 4.6 — Readiness Audit, Hardening & Modularization (2026-09-17)

- **Systemic Audit & Architecture Hardening**:
  - Restored clean compilable baseline across dev, release, and tests.
  - Implemented pure scheduler admission seam (`decide_admission`, `decide_idle_tick`) with atomic `TabState` tracking (`Loading`, `Live`, `Suspended`), in-flight duplicate suspend suppression, and pinned/loading tab protection.
  - Hardened tab close lifecycle: proper tab deletion, snapshot file unlinking, and dynamic page-to-id reindexing.
  - SQLite persistence hardening: added `idx_history_visited` descending index, suppressed benign duplicate column migration warnings, and ensured isolated directory permissions (0700).
  - Security boundaries: added HTML entity escaping for XSS prevention on error pages, URL normalization rules, download filename path traversal sanitization, and valid content-blocker rule JSON escaping.
  - Adblock FFI lifecycle: panic-free C callbacks, proper `GError` deallocation via `g_error_free`, and manager detachment on view destruction.
- **Production Modularization (LOC <= 250 rule)**:
  - Decomposed oversized files into targeted submodules under `src/`: `builder.rs`, `lifecycle.rs`, `navigation.rs`, `signals.rs`, `tabs.rs`, `ui.rs`, `capture.rs`, `download.rs`, `keymap.rs`, `labs.rs`, `procstat.rs`, `sanitize.rs`, `snapshot.rs`, `urlbar.rs`, plus the `adblock/` directory (`mod.rs`, `engine.rs`, `rules.rs`). Every touched production file complies with pure-LOC <= 250.
- **Deterministic Test Harness & Verification Matrix**:
  - Added deterministic CLI options (`--verify`, `--tab-list`, `--tabs`, `--url`, `--url2`, `--url3`, `--max-live`, `--suspend-after`, `--run-for`, `--lab-*`).
  - Added `scripts/verify.sh` running 7 comprehensive quality gates.
  - Added `scripts/run_task9_matrix.sh` executing complete 12/12 GTK/WebKit acceptance matrix (keys, urlbar, resume, zoom, 10-tab cap, close middle, adblock block/control, spike, malformed TOML, missing snapshot, SIGKILL recovery).
  - Added `scripts/record_task10_d0_budget.sh` verifying D0 budget (10 open tabs, 5 live tabs at 333 MB PSS, dropping to 377 MB RSS / 224 MB PSS at steady state).

## Phase 4.2 — adblock (2026-09-02)

- Content filtering via `WebKitUserContentFilterStore` (raw FFI: the
  webkit2gtk 2.0.2 crate does not generate the type; signatures grep-proven
  into docs/VERIFIED-API.md first). Filters compile once into WebKit's
  binary cache on first launch (save_from_file), later starts load the
  compiled form.
- Filter source: EasyList + EasyPrivacy network rules converted to
  WebKitGTK content-blocker JSON by scripts/easylist_convert.py
  (105k rules; elemhide + option rules skipped in v1). Fetch/refresh via
  scripts/fetch-filters.sh -> $XDG_DATA_HOME/mmbrowser/filters/.
- Attach order invariant: filter attached to each view's
  user_content_manager BEFORE the first load_uri (open_tab AND the
  resume-rebuilt view path).
- Discovery recorded in VERIFIED-API.md: WebKit enforces content-filter
  blocks SILENTLY (no WebResource::failed / PolicyError signal), so the
  acceptance lab reads page state instead: --lab-adblock serves 3 local
  pages that load blocked.js and sets a flag from the script's onload;
  blocked-run 3/3 PASS (page=ok script=never) + MM_LAB_BLOCK=none control
  run (script=loaded) proves the block comes from the filter.
- mem_probe A/B (probe during steady state, filter state proven from
  stderr): adblock OFF 747 MB, ON 723 MB — delta ~0, within the
  AGENTS.md §3 budget (filter compiles in the web process).
- 30 tests green, clippy clean.

## Phase 4.1 — keyboard-driven tabs (2026-09-02)

- Pure keymap `map_key` + `handle_key_action` dispatch shared by the
  toplevel key handler and the `--lab-keys` driver. Ctrl+T/W/L,
  Ctrl+Tab(+Shift) cycles, Alt+1..9 jumps, Escape hides url bar.
- `--tab-list 1`: JSON lines {id,page,title,url,live} on stdout, read
  from the tabs table (no widgets needed); all app diagnostics moved to
  stderr so rofi/jq get clean data: `mmbrowser --tab-list 1 | jq -r .url`.
- Lab fixes found on the way: seeded-tab focus never set (switch_page
  fired before page_to_id was populated; set_current_page no-op) —
  open_tab now sets focus + touch_focus explicitly; GTK3 page appended
  after show_all is invisible until shown; RefCell borrow scopes
  tightened in close_tab/commit_url_bar/switch_page; wire_history now
  attached to every view including resume-rebuilt ones.
- 30 unit tests green (incl. 6 keymap tests), clippy clean, --lab-keys
  6/6 PASS, --lab-urlbar regression PASS (uri-after-commit + history).

## Phase 3.4 — kill-loop crash recovery (2026-09-01)

- Verified (no code change needed): suspend persists the DB row BEFORE
  destroying the view, so the classic "killed between destroy and DB
  write" window does not exist. The real worst case — SIGKILL before
  mark_suspended — leaves live=1 rows, which the 3.1 restore normalizes
  and restores from URL alone.
- Scripted kill loop: 10x SIGKILL at 3-14s (pre- and post-suspend), same
  DB across relaunches: no lost URLs, final relaunch restores all tabs as
  suspended snapshots with zero auto-resume.

## Phase 3.3 — history + Ctrl+L typeahead (2026-09-01)

- History table fills on every COMMITTED load (http only; about:blank and
  crash error pages excluded). <title> notify backfills the newest
  title-less row for that URL (store.set_history_title).
- Ctrl+L opens a url bar floating over the content (gtk::Overlay,
  no_show_all): EntryCompletion typeahead over the 50 newest history rows
  ("title — url" display). Enter or picking a row navigates the focused
  tab: dotted/scheme text becomes https://, plain words search DDG.
  Committing on a suspended tab rewrites the row URL (store.set_url) and
  resumes from the new URL.
- Scroll-restore refactor: Tab.pending_scroll replaces the baked-in
  closure value — one load-changed hook serves every navigation, fresh
  navigations zero it (fixes latent stale-scroll bug on in-tab navigation).
- Lab driver --lab-urlbar for acceptance.

## Phase 3.2 — config.toml (2026-09-01)

- New `src/config.rs`: parses `$XDG_CONFIG_HOME/mmbrowser/config.toml`
  (max_live_tabs, suspend_after_secs, restore_mode, adblock). Pure
  `parse_str` returns (Config, warnings) — unit-testable; `load()` prints
  warnings to stderr. Missing file = silent defaults; unknown key / wrong
  type / out-of-range / invalid TOML = warn + default for that key, never
  a panic. restore_mode "last-session"/"empty" parse but warn as not
  implemented (Snapshots is the only wired mode).
- Layering: config file < CLI flags (`--max-live`, `--suspend-after`
  override the file when given) so labs keep working unchanged.
- Startup log now prints the config path actually used.

## Phase 3.1 — session restore (2026-09-01)

- Startup rebuilds the tab strip from the DB as suspended SnapshotPanes
  (no WebView, no load): zero web+network processes until a tab is clicked.
  Restore runs before connect_signals; `resume_armed` one-shot idle gate
  makes GTK's show_all auto-switch_page(0) a non-event — only real user
  clicks resume (§5: never auto-live).
- §5 invariant enforced at restore: leftover live=1 rows (previous run
  SIGKILLed) are normalized to suspended in the DB.
- Bug fix (found by 2.4 regression on cold cache): scroll restore hook
  moved LoadEvent::Committed -> Finished. At COMMITTED a big page is still
  growing; scrollTo(1500) clamped to 577 on Wikipedia. Now delta 0px cold.
- main.rs: CLI seeding only on fresh profile or explicit --tabs (labs).

## Phase 2.5 — crash isolation (2026-09-01)

- `web-process-terminated` handler per view: on crash, that tab alone paints
  a dark error page (system-ui, 4px) with a Reload link; UI process and
  other tabs unaffected (kill -9 lab: `[crash] reason Crashed`, UI ALIVE).
- Per-tab `alive` Cell distinguishes intentional teardown (suspend/close)
  from real crashes — no false error page during suspend (0 [crash] lines
  in the suspend lab run).

## Phase 2.3–2.4 — real suspend/resume (2026-09-01)

- `app.rs`: BrowserApp — notebook pages are `gtk::Stack` (live view XOR
  snapshot pane, invariant I4). Scheduler tick (5s) drives the §3 suspend
  path: capture scrollY+title via `evaluate_javascript_future` (2s timeout),
  snapshot to PNG, persist row (live=0), destroy view. Lab: 4 tabs -> 1 web
  process, TOTAL 413 MB (mem_probe), 3 PNGs + DB rows verified.
- Resume path (§3): switching to a suspended tab loads a fresh view;
  on `load-changed == COMMITTED` restores scroll via JS, skipped when the
  URL has a `#fragment` (WebKit restores anchors itself). Lab: scrollY
  1500 -> suspend -> resume -> 1500 (delta 0px, target ±50px).
- `procstat.rs`: /proc PSS/RSS readers for the in-app memory log.
- New deps (see DEPENDENCIES.md): javascriptcore-rs 1.1, futures-util 0.3
  (both unify with existing transitive deps — no new compiled code).
- Lab hooks in main.rs: `--tabs/--url/--url2/--suspend-after/--max-live/
  --run-for/--lab-resume`.
- API gotchas recorded in VERIFIED-API.md (Option<Result<..>> folding).

## Phase 2.1–2.2 — store + scheduler (2026-09-01)

- `store.rs`: rusqlite WAL, tabs/history schema (§5), 8 tests.
- `scheduler.rs`: pure `decide(&[TabMeta], now, cfg)`, invariants I1–I3,
  9 tests. I2/I3 > I1 precedence documented.

## Phase 1 — spike (2026-09-01)

- Destroy-view returns RAM: web RSS 701->470 MB, procs 3->2. Green-lit.
- Snapshot -> PNG proven. PSS added as honest per-tab metric.

## Phase 0 — toolchain (2026-09-01)

- Rust + workspace scaffold, pinned deps link-checked vs system
  webkit2gtk-4.1 / gtk 3.24.52. `scripts/mem_probe.sh`.
