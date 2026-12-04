use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use ultratube_core::{Error, PrivacyFilter, Result};

pub const API_BASE: &str = "https://www.googleapis.com/youtube/v3";

pub struct QuotaTracker {
    limit: u64,
    used: AtomicU64,
    day: AtomicU64,
}

impl QuotaTracker {
    pub fn new(limit: u64) -> Self {
        Self {
            limit,
            used: AtomicU64::new(0),
            day: AtomicU64::new(current_day()),
        }
    }

    pub fn ensure_capacity(&self, cost: u64) -> Result<()> {
        self.roll_if_needed();
        if self.used.load(Ordering::Relaxed) + cost > self.limit {
            return Err(Error::QuotaExceeded);
        }
        Ok(())
    }

    pub fn spend(&self, cost: u64) {
        self.roll_if_needed();
        self.used.fetch_add(cost, Ordering::Relaxed);
    }

    pub fn used_today(&self) -> u64 {
        self.roll_if_needed();
        self.used.load(Ordering::Relaxed)
    }

    pub fn limit(&self) -> u64 {
        self.limit
    }

    fn roll_if_needed(&self) {
        let today = current_day();
        let stored = self.day.load(Ordering::Relaxed);
        if stored != today
            && self
                .day
                .compare_exchange(stored, today, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            self.used.store(0, Ordering::Relaxed);
        }
    }
}

fn current_day() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0)
}

struct ClientInner {
    http: reqwest::Client,
    api_key: std::sync::RwLock<Option<String>>,
    quota: QuotaTracker,
    privacy: PrivacyFilter,
}

#[derive(Clone)]
pub struct Client {
    inner: Arc<ClientInner>,
}

impl Client {
    pub fn new(
        api_key: Option<String>,
        timeout: Duration,
        quota_limit: u64,
        privacy: PrivacyFilter,
    ) -> Result<Self> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .pool_idle_timeout(Duration::from_secs(90))
            .user_agent(concat!("UltraTube/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| Error::Http(e.to_string()))?;
        Ok(Self {
            inner: Arc::new(ClientInner {
                http,
                api_key: std::sync::RwLock::new(api_key),
                quota: QuotaTracker::new(quota_limit),
                privacy,
            }),
        })
    }

    pub fn set_api_key(&self, key: Option<String>) {
        let trimmed = key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
        *self.inner.api_key.write().expect("api key lock poisoned") = trimmed;
    }

    pub fn api_key(&self) -> Option<String> {
        self.inner
            .api_key
            .read()
            .expect("api key lock poisoned")
            .clone()
    }

    pub fn has_api_key(&self) -> bool {
        self.inner
            .api_key
            .read()
            .expect("api key lock poisoned")
            .is_some()
    }

    pub fn quota(&self) -> &QuotaTracker {
        &self.inner.quota
    }

    pub fn privacy(&self) -> &PrivacyFilter {
        &self.inner.privacy
    }

    pub async fn download_bytes(&self, url: &str) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            return Err(Error::InvalidInput("only https urls are allowed".into()));
        }
        if self.inner.privacy.classify(url) == ultratube_core::privacy::Classification::Blocked {
            // Never echo the URL into the error (log-scrubbing rule).
            return Err(Error::InvalidInput(
                "request blocked by the privacy filter".into(),
            ));
        }
        let bytes = self
            .inner
            .http
            .get(url)
            .send()
            .await
            .map_err(map_http_err)?
            .error_for_status()
            .map_err(map_http_err)?
            .bytes()
            .await
            .map_err(map_http_err)?;
        Ok(bytes.to_vec())
    }

    pub(crate) async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, String)],
        cost: u64,
    ) -> Result<T> {
        let key = self.api_key().ok_or_else(|| {
            Error::Config("YouTube API key is not configured. Set it in Settings or via ULTRATUBE_YOUTUBE_API_KEY.".into())
        })?;
        let url = format!("{API_BASE}/{path}");
        let resp = self
            .inner
            .http
            .get(&url)
            .query(params)
            .query(&[("key", key)])
            .send()
            .await
            .map_err(map_http_err)?;
        finish_json(resp, &self.inner.quota, cost).await
    }

    /// Authorized YouTube Data API call: authenticates with the signed-in
    /// user's OAuth bearer token instead of an API key (login spec PART 2/3).
    /// Shares the quota tracker; authorized calls bill the OAuth client's
    /// project, so the displayed quota stays a conservative estimate.
    pub async fn get_json_authorized<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, String)],
        cost: u64,
        bearer_token: &str,
    ) -> Result<T> {
        self.quota().ensure_capacity(cost)?;
        let url = format!("{API_BASE}/{path}");
        let resp = self
            .inner
            .http
            .get(&url)
            .query(params)
            .bearer_auth(bearer_token)
            .send()
            .await
            .map_err(map_http_err)?;
        finish_json(resp, &self.inner.quota, cost).await
    }
}

/// Shared tail of both API paths: quota accounting, Google error mapping
/// and JSON decoding. The cost is only spent on success.
async fn finish_json<T: DeserializeOwned>(
    resp: reqwest::Response,
    quota: &QuotaTracker,
    cost: u64,
) -> Result<T> {
    let status = resp.status();
    let body = resp.bytes().await.map_err(map_http_err)?;
    if !status.is_success() {
        if let Some(reason) = api_error_reason(&body)
            && matches!(reason.as_str(), "quotaExceeded" | "dailyLimitExceeded")
        {
            return Err(Error::QuotaExceeded);
        }
        let message = serde_json::from_slice::<ApiEnvelope>(&body)
            .ok()
            .and_then(|e| e.error.message)
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(Error::YouTubeApi {
            status: status.as_u16(),
            message,
        });
    }
    quota.spend(cost);
    serde_json::from_slice(&body).map_err(|e| Error::Data(e.to_string()))
}

fn map_http_err(e: reqwest::Error) -> Error {
    let scrubbed = if e.url().is_some() {
        e.without_url()
    } else {
        e
    };
    Error::Http(scrubbed.to_string())
}

fn api_error_reason(body: &[u8]) -> Option<String> {
    let env: ApiEnvelope = serde_json::from_slice(body).ok()?;
    env.error
        .errors
        .and_then(|list| list.into_iter().next())
        .map(|e| e.reason)
}

#[derive(Deserialize)]
struct ApiEnvelope {
    error: ApiError,
}

#[derive(Deserialize)]
struct ApiError {
    message: Option<String>,
    errors: Option<Vec<ApiErrorItem>>,
}

#[derive(Deserialize)]
struct ApiErrorItem {
    reason: String,
}

pub fn parse_iso8601_duration(input: &str) -> Option<u64> {
    let rest = input.strip_prefix('P')?;
    let mut total: u64 = 0;
    let mut num = String::new();
    let mut in_time = false;
    let mut parsed_any = false;
    for ch in rest.chars() {
        match ch {
            'T' => in_time = true,
            '0'..='9' => num.push(ch),
            'D' if !in_time => {
                total += parse_component(&num)? * 86_400;
                parsed_any = true;
            }
            'H' if in_time => {
                total += parse_component(&num)? * 3_600;
                parsed_any = true;
            }
            'M' if in_time => {
                total += parse_component(&num)? * 60;
                parsed_any = true;
            }
            'S' if in_time => {
                total += parse_component(&num)?;
                parsed_any = true;
            }
            _ => return None,
        }
        if !ch.is_ascii_digit() {
            num.clear();
        }
    }
    if !parsed_any {
        return None;
    }
    Some(total)
}

fn parse_component(num: &str) -> Option<u64> {
    if num.is_empty() {
        return None;
    }
    num.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_tracks_daily_usage() {
        let q = QuotaTracker::new(100);
        assert!(q.ensure_capacity(100).is_ok());
        q.spend(60);
        assert!(q.ensure_capacity(50).is_err());
        assert!(q.ensure_capacity(40).is_ok());
        assert_eq!(q.used_today(), 60);
    }

    #[test]
    fn quota_zero_limit_blocks_everything() {
        let q = QuotaTracker::new(0);
        assert!(q.ensure_capacity(1).is_err());
    }

    #[test]
    fn parses_iso8601_durations() {
        assert_eq!(parse_iso8601_duration("PT0S"), Some(0));
        assert_eq!(parse_iso8601_duration("PT4M13S"), Some(253));
        assert_eq!(parse_iso8601_duration("PT1H"), Some(3_600));
        assert_eq!(parse_iso8601_duration("PT1H2M3S"), Some(3_723));
        assert_eq!(parse_iso8601_duration("P1DT12H"), Some(129_600));
        assert_eq!(parse_iso8601_duration("PT"), None);
        assert_eq!(parse_iso8601_duration("garbage"), None);
        assert_eq!(parse_iso8601_duration("P1Y"), None);
    }
}
