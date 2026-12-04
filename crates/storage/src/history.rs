use super::Database;
use ultratube_core::models::Video;

/// One row of watch history with the cached video metadata needed to render
/// it. `unique_watched_duration` approximates the high-water watched position
/// (re-seeking never accumulates watch time — personalization spec §8).
#[derive(Debug, Clone)]
pub struct HistoryEntry {
    pub video: Video,
    pub position_secs: f64,
    pub completion_rate: f64,
    pub watched_at: i64,
}

impl Database {
    /// Upsert video metadata, then record or update the watch entry.
    pub fn history_record(
        &self,
        video: &Video,
        position_secs: f64,
        completion_rate: f64,
    ) -> ultratube_core::Result<()> {
        let now = super::now_unix();
        let completion = completion_rate.clamp(0.0, 1.0);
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
            conn.execute(
                "INSERT INTO watch_history
                    (video_id, last_watched_at, playback_position, unique_watched_duration, completion_rate)
                 VALUES (?1, ?2, ?3, ?3, ?4)
                 ON CONFLICT(video_id) DO UPDATE SET
                    last_watched_at = excluded.last_watched_at,
                    playback_position = excluded.playback_position,
                    unique_watched_duration = excluded.unique_watched_duration,
                    completion_rate = excluded.completion_rate",
                rusqlite::params![video.id, now, position_secs, completion],
            )?;
            Ok(())
        })
    }

    /// Most recent watch entries (bounded by `limit`).
    pub fn history_list(&self, limit: i64) -> ultratube_core::Result<Vec<HistoryEntry>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT v.video_id, v.title, v.channel_title, v.duration_secs, v.thumbnail_url,
                        h.playback_position, h.completion_rate, h.last_watched_at
                 FROM watch_history h JOIN videos v ON v.video_id = h.video_id
                 ORDER BY h.last_watched_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map([limit], |row| {
                Ok(HistoryEntry {
                    video: Video {
                        id: row.get(0)?,
                        title: row.get(1)?,
                        channel_title: row.get(2)?,
                        duration_secs: row.get::<_, Option<i64>>(3)?.map(|d| d as u64),
                        thumbnail_url: row.get(4)?,
                        ..Default::default()
                    },
                    position_secs: row.get(5)?,
                    completion_rate: row.get(6)?,
                    watched_at: row.get(7)?,
                })
            })?;
            let mut entries = Vec::new();
            for entry in rows {
                entries.push(entry?);
            }
            Ok(entries)
        })
    }

    pub fn history_clear(&self) -> ultratube_core::Result<()> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM watch_history", [])?;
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
            title: "Test video".into(),
            channel_title: "Channel".into(),
            duration_secs: Some(300),
            thumbnail_url: Some("https://i.ytimg.com/vi/x/hqdefault.jpg".into()),
            ..Default::default()
        }
    }

    #[test]
    fn record_then_list_roundtrip() {
        let db = Database::open_in_memory().expect("db");
        db.history_record(&video("abc"), 42.0, 0.14)
            .expect("record");
        let entries = db.history_list(10).expect("list");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].video.id, "abc");
        assert_eq!(entries[0].video.title, "Test video");
        assert!((entries[0].position_secs - 42.0).abs() < f64::EPSILON);
        assert!((entries[0].completion_rate - 0.14).abs() < f64::EPSILON);

        // A second watch updates the row instead of duplicating it.
        db.history_record(&video("abc"), 100.0, 0.33)
            .expect("record");
        let entries = db.history_list(10).expect("list");
        assert_eq!(entries.len(), 1);
        assert!((entries[0].position_secs - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn completion_rate_is_clamped() {
        let db = Database::open_in_memory().expect("db");
        db.history_record(&video("abc"), 999.0, 5.0)
            .expect("record");
        let entries = db.history_list(10).expect("list");
        assert!((entries[0].completion_rate - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn clear_removes_history_but_keeps_metadata() {
        let db = Database::open_in_memory().expect("db");
        db.history_record(&video("abc"), 1.0, 0.1).expect("record");
        db.history_clear().expect("clear");
        assert!(db.history_list(10).expect("list").is_empty());
        // Metadata cache survives (spec: separate table).
        let count: i64 = db
            .with_conn(|conn| conn.query_row("SELECT COUNT(*) FROM videos", [], |r| r.get(0)))
            .expect("count");
        assert_eq!(count, 1);
    }
}
