use rusqlite::{OptionalExtension, params};

use crate::store::{Store, StoreError};

/// One row of `pinned_sites` — homepage speed dial entry.
#[derive(Debug, Clone, PartialEq)]
pub struct PinnedSite {
    pub id: i64,
    pub url: String,
    pub label: String,
    pub sort_order: i64,
}

impl Store {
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
        if !crate::homepage::is_allowed_pin_url(url) {
            return Err(StoreError::InvalidUrl(url.to_string()));
        }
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
