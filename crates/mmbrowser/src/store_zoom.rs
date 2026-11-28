// 9.12 per-site zoom: one row per host (no scheme or port, so 127.0.0.1 and localhost differ).
use rusqlite::{params, OptionalExtension};

use crate::store::{Store, StoreError};

pub(crate) const MIGRATIONS: &[(&str, &str)] = &[(
    "9.12 site_zoom",
    "CREATE TABLE IF NOT EXISTS site_zoom (host TEXT PRIMARY KEY, zoom REAL NOT NULL)",
)];

/// Lowercase host of an http(s) URL, `None` for about:, data:, file: and the like.
pub(crate) fn host_of(url: &str) -> Option<String> {
    let origin = crate::store_passwords::extract_origin(url)?;
    let hp = origin.split_once("://")?.1;
    let host = match hp.strip_prefix('[') {
        Some(v6) => format!("[{}", v6.split_once(']')?.0) + "]",
        None => hp.rsplit_once(':').map_or(hp, |(h, _)| h).to_string(),
    };
    Some(host)
}

impl Store {
    pub fn site_zoom_get(&self, host: &str) -> Option<f64> {
        self.conn
            .query_row(
                "SELECT zoom FROM site_zoom WHERE host=?1",
                params![host],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn site_zoom_set(&mut self, host: &str, zoom: f64) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO site_zoom(host, zoom) VALUES (?1, ?2) \
             ON CONFLICT(host) DO UPDATE SET zoom=excluded.zoom",
            params![host, zoom],
        )?;
        Ok(())
    }

    pub fn site_zoom_remove(&mut self, host: &str) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM site_zoom WHERE host=?1", params![host])?;
        Ok(())
    }

    pub fn site_zoom_list(&self) -> Result<Vec<(String, f64)>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT host, zoom FROM site_zoom ORDER BY host")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::host_of;
    use crate::store::Store;

    #[test]
    fn host_of_strips_scheme_port_and_rejects_internal() {
        assert_eq!(
            host_of("https://Example.com:8443/a?b#c").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            host_of("http://127.0.0.1:80/").as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(host_of("http://localhost/").as_deref(), Some("localhost"));
        assert_eq!(host_of("http://[::1]:8080/x").as_deref(), Some("[::1]"));
        assert_eq!(host_of("about:blank"), None);
        assert_eq!(host_of("data:text/html,x"), None);
    }

    #[test]
    fn site_zoom_crud() {
        let mut s = Store::open_in_memory().unwrap();
        assert_eq!(s.site_zoom_get("a.test"), None);
        s.site_zoom_set("a.test", 1.5).unwrap();
        s.site_zoom_set("a.test", 1.25).unwrap();
        s.site_zoom_set("b.test", 0.75).unwrap();
        assert_eq!(s.site_zoom_get("a.test"), Some(1.25));
        assert_eq!(s.site_zoom_list().unwrap().len(), 2);
        s.site_zoom_remove("a.test").unwrap();
        assert_eq!(s.site_zoom_get("a.test"), None);
        assert_eq!(s.site_zoom_list().unwrap().len(), 1);
    }
}
