// TabStore — SQLite persistence for tab state (docs/IMPLEMENTATION.md §5).
//
// Invariants enforced here (schema level):
//   - `live` is only ever written 0 by mark_suspended / insert; resume-row
//     writes live=1 but a restored session NEVER auto-lives (Phase 3.1 reads
//     rows with live=0 semantics at startup — see ROADMAP 3.1).
//   - WAL mode: crash mid-write must not corrupt the tab graph (Phase 3.4).
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("tab {0} not found")]
    NotFound(i64),
    #[error("{0}: invalid transition for tab {1} (already in target state)")]
    BadTransition(&'static str, i64),
}

/// One row of `tabs`. Mirrors IMPLEMENTATION.md §5 exactly (plus 4.5 zoom).
#[derive(Debug, Clone, PartialEq)]
pub struct TabRow {
    pub id: i64,
    pub url: String,
    pub title: Option<String>,
    pub scroll_y: i64,
    pub snapshot_path: Option<String>,
    pub keep_alive: bool,
    pub last_focus_ms: i64,
    pub created_ms: i64,
    pub suspended_ms: Option<i64>,
    pub live: bool,
    /// 4.5: WebKit zoom level persisted per tab (1.0 = 100%).
    pub zoom: f64,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tabs (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL,
  title TEXT,
  scroll_y INTEGER DEFAULT 0,
  snapshot_path TEXT,
  keep_alive INTEGER DEFAULT 0,
  last_focus_ms INTEGER,
  created_ms INTEGER,
  suspended_ms INTEGER,
  live INTEGER DEFAULT 0        -- restored as suspended; never persist live=1
);
CREATE TABLE IF NOT EXISTS history (url TEXT, title TEXT, visited_ms INTEGER);
CREATE TABLE IF NOT EXISTS pinned_sites (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL,
  label TEXT NOT NULL,
  sort_order INTEGER DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_tabs_last_focus ON tabs(last_focus_ms);
CREATE INDEX IF NOT EXISTS idx_history_visited ON history(visited_ms DESC);
";

pub const MAX_HISTORY_ROWS: usize = 5000;

/// Phase 4.5 / 5.0: schema evolution. Each entry runs once in order; an entry whose
/// SQL fails is assumed already applied (SQLite has no IF NOT EXISTS for
/// ALTER TABLE ADD COLUMN). Idempotent across every existing state DB.
const MIGRATIONS: &[(&str, &str)] = &[
    (
        "4.5 tabs.zoom",
        "ALTER TABLE tabs ADD COLUMN zoom REAL NOT NULL DEFAULT 1.0",
    ),
    (
        "5.0 pinned_sites",
        "CREATE TABLE IF NOT EXISTS pinned_sites (\
          id INTEGER PRIMARY KEY, url TEXT NOT NULL, \
          label TEXT NOT NULL, sort_order INTEGER DEFAULT 0)",
    ),
];

/// One row of `pinned_sites` — homepage speed dial entry.
#[derive(Debug, Clone, PartialEq)]
pub struct PinnedSite {
    pub id: i64,
    pub url: String,
    pub label: String,
    pub sort_order: i64,
}

/// Shared SELECT list for get()/all() — one place per row shape (4.5 zoom).
const SELECT_TAB: &str = "id, url, title, scroll_y, snapshot_path, keep_alive, \
                          COALESCE(last_focus_ms,0), COALESCE(created_ms,0), \
                          suspended_ms, live, zoom";

fn row_to_tab(r: &rusqlite::Row<'_>) -> rusqlite::Result<TabRow> {
    Ok(TabRow {
        id: r.get(0)?,
        url: r.get(1)?,
        title: r.get(2)?,
        scroll_y: r.get(3)?,
        snapshot_path: r.get(4)?,
        keep_alive: r.get::<_, i64>(5)? != 0,
        last_focus_ms: r.get(6)?,
        created_ms: r.get(7)?,
        suspended_ms: r.get(8)?,
        live: r.get::<_, i64>(9)? != 0,
        zoom: r.get(10)?,
    })
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (or create) the state DB at `path` with WAL + busy_timeout.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory DB for unit tests.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, StoreError> {
        // busy_timeout: scheduler tick and UI writes may collide on WAL
        // checkpoint moments. 5s matches "never lose a tab row" priority.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        conn.execute_batch(SCHEMA)?;
        for (name, sql) in MIGRATIONS {
            if let Err(e) = conn.execute_batch(sql) {
                let msg = e.to_string().to_lowercase();
                if msg.contains("duplicate column") {
                    // "duplicate column" = already migrated (fresh DBs get zoom
                    // from SCHEMA directly).
                    eprintln!("[store] migration '{name}' skipped: {e}");
                } else {
                    // Fail loudly on unexpected migration errors
                    return Err(StoreError::Sqlite(e));
                }
            }
        }
        Ok(Self { conn })
    }

    /// Insert a fresh tab as live (it was just created in the UI).
    /// Returns its id. `now_ms` is injected (no wall-clock in tests).
    pub fn insert(&mut self, url: &str, now_ms: i64) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO tabs(url, live, last_focus_ms, created_ms) VALUES (?1, 1, ?2, ?2)",
            params![url, now_ms],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn get(&self, id: i64) -> Result<TabRow, StoreError> {
        self.conn
            .query_row(
                &format!("SELECT {SELECT_TAB} FROM tabs WHERE id = ?1"),
                params![id],
                row_to_tab,
            )
            .optional()?
            .ok_or(StoreError::NotFound(id))
    }

    pub fn all(&self) -> Result<Vec<TabRow>, StoreError> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {SELECT_TAB} FROM tabs ORDER BY id"))?;
        let rows = stmt.query_map([], row_to_tab)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Suspend transition (§3 step 3): persist captured state, live=0.
    /// Snapshot path may arrive async after the row write — separate setter.
    pub fn mark_suspended(
        &mut self,
        id: i64,
        scroll_y: i64,
        title: Option<&str>,
        now_ms: i64,
    ) -> Result<(), StoreError> {
        let n = self.conn.execute(
            "UPDATE tabs SET live=0, scroll_y=?2, title=COALESCE(?3,title),
                    suspended_ms=?4 WHERE id=?1 AND live=1",
            params![id, scroll_y, title, now_ms],
        )?;
        if n == 0 {
            return Err(self.check_exists(id, "suspend"));
        }
        Ok(())
    }

    /// Resume transition: live=1, clear suspended stamp. Snapshot stays on
    /// disk until the new paint replaces it (SnapshotPane fade, §3 resume).
    pub fn mark_live(&mut self, id: i64, now_ms: i64) -> Result<(), StoreError> {
        let n = self.conn.execute(
            "UPDATE tabs SET live=1, suspended_ms=NULL, last_focus_ms=?2
             WHERE id=?1 AND live=0",
            params![id, now_ms],
        )?;
        if n == 0 {
            return Err(self.check_exists(id, "resume"));
        }
        Ok(())
    }

    pub fn set_snapshot(&mut self, id: i64, path: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE tabs SET snapshot_path=?2 WHERE id=?1",
            params![id, path],
        )?;
        Ok(())
    }

    pub fn set_keep_alive(&mut self, id: i64, on: bool) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE tabs SET keep_alive=?2 WHERE id=?1",
            params![id, on as i64],
        )?;
        Ok(())
    }

    /// Phase 4.5: persist the WebKit zoom level for a tab (restored on
    /// resume; survives relaunch like every other row state).
    pub fn set_zoom(&mut self, id: i64, zoom: f64) -> Result<(), StoreError> {
        self.conn
            .execute("UPDATE tabs SET zoom=?2 WHERE id=?1", params![id, zoom])?;
        Ok(())
    }

    pub fn touch_focus(&mut self, id: i64, now_ms: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE tabs SET last_focus_ms=?2 WHERE id=?1",
            params![id, now_ms],
        )?;
        Ok(())
    }

    pub fn close(&mut self, id: i64) -> Result<Option<String>, StoreError> {
        // Return snapshot path so caller can unlink the file.
        let snap: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT snapshot_path FROM tabs WHERE id=?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(snap) = snap else {
            return Err(StoreError::NotFound(id));
        };
        self.delete(id)?;
        Ok(snap)
    }

    /// Phase 4.1: remove the row only (no snapshot readback) — --tab-list
    /// needs a close that works without widgets.
    pub fn delete(&mut self, id: i64) -> Result<(), StoreError> {
        let n = self
            .conn
            .execute("DELETE FROM tabs WHERE id=?1", params![id])?;
        if n == 0 {
            return Err(StoreError::NotFound(id));
        }
        Ok(())
    }

    pub fn record_history(
        &mut self,
        url: &str,
        title: Option<&str>,
        now_ms: i64,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO history(url, title, visited_ms) VALUES (?1, ?2, ?3)",
            params![url, title, now_ms],
        )?;
        self.prune_history(MAX_HISTORY_ROWS)?;
        Ok(())
    }

    /// Retain the most recent `max_rows` entries by visited_ms / rowid.
    pub fn prune_history(&mut self, max_rows: usize) -> Result<usize, StoreError> {
        let deleted = self.conn.execute(
            "DELETE FROM history WHERE rowid NOT IN (\
                 SELECT rowid FROM history ORDER BY visited_ms DESC, rowid DESC LIMIT ?1\
             )",
            params![max_rows as i64],
        )?;
        Ok(deleted)
    }

    /// Phase 3.3: newest-first history for the Ctrl+L typeahead model.
    /// NULL titles sort last and read back as None (recently visited pages
    /// are still loading their <title>). Rows are deduped only by lookback:
    /// history is an append log, the completion model just shows recent.
    pub fn recent_history(&self, limit: u32) -> Result<Vec<(String, Option<String>)>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT url, title FROM history \
             ORDER BY visited_ms DESC, rowid DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Phase 3.3: a live view's <title> arrives after record_history wrote
    /// the URL row. Backfill the most recent title-less row for this URL.
    pub fn set_history_title(&mut self, url: &str, title: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE history SET title=?2 WHERE rowid = (\
                 SELECT rowid FROM history WHERE url=?1 AND title IS NULL \
                 ORDER BY visited_ms DESC, rowid DESC LIMIT 1)",
            params![url, title],
        )?;
        Ok(())
    }

    /// Phase 3.3: navigate a tab to a new URL while suspended (Ctrl+L on a
    /// snapshot tab): the row URL is the thing resume() will load.
    pub fn set_url(&mut self, id: i64, url: &str) -> Result<(), StoreError> {
        let n = self
            .conn
            .execute("UPDATE tabs SET url=?2 WHERE id=?1", params![id, url])?;
        if n == 0 {
            return Err(self.check_exists(id, "set_url"));
        }
        Ok(())
    }

    fn check_exists(&self, id: i64, what: &'static str) -> StoreError {
        let exists: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tabs WHERE id=?1", params![id], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        if exists == 0 {
            StoreError::NotFound(id)
        } else {
            // row exists but transition guard (live=1 / live=0) rejected it
            StoreError::BadTransition(what, id)
        }
    }

    // -------------------------------------------------------------------------
    // Phase 5.0: Speed Dial (pinned_sites)
    // -------------------------------------------------------------------------

    /// Return all pinned sites ordered by sort_order, then id.
    pub fn pinned_list(&self) -> Result<Vec<PinnedSite>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, label, sort_order FROM pinned_sites ORDER BY sort_order, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(PinnedSite {
                id: r.get(0)?,
                url: r.get(1)?,
                label: r.get(2)?,
                sort_order: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn pin_add(&mut self, url: &str, label: &str) -> Result<i64, StoreError> {
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM pinned_sites WHERE url = ?1",
                params![url],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            self.conn.execute(
                "UPDATE pinned_sites SET label = ?1 WHERE id = ?2",
                params![label, id],
            )?;
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO pinned_sites(url, label) VALUES (?1, ?2)",
            params![url, label],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn pin_remove(&mut self, id: i64) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM pinned_sites WHERE id=?1", params![id])?;
        Ok(())
    }

    /// Seeds default speed dial entries when the table is empty (first run).
    pub fn ensure_pinned_defaults(&mut self) -> Result<(), StoreError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM pinned_sites", [], |r| r.get(0))?;
        if count == 0 {
            let defaults = [
                ("https://github.com", "GitHub"),
                ("https://youtube.com", "YouTube"),
                ("https://docs.rs", "Docs.rs"),
            ];
            for (url, label) in defaults {
                self.pin_add(url, label)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn insert_then_get_is_live() {
        let mut s = store();
        let id = s.insert("https://example.com", 1000).unwrap();
        let row = s.get(id).unwrap();
        assert_eq!(row.url, "https://example.com");
        assert!(row.live);
        assert_eq!(row.last_focus_ms, 1000);
        assert_eq!(row.created_ms, 1000);
        assert_eq!(row.suspended_ms, None);
        assert!(!row.keep_alive);
    }

    #[test]
    fn suspend_resume_cycle() {
        let mut s = store();
        let id = s.insert("https://a.test", 1000).unwrap();

        s.mark_suspended(id, 4200, Some("A page"), 5000).unwrap();
        let row = s.get(id).unwrap();
        assert!(!row.live);
        assert_eq!(row.scroll_y, 4200);
        assert_eq!(row.title.as_deref(), Some("A page"));
        assert_eq!(row.suspended_ms, Some(5000));

        s.mark_live(id, 9000).unwrap();
        let row = s.get(id).unwrap();
        assert!(row.live);
        assert_eq!(row.suspended_ms, None);
        assert_eq!(row.last_focus_ms, 9000);
        // scroll survives until next suspend overwrites it
        assert_eq!(row.scroll_y, 4200);
    }

    #[test]
    fn double_suspend_is_invalid_transition() {
        let mut s = store();
        let id = s.insert("https://a.test", 1000).unwrap();
        s.mark_suspended(id, 0, None, 2000).unwrap();
        let err = s.mark_suspended(id, 0, None, 3000).unwrap_err();
        assert!(format!("{err}").contains("invalid transition"), "{err}");
    }

    #[test]
    fn suspend_missing_row_is_not_found() {
        let mut s = store();
        assert!(matches!(
            s.mark_suspended(999, 0, None, 1).unwrap_err(),
            StoreError::NotFound(999)
        ));
    }

    #[test]
    fn snapshot_and_keepalive_and_focus() {
        let mut s = store();
        let id = s.insert("https://a.test", 1000).unwrap();
        s.set_snapshot(id, "/tmp/x.png").unwrap();
        s.set_keep_alive(id, true).unwrap();
        s.touch_focus(id, 7777).unwrap();
        let row = s.get(id).unwrap();
        assert_eq!(row.snapshot_path.as_deref(), Some("/tmp/x.png"));
        assert!(row.keep_alive);
        assert_eq!(row.last_focus_ms, 7777);
    }

    #[test]
    fn close_returns_snapshot_path_for_unlink() {
        let mut s = store();
        let id = s.insert("https://a.test", 1000).unwrap();
        s.set_snapshot(id, "/tmp/y.png").unwrap();
        assert_eq!(s.close(id).unwrap().as_deref(), Some("/tmp/y.png"));
        assert!(s.all().unwrap().is_empty());
        assert!(matches!(s.close(id).unwrap_err(), StoreError::NotFound(_)));
    }

    #[test]
    fn close_handles_live_suspended_and_no_snapshot_cases() {
        let mut s = store();
        // 1. Live tab without snapshot
        let id_live = s.insert("https://live.test", 100).unwrap();
        assert_eq!(s.close(id_live).unwrap(), None);

        // 2. Suspended tab with snapshot
        let id_sus = s.insert("https://sus.test", 200).unwrap();
        s.set_snapshot(id_sus, "/tmp/snap.png").unwrap();
        assert_eq!(s.close(id_sus).unwrap().as_deref(), Some("/tmp/snap.png"));

        // 3. Not found
        assert!(matches!(
            s.close(9999).unwrap_err(),
            StoreError::NotFound(9999)
        ));
    }

    #[test]
    fn all_orders_by_id_and_history_appends() {
        let mut s = store();
        let a = s.insert("https://a.test", 1).unwrap();
        let b = s.insert("https://b.test", 2).unwrap();
        assert_eq!(
            s.all().unwrap().iter().map(|r| r.id).collect::<Vec<_>>(),
            vec![a, b]
        );
        s.record_history("https://a.test", Some("A"), 3).unwrap();
        s.record_history("https://a.test", Some("A"), 4).unwrap();
        let n: i64 = s
            .conn
            .query_row("SELECT COUNT(*) FROM history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn recent_history_newest_first_and_title_backfill() {
        let mut s = store();
        s.record_history("https://b.example", None, 200).unwrap();
        s.record_history("https://a.example", Some("A"), 100)
            .unwrap();
        s.set_history_title("https://b.example", "B").unwrap();

        let rows = s.recent_history(10).unwrap();
        assert_eq!(
            rows,
            vec![
                ("https://b.example".into(), Some("B".into())),
                ("https://a.example".into(), Some("A".into())),
            ]
        );

        // limit respected
        assert_eq!(s.recent_history(1).unwrap().len(), 1);

        // only the latest title-less row for the URL is filled; an OLDER
        // title-less row stays NULL
        s.record_history("https://c.example", None, 300).unwrap();
        s.record_history("https://c.example", None, 400).unwrap();
        s.set_history_title("https://c.example", "C").unwrap();
        let c_rows: Vec<Option<String>> = s
            .recent_history(10)
            .unwrap()
            .into_iter()
            .filter(|(u, _)| u == "https://c.example")
            .map(|(_, t)| t)
            .collect();
        assert_eq!(c_rows, vec![Some("C".into()), None]);
    }

    #[test]
    fn wal_mode_is_active_on_file_db() {
        let dir = std::env::temp_dir().join(format!("mmb-store-test-{}", std::process::id()));
        let mut s = Store::open(&dir.join("state.db")).unwrap();
        let mode: String = s
            .conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let id = s.insert("https://persist.test", 10).unwrap();
        s.mark_suspended(id, 55, None, 20).unwrap();
        drop(s);
        // reopen: suspended state survived the file round-trip
        let s2 = Store::open(&dir.join("state.db")).unwrap();
        let row = s2.get(id).unwrap();
        assert!(!row.live);
        assert_eq!(row.scroll_y, 55);
        drop(row);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn zoom_defaults_to_1_and_persists() {
        let mut s = store();
        let id = s.insert("https://z.test", 1000).unwrap();
        assert_eq!(s.get(id).unwrap().zoom, 1.0);
        s.set_zoom(id, 1.5).unwrap();
        assert_eq!(s.get(id).unwrap().zoom, 1.5);
    }

    /// 4.5 acceptance: a DB written by pre-4.5 binaries (no zoom column)
    /// must still open — the migration adds the column with 1.0 defaults.
    #[test]
    fn migration_adds_zoom_to_legacy_db() {
        let dir = std::env::temp_dir().join(format!("mmb-mig-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = "
CREATE TABLE IF NOT EXISTS tabs (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL,
  title TEXT,
  scroll_y INTEGER DEFAULT 0,
  snapshot_path TEXT,
  keep_alive INTEGER DEFAULT 0,
  last_focus_ms INTEGER,
  created_ms INTEGER,
  suspended_ms INTEGER,
  live INTEGER DEFAULT 0
);
INSERT INTO tabs(url, live, scroll_y) VALUES ('https://old.test', 0, 77);
";
        {
            let conn = rusqlite::Connection::open(dir.join("state.db")).unwrap();
            conn.execute_batch(legacy).unwrap();
        }
        let s = Store::open(&dir.join("state.db")).unwrap();
        let rows = s.all().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].url, "https://old.test");
        assert_eq!(rows[0].zoom, 1.0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn non_duplicate_migration_failure_fails_loudly() {
        let dir = std::env::temp_dir().join(format!("mmb-mig-fail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_file = dir.join("state.db");
        // Create an incompatible schema that causes migration or init to fail loudly
        {
            let conn = rusqlite::Connection::open(&db_file).unwrap();
            conn.execute_batch("CREATE TABLE tabs (id TEXT PRIMARY KEY, zoom TEXT UNIQUE);")
                .unwrap();
        }
        let res = Store::open(&db_file);
        assert!(res.is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn history_retention_and_index() {
        let mut s = store();
        let index_count: i64 = s
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_history_visited'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(index_count, 1);

        for i in 0..100 {
            s.record_history(&format!("https://test{i}.com"), None, i)
                .unwrap();
        }
        let pruned = s.prune_history(10).unwrap();
        assert_eq!(pruned, 90);
        let recent = s.recent_history(100).unwrap();
        assert_eq!(recent.len(), 10);
        assert_eq!(recent[0].0, "https://test99.com");
    }

    #[test]
    fn pinned_sites_crud_and_defaults() {
        let mut s = store();
        assert_eq!(s.pinned_list().unwrap(), vec![]);

        s.ensure_pinned_defaults().unwrap();
        let list = s.pinned_list().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].label, "GitHub");
        assert_eq!(list[0].url, "https://github.com");
        assert_eq!(list[1].label, "YouTube");
        assert_eq!(list[2].label, "Docs.rs");

        // Idempotent: does not duplicate rows
        s.ensure_pinned_defaults().unwrap();
        assert_eq!(s.pinned_list().unwrap().len(), 3);

        // Pin add new site
        let new_id = s.pin_add("https://crates.io", "Crates.io").unwrap();
        let list = s.pinned_list().unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(list[3].id, new_id);
        assert_eq!(list[3].url, "https://crates.io");

        // Pin add existing URL updates label without adding duplicate row
        let same_id = s.pin_add("https://crates.io", "Rust Crates").unwrap();
        assert_eq!(new_id, same_id);
        let list = s.pinned_list().unwrap();
        assert_eq!(list.len(), 4);
        assert_eq!(list[3].label, "Rust Crates");

        // Pin remove
        s.pin_remove(new_id).unwrap();
        assert_eq!(s.pinned_list().unwrap().len(), 3);
    }

    #[test]
    fn migration_adds_pinned_sites_to_legacy_db() {
        let dir = std::env::temp_dir().join(format!("mmb-pinned-mig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = "
CREATE TABLE IF NOT EXISTS tabs (
  id INTEGER PRIMARY KEY,
  url TEXT NOT NULL,
  title TEXT,
  scroll_y INTEGER DEFAULT 0,
  snapshot_path TEXT,
  keep_alive INTEGER DEFAULT 0,
  last_focus_ms INTEGER,
  created_ms INTEGER,
  suspended_ms INTEGER,
  live INTEGER DEFAULT 0,
  zoom REAL NOT NULL DEFAULT 1.0
);
";
        let db_file = dir.join("state.db");
        {
            let conn = rusqlite::Connection::open(&db_file).unwrap();
            conn.execute_batch(legacy).unwrap();
        }
        let s = Store::open(&db_file).unwrap();
        let list = s.pinned_list().unwrap();
        assert_eq!(list, vec![]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
