use serde::Deserialize;
use ultratube_core::Result;
use ultratube_core::models::{Page, Video};

use crate::client::Client;
use crate::metadata::videos_details;

#[derive(Debug, Clone, Default)]
pub struct SearchParams {
    pub query: String,
    pub page_token: Option<String>,
    pub region_code: Option<String>,
    pub relevance_language: Option<String>,
    pub max_results: u32,
}

impl SearchParams {
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            max_results: 25,
            ..Default::default()
        }
    }
}

pub async fn search_videos(client: &Client, params: &SearchParams) -> Result<Page<Video>> {
    let query = params.query.trim();
    if query.is_empty() {
        return Ok(Page::default());
    }
    let mut q: Vec<(&str, String)> = vec![
        ("part", "snippet".into()),
        ("type", "video".into()),
        ("maxResults", params.max_results.clamp(1, 50).to_string()),
        ("q", query.to_string()),
        ("safeSearch", "moderate".into()),
    ];
    if let Some(t) = &params.page_token {
        q.push(("pageToken", t.clone()));
    }
    if let Some(r) = &params.region_code {
        q.push(("regionCode", r.clone()));
    }
    if let Some(l) = &params.relevance_language {
        q.push(("relevanceLanguage", l.clone()));
    }
    let resp: SearchResponse = client.get_json("search", &q, 100).await?;
    let next_page_token = resp.next_page_token;
    let ids: Vec<String> = resp
        .items
        .iter()
        .filter_map(|i| i.id.video_id.clone())
        .collect();
    let mut details = match videos_details(client, &ids).await {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!(error = %e, "video details lookup failed, continuing without durations");
            Vec::new()
        }
    };
    details.sort_by(|a, b| {
        ids.iter()
            .position(|id| id == &a.id)
            .unwrap_or(usize::MAX)
            .cmp(&ids.iter().position(|id| id == &b.id).unwrap_or(usize::MAX))
    });
    let by_id: std::collections::HashMap<&str, Video> =
        details.iter().map(|v| (v.id.as_str(), v.clone())).collect();
    let items = resp
        .items
        .iter()
        .filter_map(|item| {
            let id = item.id.video_id.clone()?;
            let base = by_id.get(id.as_str()).cloned().unwrap_or_default();
            Some(merge_search_item(base, item))
        })
        .collect();
    Ok(Page {
        items,
        next_page_token,
    })
}

fn merge_search_item(mut base: Video, item: &SearchItem) -> Video {
    if base.id.is_empty() {
        base.id = item.id.video_id.clone().unwrap_or_default();
        base.title = item.snippet.title.clone().unwrap_or_default();
        base.channel_id = item.snippet.channel_id.clone().unwrap_or_default();
        base.channel_title = item.snippet.channel_title.clone().unwrap_or_default();
        base.published_at = item.snippet.published_at.clone();
        base.thumbnail_url = item.snippet.thumbnail_url();
    }
    base
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
    #[serde(default)]
    items: Vec<SearchItem>,
}

#[derive(Deserialize)]
struct SearchItem {
    #[serde(default)]
    id: SearchItemId,
    #[serde(default)]
    snippet: Snippet,
}

#[derive(Deserialize, Default)]
struct SearchItemId {
    #[serde(rename = "videoId", default)]
    video_id: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct Snippet {
    #[serde(default)]
    title: Option<String>,
    #[serde(rename = "channelId", default)]
    channel_id: Option<String>,
    #[serde(rename = "channelTitle", default)]
    channel_title: Option<String>,
    #[serde(rename = "publishedAt", default)]
    published_at: Option<String>,
    #[serde(rename = "categoryId", default)]
    category_id: Option<String>,
    #[serde(default)]
    thumbnails: Thumbnails,
}

impl Snippet {
    pub(crate) fn thumbnail_url(&self) -> Option<String> {
        self.thumbnails
            .high
            .as_ref()
            .or(self.thumbnails.medium.as_ref())
            .or(self.thumbnails.def.as_ref())
            .map(|t| t.url.clone())
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct Thumbnails {
    #[serde(rename = "high", default)]
    pub(crate) high: Option<Thumb>,
    #[serde(rename = "medium", default)]
    pub(crate) medium: Option<Thumb>,
    #[serde(rename = "default", default)]
    pub(crate) def: Option<Thumb>,
}

#[derive(Deserialize)]
pub(crate) struct Thumb {
    pub(crate) url: String,
}

#[derive(Deserialize)]
pub(crate) struct VideoItemResponse {
    #[serde(default)]
    id: String,
    #[serde(default)]
    snippet: Snippet,
    #[serde(rename = "contentDetails", default)]
    content_details: ContentDetails,
    #[serde(default)]
    statistics: Statistics,
}

impl VideoItemResponse {
    pub(crate) fn into_video(self) -> Video {
        let thumbnail_url = self.snippet.thumbnail_url();
        let published_at = self.snippet.published_at;
        Video {
            id: self.id,
            title: self.snippet.title.unwrap_or_default(),
            channel_id: self.snippet.channel_id.unwrap_or_default(),
            channel_title: self.snippet.channel_title.unwrap_or_default(),
            thumbnail_url,
            published_at: published_at.clone(),
            duration_secs: crate::client::parse_iso8601_duration(
                self.content_details.duration.as_deref().unwrap_or(""),
            ),
            view_count: self.statistics.view_count.and_then(|v| v.parse().ok()),
            category_id: self.snippet.category_id,
            live: published_at.is_none(),
        }
    }
}

#[derive(Deserialize, Default)]
pub(crate) struct ContentDetails {
    #[serde(default)]
    duration: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct Statistics {
    #[serde(rename = "viewCount", default)]
    view_count: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultratube_core::models::validate_video_id;

    #[test]
    fn parses_search_response_fixture() {
        let json = r#"{
            "nextPageToken": "CAUQAA",
            "items": [
                {
                    "id": {"kind": "youtube#video", "videoId": "dQw4w9WgXcQ"},
                    "snippet": {
                        "title": "Sample Video",
                        "channelId": "UC123",
                        "channelTitle": "Sample Channel",
                        "publishedAt": "2024-01-01T00:00:00Z",
                        "thumbnails": {"medium": {"url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg"}}
                    }
                },
                {"id": {}, "snippet": {}}
            ]
        }"#;
        let resp: SearchResponse = serde_json::from_str(json).expect("fixture must parse");
        assert_eq!(resp.next_page_token.as_deref(), Some("CAUQAA"));
        assert_eq!(resp.items.len(), 2);
        assert_eq!(resp.items[0].id.video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert!(validate_video_id(
            resp.items[0].id.video_id.as_deref().unwrap()
        ));
        assert_eq!(
            resp.items[0].snippet.thumbnail_url().as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg")
        );
        let merged = merge_search_item(Video::default(), &resp.items[0]);
        assert_eq!(merged.title, "Sample Video");
        assert_eq!(merged.channel_title, "Sample Channel");
        assert!(resp.items[1].id.video_id.is_none());
    }
}
