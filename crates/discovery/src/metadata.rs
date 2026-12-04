use ultratube_core::Result;
use ultratube_core::models::{Channel, Video};

use crate::client::Client;
use crate::search::VideoItemResponse;

pub async fn video(client: &Client, id: &str) -> Result<Video> {
    let items = videos_details(client, std::slice::from_ref(&id.to_string())).await?;
    items
        .into_iter()
        .next()
        .ok_or_else(|| ultratube_core::Error::YouTubeApi {
            status: 404,
            message: "video not found".into(),
        })
}

pub async fn channel(client: &Client, id: &str) -> Result<Channel> {
    let q: Vec<(&str, String)> = vec![
        ("part", "snippet,statistics".into()),
        ("id", id.to_string()),
    ];
    let resp: ChannelsResponse = client.get_json("channels", &q, 1).await?;
    resp.items
        .into_iter()
        .next()
        .map(|c| {
            let thumbnail_url = c.snippet.thumbnail_url();
            Channel {
                id: c.id,
                title: c.snippet.title.unwrap_or_default(),
                thumbnail_url,
                subscriber_count: c.statistics.subscriber_count.and_then(|v| v.parse().ok()),
            }
        })
        .ok_or_else(|| ultratube_core::Error::YouTubeApi {
            status: 404,
            message: "channel not found".into(),
        })
}

pub(crate) async fn videos_details(client: &Client, ids: &[String]) -> Result<Vec<Video>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::with_capacity(ids.len());
    for chunk in ids.chunks(50) {
        let q: Vec<(&str, String)> = vec![
            ("part", "snippet,contentDetails,statistics".into()),
            ("id", chunk.join(",")),
        ];
        let resp: VideosListResponse = client.get_json("videos", &q, 1).await?;
        out.extend(resp.items.into_iter().map(|i| i.into_video()));
    }
    Ok(out)
}

#[derive(serde::Deserialize)]
struct VideosListResponse {
    #[serde(default)]
    items: Vec<VideoItemResponse>,
}

#[derive(serde::Deserialize)]
struct ChannelsResponse {
    #[serde(default)]
    items: Vec<ChannelItem>,
}

#[derive(serde::Deserialize)]
struct ChannelItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    snippet: ChannelSnippet,
    #[serde(default)]
    statistics: ChannelStatistics,
}

#[derive(serde::Deserialize, Default)]
struct ChannelSnippet {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    thumbnails: crate::search::Thumbnails,
}

impl ChannelSnippet {
    fn thumbnail_url(&self) -> Option<String> {
        self.thumbnails
            .high
            .as_ref()
            .or(self.thumbnails.medium.as_ref())
            .or(self.thumbnails.def.as_ref())
            .map(|t| t.url.clone())
    }
}

#[derive(serde::Deserialize, Default)]
struct ChannelStatistics {
    #[serde(rename = "subscriberCount", default)]
    subscriber_count: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_channels_response_fixture() {
        let json = r#"{
            "items": [
                {
                    "id": "UC123",
                    "snippet": {"title": "Chan", "thumbnails": {"default": {"url": "https://yt3.ggpht.com/x=s88-c-k-c0x00ffffff-no-rj"}}},
                    "statistics": {"subscriberCount": "42000"}
                }
            ]
        }"#;
        let resp: ChannelsResponse = serde_json::from_str(json).expect("fixture must parse");
        let ch = resp.items.into_iter().next().expect("one item");
        assert_eq!(ch.id, "UC123");
        assert_eq!(ch.snippet.title.as_deref(), Some("Chan"));
        assert_eq!(ch.statistics.subscriber_count.as_deref(), Some("42000"));
    }

    #[test]
    fn channels_snippet_defaults() {
        let empty: ChannelSnippet = Default::default();
        assert!(empty.title.is_none());
        assert!(empty.thumbnail_url().is_none());
    }
}
