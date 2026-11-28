// 9.15 page dark mode: hosts excluded from the "Dark mode for web pages" setting.
use rusqlite::params;

use crate::store::{Store, StoreError};

pub(crate) const MIGRATIONS: &[(&str, &str)] = &[(
    "9.15 dark_exceptions",
    "CREATE TABLE IF NOT EXISTS dark_exceptions (host TEXT PRIMARY KEY)",
)];

impl Store {
    pub fn dark_excepted(&self, host: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM dark_exceptions WHERE host=?1",
                params![host],
                |_| Ok(()),
            )
            .is_ok()
    }

    pub fn dark_except_set(&mut self, host: &str, on: bool) -> Result<(), StoreError> {
        let sql = if on {
            "INSERT OR IGNORE INTO dark_exceptions(host) VALUES (?1)"
        } else {
            "DELETE FROM dark_exceptions WHERE host=?1"
        };
        self.conn.execute(sql, params![host])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::store::Store;

    #[test]
    fn dark_exception_crud() {
        let mut s = Store::open_in_memory().unwrap();
        assert!(!s.dark_excepted("a.test"));
        s.dark_except_set("a.test", true).unwrap();
        s.dark_except_set("a.test", true).unwrap();
        assert!(s.dark_excepted("a.test"));
        assert!(!s.dark_excepted("b.test"));
        s.dark_except_set("a.test", false).unwrap();
        assert!(!s.dark_excepted("a.test"));
    }
}
