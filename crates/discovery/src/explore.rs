use serde::Deserialize;
use ultratube_core::Result;
use ultratube_core::models::{Category, Page, Video};

use crate::client::Client;
use crate::search::VideoItemResponse;

#[derive(Debug, Clone, Default)]
pub struct ExploreParams {
    pub region_code: String,
    pub category_id: Option<String>,
    pub page_token: Option<String>,
    pub max_results: u32,
}

pub async fn popular_videos(client: &Client, params: &ExploreParams) -> Result<Page<Video>> {
    let region = params.region_code.trim().to_uppercase();
    let region = if region.len() == 2 {
        region
    } else {
        "US".to_string()
    };
    let mut q: Vec<(&str, String)> = vec![
        ("part", "snippet,contentDetails,statistics".into()),
        ("chart", "mostPopular".into()),
        ("regionCode", region),
        ("maxResults", params.max_results.clamp(1, 50).to_string()),
    ];
    if let Some(cat) = &params.category_id
        && !cat.is_empty()
        && cat != "all"
    {
        q.push(("videoCategoryId", cat.clone()));
    }
    if let Some(t) = &params.page_token {
        q.push(("pageToken", t.clone()));
    }
    let resp: VideosResponse = client.get_json("videos", &q, 1).await?;
    let items = resp.items.into_iter().map(|i| i.into_video()).collect();
    Ok(Page {
        items,
        next_page_token: resp.next_page_token,
    })
}

pub async fn categories(client: &Client, region_code: &str) -> Result<Vec<Category>> {
    let region = region_code.trim().to_uppercase();
    let region = if region.len() == 2 {
        region
    } else {
        "US".to_string()
    };
    let q: Vec<(&str, String)> = vec![("part", "snippet".into()), ("regionCode", region)];
    let resp: CategoriesResponse = client.get_json("videoCategories", &q, 1).await?;
    Ok(resp
        .items
        .into_iter()
        .filter(|c| c.snippet.assignable)
        .map(|c| Category {
            id: c.id,
            title: c.snippet.title,
        })
        .collect())
}

#[derive(Deserialize)]
struct VideosResponse {
    #[serde(rename = "nextPageToken", default)]
    next_page_token: Option<String>,
    #[serde(default)]
    items: Vec<VideoItemResponse>,
}

#[derive(Deserialize)]
struct CategoriesResponse {
    #[serde(default)]
    items: Vec<CategoryItem>,
}

#[derive(Deserialize)]
struct CategoryItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    snippet: CategorySnippet,
}

#[derive(Deserialize, Default)]
struct CategorySnippet {
    #[serde(default)]
    title: String,
    #[serde(default = "default_true")]
    assignable: bool,
}

fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_videos_response_fixture() {
        let json = r#"{
            "nextPageToken": "CAUQAA",
            "items": [
                {
                    "id": "dQw4w9WgXcQ",
                    "snippet": {
                        "title": "Sample",
                        "channelId": "UC123",
                        "channelTitle": "Chan",
                        "publishedAt": "2024-01-01T00:00:00Z",
                        "thumbnails": {"high": {"url": "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"}}
                    },
                    "contentDetails": {"duration": "PT4M13S"},
                    "statistics": {"viewCount": "1234567"}
                }
            ]
        }"#;
        let resp: VideosResponse = serde_json::from_str(json).expect("fixture must parse");
        assert_eq!(resp.next_page_token.as_deref(), Some("CAUQAA"));
        let video = resp
            .items
            .into_iter()
            .next()
            .expect("one item")
            .into_video();
        assert_eq!(video.id, "dQw4w9WgXcQ");
        assert_eq!(video.duration_secs, Some(253));
        assert_eq!(video.view_count, Some(1_234_567));
        assert_eq!(
            video.thumbnail_url.as_deref(),
            Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg")
        );
    }

    #[test]
    fn parses_categories_response_fixture() {
        let json = r#"{
            "items": [
                {"id": "10", "snippet": {"title": "Music", "assignable": true}},
                {"id": "0", "snippet": {"title": "All", "assignable": false}}
            ]
        }"#;
        let resp: CategoriesResponse = serde_json::from_str(json).expect("fixture must parse");
        let cats: Vec<Category> = resp
            .items
            .into_iter()
            .filter(|c| c.snippet.assignable)
            .map(|c| Category {
                id: c.id,
                title: c.snippet.title,
            })
            .collect();
        assert_eq!(cats.len(), 1);
        assert_eq!(cats[0].id, "10");
        assert_eq!(cats[0].title, "Music");
    }
}
