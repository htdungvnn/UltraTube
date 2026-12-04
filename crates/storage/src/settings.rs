use super::Database;

impl Database {
    pub fn settings_get(&self, key: &str) -> ultratube_core::Result<Option<String>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
            let mut rows = stmt.query([key])?;
            match rows.next()? {
                Some(row) => Ok(Some(row.get(0)?)),
                None => Ok(None),
            }
        })
    }

    pub fn settings_set(&self, key: &str, value: &str) -> ultratube_core::Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [key, value],
            )?;
            Ok(())
        })
    }

    pub fn settings_delete(&self, key: &str) -> ultratube_core::Result<bool> {
        self.with_conn(|conn| {
            let n = conn.execute("DELETE FROM settings WHERE key = ?1", [key])?;
            Ok(n > 0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let db = Database::open_in_memory().expect("db");
        assert_eq!(db.settings_get("api_key").expect("get"), None);
        db.settings_set("api_key", "abc").expect("set");
        assert_eq!(
            db.settings_get("api_key").expect("get").as_deref(),
            Some("abc")
        );
        db.settings_set("api_key", "def").expect("overwrite");
        assert_eq!(
            db.settings_get("api_key").expect("get").as_deref(),
            Some("def")
        );
        db.settings_set("region_code", "US").expect("set other key");
        assert_eq!(
            db.settings_get("region_code").expect("get").as_deref(),
            Some("US")
        );
        assert!(db.settings_delete("api_key").expect("delete"));
        assert_eq!(db.settings_get("api_key").expect("get"), None);
    }
}
