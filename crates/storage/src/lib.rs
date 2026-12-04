pub mod cache;
pub mod settings;

use std::path::Path;
use std::sync::{Arc, Mutex};

use ultratube_core::{Error, Result};

const MIGRATIONS: &[&str] = &[
    // v1 - settings only. Databases created by older builds keep their extra
    // tables on disk; this build neither reads nor writes them.
    "
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
",
];

fn migrate(conn: &rusqlite::Connection) -> Result<()> {
    let current: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(map_err)?;
    for (index, script) in MIGRATIONS.iter().enumerate() {
        let version = (index + 1) as i64;
        if current < version {
            conn.execute_batch(script).map_err(map_err)?;
            conn.pragma_update(None, "user_version", version)
                .map_err(map_err)?;
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<rusqlite::Connection>>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = rusqlite::Connection::open(path).map_err(map_err)?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = rusqlite::Connection::open_in_memory().map_err(map_err)?;
        Self::init(conn)
    }

    fn init(conn: rusqlite::Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(map_err)?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(map_err)?;
        migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn with_conn<T>(
        &self,
        f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>,
    ) -> Result<T> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| Error::Storage("database lock poisoned".into()))?;
        f(&conn).map_err(map_err)
    }
}

fn map_err(e: rusqlite::Error) -> Error {
    Error::Storage(e.to_string())
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
