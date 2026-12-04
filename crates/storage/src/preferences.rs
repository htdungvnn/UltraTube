use std::collections::{HashMap, HashSet};

use ultratube_core::Result;

use super::Database;

pub const FEEDBACK_INTERESTED: &str = "interested";
pub const FEEDBACK_NOT_INTERESTED: &str = "not-interested";
pub const FEEDBACK_HIDE_CHANNEL: &str = "hide-channel";
pub const FEEDBACK_FAVORITE: &str = "favorite";
pub const FEEDBACK_WATCHED: &str = "watched";

const MAX_PROFILE_ENTRIES: usize = 200;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PreferenceProfile {
    pub topic_weights: HashMap<String, f32>,
    pub channel_weights: HashMap<String, f32>,
    pub hidden_channels: HashSet<String>,
    pub disliked_topics: HashSet<String>,
}

impl Database {
    pub fn topic_weight_add(&self, topic_id: &str, delta: f32) -> Result<()> {
        self.with_conn(|conn| {
            let now = super::now_unix();
            conn.execute(
                "INSERT INTO topic_preferences (topic_id, weight, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(topic_id) DO UPDATE SET
                    weight = MAX(0.0, MIN(10.0, weight + ?2)),
                    updated_at = ?3",
                rusqlite::params![topic_id, delta, now],
            )?;
            Ok(())
        })
    }

    pub fn topic_weight_set_disliked(&self, topic_id: &str, disliked: bool) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO topic_preferences (topic_id, weight, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(topic_id) DO UPDATE SET weight = ?2, updated_at = ?3",
                rusqlite::params![
                    topic_id,
                    if disliked { -1.0 } else { 0.0 },
                    super::now_unix()
                ],
            )?;
            Ok(())
        })
    }

    pub fn channel_weight_add(&self, channel_id: &str, delta: f32) -> Result<()> {
        self.with_conn(|conn| {
            let now = super::now_unix();
            conn.execute(
                "INSERT INTO channel_preferences (channel_id, weight, hidden, updated_at)
                 VALUES (?1, ?2, 0, ?3)
                 ON CONFLICT(channel_id) DO UPDATE SET
                    weight = MAX(0.0, MIN(10.0, weight + ?2)),
                    updated_at = ?3",
                rusqlite::params![channel_id, delta, now],
            )?;
            Ok(())
        })
    }

    pub fn channel_set_hidden(&self, channel_id: &str, hidden: bool) -> Result<()> {
        self.with_conn(|conn| {
            let now = super::now_unix();
            conn.execute(
                "INSERT INTO channel_preferences (channel_id, weight, hidden, updated_at)
                 VALUES (?1, 0, ?2, ?3)
                 ON CONFLICT(channel_id) DO UPDATE SET hidden = ?2, updated_at = ?3",
                rusqlite::params![channel_id, hidden as i64, now],
            )?;
            Ok(())
        })
    }

    pub fn record_feedback(&self, video_id: &str, feedback_type: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO recommendation_feedback (video_id, feedback_type, created_at)
                 VALUES (?1, ?2, ?3)",
                rusqlite::params![video_id, feedback_type, super::now_unix()],
            )?;
            Ok(())
        })
    }

    pub fn feedback_video_ids(&self, feedback_type: &str, limit: u32) -> Result<HashSet<String>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT video_id FROM recommendation_feedback
                 WHERE feedback_type = ?1 ORDER BY created_at DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(rusqlite::params![feedback_type, limit], |row| {
                row.get::<_, String>(0)
            })?;
            rows.collect()
        })
    }

    pub fn search_history_record(&self, query: &str) -> Result<()> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(());
        }
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO search_history (query, last_used_at, use_count)
                 VALUES (?1, ?2, 1)
                 ON CONFLICT(query) DO UPDATE SET
                    last_used_at = ?2,
                    use_count = use_count + 1",
                rusqlite::params![query, super::now_unix()],
            )?;
            Ok(())
        })
    }

    pub fn search_history_recent(&self, limit: u32) -> Result<Vec<String>> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT query FROM search_history ORDER BY last_used_at DESC LIMIT ?1")?;
            let rows = stmt.query_map([limit as i64], |row| row.get::<_, String>(0))?;
            rows.collect()
        })
    }

    pub fn preference_profile(&self) -> Result<PreferenceProfile> {
        self.with_conn(|conn| {
            let mut profile = PreferenceProfile::default();
            let mut stmt = conn.prepare(
                "SELECT topic_id, weight FROM topic_preferences
                 ORDER BY updated_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map([MAX_PROFILE_ENTRIES as i64], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
            })?;
            for row in rows {
                let (topic, weight) = row?;
                if weight < 0.0 {
                    profile.disliked_topics.insert(topic);
                } else if weight > 0.0 {
                    profile.topic_weights.insert(topic, weight as f32);
                }
            }
            let mut stmt = conn.prepare(
                "SELECT channel_id, weight, hidden FROM channel_preferences
                 ORDER BY updated_at DESC LIMIT ?1",
            )?;
            let rows = stmt.query_map([MAX_PROFILE_ENTRIES as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, f64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?;
            for row in rows {
                let (channel, weight, hidden) = row?;
                if hidden != 0 {
                    profile.hidden_channels.insert(channel);
                } else if weight > 0.0 {
                    profile.channel_weights.insert(channel, weight as f32);
                }
            }
            Ok(profile)
        })
    }

    pub fn reset_recommendations(&self) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute_batch(
                "DELETE FROM topic_preferences;
                 DELETE FROM channel_preferences;
                 DELETE FROM recommendation_feedback;
                 DELETE FROM search_history;",
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_weights_update_incrementally_and_bounded() {
        let db = Database::open_in_memory().expect("db");
        db.topic_weight_add("10", 1.0).expect("add");
        db.topic_weight_add("10", 1.0).expect("add");
        let profile = db.preference_profile().expect("profile");
        assert_eq!(profile.topic_weights.get("10"), Some(&2.0));
        db.topic_weight_add("10", -100.0).expect("clamped add");
        let profile = db.preference_profile().expect("profile");
        assert_eq!(profile.topic_weights.get("10"), None, "clamped to 0");
    }

    #[test]
    fn disliked_topics_and_hidden_channels() {
        let db = Database::open_in_memory().expect("db");
        db.topic_weight_set_disliked("24", true).expect("dislike");
        db.channel_set_hidden("UC123", true).expect("hide");
        let profile = db.preference_profile().expect("profile");
        assert!(profile.disliked_topics.contains("24"));
        assert!(profile.hidden_channels.contains("UC123"));
        db.channel_set_hidden("UC123", false).expect("unhide");
        let profile = db.preference_profile().expect("profile");
        assert!(!profile.hidden_channels.contains("UC123"));
    }

    #[test]
    fn feedback_and_search_history_roundtrip() {
        let db = Database::open_in_memory().expect("db");
        db.record_feedback("dQw4w9WgXcQ", FEEDBACK_NOT_INTERESTED)
            .expect("feedback");
        db.record_feedback("aaaaaaaaaaa", FEEDBACK_FAVORITE)
            .expect("feedback");
        let dismissed = db
            .feedback_video_ids(FEEDBACK_NOT_INTERESTED, 100)
            .expect("dismissed");
        assert!(dismissed.contains("dQw4w9WgXcQ"));
        assert!(!dismissed.contains("aaaaaaaaaaa"));

        db.search_history_record("rust").expect("record");
        db.search_history_record("rust").expect("record again");
        db.search_history_record("  slint  ")
            .expect("trimmed record");
        let recent = db.search_history_recent(10).expect("recent");
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0], "rust");
        db.search_history_record("").expect("empty ignored");
        assert_eq!(db.search_history_recent(10).expect("recent").len(), 2);
    }

    #[test]
    fn reset_clears_all_personalization() {
        let db = Database::open_in_memory().expect("db");
        db.topic_weight_add("10", 1.0).expect("add");
        db.channel_set_hidden("UC123", true).expect("hide");
        db.record_feedback("dQw4w9WgXcQ", FEEDBACK_FAVORITE)
            .expect("fb");
        db.search_history_record("rust").expect("search");
        db.reset_recommendations().expect("reset");
        let profile = db.preference_profile().expect("profile");
        assert!(profile.topic_weights.is_empty());
        assert!(profile.hidden_channels.is_empty());
        assert!(db.search_history_recent(10).expect("recent").is_empty());
    }
}
