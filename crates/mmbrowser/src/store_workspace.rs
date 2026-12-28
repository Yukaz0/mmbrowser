use rusqlite::{OptionalExtension, params};

use crate::store::{Store, StoreError};

/// Workspace that always exists (seeded by the 6.2 migration); legacy tabs belong to it.
pub const DEFAULT_WORKSPACE: i64 = 1;

/// Schema migrations for 6.2 (kept here so store.rs stays within the D7 budget).
pub(crate) const MIGRATIONS: &[(&str, &str)] = &[
    (
        "6.2 workspaces",
        "CREATE TABLE IF NOT EXISTS workspaces (id INTEGER PRIMARY KEY, name TEXT NOT NULL); \
         INSERT OR IGNORE INTO workspaces(id, name) VALUES (1, 'Personal')",
    ),
    (
        "7.2 kv",
        "CREATE TABLE IF NOT EXISTS kv (k TEXT PRIMARY KEY, v TEXT NOT NULL)",
    ),
    (
        "6.2 tabs.workspace_id",
        "ALTER TABLE tabs ADD COLUMN workspace_id INTEGER NOT NULL DEFAULT 1",
    ),
    (
        "9.11 tabs.sort_order",
        "ALTER TABLE tabs ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
    ),
];

pub(crate) fn extra_migrations() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    MIGRATIONS
        .iter()
        .chain(crate::store_bookmarks::MIGRATIONS)
        .chain(crate::store_passwords::MIGRATIONS)
        .chain(crate::store_permissions::MIGRATIONS)
        .chain(crate::store_zoom::MIGRATIONS)
        .chain(crate::store_dark::MIGRATIONS)
        .chain(crate::store_js::MIGRATIONS)
}

impl Store {
    /// All workspaces as (id, name), oldest first.
    pub fn workspace_list(&self) -> Result<Vec<(i64, String)>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name FROM workspaces ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn workspace_add(&mut self, name: &str) -> Result<i64, StoreError> {
        self.conn
            .execute("INSERT INTO workspaces(name) VALUES (?1)", params![name])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn workspace_rename(&mut self, id: i64, name: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE workspaces SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    /// Delete a workspace; its tabs move to the default one. The default is kept.
    pub fn workspace_delete(&mut self, id: i64) -> Result<(), StoreError> {
        if id == DEFAULT_WORKSPACE {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE tabs SET workspace_id = ?2 WHERE workspace_id = ?1",
            params![id, DEFAULT_WORKSPACE],
        )?;
        tx.execute("DELETE FROM workspaces WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    /// Small persisted UI state (last workspace, split tab).
    pub fn kv_get(&self, k: &str) -> Option<String> {
        self.conn
            .query_row("SELECT v FROM kv WHERE k = ?1", params![k], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn kv_set(&mut self, k: &str, v: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO kv(k, v) VALUES (?1, ?2) ON CONFLICT(k) DO UPDATE SET v = ?2",
            params![k, v],
        )?;
        Ok(())
    }

    /// Workspace of a tab; unknown tabs fall back to the default workspace.
    pub fn tab_workspace(&self, tab_id: i64) -> i64 {
        self.conn
            .query_row(
                "SELECT workspace_id FROM tabs WHERE id = ?1",
                params![tab_id],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or(DEFAULT_WORKSPACE)
    }

    pub fn set_tab_workspace(&mut self, tab_id: i64, ws: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE tabs SET workspace_id = ?2 WHERE id = ?1",
            params![tab_id, ws],
        )?;
        Ok(())
    }

    /// 9.11: persist tab order; `ids[i]` gets sort_order i. Ids not listed keep theirs.
    pub fn set_tab_order(&mut self, ids: &[i64]) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        for (i, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE tabs SET sort_order = ?2 WHERE id = ?1",
                params![id, i as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_workspace_seeded_and_add() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.workspace_list().unwrap().len(), 1);
        assert_eq!(s.workspace_list().unwrap()[0].0, DEFAULT_WORKSPACE);
        let w = s.workspace_add("Work").unwrap();
        assert_eq!(s.workspace_list().unwrap().len(), 2);
        assert_ne!(w, DEFAULT_WORKSPACE);
    }

    #[test]
    fn rename_and_delete_moves_tabs_to_default() {
        let mut s = Store::open_in_memory().unwrap();
        let w = s.workspace_add("Work").unwrap();
        s.workspace_rename(w, "Job").unwrap();
        assert_eq!(s.workspace_list().unwrap()[1].1, "Job");
        let t = s.insert("https://a.test", 1).unwrap();
        s.set_tab_workspace(t, w).unwrap();
        s.workspace_delete(DEFAULT_WORKSPACE).unwrap(); // refused silently
        assert_eq!(s.workspace_list().unwrap().len(), 2);
        s.workspace_delete(w).unwrap();
        assert_eq!(s.workspace_list().unwrap().len(), 1);
        assert_eq!(s.tab_workspace(t), DEFAULT_WORKSPACE);
    }

    #[test]
    fn kv_roundtrip_and_overwrite() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.kv_get("last_ws"), None);
        s.kv_set("last_ws", "2").unwrap();
        s.kv_set("last_ws", "3").unwrap();
        assert_eq!(s.kv_get("last_ws").as_deref(), Some("3"));
    }

    #[test]
    fn tab_workspace_defaults_and_moves() {
        let mut s = Store::open_in_memory().unwrap();
        let t = s.insert("https://a.test", 1).unwrap();
        assert_eq!(s.tab_workspace(t), DEFAULT_WORKSPACE);
        let w = s.workspace_add("Work").unwrap();
        s.set_tab_workspace(t, w).unwrap();
        assert_eq!(s.tab_workspace(t), w);
        assert_eq!(s.tab_workspace(9999), DEFAULT_WORKSPACE);
    }

    #[test]
    fn migration_idempotent_and_legacy_tabs_get_default() {
        let dir = std::env::temp_dir().join(format!("mmb-ws-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // left by an earlier run with the same PID
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("state.db");
        {
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute_batch(
                "CREATE TABLE tabs (id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT,
                 scroll_y INTEGER DEFAULT 0, snapshot_path TEXT, keep_alive INTEGER DEFAULT 0,
                 last_focus_ms INTEGER, created_ms INTEGER, suspended_ms INTEGER,
                 live INTEGER DEFAULT 0, zoom REAL DEFAULT 1.0);
                 INSERT INTO tabs(url) VALUES ('https://old.test');",
            )
            .unwrap();
        }
        let id = Store::open(&db).unwrap().all().unwrap()[0].id;
        let s = Store::open(&db).unwrap(); // second open: migrations must be a no-op
        assert_eq!(s.tab_workspace(id), DEFAULT_WORKSPACE);
        assert_eq!(s.workspace_list().unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }
}
