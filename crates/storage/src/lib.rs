pub mod cache;
pub mod favorites;
pub mod history;
pub mod profile;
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
    // v2 - watch history, favorites, and the video metadata cache
    // (personalization spec phase 2; recommendation tables arrive with
    // phase 3). All user-clearable.
    "
CREATE TABLE IF NOT EXISTS videos (
    video_id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    channel_id TEXT NOT NULL DEFAULT '',
    channel_title TEXT NOT NULL DEFAULT '',
    duration_secs INTEGER,
    thumbnail_url TEXT,
    metadata_updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS watch_history (
    video_id TEXT PRIMARY KEY REFERENCES videos(video_id),
    last_watched_at INTEGER NOT NULL,
    playback_position REAL NOT NULL DEFAULT 0,
    unique_watched_duration REAL NOT NULL DEFAULT 0,
    completion_rate REAL NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS favorites (
    video_id TEXT PRIMARY KEY REFERENCES videos(video_id),
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_watch_history_last_watched
    ON watch_history(last_watched_at DESC);
CREATE INDEX IF NOT EXISTS idx_favorites_created
    ON favorites(created_at DESC);
",
    // v3 - preference profile for the local recommendation engine
    // (personalization spec phase 3 / ADR-009). Bounded tables; fully
    // resettable.
    "
CREATE TABLE IF NOT EXISTS topic_preferences (
    topic_id TEXT PRIMARY KEY,
    weight REAL NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS channel_preferences (
    channel_id TEXT PRIMARY KEY,
    weight REAL NOT NULL,
    hidden INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS recommendation_feedback (
    video_id TEXT PRIMARY KEY,
    feedback_type TEXT NOT NULL,
    created_at INTEGER NOT NULL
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

pub(crate) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
