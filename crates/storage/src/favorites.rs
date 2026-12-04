use super::Database;
use ultratube_core::models::Video;

impl Database {
    /// Toggle favorite state for a video; returns the new state
    /// (`true` = favorited).
    pub fn favorite_toggle(&self, video: &Video) -> ultratube_core::Result<bool> {
        let now = super::now_unix();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO videos
                    (video_id, title, channel_id, channel_title, duration_secs, thumbnail_url, metadata_updated_at)
                 VALUES (?1, ?2, '', ?3, ?4, ?5, ?6)
                 ON CONFLICT(video_id) DO UPDATE SET
                    title = excluded.title,
                    channel_title = excluded.channel_title,
                    duration_secs = excluded.duration_secs,
                    thumbnail_url = COALESCE(excluded.thumbnail_url, videos.thumbnail_url),
                    metadata_updated_at = excluded.metadata_updated_at",
                rusqlite::params![
                    video.id,
                    video.title,
                    video.channel_title,
                    video.duration_secs.map(|d| d as i64),
                    video.thumbnail_url,
                    now,
                ],
            )?;
            let existing: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM favorites WHERE video_id = ?1)",
                    [&video.id],
                    |row| row.get(0),
                )?;
            if existing {
                conn.execute("DELETE FROM favorites WHERE video_id = ?1", [&video.id])?;
                Ok(false)
            } else {
                conn.execute(
                    "INSERT INTO favorites (video_id, created_at) VALUES (?1, ?2)",
                    rusqlite::params![video.id, now],
                )?;
                Ok(true)
            }
        })
    }

    pub fn favorite_contains(&self, video_id: &str) -> ultratube_core::Result<bool> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM favorites WHERE video_id = ?1)",
                [video_id],
                |row| row.get(0),
            )
        })
    }

    /// Most recently favorited videos (bounded by `limit`).
    pub fn favorite_list(&self, limit: i64) -> ultratube_core::Result<Vec<Video>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT v.video_id, v.title, v.channel_title, v.duration_secs, v.thumbnail_url
                 FROM favorites f JOIN videos v ON v.video_id = f.video_id
                 ORDER BY f.created_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map([limit], |row| {
                Ok(Video {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    channel_title: row.get(2)?,
                    duration_secs: row.get::<_, Option<i64>>(3)?.map(|d| d as u64),
                    thumbnail_url: row.get(4)?,
                    ..Default::default()
                })
            })?;
            let mut videos = Vec::new();
            for video in rows {
                videos.push(video?);
            }
            Ok(videos)
        })
    }

    pub fn favorites_clear(&self) -> ultratube_core::Result<()> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM favorites", [])?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> Video {
        Video {
            id: id.into(),
            title: "Fav".into(),
            channel_title: "Channel".into(),
            duration_secs: None,
            thumbnail_url: None,
            ..Default::default()
        }
    }

    #[test]
    fn toggle_roundtrip() {
        let db = Database::open_in_memory().expect("db");
        assert!(!db.favorite_contains("abc").expect("contains"));
        assert!(db.favorite_toggle(&video("abc")).expect("toggle"));
        assert!(db.favorite_contains("abc").expect("contains"));
        assert!(!db.favorite_toggle(&video("abc")).expect("toggle"));
        assert!(!db.favorite_contains("abc").expect("contains"));
    }

    #[test]
    fn list_orders_newest_first() {
        let db = Database::open_in_memory().expect("db");
        db.favorite_toggle(&video("a")).expect("toggle");
        std::thread::sleep(std::time::Duration::from_millis(1100));
        db.favorite_toggle(&video("b")).expect("toggle");
        let list = db.favorite_list(10).expect("list");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "b");
        // Limit bounds the result.
        assert_eq!(db.favorite_list(1).expect("list").len(), 1);
    }
}
