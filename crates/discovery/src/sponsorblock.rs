use std::collections::HashSet;
use std::time::Duration;

use serde::Deserialize;
use ultratube_core::models::validate_video_id;
use ultratube_core::{Error, Result};

pub const API_BASE: &str = "https://sponsor.ajay.app/api/skipSegments";

pub const DEFAULT_CATEGORIES: [&str; 6] = [
    "sponsor",
    "intro",
    "outro",
    "selfpromo",
    "interaction",
    "preview",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkipMode {
    Disabled,
    #[default]
    Manual,
    Automatic,
}

impl SkipMode {
    pub const ALL: [SkipMode; 3] = [SkipMode::Disabled, SkipMode::Manual, SkipMode::Automatic];

    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Manual => "Manual",
            Self::Automatic => "Automatic",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(1)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Manual => "manual",
            Self::Automatic => "automatic",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        match key.trim().to_lowercase().as_str() {
            "disabled" => Some(Self::Disabled),
            "manual" => Some(Self::Manual),
            "automatic" | "auto" => Some(Self::Automatic),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub category: String,
    pub start_secs: f64,
    pub end_secs: f64,
}

#[derive(Clone)]
pub struct SponsorBlockClient {
    http: reqwest::Client,
    categories: Vec<String>,
}

#[derive(Deserialize)]
struct ApiSegment {
    segment: [f64; 2],
    category: String,
}

impl SponsorBlockClient {
    pub fn new(timeout: Duration, categories: Vec<String>) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .user_agent(concat!("UltraTube/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| Error::Http(e.to_string()))?;
        Ok(Self {
            http,
            categories: if categories.is_empty() {
                DEFAULT_CATEGORIES.iter().map(|c| c.to_string()).collect()
            } else {
                categories
            },
        })
    }

    pub fn categories(&self) -> &[String] {
        &self.categories
    }

    pub async fn segments(&self, video_id: &str) -> Result<Vec<Segment>> {
        if !validate_video_id(video_id) {
            return Err(Error::InvalidInput(format!(
                "invalid video id: {video_id:?}"
            )));
        }
        let categories: Vec<String> = self.categories.iter().map(|c| format!("\"{c}\"")).collect();
        let url = format!(
            "{API_BASE}?videoID={video_id}&categories=[{}]",
            categories.join(",")
        );
        let body = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| Error::Http(e.without_url().to_string()))?
            .error_for_status()
            .map_err(|e| Error::Http(e.without_url().to_string()))?
            .bytes()
            .await
            .map_err(|e| Error::Http(e.without_url().to_string()))?;
        parse_segments(&body)
    }
}

pub fn parse_segments(body: &[u8]) -> Result<Vec<Segment>> {
    let raw: Vec<ApiSegment> =
        serde_json::from_slice(body).map_err(|e| Error::Data(e.to_string()))?;
    Ok(raw
        .into_iter()
        .filter(|s| s.segment[0] < s.segment[1])
        .map(|s| Segment {
            category: s.category,
            start_secs: s.segment[0].max(0.0),
            end_secs: s.segment[1],
        })
        .collect())
}

#[derive(Debug, Clone, Default)]
pub struct SkipController {
    segments: Vec<Segment>,
    active_categories: HashSet<String>,
}

impl SkipController {
    pub fn new(segments: Vec<Segment>, active_categories: &[String]) -> Self {
        let active: HashSet<String> = if active_categories.is_empty() {
            DEFAULT_CATEGORIES.iter().map(|c| c.to_string()).collect()
        } else {
            active_categories.iter().cloned().collect()
        };
        Self {
            segments,
            active_categories: active,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn segment_at(&self, position_secs: f64) -> Option<&Segment> {
        self.segments.iter().find(|segment| {
            self.active_categories.contains(&segment.category)
                && position_secs >= segment.start_secs
                && position_secs < segment.end_secs
        })
    }

    pub fn next_action(&self, position_secs: f64) -> Option<f64> {
        let segment = self.segment_at(position_secs)?;
        Some(segment.end_secs)
    }

    pub fn upcoming_within(&self, position_secs: f64, lookahead_secs: f64) -> Option<&Segment> {
        self.segments
            .iter()
            .filter(|segment| {
                self.active_categories.contains(&segment.category)
                    && segment.start_secs > position_secs
                    && segment.start_secs <= position_secs + lookahead_secs
            })
            .min_by(|a, b| {
                a.start_secs
                    .partial_cmp(&b.start_secs)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_mode_roundtrips() {
        for mode in SkipMode::ALL {
            assert_eq!(SkipMode::parse(mode.key()), Some(mode));
        }
        assert_eq!(SkipMode::Manual.index(), 1);
        assert_eq!(SkipMode::ALL.len(), 3);
    }

    #[test]
    fn skip_mode_parsing() {
        assert_eq!(SkipMode::parse("disabled"), Some(SkipMode::Disabled));
        assert_eq!(SkipMode::parse("Manual"), Some(SkipMode::Manual));
        assert_eq!(SkipMode::parse("automatic"), Some(SkipMode::Automatic));
        assert_eq!(SkipMode::parse("auto"), Some(SkipMode::Automatic));
        assert_eq!(SkipMode::parse("bogus"), None);
        assert_eq!(
            SkipMode::default(),
            SkipMode::Manual,
            "spec default is Manual"
        );
    }

    #[test]
    fn parses_segments_fixture() {
        let json = br#"[
            {"category": "sponsor", "segment": [12.5, 97.25], "UUID": "abc"},
            {"category": "intro", "segment": [0.0, 8.0], "UUID": "def"},
            {"category": "outro", "segment": [500.0, 500.0], "UUID": "empty"}
        ]"#;
        let segments = parse_segments(json).expect("parse");
        assert_eq!(segments.len(), 2, "zero-length segments are dropped");
        assert_eq!(segments[0].category, "sponsor");
        assert_eq!(segments[0].start_secs, 12.5);
        assert_eq!(segments[1].category, "intro");
        let broken = parse_segments(br#"not json"#);
        assert!(broken.is_err());
    }

    #[test]
    fn controller_skips_only_active_categories() {
        let segments = vec![
            Segment {
                category: "sponsor".into(),
                start_secs: 10.0,
                end_secs: 20.0,
            },
            Segment {
                category: "intro".into(),
                start_secs: 30.0,
                end_secs: 35.0,
            },
        ];
        let controller = SkipController::new(segments, &["sponsor".to_string()]);
        assert_eq!(controller.next_action(12.0), Some(20.0));
        assert_eq!(
            controller.next_action(31.0),
            None,
            "intro is not an active category"
        );
        assert_eq!(controller.next_action(25.0), None);
        assert!(
            controller.upcoming_within(8.0, 5.0).is_some(),
            "sponsor at 10 is within lookahead"
        );
        assert!(controller.upcoming_within(0.0, 5.0).is_none());
    }

    #[test]
    fn empty_categories_fall_back_to_defaults() {
        let controller = SkipController::new(Vec::new(), &[]);
        assert!(controller.is_empty());
        assert_eq!(DEFAULT_CATEGORIES.len(), 6);
        assert!(DEFAULT_CATEGORIES.contains(&"selfpromo"));
        assert!(DEFAULT_CATEGORIES.contains(&"interaction"));
    }

    #[test]
    fn segments_reject_invalid_video_ids_without_network() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        rt.block_on(async {
            let client =
                SponsorBlockClient::new(Duration::from_secs(3), Vec::new()).expect("client");
            let err = client
                .segments("short")
                .await
                .expect_err("invalid id must fail fast");
            assert!(matches!(err, Error::InvalidInput(_)));
            let err = client
                .segments("")
                .await
                .expect_err("empty id must fail fast");
            assert!(matches!(err, Error::InvalidInput(_)));
        });
    }
}
