# Plan: Homepage (`about:home`) + Burger Menu

> Status: **COMPLETED**  
> Target commit: Phase 5.0

---

## Scope (confirmed dari brainstorming)

| # | Fitur | File utama |
|---|-------|-----------|
| A | `about:home` — halaman new tab HTML | `src/homepage.rs` (baru) |
| B | DuckDuckGo search bar di homepage | `src/homepage.rs` |
| C | DDG Bangs (`!yt`, `!gh`, `!wiki`) di homepage search | `src/homepage.rs` + `src/sanitize.rs` |
| D | Speed Dial — pinned shortcuts grid | `src/homepage.rs` + `src/store.rs` |
| E | Memory dashboard di homepage | `src/homepage.rs` + `src/procstat.rs` |
| F | Burger menu button di HeaderBar | `src/builder.rs` + `src/app.rs` |
| G | Keyboard Cheatsheet di burger popup | `src/burger.rs` (baru) |
| H | Export session (URLs ke file) di burger | `src/burger.rs` |
| I | "Hemat Data" mode toggle (blokir gambar) di burger | `src/burger.rs` + `src/signals.rs` |
| J | Omnibox Bangs (`@ddg`, `@yt`, `@gh`) di URL bar | `src/sanitize.rs` |
| K | New tab buka `about:home` bukan `about:blank` | `src/app.rs` + `src/navigation.rs` |

---

## Fase implementasi

### Fase 5.0-A — `src/homepage.rs` + routing `about:home`

**Tujuan**: ketik `about:home` atau buka tab baru → tampilkan halaman HTML yang dirender via `load_html()`.

**Detail teknis**:
- Buat `src/homepage.rs` dengan fungsi:
  ```rust
  pub(crate) fn render(store: &Store, procstat: bool) -> String
  ```
  Return value: full HTML string, inline CSS, tidak ada external resource.
- HTML structure:
  ```
  <body dark bg=#1a1a1a>
    <header> greeting (jam + nama hari) </header>
    <section class=search>  ← DDG search input </section>
    <section class=dial>    ← Speed Dial grid </section>
    <section class=stats>   ← Memory dashboard </section>
  </body>
  ```
- **Style constraint** (AGENTS.md): `font-family: system-ui`, dark theme (`#1a1a1a` bg, `#e0e0e0` text), border-radius max 4px, no gradients.
- CSS semua inline di satu `<style>` tag di `<head>`.
- **Tidak ada file eksternal**, tidak ada JS fetch — halaman harus bisa ditampilkan dari string.

**Routing**:
- Di `src/navigation.rs` → `open_tab()`: ubah fallback dari `"about:blank"` menjadi `"about:home"`.
- Di `src/lifecycle.rs` → intercept sebelum `load_uri()`:
  ```rust
  if url == "about:home" {
      let html = crate::homepage::render(&store, true);
      view.load_html(&html, Some("about:home"));
      return;
  }
  ```
- Di `src/signals.rs` → `connect_load_changed` / policy decision: URL `about:home` tidak di-follow sebagai HTTP request — cukup intercept di `normalize_url_input` agar lolos ke `load_html`.
- `normalize_url_input` di `sanitize.rs`: tambah `about:home` ke whitelist scheme (sudah ada `about:blank`, tinggal generalize ke `about:*`).

**File baru**: `src/homepage.rs` (≤ 250 non-blank LOC)

---

### Fase 5.0-B — DuckDuckGo search bar + DDG Bangs

**Search bar HTML** (dalam `homepage.rs`):
```html
<form id=search action="https://duckduckgo.com/" method=GET>
  <input name=q placeholder="Search atau !yt, !gh, !wiki..." autofocus>
  <button type=submit>&#x2192;</button>
</form>
```
- `action="https://duckduckgo.com/"` + `name=q` → submit langsung jadi `https://duckduckgo.com/?q=query`
- DDG Bangs (`!yt query`) otomatis dihandle server DDG — tidak perlu logic Rust tambahan.
- Submit form via WebKit → WebView intercept di `decide_policy` karena form submit ke external URL → buka di tab yang sama (bukan new tab).

**Verifikasi**: pastikan `wire_policy_decision` tidak memblokir navigation dari `about:home` ke `https://duckduckgo.com/`.

---

### Fase 5.0-C — Omnibox Bangs (`@ddg`, `@yt`, `@gh`)

Di `src/sanitize.rs` → `normalize_url_input()`, tambah sebelum domain-detection:
```rust
if let Some(rest) = t.strip_prefix("@ddg ").or(t.strip_prefix("@duck ")) {
    return format!("https://duckduckgo.com/?q={}", url_encode_query(rest));
}
if let Some(rest) = t.strip_prefix("@yt ") {
    return format!("https://www.youtube.com/results?search_query={}", url_encode_query(rest));
}
if let Some(rest) = t.strip_prefix("@gh ") {
    return format!("https://github.com/search?q={}", url_encode_query(rest));
}
if let Some(rest) = t.strip_prefix("@wiki ") {
    return format!("https://en.wikipedia.org/w/index.php?search={}", url_encode_query(rest));
}
```
- Semua pure string — tidak ada HTTP call, tidak ada dependency baru.
- Unit test: tambah 4 assertion di `sanitization_tests`.

---

### Fase 5.0-D — Speed Dial (Pinned Shortcuts)

**Store changes** (`src/store.rs`):
- Tambah tabel SQLite `pinned_sites`:
  ```sql
  CREATE TABLE IF NOT EXISTS pinned_sites (
      id INTEGER PRIMARY KEY,
      url TEXT NOT NULL,
      label TEXT NOT NULL,
      sort_order INTEGER DEFAULT 0
  );
  ```
- Migration diberi nama `"5.0 pinned_sites"` di migration chain.
- Fungsi baru:
  - `Store::pinned_list() -> Vec<PinnedSite>`
  - `Store::pin_add(url, label)` 
  - `Store::pin_remove(id)`

**Homepage rendering**:
- `homepage::render()` memanggil `store.pinned_list()` → render sebagai CSS Grid:
  ```html
  <div class=dial>
    <a href="https://github.com" class=dial-item>
      <span class=favicon>gh</span>
      <span class=label>GitHub</span>
    </a>
    ...
  </div>
  ```
- Favicon: tidak fetch real favicon (network call saat homepage load = buruk). Gunakan 2 huruf awal domain, uppercase, dengan background warna hash dari domain nama.
- Klik dial item → navigation normal via WebKit.

**Default pinned sites** (seed saat tabel kosong pertama kali):
| Label | URL |
|-------|-----|
| GitHub | https://github.com |
| YouTube | https://youtube.com |
| Docs.rs | https://docs.rs |

**Tambah via burger menu** → lihat Fase 5.0-F.

---

### Fase 5.0-E — Memory Dashboard di Homepage

Di `homepage::render()`, panggil `crate::procstat::web_processes()` dan `rss_kb_self()` secara synchronous (sudah tersedia, pure `/proc` read):

```html
<section class=stats>
  <span>🌐 3 tab aktif &bull; 💤 5 suspended &bull; RAM: ~245 MB</span>
</section>
```

Kalkulasi:
- "tab aktif" = `tabs.values().filter(|t| t.view.is_some()).count()`
- "suspended" = total tabs - live tabs  
- "RAM" = `(web_pss_kb + ui_rss_kb) / 1024` MB (PSS lebih akurat dari RSS)

**Catatan**: `render()` menerima parameter tambahan:
```rust
pub(crate) fn render(live_count: usize, sus_count: usize, ram_mb: u64) -> String
```
Caller (`navigation.rs` atau `lifecycle.rs`) yang compute nilai ini sebelum memanggil render.

---

### Fase 5.0-F — Burger Menu Button + Popup

**`src/builder.rs`** — tambah `btn_burger: gtk::MenuButton` ke `UiWidgets`:
```rust
let btn_burger = gtk::MenuButton::new();
let img_burger = gtk::Image::from_icon_name(Some("open-menu-symbolic"), gtk::IconSize::Button);
btn_burger.set_image(Some(&img_burger));
btn_burger.set_tooltip_text(Some("Menu (Alt+M)"));
header.pack_end(&btn_burger);
```
- Icon `open-menu-symbolic` — tersedia di Adwaita/system icon theme GTK3. **Harus diverifikasi** di `VERIFIED-API.md` dulu.
- `gtk::MenuButton` di GTK3 (crate 0.18): verified API → `MenuButton::new()`, `set_popover()`, `set_popup()`.

**`src/burger.rs`** (file baru) — buat popup:
```rust
pub(crate) fn build_menu_popup(app: &Rc<BrowserApp>) -> gtk::Popover
```
Isi popover: `gtk::Box` vertikal berisi `gtk::Button` per aksi:

| Tombol | Aksi |
|--------|------|
| "⌨ Keyboard Shortcuts" | buka dialog cheatsheet |
| "💾 Export Session" | simpan URLs ke file |
| "🚫 Hemat Data" (toggle) | blokir gambar |
| "📌 Pin Situs Ini" | tambah tab URL ke speed dial |
| "🏠 Homepage" | buka about:home di tab ini |

**`src/app.rs`** — tambah field `btn_burger: gtk::MenuButton`.

**Keymap** — tambah `KeyAction::BurgerMenu` → `Alt+M` → toggle popover.

---

### Fase 5.0-G — Keyboard Cheatsheet Dialog

Di `src/burger.rs`:
```rust
fn show_cheatsheet(parent: &gtk::Window) {
    let dialog = gtk::Dialog::new_with_buttons(
        Some("Keyboard Shortcuts"), Some(parent),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[("Tutup", gtk::ResponseType::Close)],
    );
    // isi: gtk::Grid dengan kolom Shortcut | Aksi
    ...
}
```
Daftar shortcut dari `keymap.rs` (hardcoded string — tidak generate dari kode, cukup tabel statis):
```
Ctrl+T       Tab baru
Ctrl+W       Tutup tab
Ctrl+L       Focus URL bar
Ctrl+Tab     Tab berikutnya
Ctrl+R / F5  Reload
Alt+Left     Back
Alt+Right    Forward
Alt+1..9     Lompat ke tab N
Ctrl++/-/0   Zoom in/out/reset
Alt+P        Pin tab
Alt+M        Burger menu
```

---

### Fase 5.0-H — Export Session

Di `src/burger.rs`:
```rust
fn export_session(app: &Rc<BrowserApp>, parent: &gtk::Window) {
    let dialog = gtk::FileChooserDialog::new(
        Some("Simpan Session"), Some(parent),
        gtk::FileChooserAction::Save,
    );
    dialog.add_button("Batal", gtk::ResponseType::Cancel);
    dialog.add_button("Simpan", gtk::ResponseType::Accept);
    dialog.set_current_name("mmbrowser-session.txt");
    if dialog.run() == gtk::ResponseType::Accept {
        if let Some(path) = dialog.filename() {
            let rows = app.store.borrow().all().unwrap_or_default();
            let content = rows.iter().map(|r| r.url.as_str()).collect::<Vec<_>>().join("\n");
            let _ = std::fs::write(path, content);
        }
    }
    dialog.close();
}
```
- Tidak ada dependency baru.
- Output: satu URL per baris.

---

### Fase 5.0-I — Hemat Data Mode (Blokir Gambar)

**State**: `BrowserApp` tambah field `data_saver: Rc<Cell<bool>>`.

**Toggle di burger**:
- Klik tombol "Hemat Data" → flip `data_saver`, update label tombol.
- Aplikasikan ke semua live WebView via:
  ```rust
  // webkit2gtk::WebViewExt::settings() -> WebSettings
  // WebSettings::set_auto_load_images(false)
  ```
  Ini sudah ada di settings API yang verified di `VERIFIED-API.md`.
- Tab baru yang dibuka saat mode aktif: `configure_web_view()` di `signals.rs` cek `app.data_saver.get()` dan set `auto_load_images` accordingly.
- Mode **tidak persistent** — reset saat restart (sengaja, ini quick toggle).

---

## File yang diubah / dibuat

| File | Status | Perubahan |
|------|--------|-----------|
| `src/homepage.rs` | **BARU** | Full homepage renderer |
| `src/burger.rs` | **BARU** | Burger popup, cheatsheet dialog, export, data saver |
| `src/builder.rs` | Edit | Tambah `btn_burger: gtk::MenuButton` |
| `src/app.rs` | Edit | Tambah field `btn_burger`, `data_saver` |
| `src/sanitize.rs` | Edit | Omnibox bangs (`@ddg`, `@yt`, `@gh`, `@wiki`), generalize `about:*` |
| `src/navigation.rs` | Edit | Default URL `about:home`, intercept `about:home` → `load_html` |
| `src/lifecycle.rs` | Edit | Intercept `about:home` on resume |
| `src/keymap.rs` | Edit | Tambah `KeyAction::BurgerMenu` → `Alt+M` |
| `src/signals.rs` | Edit | Wire `BurgerMenu` key, `data_saver` di `configure_web_view` |
| `src/store.rs` | Edit | Tabel `pinned_sites` + migration `5.0`, CRUD functions |
| `docs/CHANGELOG.md` | Edit | Entry Phase 5.0 |
| `docs/ROADMAP.md` | Edit | Centang task |
| `docs/VERIFIED-API.md` | Edit | Tambah `MenuButton`, `open-menu-symbolic` |

---

## Urutan commit yang aman

```
commit 1: sanitize.rs — omnibox bangs + about:* generalize (+ tests)
commit 2: store.rs — pinned_sites table + migration
commit 3: homepage.rs — full renderer (no routing yet)
commit 4: navigation.rs + lifecycle.rs — about:home routing
commit 5: builder.rs + app.rs — burger button wired
commit 6: burger.rs — popup, cheatsheet, export, data saver
commit 7: keymap.rs + signals.rs — Alt+M keybinding
commit 8: docs update
```

Tiap commit harus: `cargo build` bersih + `cargo test` hijau.

---

## Hal yang HARUS diverifikasi sebelum coding

1. `gtk::MenuButton` tersedia di crate `gtk` 0.18.x — cek di `~/.cargo/registry/.../gtk-*/src/auto/menu_button.rs`
2. Icon `open-menu-symbolic` ada di system — `gtk-icon-viewer` atau `find /usr/share/icons -name "open-menu*"`
3. `WebSettings::set_auto_load_images()` — grep `/usr/include/webkitgtk-4.1/webkit/WebKitSettings.h` untuk confirm field name
4. `gtk::FileChooserDialog` constructor API di crate 0.18 — tidak ada breaking change dari GTK3 standard API

Semua hasil verifikasi dicatat di `docs/VERIFIED-API.md` sebelum kode ditulis.

---

## Acceptance criteria

- [x] `about:home` terbuka saat Ctrl+T
- [x] Search DDG dari homepage bekerja (termasuk `!yt`, `!gh`)
- [x] Omnibox `@ddg test` di URL bar bekerja
- [x] Speed dial menampilkan 3 default sites, klik membuka URL
- [x] Memory stats di homepage akurat (dibandingkan `btop`)
- [x] Burger menu muncul di klik dan `Alt+M`
- [x] Keyboard cheatsheet dialog tampil
- [x] Export session menghasilkan file `.txt` dengan URL per baris
- [x] Hemat Data toggle memblokir gambar di semua live tab
- [x] `cargo build` clean, `cargo clippy` no warnings
- [x] `cargo test` semua hijau (termasuk test baru untuk omnibox bangs)
