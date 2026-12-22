// 10.7: hosts with JavaScript turned off (`js_blocked`). The per-view logic is in site_js.rs.
use rusqlite::params;

use crate::store::{Store, StoreError};

pub(crate) const MIGRATIONS: &[(&str, &str)] = &[(
    "10.7 js_blocked",
    "CREATE TABLE IF NOT EXISTS js_blocked (host TEXT PRIMARY KEY)",
)];

impl Store {
    pub fn js_blocked(&self, host: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM js_blocked WHERE host=?1",
                params![host],
                |_| Ok(()),
            )
            .is_ok()
    }

    pub fn js_block_set(&mut self, host: &str, blocked: bool) -> Result<(), StoreError> {
        let sql = if blocked {
            "INSERT OR IGNORE INTO js_blocked(host) VALUES (?1)"
        } else {
            "DELETE FROM js_blocked WHERE host=?1"
        };
        self.conn.execute(sql, params![host])?;
        Ok(())
    }
}
