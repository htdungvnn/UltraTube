use ultratube_core::models::Video;

use super::Database;
use super::history::HistoryEntry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavoriteEntry {
    pub video_id: String,
    pub title: String,
    pub channel_title: String,
    pub thumbnail_url: Option<String>,
    pub duration_secs: Option<u64>,
    pub added_at: i64,
}

impl Database {
    pub fn favorites_add(&self, entry: &FavoriteEntry) -> ultratube_core::Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO favorites (video_id, title, channel_title, thumbnail_url, duration_secs, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    entry.video_id,
                    entry.title,
                    entry.channel_title,
                    entry.thumbnail_url.clone().unwrap_or_default(),
                    entry.duration_secs.map(|d| d as i64),
                    entry.added_at,
                ],
            )?;
            Ok(())
        })
    }

    pub fn favorites_remove(&self, video_id: &str) -> ultratube_core::Result<bool> {
        self.with_conn(|conn| {
            let n = conn.execute("DELETE FROM favorites WHERE video_id = ?1", [video_id])?;
            Ok(n > 0)
        })
    }

    pub fn favorites_toggle(&self, entry: &FavoriteEntry) -> ultratube_core::Result<bool> {
        let exists = self.with_conn(|conn| {
            conn.query_row(
                "SELECT 1 FROM favorites WHERE video_id = ?1",
                [&entry.video_id],
                |_| Ok(true),
            )
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(false),
                other => Err(other),
            })
        })?;
        if exists {
            self.favorites_remove(&entry.video_id)?;
            Ok(false)
        } else {
            self.favorites_add(entry)?;
            Ok(true)
        }
    }

    pub fn favorites_list(
        &self,
        limit: u32,
        offset: u32,
    ) -> ultratube_core::Result<Vec<FavoriteEntry>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT video_id, title, channel_title, thumbnail_url, duration_secs, added_at
                 FROM favorites ORDER BY added_at DESC LIMIT ?1 OFFSET ?2",
            )?;
            let rows = stmt.query_map(rusqlite::params![limit, offset], |row| {
                Ok(FavoriteEntry {
                    video_id: row.get(0)?,
                    title: row.get(1)?,
                    channel_title: row.get(2)?,
                    thumbnail_url: row.get(3)?,
                    duration_secs: row.get::<_, Option<i64>>(4)?.map(|d| d.max(0) as u64),
                    added_at: row.get(5)?,
                })
            })?;
            rows.collect()
        })
    }

    pub fn favorites_clear(&self) -> ultratube_core::Result<u64> {
        self.with_conn(|conn| {
            let n = conn.execute("DELETE FROM favorites", [])?;
            Ok(n as u64)
        })
    }
}

impl From<&FavoriteEntry> for HistoryEntry {
    fn from(f: &FavoriteEntry) -> Self {
        Self {
            video_id: f.video_id.clone(),
            title: f.title.clone(),
            channel_title: f.channel_title.clone(),
            thumbnail_url: f.thumbnail_url.clone(),
            duration_secs: f.duration_secs,
            position_secs: 0,
            watched_at: f.added_at,
            completion_rate: 0.0,
        }
    }
}

impl From<&Video> for FavoriteEntry {
    fn from(v: &Video) -> Self {
        Self {
            video_id: v.id.clone(),
            title: v.title.clone(),
            channel_title: v.channel_title.clone(),
            thumbnail_url: v.thumbnail_url.clone(),
            duration_secs: v.duration_secs,
            added_at: super::now_unix(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str) -> FavoriteEntry {
        FavoriteEntry {
            video_id: id.into(),
            title: format!("Fav {id}"),
            channel_title: "Chan".into(),
            thumbnail_url: None,
            duration_secs: Some(42),
            added_at: 1_700_000_000,
        }
    }

    #[test]
    fn favorites_toggle_roundtrip() {
        let db = Database::open_in_memory().expect("db");
        assert!(
            db.favorites_toggle(&sample("dQw4w9WgXcQ"))
                .expect("toggle on")
        );
        assert!(
            !db.favorites_toggle(&sample("dQw4w9WgXcQ"))
                .expect("toggle off")
        );
        assert!(
            db.favorites_toggle(&sample("dQw4w9WgXcQ"))
                .expect("toggle on again")
        );
        let list = db.favorites_list(10, 0).expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "Fav dQw4w9WgXcQ");
        assert_eq!(db.favorite_ids().expect("ids").len(), 1);
    }

    #[test]
    fn favorites_add_ignores_duplicates() {
        let db = Database::open_in_memory().expect("db");
        db.favorites_add(&sample("dQw4w9WgXcQ")).expect("add");
        db.favorites_add(&sample("dQw4w9WgXcQ")).expect("add again");
        assert_eq!(db.favorites_list(10, 0).expect("list").len(), 1);
        assert!(db.favorites_remove("dQw4w9WgXcQ").expect("remove"));
        assert_eq!(db.favorites_clear().expect("clear"), 0);
    }
}
