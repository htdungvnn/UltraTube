//! Local rule-based recommendation engine (personalization spec §7, ADR-009).
//!
//! Pure CPU over a bounded candidate pool; no ML, no cloud, no quota spend.
//! The score implements the spec formula with weights that are initial
//! configuration, not validated optima:
//!
//! ```text
//! 0.30 × TopicRelevance + 0.20 × ChannelPreference + 0.15 × HistorySimilarity
//! + 0.15 × Freshness + 0.10 × DiscoveryBonus + 0.10 × ExplicitFeedback
//! ```

use std::collections::{HashMap, HashSet};

use crate::models::Video;

/// Bounded local preference profile (spec §6). Loaded from SQLite by the
/// caller; never leaves the device.
#[derive(Debug, Clone, Default)]
pub struct PreferenceProfile {
    pub topic_weights: HashMap<String, f64>,
    pub channel_weights: HashMap<String, f64>,
    pub hidden_channels: HashSet<String>,
    pub disliked_topics: HashSet<String>,
    pub dismissed: HashSet<String>,
    /// Channels seen in recent watch history (history similarity signal).
    pub recent_channels: HashSet<String>,
    /// Explicit per-video feedback: +1 interested, -1 not interested.
    pub video_feedback: HashMap<String, f64>,
}

impl PreferenceProfile {
    /// True when the profile carries any signal; otherwise Explore falls back
    /// to raw trending order (cold-start rule, spec §6).
    pub fn has_signal(&self) -> bool {
        !self.topic_weights.is_empty()
            || !self.channel_weights.is_empty()
            || !self.recent_channels.is_empty()
            || !self.video_feedback.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct RankConfig {
    /// Diversity: at most N videos per channel in the result.
    pub per_channel_cap: usize,
    /// Diversity: fraction of results reserved for channels with no history.
    pub discovery_ratio: f64,
    /// Output size.
    pub limit: usize,
}

impl Default for RankConfig {
    fn default() -> Self {
        Self {
            per_channel_cap: 3,
            discovery_ratio: 0.10,
            limit: 50,
        }
    }
}

/// 0.00–1.00 per signal, normalized before weighting.
#[derive(Debug, Clone, Copy, Default)]
struct Signals {
    topic: f64,
    channel: f64,
    history: f64,
    freshness: f64,
    discovery: f64,
    feedback: f64,
}

pub fn recommendation_score(video: &Video, profile: &PreferenceProfile, now_unix: i64) -> f64 {
    let s = signals(video, profile, now_unix);
    0.30 * s.topic
        + 0.20 * s.channel
        + 0.15 * s.history
        + 0.15 * s.freshness
        + 0.10 * s.discovery
        + 0.10 * s.feedback
}

fn signals(video: &Video, profile: &PreferenceProfile, now_unix: i64) -> Signals {
    let max_of = |map: &HashMap<String, f64>, key: Option<&String>| {
        key.and_then(|k| map.get(k))
            .copied()
            .unwrap_or(0.0)
            .clamp(0.0, 1.0)
    };
    Signals {
        topic: max_of(&profile.topic_weights, video.category_id.as_ref()),
        channel: max_of(
            &profile.channel_weights,
            Some(&video.channel_id)
                .filter(|c| !c.is_empty())
                .or(Some(&video.channel_title)),
        ),
        history: if profile.recent_channels.contains(&video.channel_id) {
            1.0
        } else {
            0.0
        },
        freshness: freshness(video.published_at.as_deref(), now_unix),
        // Discovery bonus: channel with no accumulated signal at all.
        discovery: if profile.channel_weights.contains_key(&video.channel_id)
            || profile.recent_channels.contains(&video.channel_id)
        {
            0.0
        } else {
            1.0
        },
        feedback: video.feedback_signal(&profile.video_feedback),
    }
}

trait FeedbackSignal {
    fn feedback_signal(&self, feedback: &HashMap<String, f64>) -> f64;
}

impl FeedbackSignal for Video {
    fn feedback_signal(&self, feedback: &HashMap<String, f64>) -> f64 {
        feedback
            .get(&self.id)
            .map(|v| (v.clamp(-1.0, 1.0) + 1.0) / 2.0)
            .unwrap_or(0.5)
    }
}

/// Parse the RFC3339 date prefix of `published_at`; clamp age into 0..1 where
/// <= 1 day is fresh (1.0) and >= 365 days is stale (0.0). Missing dates are
/// neutral (0.5).
fn freshness(published_at: Option<&str>, now_unix: i64) -> f64 {
    let Some(date) = published_at.and_then(|p| p.split('T').next()) else {
        return 0.5;
    };
    let Some(secs) = parse_date_unix(date) else {
        return 0.5;
    };
    let age_days = ((now_unix - secs) / 86_400).max(0);
    (1.0 - (age_days as f64 / 365.0)).clamp(0.0, 1.0)
}

/// Days-from-epoch for a `YYYY-MM-DD` date (no external time crate: fixed
/// civil-from-days algorithm, exact for dates after 1970-03-01 and within ±1
/// day around the 1969/1970 boundary, which is irrelevant for freshness).
fn parse_date_unix(date: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month_days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut days = (year - 1970) * 365;
    days += (1970..year).filter(|y| leap(*y)).count() as i64;
    days += month_days[..(month - 1) as usize].iter().sum::<i64>();
    if month > 2 && leap(year) {
        days += 1;
    }
    Some((days + day - 1) * 86_400)
}

/// Filter, score, and diversity-rank candidates. Order of operations per
/// spec §7: filtering → scoring → per-channel cap → discovery reserve.
pub fn rank(
    candidates: &[Video],
    profile: &PreferenceProfile,
    config: &RankConfig,
    now_unix: i64,
) -> Vec<Video> {
    let mut seen_ids: HashSet<&str> = HashSet::new();
    let mut scored: Vec<(f64, &Video)> = candidates
        .iter()
        .filter(|video| {
            !profile.hidden_channels.contains(&video.channel_id)
                && video
                    .category_id
                    .as_ref()
                    .map(|t| !profile.disliked_topics.contains(t))
                    .unwrap_or(true)
                && !profile.dismissed.contains(&video.id)
                && seen_ids.insert(&video.id)
        })
        .map(|video| (recommendation_score(video, profile, now_unix), video))
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut result: Vec<&Video> = Vec::with_capacity(config.limit);
    let mut per_channel: HashMap<&str, usize> = HashMap::new();
    let mut discovery_used = 0usize;
    let discovery_target = ((config.limit as f64) * config.discovery_ratio).ceil() as usize;
    let mut deferred: Vec<&Video> = Vec::new();

    for (_, video) in &scored {
        if result.len() >= config.limit {
            break;
        }
        let known = profile.channel_weights.contains_key(&video.channel_id)
            || profile.recent_channels.contains(&video.channel_id);
        if known && discovery_used < discovery_target && !deferred.len() >= config.limit {
            // Keep discovery slots open initially; re-fill below if unused.
            deferred.push(video);
            continue;
        }
        let count = per_channel.entry(video.channel_id.as_str()).or_insert(0);
        if *count >= config.per_channel_cap {
            continue;
        }
        *count += 1;
        if !known && discovery_used < discovery_target {
            discovery_used += 1;
        }
        result.push(video);
    }
    // Fill any unused discovery reserve with deferred entries (cap still
    // applies), then remaining overflow.
    for video in deferred.drain(..) {
        if result.len() >= config.limit {
            break;
        }
        let count = per_channel.entry(video.channel_id.as_str()).or_insert(0);
        if *count >= config.per_channel_cap {
            continue;
        }
        *count += 1;
        result.push(video);
    }
    result.into_iter().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, channel: &str, category: Option<&str>, age_days: i64) -> Video {
        Video {
            id: id.into(),
            channel_id: channel.into(),
            channel_title: channel.into(),
            category_id: category.map(Into::into),
            published_at: Some(format!(
                "{}-{:02}-{:02}T00:00:00Z",
                2026,
                if age_days < 30 { 12 } else { 6 },
                if age_days < 30 { 1 + age_days } else { 1 }
            )),
            ..Default::default()
        }
    }

    #[test]
    fn weights_drive_ordering() {
        let now = parse_date_unix("2026-12-04").unwrap();
        let profile = PreferenceProfile {
            channel_weights: HashMap::from([("fav-chan".to_string(), 1.0)]),
            topic_weights: HashMap::from([("10".to_string(), 1.0)]),
            ..Default::default()
        };
        let fav = video("a", "fav-chan", Some("10"), 1);
        let other = video("b", "other", Some("28"), 1);
        assert!(
            recommendation_score(&fav, &profile, now) > recommendation_score(&other, &profile, now)
        );
    }

    #[test]
    fn filters_hidden_disliked_dismissed_duplicates() {
        let now = parse_date_unix("2026-12-04").unwrap();
        let profile = PreferenceProfile {
            hidden_channels: HashSet::from(["hidden-chan".to_string()]),
            disliked_topics: HashSet::from(["28".to_string()]),
            dismissed: HashSet::from(["gone".to_string()]),
            ..Default::default()
        };
        let candidates = vec![
            video("1", "hidden-chan", None, 1),
            video("2", "any", Some("28"), 1),
            video("gone", "any", None, 1),
            video("3", "any", None, 1),
            video("3", "any", None, 1), // duplicate id
        ];
        let ranked = rank(&candidates, &profile, &RankConfig::default(), now);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].id, "3");
    }

    #[test]
    fn per_channel_cap_enforced() {
        let now = parse_date_unix("2026-12-04").unwrap();
        let profile = PreferenceProfile::default();
        let candidates: Vec<Video> = (0..10)
            .map(|i| video(&format!("v{i}"), "one-channel", None, 1))
            .collect();
        let ranked = rank(&candidates, &profile, &RankConfig::default(), now);
        assert_eq!(ranked.len(), 3); // per_channel_cap = 3
    }

    #[test]
    fn fresh_beats_stale() {
        let now = parse_date_unix("2026-12-04").unwrap();
        let profile = PreferenceProfile::default();
        let fresh = video("a", "c", None, 1);
        let mut stale = video("b", "c", None, 200);
        stale.published_at = Some("2025-01-01T00:00:00Z".into());
        assert!(
            recommendation_score(&fresh, &profile, now)
                > recommendation_score(&stale, &profile, now)
        );
    }

    #[test]
    fn missing_date_is_neutral() {
        let now = parse_date_unix("2026-12-04").unwrap();
        let mut v = video("a", "c", None, 1);
        v.published_at = None;
        assert!((freshness(v.published_at.as_deref(), now) - 0.5).abs() < f64::EPSILON);
    }

    #[test]
    fn feedback_extremes_map_to_half_and_full() {
        let now = parse_date_unix("2026-12-04").unwrap();
        let profile = PreferenceProfile {
            video_feedback: HashMap::from([("liked".to_string(), 1.0)]),
            ..Default::default()
        };
        let liked = video("liked", "c", None, 1);
        let plain = video("plain", "c", None, 1);
        assert!(
            recommendation_score(&liked, &profile, now)
                > recommendation_score(&plain, &profile, now)
        );
    }

    #[test]
    fn cold_start_has_no_signal() {
        let profile = PreferenceProfile::default();
        assert!(!profile.has_signal());
    }
}
