use rusqlite::params;

use crate::store::{Store, StoreError, MAX_HISTORY_ROWS};

impl Store {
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

    pub fn clear_history_since(&mut self, since_ms: i64) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM history WHERE visited_ms >= ?1",
            params![since_ms],
        )?;
        Ok(())
    }

    pub fn clear_history(&mut self) -> Result<(), StoreError> {
        self.conn.execute("DELETE FROM history", [])?;
        Ok(())
    }

    pub fn search_history(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<(String, Option<String>, i64)>, StoreError> {
        let q = query.trim();
        if q.is_empty() {
            let mut stmt = self.conn.prepare_cached(
                "SELECT url, title, visited_ms FROM history \
                 ORDER BY visited_ms DESC, rowid DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?;
            return Ok(rows.collect::<Result<Vec<_>, _>>()?);
        }
        let pat = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
        let mut stmt = self.conn.prepare_cached(
            "SELECT url, title, visited_ms FROM history \
             WHERE url LIKE ?1 ESCAPE '\\' OR COALESCE(title, '') LIKE ?1 ESCAPE '\\' \
             ORDER BY visited_ms DESC, rowid DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![pat, limit as i64], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_clear_history() {
        let mut s = Store::open_in_memory().unwrap();
        s.record_history("https://rust-lang.org", Some("Rust"), 100)
            .unwrap();
        s.record_history("https://example.com", Some("Example"), 200)
            .unwrap();
        assert_eq!(s.search_history("", 10).unwrap().len(), 2);
        let hits = s.search_history("rust", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "https://rust-lang.org");
        s.clear_history().unwrap();
        assert!(s.search_history("", 10).unwrap().is_empty());
    }
}
