use rusqlite::{OptionalExtension, params};

use crate::store::{Store, StoreError};

pub(crate) const MIGRATIONS: &[(&str, &str)] = &[(
    "9.1 site_permissions",
    "CREATE TABLE IF NOT EXISTS site_permissions (\
     origin TEXT NOT NULL, kind TEXT NOT NULL, allow INTEGER NOT NULL, \
     PRIMARY KEY(origin, kind))",
)];

impl Store {
    pub fn perm_get(&self, origin: &str, kind: &str) -> Option<bool> {
        self.conn
            .query_row(
                "SELECT allow FROM site_permissions WHERE origin=?1 AND kind=?2",
                params![origin, kind],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .ok()
            .flatten()
            .map(|v| v != 0)
    }

    pub fn perm_set(&mut self, origin: &str, kind: &str, allow: bool) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO site_permissions(origin, kind, allow) VALUES (?1, ?2, ?3) \
             ON CONFLICT(origin, kind) DO UPDATE SET allow=excluded.allow",
            params![origin, kind, allow as i64],
        )?;
        Ok(())
    }

    pub fn perm_list(&self) -> Result<Vec<(String, String, bool)>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT origin, kind, allow FROM site_permissions ORDER BY origin, kind")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn perm_remove(&mut self, origin: &str, kind: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM site_permissions WHERE origin=?1 AND kind=?2",
            params![origin, kind],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::store::Store;

    #[test]
    fn perm_crud() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.perm_get("https://a.test", "camera"), None);
        s.perm_set("https://a.test", "camera", true).unwrap();
        s.perm_set("https://a.test", "microphone", false).unwrap();
        assert_eq!(s.perm_get("https://a.test", "camera"), Some(true));
        s.perm_set("https://a.test", "camera", false).unwrap();
        assert_eq!(s.perm_get("https://a.test", "camera"), Some(false));
        assert_eq!(s.perm_get("https://b.test", "camera"), None);
        assert_eq!(s.perm_list().unwrap().len(), 2);
        s.perm_remove("https://a.test", "camera").unwrap();
        assert_eq!(s.perm_get("https://a.test", "camera"), None);
        assert_eq!(s.perm_list().unwrap().len(), 1);
    }
}
