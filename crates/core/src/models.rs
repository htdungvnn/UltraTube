use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Video {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub channel_title: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub duration_secs: Option<u64>,
    #[serde(default)]
    pub view_count: Option<u64>,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Channel {
    pub id: String,
    pub title: String,
    pub thumbnail_url: Option<String>,
    pub subscriber_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_page_token: Option<String>,
}

pub fn validate_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn format_duration(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_count(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!(
            "{}B",
            trim_zero(format!("{:.1}", n as f64 / 1_000_000_000.0))
        )
    } else if n >= 1_000_000 {
        format!("{}M", trim_zero(format!("{:.1}", n as f64 / 1_000_000.0)))
    } else if n >= 1_000 {
        format!("{}K", trim_zero(format!("{:.1}", n as f64 / 1_000.0)))
    } else {
        n.to_string()
    }
}

fn trim_zero(mut s: String) -> String {
    if s.ends_with('0') && s.contains('.') {
        s.pop();
        if s.ends_with('.') {
            s.pop();
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_id_validation() {
        assert!(validate_video_id("dQw4w9WgXcQ"));
        assert!(validate_video_id("a-b_c12345-"));
        assert!(!validate_video_id("short"));
        assert!(!validate_video_id("way-toolong-vid"));
        assert!(!validate_video_id("has space 11"));
        assert!(!validate_video_id(""));
    }

    #[test]
    fn duration_formatting() {
        assert_eq!(format_duration(0), "0:00");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3600), "1:00:00");
        assert_eq!(format_duration(3753), "1:02:33");
    }

    #[test]
    fn count_formatting() {
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_200), "1.2K");
        assert_eq!(format_count(1_000_000), "1M");
        assert_eq!(format_count(2_500_000_000), "2.5B");
    }
}
