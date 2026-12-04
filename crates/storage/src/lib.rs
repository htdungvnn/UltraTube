pub mod cache;
pub mod favorites;
pub mod history;
pub mod preferences;
pub mod settings;

use std::path::Path;
use std::sync::{Arc, Mutex};

use ultratube_core::{Error, Result};

const MIGRATIONS: &[&str] = &[
    // v1 - base schema
    "
CREATE TABLE IF NOT EXISTS history (
    video_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    channel_title TEXT NOT NULL DEFAULT '',
    thumbnail_url TEXT,
    duration_secs INTEGER,
    position_secs INTEGER NOT NULL DEFAULT 0,
    watched_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_history_watched ON history(watched_at DESC);
CREATE TABLE IF NOT EXISTS favorites (
    video_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    channel_title TEXT NOT NULL DEFAULT '',
    thumbnail_url TEXT,
    duration_secs INTEGER,
    added_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_favorites_added ON favorites(added_at DESC);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
",
    // v2 - personalization (accountless local preference profile)
    "
CREATE TABLE IF NOT EXISTS topic_preferences (
    topic_id TEXT PRIMARY KEY,
    weight REAL NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_topic_prefs_weight ON topic_preferences(weight DESC);
CREATE TABLE IF NOT EXISTS channel_preferences (
    channel_id TEXT PRIMARY KEY,
    weight REAL NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_channel_prefs_weight ON channel_preferences(weight DESC);
CREATE TABLE IF NOT EXISTS recommendation_feedback (
    video_id TEXT NOT NULL,
    feedback_type TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_feedback_created ON recommendation_feedback(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_feedback_video ON recommendation_feedback(video_id);
CREATE TABLE IF NOT EXISTS search_history (
    query TEXT PRIMARY KEY,
    last_used_at INTEGER NOT NULL,
    use_count INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_search_history_used ON search_history(last_used_at DESC);
ALTER TABLE history ADD COLUMN completion_rate REAL NOT NULL DEFAULT 0;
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
