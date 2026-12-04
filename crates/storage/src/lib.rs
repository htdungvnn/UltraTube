pub mod cache;
pub mod favorites;
pub mod history;
pub mod settings;

use std::path::Path;
use std::sync::{Arc, Mutex};

use ultratube_core::{Error, Result};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS history (
    video_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    channel_title TEXT NOT NULL DEFAULT '',
    thumbnail_url TEXT NOT NULL DEFAULT '',
    duration_secs INTEGER,
    position_secs INTEGER NOT NULL DEFAULT 0,
    watched_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_history_watched ON history(watched_at DESC);
CREATE TABLE IF NOT EXISTS favorites (
    video_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    channel_title TEXT NOT NULL DEFAULT '',
    thumbnail_url TEXT NOT NULL DEFAULT '',
    duration_secs INTEGER,
    added_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_favorites_added ON favorites(added_at DESC);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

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
        conn.pragma_update(None, "journal_mode", "WAL").map_err(map_err)?;
        conn.pragma_update(None, "synchronous", "NORMAL").map_err(map_err)?;
        conn.execute_batch(SCHEMA).map_err(map_err)?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    pub fn with_conn<T>(
        &self,
        f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>,
    ) -> Result<T> {
        let conn = self.conn.lock().map_err(|_| Error::Storage("database lock poisoned".into()))?;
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
