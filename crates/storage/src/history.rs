use ultratube_core::models::Video;

use super::Database;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    pub video_id: String,
    pub title: String,
    pub channel_title: String,
    pub thumbnail_url: Option<String>,
    pub duration_secs: Option<u64>,
    pub position_secs: i64,
    pub watched_at: i64,
    pub completion_rate: f32,
}

impl Database {
    pub fn history_upsert(&self, entry: &HistoryEntry) -> ultratube_core::Result<()> {
        self.history_upsert_completion(entry, 0.0)
    }

    pub fn history_upsert_completion(
        &self,
        entry: &HistoryEntry,
        completion_rate: f32,
    ) -> ultratube_core::Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO history (video_id, title, channel_title, thumbnail_url, duration_secs, position_secs, watched_at, completion_rate)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(video_id) DO UPDATE SET
                    title = excluded.title,
                    channel_title = excluded.channel_title,
                    thumbnail_url = excluded.thumbnail_url,
                    duration_secs = excluded.duration_secs,
                    position_secs = excluded.position_secs,
                    watched_at = excluded.watched_at,
                    completion_rate = ?8",
                rusqlite::params![
                    entry.video_id,
                    entry.title,
                    entry.channel_title,
                    entry.thumbnail_url.clone().unwrap_or_default(),
                    entry.duration_secs.map(|d| d as i64),
                    entry.position_secs,
                    entry.watched_at,
                    completion_rate.clamp(0.0, 1.0) as f64,
                ],
            )?;
            Ok(())
        })
    }

    pub fn history_list(
        &self,
        limit: u32,
        offset: u32,
    ) -> ultratube_core::Result<Vec<HistoryEntry>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT video_id, title, channel_title, thumbnail_url, duration_secs, position_secs, watched_at, completion_rate
                 FROM history ORDER BY watched_at DESC LIMIT ?1 OFFSET ?2",
            )?;
            let rows = stmt.query_map(
                rusqlite::params![limit, offset],
                |row| {
                    Ok(HistoryEntry {
                        video_id: row.get(0)?,
                        title: row.get(1)?,
                        channel_title: row.get(2)?,
                        thumbnail_url: row.get(3)?,
                        duration_secs: row.get::<_, Option<i64>>(4)?.map(|d| d.max(0) as u64),
                        position_secs: row.get(5)?,
                        watched_at: row.get(6)?,
                        completion_rate: row.get::<_, Option<f64>>(7)?.unwrap_or(0.0) as f32,
                    })
                },
            )?;
            rows.collect()
        })
    }

    pub fn history_remove(&self, video_id: &str) -> ultratube_core::Result<bool> {
        self.with_conn(|conn| {
            let n = conn.execute("DELETE FROM history WHERE video_id = ?1", [video_id])?;
            Ok(n > 0)
        })
    }

    pub fn history_clear(&self) -> ultratube_core::Result<u64> {
        self.with_conn(|conn| {
            let n = conn.execute("DELETE FROM history", [])?;
            Ok(n as u64)
        })
    }

    pub fn favorite_ids(&self) -> ultratube_core::Result<std::collections::HashSet<String>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare("SELECT video_id FROM favorites")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect()
        })
    }
}

impl From<&Video> for HistoryEntry {
    fn from(v: &Video) -> Self {
        Self {
            video_id: v.id.clone(),
            title: v.title.clone(),
            channel_title: v.channel_title.clone(),
            thumbnail_url: v.thumbnail_url.clone(),
            duration_secs: v.duration_secs,
            position_secs: 0,
            watched_at: super::now_unix(),
            completion_rate: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultratube_core::models::validate_video_id as vid_ok;

    fn sample(id: &str) -> HistoryEntry {
        HistoryEntry {
            video_id: id.into(),
            title: format!("Title {id}"),
            channel_title: "Chan".into(),
            thumbnail_url: Some("https://i.ytimg.com/vi/x/mqdefault.jpg".into()),
            duration_secs: Some(253),
            position_secs: 0,
            watched_at: 1_700_000_000,
            completion_rate: 0.0,
        }
    }

    #[test]
    fn history_roundtrip_upsert_and_order() {
        let db = Database::open_in_memory().expect("db");
        db.history_upsert(&sample("dQw4w9WgXcQ")).expect("insert");
        db.history_upsert(&sample("aaaaaaaaaaa")).expect("insert");
        let mut older = sample("bbbbbbbbbbb");
        older.watched_at = 1_600_000_000;
        db.history_upsert(&older).expect("insert");

        db.history_upsert(&sample("dQw4w9WgXcQ"))
            .expect("upsert dedups");

        let list = db.history_list(10, 0).expect("list");
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].video_id, "dQw4w9WgXcQ");
        assert_eq!(list[2].video_id, "bbbbbbbbbbb");

        let page = db.history_list(1, 1).expect("page");
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].video_id, "aaaaaaaaaaa");
    }

    #[test]
    fn history_remove_and_clear() {
        let db = Database::open_in_memory().expect("db");
        db.history_upsert(&sample("dQw4w9WgXcQ")).expect("insert");
        db.history_upsert(&sample("aaaaaaaaaaa")).expect("insert");
        assert!(db.history_remove("dQw4w9WgXcQ").expect("remove"));
        assert!(!db.history_remove("dQw4w9WgXcQ").expect("remove again"));
        assert_eq!(db.history_clear().expect("clear"), 1);
        assert!(db.history_list(10, 0).expect("list").is_empty());
    }

    #[test]
    fn history_entry_from_video() {
        let v = Video {
            id: "dQw4w9WgXcQ".into(),
            title: "T".into(),
            channel_title: "C".into(),
            duration_secs: Some(61),
            ..Default::default()
        };
        let e = HistoryEntry::from(&v);
        assert_eq!(e.duration_secs, Some(61));
        assert!(vid_ok(&e.video_id));
    }
}
