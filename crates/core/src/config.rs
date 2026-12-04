use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub api_key: Option<String>,
    pub region_code: String,
    pub http_timeout: Duration,
    pub search_debounce: Duration,
    pub thumbnail_cache_bytes: u64,
    pub thumbnail_concurrency: usize,
    pub quota_limit: u64,
    pub privacy_filter: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data_dir: default_data_dir(),
            cache_dir: default_cache_dir(),
            api_key: None,
            region_code: "US".to_string(),
            http_timeout: Duration::from_secs(15),
            search_debounce: Duration::from_millis(300),
            thumbnail_cache_bytes: 256 * 1024 * 1024,
            thumbnail_concurrency: 4,
            quota_limit: 10_000,
            privacy_filter: true,
        }
    }
}

fn default_data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ultratube")
}

fn default_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")))
        .join("ultratube")
}

impl Config {
    pub fn load() -> Self {
        let mut cfg = Config::default();
        if let Ok(region) = std::env::var("ULTRATUBE_REGION") {
            let region = region.trim().to_uppercase();
            if region.len() == 2 && region.chars().all(|c| c.is_ascii_alphabetic()) {
                cfg.region_code = region;
            }
        }
        if let Ok(key) = std::env::var("ULTRATUBE_YOUTUBE_API_KEY") {
            let key = key.trim().to_string();
            if !key.is_empty() {
                cfg.api_key = Some(key);
            }
        }
        if let Ok(flag) = std::env::var("ULTRATUBE_PRIVACY_FILTER") {
            let flag = flag.trim().to_ascii_lowercase();
            if matches!(flag.as_str(), "0" | "off" | "false" | "no") {
                cfg.privacy_filter = false;
            }
        }
        cfg
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        std::fs::create_dir_all(&self.cache_dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let cfg = Config::default();
        assert_eq!(cfg.region_code, "US");
        assert!(cfg.thumbnail_cache_bytes > 0);
        assert!(cfg.thumbnail_concurrency > 0);
        assert!(cfg.quota_limit > 0);
        assert!(cfg.api_key.is_none());
        assert!(cfg.privacy_filter);
    }
}
