//! Preference-profile storage for the local recommendation engine
//! (personalization spec §6, ADR-009). Incremental upserts only — the profile
//! is never rebuilt on interaction. Tables are bounded (top 200 rows by
//! weight) and fully resettable.

use super::Database;
use ultratube_core::recommend::PreferenceProfile;

const PROFILE_CAP: i64 = 200;

impl Database {
    /// Load the bounded profile with weights normalized to 0..1 (relative to
    /// the strongest signal). Recent watch channels feed the history
    /// similarity signal.
    pub fn profile_load(&self) -> ultratube_core::Result<PreferenceProfile> {
        self.with_conn(|conn| {
            let mut profile = PreferenceProfile::default();

            let load_weights = |conn: &rusqlite::Connection,
                                table: &str,
                                key: &str|
             -> rusqlite::Result<Vec<(String, f64)>> {
                let mut stmt = conn.prepare(&format!(
                    "SELECT {key}, weight FROM {table} ORDER BY weight DESC LIMIT {PROFILE_CAP}"
                ))?;
                let rows = stmt.query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
                })?;
                let mut out = Vec::new();
                for row in rows {
                    out.push(row?);
                }
                Ok(out)
            };

            for (table, key, target) in [
                ("topic_preferences", "topic_id", 0usize),
                ("channel_preferences", "channel_id", 1usize),
            ] {
                let weights = load_weights(conn, table, key)?;
                let max = weights.iter().map(|(_, w)| *w).fold(0.0_f64, f64::max);
                if max <= 0.0 {
                    continue;
                }
                for (id, weight) in weights {
                    let normalized = weight / max;
                    match target {
                        0 => {
                            profile.topic_weights.insert(id, normalized);
                        }
                        _ => {
                            profile.channel_weights.insert(id, normalized);
                        }
                    }
                }
            }

            let mut stmt =
                conn.prepare("SELECT channel_id FROM channel_preferences WHERE hidden = 1")?;
            let mut hidden = Vec::new();
            for row in stmt.query_map([], |row| row.get::<_, String>(0))? {
                hidden.push(row?);
            }
            profile.hidden_channels = hidden.into_iter().collect();

            // Recent distinct channels from watch history (history similarity).
            let mut stmt = conn.prepare(
                "SELECT DISTINCT v.channel_id
                 FROM watch_history h JOIN videos v ON v.video_id = h.video_id
                 ORDER BY h.last_watched_at DESC
                 LIMIT 20",
            )?;
            let mut recent = Vec::new();
            for row in stmt.query_map([], |row| row.get::<_, String>(0))? {
                recent.push(row?);
            }
            profile.recent_channels = recent.into_iter().collect();

            let mut stmt =
                conn.prepare("SELECT video_id, feedback_type FROM recommendation_feedback")?;
            for row in stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })? {
                let (video_id, kind) = row?;
                match kind.as_str() {
                    "interested" => {
                        profile.video_feedback.insert(video_id, 1.0);
                    }
                    "not_interested" => {
                        profile.video_feedback.insert(video_id.clone(), -1.0);
                        profile.dismissed.insert(video_id);
                    }
                    _ => {}
                }
            }
            Ok(profile)
        })
    }

    /// Small incremental bump; bounded table keeps ranking cost flat.
    pub fn profile_bump_channel(&self, channel_id: &str, delta: f64) -> ultratube_core::Result<()> {
        let now = super::now_unix();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO channel_preferences (channel_id, weight, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(channel_id) DO UPDATE SET
                    weight = MAX(0, weight + ?2),
                    updated_at = ?3",
                rusqlite::params![channel_id, delta, now],
            )?;
            Self::cap_table(conn, "channel_preferences", "channel_id")
        })
    }

    pub fn profile_bump_topic(&self, topic_id: &str, delta: f64) -> ultratube_core::Result<()> {
        let now = super::now_unix();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO topic_preferences (topic_id, weight, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(topic_id) DO UPDATE SET
                    weight = MAX(0, weight + ?2),
                    updated_at = ?3",
                rusqlite::params![topic_id, delta, now],
            )?;
            Self::cap_table(conn, "topic_preferences", "topic_id")
        })
    }

    pub fn profile_hide_channel(&self, channel_id: &str) -> ultratube_core::Result<()> {
        let now = super::now_unix();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO channel_preferences (channel_id, weight, hidden, updated_at)
                 VALUES (?1, 0, 1, ?2)
                 ON CONFLICT(channel_id) DO UPDATE SET hidden = 1, updated_at = ?2",
                rusqlite::params![channel_id, now],
            )?;
            Ok(())
        })
    }

    /// `+1.0` interested, `-1.0` not interested (also dismisses).
    pub fn profile_set_video_feedback(
        &self,
        video_id: &str,
        value: f64,
    ) -> ultratube_core::Result<()> {
        let now = super::now_unix();
        let kind = if value >= 0.0 {
            "interested"
        } else {
            "not_interested"
        };
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO recommendation_feedback (video_id, feedback_type, created_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(video_id) DO UPDATE SET
                    feedback_type = excluded.feedback_type,
                    created_at = excluded.created_at",
                rusqlite::params![video_id, kind, now],
            )?;
            Ok(())
        })
    }

    /// Full profile reset (spec §6: complete profile reset support).
    pub fn profile_reset(&self) -> ultratube_core::Result<()> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM topic_preferences", [])?;
            conn.execute("DELETE FROM channel_preferences", [])?;
            conn.execute("DELETE FROM recommendation_feedback", [])?;
            Ok(())
        })
    }

    fn cap_table(conn: &rusqlite::Connection, table: &str, key: &str) -> rusqlite::Result<()> {
        conn.execute(
            &format!(
                "DELETE FROM {table} WHERE {key} NOT IN (
                    SELECT {key} FROM {table} ORDER BY weight DESC LIMIT {PROFILE_CAP}
                )"
            ),
            [],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_profile_has_no_signal() {
        let db = Database::open_in_memory().expect("db");
        let profile = db.profile_load().expect("load");
        assert!(!profile.has_signal());
    }

    #[test]
    fn bump_loads_normalized_weights() {
        let db = Database::open_in_memory().expect("db");
        for _ in 0..4 {
            db.profile_bump_channel("a", 0.25).expect("bump");
        }
        db.profile_bump_channel("b", 0.25).expect("bump");
        let profile = db.profile_load().expect("load");
        assert!(profile.has_signal());
        assert!((profile.channel_weights["a"] - 1.0).abs() < 1e-9);
        assert!((profile.channel_weights["b"] - 0.25).abs() < 1e-9);
    }

    #[test]
    fn hide_channel_and_feedback() {
        let db = Database::open_in_memory().expect("db");
        db.profile_hide_channel("hidden").expect("hide");
        db.profile_set_video_feedback("v1", -1.0).expect("feedback");
        let profile = db.profile_load().expect("load");
        assert!(profile.hidden_channels.contains("hidden"));
        assert!(profile.dismissed.contains("v1"));
        assert!((profile.video_feedback["v1"] + 1.0).abs() < 1e-9);
        db.profile_reset().expect("reset");
        let profile = db.profile_load().expect("load");
        assert!(!profile.has_signal());
        assert!(profile.hidden_channels.is_empty());
    }

    #[test]
    fn weights_cannot_go_negative() {
        let db = Database::open_in_memory().expect("db");
        db.profile_bump_channel("a", 0.1).expect("bump");
        db.profile_bump_channel("a", -5.0).expect("bump");
        let profile = db.profile_load().expect("load");
        let weight = profile.channel_weights.get("a").copied().unwrap_or(0.0);
        assert!(weight >= 0.0);
    }
}
