use rusqlite::params;

use crate::store::{Store, StoreError};

#[derive(Debug, Clone, PartialEq)]
pub struct BookmarkRow {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created_ms: i64,
    pub folder: String,
}

pub(crate) const MIGRATIONS: &[(&str, &str)] = &[
    (
        "8.0 bookmarks",
        "CREATE TABLE IF NOT EXISTS bookmarks (\
         id INTEGER PRIMARY KEY, \
         url TEXT NOT NULL UNIQUE, \
         title TEXT NOT NULL, \
         created_ms INTEGER NOT NULL)",
    ),
    (
        "10.11 bookmarks.folder",
        "ALTER TABLE bookmarks ADD COLUMN folder TEXT NOT NULL DEFAULT ''",
    ),
];

/// Normalize folder paths like " /Work // Docs/ " -> "Work/Docs".
pub fn clean_folder(folder: &str) -> String {
    folder
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

impl Store {
    pub fn bookmark_add(&mut self, url: &str, title: &str, now_ms: i64) -> Result<(), StoreError> {
        let clean_title = if title.trim().is_empty() { url } else { title };
        self.conn.execute(
            "INSERT INTO bookmarks(url, title, created_ms) VALUES (?1, ?2, ?3) \
             ON CONFLICT(url) DO UPDATE SET title = excluded.title, created_ms = excluded.created_ms",
            params![url, clean_title, now_ms],
        )?;
        Ok(())
    }

    pub fn bookmark_set_folder(&mut self, url: &str, folder: &str) -> Result<(), StoreError> {
        let f = clean_folder(folder);
        self.conn.execute(
            "UPDATE bookmarks SET folder = ?1 WHERE url = ?2",
            params![f, url],
        )?;
        Ok(())
    }

    pub fn bookmark_remove(&mut self, url: &str) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM bookmarks WHERE url = ?1", params![url])?;
        Ok(())
    }

    pub fn bookmark_exists(&self, url: &str) -> bool {
        self.conn
            .query_row(
                "SELECT 1 FROM bookmarks WHERE url = ?1 LIMIT 1",
                params![url],
                |r| r.get::<_, i64>(0),
            )
            .is_ok()
    }

    /// Insert (url, title, created_ms, folder) rows in one transaction; existing URLs are kept
    /// untouched. Returns how many rows were new.
    pub fn bookmark_import(
        &mut self,
        items: &[(&str, &str, i64, &str)],
    ) -> Result<usize, StoreError> {
        let tx = self.conn.transaction()?;
        let mut added = 0;
        {
            let mut st = tx.prepare(
                "INSERT OR IGNORE INTO bookmarks(url, title, created_ms, folder) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (url, title, ms, folder) in items {
                let t = if title.trim().is_empty() { url } else { title };
                let f = clean_folder(folder);
                added += st.execute(params![url, t, ms, f])?;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn bookmark_list(&self) -> Result<Vec<BookmarkRow>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, created_ms, folder FROM bookmarks \
             ORDER BY folder ASC, created_ms DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BookmarkRow {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                created_ms: r.get(3)?,
                folder: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmark_crud_and_upsert() {
        let mut s = Store::open_in_memory().unwrap();
        assert!(!s.bookmark_exists("https://a.test"));
        s.bookmark_add("https://a.test", "Site A", 100).unwrap();
        s.bookmark_add("https://b.test", "Site B", 200).unwrap();
        assert!(s.bookmark_exists("https://a.test"));
        let list = s.bookmark_list().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].url, "https://b.test");
        assert_eq!(list[1].title, "Site A");
        assert_eq!(list[1].folder, "");

        s.bookmark_set_folder("https://a.test", " /Work // Rust/ ")
            .unwrap();
        s.bookmark_add("https://a.test", "Site A Updated", 300)
            .unwrap();
        let list2 = s.bookmark_list().unwrap();
        assert_eq!(list2.len(), 2);
        let a = list2.iter().find(|r| r.url == "https://a.test").unwrap();
        assert_eq!(a.title, "Site A Updated");
        assert_eq!(a.folder, "Work/Rust");

        s.bookmark_remove("https://a.test").unwrap();
        assert!(!s.bookmark_exists("https://a.test"));
        assert_eq!(s.bookmark_list().unwrap().len(), 1);
    }
}
