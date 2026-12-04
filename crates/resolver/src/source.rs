use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

pub type CancelRx = tokio::sync::oneshot::Receiver<()>;

pub enum MediaSource {
    LocalFile(PathBuf),
    AuthorizedUrl(String),
    YouTubeVideoId(String),
}

impl std::fmt::Debug for MediaSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LocalFile(path) => write!(f, "LocalFile({})", path.display()),
            Self::AuthorizedUrl(url) => {
                let scheme_end = url.find("://").map(|i| i + 3).unwrap_or(0);
                write!(f, "AuthorizedUrl({}…)", &url[..scheme_end.min(url.len())])
            }
            Self::YouTubeVideoId(id) => write!(f, "YouTubeVideoId({id})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResolvedSource {
    pub video_url: String,
    pub audio_url: Option<String>,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    pub expires_hint_secs: Option<u64>,
}

impl ResolvedSource {
    pub fn direct(url: impl Into<String>) -> Self {
        Self {
            video_url: url.into(),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolveFailureKind {
    Private,
    AgeRestricted,
    DrmProtected,
    GeoBlocked,
    Unavailable,
    Network,
    Parse,
    Unknown,
}

impl std::fmt::Display for ResolveFailureKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl ResolveFailureKind {
    pub fn user_message(self) -> &'static str {
        match self {
            Self::Private => "This video is private and cannot be played.",
            Self::AgeRestricted => {
                "This video is age-restricted; playback is not supported without an account."
            }
            Self::DrmProtected => {
                "This video is DRM-protected and cannot be played. DRM is never bypassed."
            }
            Self::GeoBlocked => "This video is not available in the current region.",
            Self::Unavailable => "This video is unavailable (removed or restricted).",
            Self::Network => "A network error occurred while resolving the source.",
            Self::Parse => "The resolver returned an unexpected response.",
            Self::Unknown => "The source could not be resolved.",
        }
    }
}

#[derive(Debug, Error)]
pub enum ResolveError {
    #[error("{0}")]
    Unsupported(&'static str),
    #[error("resolver unavailable: {0}")]
    Unavailable(String),
    #[error("resolution cancelled")]
    Cancelled,
    #[error("resolution timed out")]
    Timeout,
    #[error("{kind}: {message}")]
    Failed {
        kind: ResolveFailureKind,
        message: String,
    },
    #[error("invalid input: {0}")]
    InvalidInput(String),
}

use thiserror::Error;
use ultratube_core::errors::Error;

impl From<ResolveError> for Error {
    fn from(e: ResolveError) -> Self {
        match e {
            ResolveError::InvalidInput(m) => Error::InvalidInput(m),
            other => Error::Playback(other.to_string()),
        }
    }
}

pub trait SourceResolver: Send + Sync {
    fn name(&self) -> &'static str;

    fn supports(&self, source: &MediaSource) -> bool;

    fn resolve(
        &self,
        source: MediaSource,
        cancel: CancelRx,
    ) -> Pin<Box<dyn Future<Output = std::result::Result<ResolvedSource, ResolveError>> + Send + '_>>;
}

pub struct AuthorizedUrlRules;

impl AuthorizedUrlRules {
    pub fn validate(url: &str) -> std::result::Result<(), ResolveError> {
        let Some(rest) = url.strip_prefix("https://") else {
            return Err(ResolveError::Unsupported("only https urls are authorized"));
        };
        if rest.is_empty() {
            return Err(ResolveError::InvalidInput("url has no host".into()));
        }
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.is_empty() {
            return Err(ResolveError::InvalidInput("url has no host".into()));
        }
        if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(ResolveError::InvalidInput(
                "url contains control characters".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_never_leaks_stream_urls() {
        let src = MediaSource::AuthorizedUrl("https://example.com/stream.m3u8?token=secret".into());
        let rendered = format!("{src:?}");
        assert!(!rendered.contains("token=secret"));
        assert!(rendered.starts_with("AuthorizedUrl(https://…"));
        assert!(
            !format!("{:?}", MediaSource::YouTubeVideoId("dQw4w9WgXcQ".into()))
                .contains("watch?v=")
        );
    }

    #[test]
    fn authorized_url_rules() {
        assert!(AuthorizedUrlRules::validate("https://example.com/video.m3u8").is_ok());
        assert!(AuthorizedUrlRules::validate("http://example.com/video.m3u8").is_err());
        assert!(AuthorizedUrlRules::validate("file:///etc/passwd").is_err());
        assert!(AuthorizedUrlRules::validate("javascript:alert(1)").is_err());
        assert!(AuthorizedUrlRules::validate("not a url").is_err());
    }
}
