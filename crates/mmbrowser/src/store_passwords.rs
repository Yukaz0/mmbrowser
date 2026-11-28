use rusqlite::params;

use crate::store::{Store, StoreError};

#[derive(Debug, Clone, PartialEq)]
pub struct CredentialRow {
    pub id: i64,
    pub origin: String,
    pub username: String,
    pub created_ms: i64,
    pub updated_ms: i64,
}

pub(crate) const MIGRATIONS: &[(&str, &str)] = &[(
    "8.0 credentials",
    "CREATE TABLE IF NOT EXISTS credentials (\
     id INTEGER PRIMARY KEY, \
     origin TEXT NOT NULL, \
     username TEXT NOT NULL, \
     created_ms INTEGER NOT NULL, \
     updated_ms INTEGER NOT NULL, \
     UNIQUE(origin, username))",
)];

pub fn extract_origin(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let scheme_lc = scheme.to_ascii_lowercase();
    if scheme_lc != "http" && scheme_lc != "https" {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next().unwrap_or(authority).trim();
    if host_port.is_empty()
        || host_port
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    Some(format!("{scheme_lc}://{}", host_port.to_ascii_lowercase()))
}

impl Store {
    pub fn cred_upsert(
        &mut self,
        origin: &str,
        username: &str,
        now_ms: i64,
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO credentials(origin, username, created_ms, updated_ms) \
             VALUES (?1, ?2, ?3, ?3) \
             ON CONFLICT(origin, username) DO UPDATE SET updated_ms = excluded.updated_ms",
            params![origin, username, now_ms],
        )?;
        Ok(())
    }

    pub fn cred_list(&self) -> Result<Vec<CredentialRow>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, origin, username, created_ms, updated_ms \
             FROM credentials ORDER BY updated_ms DESC, id DESC",
        )?;
        let rows = stmt.query_map([], row_to_cred)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn cred_for_origin(&self, origin: &str) -> Result<Vec<CredentialRow>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, origin, username, created_ms, updated_ms \
             FROM credentials WHERE origin = ?1 ORDER BY updated_ms DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![origin], row_to_cred)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn cred_delete(&mut self, origin: &str, username: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM credentials WHERE origin = ?1 AND username = ?2",
            params![origin, username],
        )?;
        Ok(())
    }
}

fn row_to_cred(r: &rusqlite::Row<'_>) -> rusqlite::Result<CredentialRow> {
    Ok(CredentialRow {
        id: r.get(0)?,
        origin: r.get(1)?,
        username: r.get(2)?,
        created_ms: r.get(3)?,
        updated_ms: r.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_origin_valid_and_invalid() {
        assert_eq!(
            extract_origin("https://Example.COM:8443/login?a=1#top").as_deref(),
            Some("https://example.com:8443")
        );
        assert_eq!(
            extract_origin("http://localhost:3000/app").as_deref(),
            Some("http://localhost:3000")
        );
        assert_eq!(
            extract_origin("https://user:pass@site.test/path").as_deref(),
            Some("https://site.test")
        );
        assert_eq!(extract_origin("about:home"), None);
        assert_eq!(extract_origin("file:///etc/passwd"), None);
        assert_eq!(extract_origin("javascript:alert(1)"), None);
        assert_eq!(extract_origin("https://"), None);
    }

    #[test]
    fn credential_metadata_crud() {
        let mut s = Store::open_in_memory().unwrap();
        s.cred_upsert("https://a.test", "alice", 100).unwrap();
        s.cred_upsert("https://a.test", "bob", 200).unwrap();
        s.cred_upsert("https://b.test", "carol", 300).unwrap();

        let all = s.cred_list().unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].origin, "https://b.test");

        let a = s.cred_for_origin("https://a.test").unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].username, "bob");

        s.cred_upsert("https://a.test", "alice", 400).unwrap();
        let a2 = s.cred_for_origin("https://a.test").unwrap();
        assert_eq!(a2.len(), 2);
        assert_eq!(a2[0].username, "alice");
        assert_eq!(a2[0].created_ms, 100);
        assert_eq!(a2[0].updated_ms, 400);

        s.cred_delete("https://a.test", "bob").unwrap();
        assert_eq!(s.cred_for_origin("https://a.test").unwrap().len(), 1);
    }
}
