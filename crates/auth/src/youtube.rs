//! Authorized YouTube Data API v3 calls (login spec PART 3). Everything
//! here requires a signed-in session; guest features never touch this
//! module. Scopes: youtube.readonly (least privilege).
//!
//! Quota: authorized calls share the app's quota tracker so the Settings
//! page keeps a single honest usage estimate. Pagination is page-token based
//! and callers stay lazy (load on view, never poll).

use serde::Deserialize;
use ultratube_core::models::{Channel, Video};
use ultratube_core::{Error, Result};
use ultratube_discovery::client::Client;

use crate::tokens::TokenManager;

/// Quota cost per list call (YouTube Data API: each list operation = 1 unit).
const UNIT: u64 = 1;

/// The signed-in user's own channel (`channels.list?mine=true`).
pub async fn my_channel(client: &Client, tm: &TokenManager) -> Result<Channel> {
    let token = tm.access_token().await?;
    let q: Vec<(&str, String)> = vec![("part", "snippet".into()), ("mine", "true".into())];
    let resp: ChannelsResponse = client
        .get_json_authorized("channels", &q, UNIT, &token)
        .await?;
    resp.items
        .into_iter()
        .next()
        .map(|c| Channel {
            thumbnail_url: c.snippet.thumbnail_url(),
            title: c.snippet.title.unwrap_or_default(),
            id: c.id,
            subscriber_count: None,
        })
        .ok_or_else(|| Error::YouTubeApi {
            status: 404,
            message: "no channel bound to this Google account".into(),
        })
}

/// One subscribed channel (snippet only: no statistics round-trip).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    pub channel_id: String,
    pub title: String,
    pub thumbnail_url: Option<String>,
}

/// Subscribed channels, newest subscription first (YouTube's fixed order).
pub async fn my_subscriptions(
    client: &Client,
    tm: &TokenManager,
    page_token: Option<&str>,
    max_results: u32,
) -> Result<ultratube_core::models::Page<Subscription>> {
    let token = tm.access_token().await?;
    let mut q: Vec<(&str, String)> = vec![
        ("part", "snippet".into()),
        ("mine", "true".into()),
        ("maxResults", max_results.clamp(1, 50).to_string()),
    ];
    if let Some(t) = page_token {
        q.push(("pageToken", t.to_string()));
    }
    let resp: SubscriptionsResponse = client
        .get_json_authorized("subscriptions", &q, UNIT, &token)
        .await?;
    let items = resp
        .items
        .into_iter()
        .map(|s| Subscription {
            channel_id: s.snippet.resource_id.channel_id,
            title: s.snippet.title.unwrap_or_default(),
            thumbnail_url: s.snippet.thumbnails.as_ref().and_then(|t| t.url()),
        })
        .filter(|s| !s.channel_id.is_empty())
        .collect();
    Ok(ultratube_core::models::Page {
        items,
        next_page_token: resp.next_page_token,
    })
}

/// One user-owned playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub thumbnail_url: Option<String>,
    pub item_count: u64,
}

/// The user's own playlists.
pub async fn my_playlists(
    client: &Client,
    tm: &TokenManager,
    page_token: Option<&str>,
    max_results: u32,
) -> Result<ultratube_core::models::Page<Playlist>> {
    let token = tm.access_token().await?;
    let mut q: Vec<(&str, String)> = vec![
        ("part", "snippet,contentDetails".into()),
        ("mine", "true".into()),
        ("maxResults", max_results.clamp(1, 50).to_string()),
    ];
    if let Some(t) = page_token {
        q.push(("pageToken", t.to_string()));
    }
    let resp: PlaylistsResponse = client
        .get_json_authorized("playlists", &q, UNIT, &token)
        .await?;
    let items = resp
        .items
        .into_iter()
        .map(|p| Playlist {
            id: p.id,
            title: p.snippet.title.unwrap_or_default(),
            thumbnail_url: p.snippet.thumbnails.as_ref().and_then(|t| t.url()),
            item_count: p
                .content_details
                .and_then(|c| c.item_count)
                .unwrap_or(0)
                .max(0) as u64,
        })
        .filter(|p| !p.id.is_empty())
        .collect();
    Ok(ultratube_core::models::Page {
        items,
        next_page_token: resp.next_page_token,
    })
}

/// Videos of a playlist (playlistItems). Durations are filled in with one
/// batched `videos` call per page so the player shows real lengths without
/// a per-video lookup.
pub async fn playlist_videos(
    client: &Client,
    tm: &TokenManager,
    playlist_id: &str,
    page_token: Option<&str>,
    max_results: u32,
) -> Result<ultratube_core::models::Page<Video>> {
    let token = tm.access_token().await?;
    let mut q: Vec<(&str, String)> = vec![
        ("part", "snippet,contentDetails".into()),
        ("playlistId", playlist_id.trim().to_string()),
        ("maxResults", max_results.clamp(1, 50).to_string()),
    ];
    if let Some(t) = page_token {
        q.push(("pageToken", t.to_string()));
    }
    let resp: PlaylistItemsResponse = client
        .get_json_authorized("playlistItems", &q, UNIT, &token)
        .await?;
    let next_page_token = resp.next_page_token;
    let mut videos: Vec<Video> = resp
        .items
        .into_iter()
        .filter_map(|i| {
            let id = i.content_details.video_id?;
            Some(Video {
                id,
                title: i.snippet.title.unwrap_or_default(),
                channel_id: i.snippet.video_owner_channel_id.unwrap_or_default(),
                channel_title: i.snippet.video_owner_channel_title.unwrap_or_default(),
                published_at: i.snippet.published_at,
                thumbnail_url: i.snippet.thumbnails.as_ref().and_then(|t| t.url()),
                ..Default::default()
            })
        })
        .collect();
    fill_durations(client, &token, &mut videos).await?;
    Ok(ultratube_core::models::Page {
        items: videos,
        next_page_token,
    })
}

/// Latest uploads of one channel: resolve the channel's uploads playlist
/// (1 unit), then reuse the playlist-items path. No background polling;
/// loaded only when the user opens a channel.
pub async fn channel_uploads(
    client: &Client,
    tm: &TokenManager,
    channel_id: &str,
    page_token: Option<&str>,
    max_results: u32,
) -> Result<ultratube_core::models::Page<Video>> {
    let token = tm.access_token().await?;
    let uploads = match page_token {
        // Pagination continues on the uploads playlist itself.
        Some(t) => (String::new(), t.to_string()),
        None => {
            let q: Vec<(&str, String)> = vec![
                ("part", "contentDetails".into()),
                ("id", channel_id.trim().to_string()),
            ];
            let resp: ChannelUploadsResponse = client
                .get_json_authorized("channels", &q, UNIT, &token)
                .await?;
            let uploads = resp
                .items
                .into_iter()
                .next()
                .and_then(|c| c.content_details)
                .and_then(|c| c.related_playlists)
                .and_then(|r| r.uploads)
                .filter(|u| !u.is_empty())
                .ok_or_else(|| Error::YouTubeApi {
                    status: 404,
                    message: "channel has no public uploads playlist".into(),
                })?;
            (uploads, String::new())
        }
    };
    let (uploads_playlist, page_token) = uploads;
    let page_token = if page_token.is_empty() {
        None
    } else {
        Some(page_token)
    };
    playlist_videos(
        client,
        tm,
        &uploads_playlist,
        page_token.as_deref(),
        max_results,
    )
    .await
}

/// One batched videos.list call per page (chunks of 50) to attach durations.
async fn fill_durations(client: &Client, token: &str, videos: &mut [Video]) -> Result<()> {
    for chunk in videos.chunks_mut(50) {
        let ids: Vec<&str> = chunk.iter().map(|v| v.id.as_str()).collect();
        if ids.is_empty() {
            continue;
        }
        let q: Vec<(&str, String)> = vec![("part", "contentDetails".into()), ("id", ids.join(","))];
        let resp: VideosResponse = client
            .get_json_authorized("videos", &q, UNIT, token)
            .await?;
        let by_id: std::collections::HashMap<String, Option<u64>> = resp
            .items
            .into_iter()
            .map(|v| {
                (
                    v.id,
                    ultratube_discovery::client::parse_iso8601_duration(
                        v.content_details.duration.as_deref().unwrap_or(""),
                    ),
                )
            })
            .collect();
        for video in chunk.iter_mut() {
            if let Some(duration) = by_id.get(&video.id) {
                video.duration_secs = *duration;
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Response shapes (subset of the YouTube Data API v3 JSON)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct ChannelsResponse {
    #[serde(default)]
    items: Vec<ChannelItem>,
}

#[derive(Deserialize)]
struct ChannelItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    snippet: Snippet,
}

#[derive(Deserialize, Default)]
struct Snippet {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    thumbnails: Option<Thumbnails>,
}

impl Snippet {
    fn thumbnail_url(&self) -> Option<String> {
        self.thumbnails.as_ref().and_then(|t| t.url())
    }
}

#[derive(Deserialize, Default)]
struct Thumbnails {
    #[serde(rename = "default", default)]
    default: Option<Thumb>,
    #[serde(default)]
    medium: Option<Thumb>,
    #[serde(rename = "high", default)]
    high: Option<Thumb>,
}

impl Thumbnails {
    fn url(&self) -> Option<String> {
        self.high
            .as_ref()
            .or(self.medium.as_ref())
            .or(self.default.as_ref())
            .map(|t| t.url.clone())
            .filter(|u| !u.is_empty())
    }
}

#[derive(Deserialize)]
struct Thumb {
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct SubscriptionsResponse {
    #[serde(rename = "nextPageToken", default)]
    next_page_token: Option<String>,
    #[serde(default)]
    items: Vec<SubscriptionItem>,
}

#[derive(Deserialize)]
struct SubscriptionItem {
    #[serde(default)]
    snippet: SubscriptionSnippet,
}

#[derive(Deserialize, Default)]
struct SubscriptionSnippet {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    thumbnails: Option<Thumbnails>,
    #[serde(rename = "resourceId", default)]
    resource_id: ResourceId,
}

#[derive(Deserialize, Default)]
struct ResourceId {
    #[serde(rename = "channelId", default)]
    channel_id: String,
}

#[derive(Deserialize)]
struct PlaylistsResponse {
    #[serde(rename = "nextPageToken", default)]
    next_page_token: Option<String>,
    #[serde(default)]
    items: Vec<PlaylistItem>,
}

#[derive(Deserialize)]
struct PlaylistItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    snippet: Snippet,
    #[serde(rename = "contentDetails", default)]
    content_details: Option<PlaylistContentDetails>,
}

#[derive(Deserialize, Default)]
struct PlaylistContentDetails {
    #[serde(rename = "itemCount", default)]
    item_count: Option<i64>,
}

#[derive(Deserialize)]
struct PlaylistItemsResponse {
    #[serde(rename = "nextPageToken", default)]
    next_page_token: Option<String>,
    #[serde(default)]
    items: Vec<PlaylistVideoItem>,
}

#[derive(Deserialize)]
struct PlaylistVideoItem {
    #[serde(default)]
    snippet: PlaylistVideoSnippet,
    #[serde(rename = "contentDetails", default)]
    content_details: PlaylistVideoContentDetails,
}

#[derive(Deserialize, Default)]
struct PlaylistVideoSnippet {
    #[serde(default)]
    title: Option<String>,
    #[serde(rename = "publishedAt", default)]
    published_at: Option<String>,
    #[serde(default)]
    thumbnails: Option<Thumbnails>,
    #[serde(rename = "videoOwnerChannelId", default)]
    video_owner_channel_id: Option<String>,
    #[serde(rename = "videoOwnerChannelTitle", default)]
    video_owner_channel_title: Option<String>,
}

#[derive(Deserialize, Default)]
struct PlaylistVideoContentDetails {
    #[serde(rename = "videoId", default)]
    video_id: Option<String>,
}

#[derive(Deserialize)]
struct ChannelUploadsResponse {
    #[serde(default)]
    items: Vec<ChannelUploadsItem>,
}

#[derive(Deserialize)]
struct ChannelUploadsItem {
    #[serde(rename = "contentDetails", default)]
    content_details: Option<UploadsContentDetails>,
}

#[derive(Deserialize, Default)]
struct UploadsContentDetails {
    #[serde(rename = "relatedPlaylists", default)]
    related_playlists: Option<RelatedPlaylists>,
}

#[derive(Deserialize, Default)]
struct RelatedPlaylists {
    #[serde(default)]
    uploads: Option<String>,
}

#[derive(Deserialize)]
struct VideosResponse {
    #[serde(default)]
    items: Vec<VideosItem>,
}

#[derive(Deserialize)]
struct VideosItem {
    #[serde(default)]
    id: String,
    #[serde(rename = "contentDetails", default)]
    content_details: VideoContentDetails,
}

#[derive(Deserialize, Default)]
struct VideoContentDetails {
    #[serde(default)]
    duration: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_subscriptions_fixture() {
        let json = r#"{
            "nextPageToken": "CAUQAA",
            "items": [
                {
                    "snippet": {
                        "title": "Some Channel",
                        "publishedAt": "2024-02-03T00:00:00Z",
                        "resourceId": {"channelId": "UC123"},
                        "thumbnails": {"medium": {"url": "https://yt3.ggpht.com/a.jpg"}}
                    }
                }
            ]
        }"#;
        let resp: SubscriptionsResponse = serde_json::from_str(json).expect("parse");
        assert_eq!(resp.next_page_token.as_deref(), Some("CAUQAA"));
        let s = &resp.items[0];
        assert_eq!(s.snippet.resource_id.channel_id, "UC123");
        assert_eq!(s.snippet.title.as_deref(), Some("Some Channel"));
    }

    #[test]
    fn parses_playlists_fixture_with_counts() {
        let json = r#"{
            "items": [
                {
                    "id": "PL1",
                    "snippet": {"title": "Faves", "thumbnails": {"high": {"url": "https://i.ytimg.com/p.jpg"}}},
                    "contentDetails": {"itemCount": 12}
                }
            ]
        }"#;
        let resp: PlaylistsResponse = serde_json::from_str(json).expect("parse");
        assert_eq!(resp.items[0].id, "PL1");
        assert_eq!(
            resp.items[0]
                .content_details
                .as_ref()
                .and_then(|c| c.item_count),
            Some(12)
        );
    }

    #[test]
    fn parses_playlist_items_fixture() {
        let json = r#"{
            "items": [
                {
                    "snippet": {
                        "title": "Video",
                        "publishedAt": "2024-01-01T00:00:00Z",
                        "videoOwnerChannelTitle": "Chan",
                        "thumbnails": {"default": {"url": "https://i.ytimg.com/v.jpg"}}
                    },
                    "contentDetails": {"videoId": "dQw4w9WgXcQ"}
                },
                {"contentDetails": {}}
            ]
        }"#;
        let resp: PlaylistItemsResponse = serde_json::from_str(json).expect("parse");
        assert_eq!(resp.items.len(), 2);
        assert_eq!(
            resp.items[0].content_details.video_id.as_deref(),
            Some("dQw4w9WgXcQ")
        );
        assert!(resp.items[1].content_details.video_id.is_none());
    }

    #[test]
    fn parses_uploads_playlist_reference() {
        let json = r#"{"items": [{"contentDetails": {"relatedPlaylists": {"uploads": "UU123"}}}]}"#;
        let resp: ChannelUploadsResponse = serde_json::from_str(json).expect("parse");
        assert_eq!(
            resp.items[0]
                .content_details
                .as_ref()
                .and_then(|c| c.related_playlists.as_ref())
                .and_then(|r| r.uploads.as_deref()),
            Some("UU123")
        );
    }

    #[test]
    fn empty_and_missing_arrays_stay_safe() {
        let resp: SubscriptionsResponse = serde_json::from_str("{}").expect("parse");
        assert!(resp.items.is_empty());
        let resp: PlaylistsResponse = serde_json::from_str("{}").expect("parse");
        assert!(resp.items.is_empty());
    }
}
