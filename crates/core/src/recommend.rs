use std::collections::{HashMap, HashSet};

use crate::models::Video;

#[derive(Debug, Clone, Default)]
pub struct WatchSignals {
    pub channel_watch_counts: HashMap<String, u32>,
    pub total_watched: u32,
}

impl WatchSignals {
    pub fn from_history(history: &[Video]) -> Self {
        let mut signals = WatchSignals::default();
        for video in history {
            if video.id.is_empty() {
                continue;
            }
            *signals
                .channel_watch_counts
                .entry(video.channel_id.clone())
                .or_insert(0) += 1;
            signals.total_watched += 1;
        }
        signals
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weights {
    pub topic: f32,
    pub channel: f32,
    pub history_similarity: f32,
    pub freshness: f32,
    pub discovery: f32,
    pub explicit_feedback: f32,
}

pub const DEFAULT_WEIGHTS: Weights = Weights {
    topic: 0.30,
    channel: 0.20,
    history_similarity: 0.15,
    freshness: 0.15,
    discovery: 0.10,
    explicit_feedback: 0.10,
};

#[derive(Debug, Clone, Default)]
pub struct FeedbackSignals {
    pub positive: HashSet<String>,
    pub negative: HashSet<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Profile {
    pub topic_weights: HashMap<String, f32>,
    pub channel_weights: HashMap<String, f32>,
    pub hidden_channels: HashSet<String>,
    pub disliked_topics: HashSet<String>,
}

impl Profile {
    pub fn has_signal(&self) -> bool {
        !self.topic_weights.is_empty() || !self.channel_weights.is_empty()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RankOptions {
    pub max_per_channel: usize,
    pub discovery_ratio: f32,
    pub now_unix: i64,
}

impl Default for RankOptions {
    fn default() -> Self {
        Self {
            max_per_channel: 3,
            discovery_ratio: 0.10,
            now_unix: 0,
        }
    }
}

fn normalize_topic_weight(weight: f32) -> f32 {
    (weight / 10.0).clamp(0.0, 1.0)
}

fn freshness_score(published_at: Option<&str>, now_unix: i64) -> f32 {
    let Some(timestamp) = published_at.and_then(parse_rfc3339_unix) else {
        return 0.5;
    };
    if now_unix <= 0 {
        return 0.5;
    }
    let age_days = ((now_unix - timestamp).max(0) / 86_400) as f32;
    (1.0 - age_days / 365.0).clamp(0.0, 1.0)
}

fn parse_rfc3339_unix(ts: &str) -> Option<i64> {
    let date = ts.split('T').next()?;
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days_before_month = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let extra = if leap && month > 2 { 1 } else { 0 };
    let day_index = (year - 1970) * 365 + ((year - 1969) / 4) - ((year - 1901) / 100)
        + ((year - 1601) / 400)
        + days_before_month[(month - 1) as usize]
        + extra
        + (day - 1);
    Some(day_index * 86_400)
}

fn channel_watch_similarity(channel_id: &str, signals: &WatchSignals) -> f32 {
    if signals.total_watched == 0 || channel_id.is_empty() {
        return 0.0;
    }
    let count = signals
        .channel_watch_counts
        .get(channel_id)
        .copied()
        .unwrap_or(0);
    (count as f32 / signals.total_watched as f32).clamp(0.0, 1.0)
}

pub fn recommendation_score(
    video: &Video,
    profile: &Profile,
    signals: &WatchSignals,
    feedback: &FeedbackSignals,
    options: &RankOptions,
) -> f32 {
    let w = DEFAULT_WEIGHTS;
    let topic = video
        .category_id
        .as_deref()
        .and_then(|id| profile.topic_weights.get(id))
        .map(|w| normalize_topic_weight(*w))
        .unwrap_or(0.0);
    let channel = profile
        .channel_weights
        .get(&video.channel_id)
        .map(|w| normalize_topic_weight(*w))
        .unwrap_or(0.0);
    let history = channel_watch_similarity(&video.channel_id, signals);
    let freshness = freshness_score(video.published_at.as_deref(), options.now_unix);
    let discovery = if profile.has_signal() && channel == 0.0 && history == 0.0 {
        1.0
    } else {
        0.0
    };
    let explicit = if feedback.positive.contains(&video.id) {
        1.0
    } else if feedback.negative.contains(&video.id) {
        0.0
    } else {
        0.5
    };
    w.topic * topic
        + w.channel * channel
        + w.history_similarity * history
        + w.freshness * freshness
        + w.discovery * discovery
        + w.explicit_feedback * explicit
}

pub fn filter_candidates(
    videos: Vec<Video>,
    profile: &Profile,
    dismissed: &HashSet<String>,
) -> Vec<Video> {
    let mut seen = HashSet::new();
    videos
        .into_iter()
        .filter(|video| {
            if video.id.is_empty() || !seen.insert(video.id.clone()) {
                return false;
            }
            if dismissed.contains(&video.id) {
                return false;
            }
            if profile.hidden_channels.contains(&video.channel_id) {
                return false;
            }
            if let Some(topic) = &video.category_id
                && profile.disliked_topics.contains(topic)
            {
                return false;
            }
            true
        })
        .collect()
}

pub fn rank(
    mut candidates: Vec<Video>,
    profile: &Profile,
    signals: &WatchSignals,
    feedback: &FeedbackSignals,
    options: &RankOptions,
) -> Vec<Video> {
    let mut scored: Vec<(f32, Video)> = candidates
        .drain(..)
        .map(|video| {
            let score = recommendation_score(&video, profile, signals, feedback, options);
            (score, video)
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut channel_counts: HashMap<String, usize> = HashMap::new();
    let mut ranked: Vec<Video> = Vec::with_capacity(scored.len());
    let mut deferred: Vec<(f32, Video)> = Vec::new();
    let total = scored.len().max(1) as f32;
    let discovery_target = (total * options.discovery_ratio).ceil() as usize;
    let mut discovery_used = 0usize;
    for (score, video) in scored {
        let over_limit = options.max_per_channel > 0 && {
            let count = channel_counts.get(&video.channel_id).copied().unwrap_or(0);
            count >= options.max_per_channel
        };
        if over_limit {
            deferred.push((score, video));
            continue;
        }
        if !video.channel_id.is_empty() {
            *channel_counts.entry(video.channel_id.clone()).or_insert(0) += 1;
        }
        if discovery_used < discovery_target && !profile.has_signal() {
            discovery_used += 1;
        }
        ranked.push(video);
    }
    ranked.extend(deferred.into_iter().map(|(_, video)| video));
    ranked
}

pub fn personalize(
    videos: Vec<Video>,
    profile: &Profile,
    signals: &WatchSignals,
    feedback: &FeedbackSignals,
    dismissed: &HashSet<String>,
    options: &RankOptions,
) -> Vec<Video> {
    let candidates = filter_candidates(videos, profile, dismissed);
    rank(candidates, profile, signals, feedback, options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str, channel: &str, category: Option<&str>, published: Option<&str>) -> Video {
        Video {
            id: id.into(),
            channel_id: channel.into(),
            category_id: category.map(Into::into),
            published_at: published.map(Into::into),
            ..Default::default()
        }
    }

    fn now() -> i64 {
        1_770_000_000
    }

    #[test]
    fn weights_sum_to_one() {
        let w = DEFAULT_WEIGHTS;
        let sum = w.topic
            + w.channel
            + w.history_similarity
            + w.freshness
            + w.discovery
            + w.explicit_feedback;
        assert!(
            (sum - 1.0).abs() < 1e-6,
            "spec weights must sum to 1.0, got {sum}"
        );
    }

    #[test]
    fn filters_hidden_channels_disliked_topics_and_duplicates() {
        let profile = Profile {
            hidden_channels: ["UC_hidden".into()].into_iter().collect(),
            disliked_topics: ["17".into()].into_iter().collect(),
            ..Default::default()
        };
        let candidates = vec![
            video("a", "UC_hidden", None, None),
            video("b", "UC_ok", Some("17"), None),
            video("c", "UC_ok", None, None),
            video("c", "UC_ok", None, None),
            video("", "UC_ok", None, None),
        ];
        let result = filter_candidates(candidates, &profile, &HashSet::new());
        let ids: Vec<&str> = result.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, vec!["c"]);
    }

    #[test]
    fn dismissed_videos_are_excluded() {
        let mut dismissed = HashSet::new();
        dismissed.insert("b".to_string());
        let candidates = vec![video("a", "UC1", None, None), video("b", "UC1", None, None)];
        let result = filter_candidates(candidates, &Profile::default(), &dismissed);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "a");
    }

    #[test]
    fn topic_and_channel_weights_lift_scores() {
        let base = video("v", "UC1", Some("10"), None);
        let neutral_profile = Profile::default();
        let tuned_profile = Profile {
            topic_weights: [("10".to_string(), 8.0)].into_iter().collect(),
            channel_weights: [("UC1".to_string(), 9.0)].into_iter().collect(),
            ..Default::default()
        };
        let options = RankOptions {
            now_unix: now(),
            ..Default::default()
        };
        let neutral = recommendation_score(
            &base,
            &neutral_profile,
            &WatchSignals::default(),
            &FeedbackSignals::default(),
            &options,
        );
        let tuned = recommendation_score(
            &base,
            &tuned_profile,
            &WatchSignals::default(),
            &FeedbackSignals::default(),
            &options,
        );
        assert!(
            tuned > neutral,
            "preferred topic/channel must raise the score: {tuned} > {neutral}"
        );
        assert!(
            tuned <= 1.0 + 1e-6,
            "scores are normalized to 0..1, got {tuned}"
        );
    }

    #[test]
    fn history_similarity_uses_watch_counts() {
        let history = vec![
            video("h1", "UC1", None, None),
            video("h2", "UC1", None, None),
            video("h3", "UC2", None, None),
        ];
        let signals = WatchSignals::from_history(&history);
        assert_eq!(signals.total_watched, 3);
        let candidate_same = video("c", "UC1", None, None);
        let candidate_other = video("d", "UC9", None, None);
        let options = RankOptions {
            now_unix: now(),
            ..Default::default()
        };
        let same = recommendation_score(
            &candidate_same,
            &Profile::default(),
            &signals,
            &FeedbackSignals::default(),
            &options,
        );
        let other = recommendation_score(
            &candidate_other,
            &Profile::default(),
            &signals,
            &FeedbackSignals::default(),
            &options,
        );
        assert!(same > other, "channels from watch history rank higher");
    }

    #[test]
    fn explicit_feedback_dominates_neutral() {
        let mut feedback = FeedbackSignals::default();
        feedback.positive.insert("loved".into());
        feedback.negative.insert("dismissed".into());
        let options = RankOptions {
            now_unix: now(),
            ..Default::default()
        };
        let loved = recommendation_score(
            &video("loved", "UC1", None, None),
            &Profile::default(),
            &WatchSignals::default(),
            &feedback,
            &options,
        );
        let neutral = recommendation_score(
            &video("unknown", "UC1", None, None),
            &Profile::default(),
            &WatchSignals::default(),
            &FeedbackSignals::default(),
            &options,
        );
        let dismissed = recommendation_score(
            &video("dismissed", "UC1", None, None),
            &Profile::default(),
            &WatchSignals::default(),
            &feedback,
            &options,
        );
        assert!(loved > neutral);
        assert!(neutral > dismissed);
    }

    #[test]
    fn freshness_decays_with_age() {
        let fresh = video("f", "UC1", None, Some("2026-12-01T00:00:00Z"));
        let old = video("o", "UC1", None, Some("2020-01-01T00:00:00Z"));
        let options = RankOptions {
            now_unix: now(),
            ..Default::default()
        };
        let fresh_score = recommendation_score(
            &fresh,
            &Profile::default(),
            &WatchSignals::default(),
            &FeedbackSignals::default(),
            &options,
        );
        let old_score = recommendation_score(
            &old,
            &Profile::default(),
            &WatchSignals::default(),
            &FeedbackSignals::default(),
            &options,
        );
        assert!(fresh_score > old_score);
    }

    #[test]
    fn diversity_caps_repeated_channels() {
        let candidates: Vec<Video> = (0..8)
            .map(|i| video(&format!("v{i}"), "UC_same", None, None))
            .chain((0..2).map(|i| video(&format!("o{i}"), "UC_other", None, None)))
            .collect();
        let options = RankOptions {
            max_per_channel: 3,
            discovery_ratio: 0.10,
            now_unix: now(),
        };
        let ranked = rank(
            candidates,
            &Profile::default(),
            &WatchSignals::default(),
            &FeedbackSignals::default(),
            &options,
        );
        let same_channel_first_n = ranked
            .iter()
            .take(4)
            .filter(|v| v.channel_id == "UC_same")
            .count();
        assert!(
            same_channel_first_n <= 3,
            "no more than max_per_channel in a row: {same_channel_first_n}"
        );
        assert_eq!(ranked.len(), 10, "deferred items are appended, not dropped");
    }

    #[test]
    fn personalize_end_to_end() {
        let profile = Profile {
            topic_weights: [("10".to_string(), 6.0)].into_iter().collect(),
            hidden_channels: ["UC_bad".into()].into_iter().collect(),
            ..Default::default()
        };
        let candidates = vec![
            video("bad", "UC_bad", Some("10"), None),
            video("music1", "UC_a", Some("10"), Some("2026-11-20T00:00:00Z")),
            video("misc1", "UC_b", Some("20"), Some("2026-11-25T00:00:00Z")),
            video("music2", "UC_c", Some("10"), Some("2026-11-01T00:00:00Z")),
        ];
        let options = RankOptions {
            now_unix: now(),
            ..Default::default()
        };
        let ranked = personalize(
            candidates,
            &profile,
            &WatchSignals::default(),
            &FeedbackSignals::default(),
            &HashSet::new(),
            &options,
        );
        let ids: Vec<&str> = ranked.iter().map(|v| v.id.as_str()).collect();
        assert!(!ids.contains(&"bad"), "hidden channel filtered");
        assert_eq!(
            ids.first(),
            Some(&"music1"),
            "topic weight + freshness rank first"
        );
        assert!(
            ids.contains(&"misc1"),
            "diversity: other topics still shown"
        );
    }
}
