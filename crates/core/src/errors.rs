use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("youtube api error ({status}): {message}")]
    YouTubeApi { status: u16, message: String },
    #[error("youtube api quota exceeded")]
    QuotaExceeded,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("playback error: {0}")]
    Playback(String),
    #[error("network error: {0}")]
    Http(String),
    #[error("data error: {0}")]
    Data(String),
    #[error("authentication error: {0}")]
    Auth(String),
    #[error("authentication session expired")]
    SessionExpired,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
