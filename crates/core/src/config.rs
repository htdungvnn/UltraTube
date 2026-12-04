use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PerformanceMode {
    Performance,
    #[default]
    Balanced,
    UltraEco,
}

impl PerformanceMode {
    pub const ALL: [PerformanceMode; 3] = [
        PerformanceMode::Performance,
        PerformanceMode::Balanced,
        PerformanceMode::UltraEco,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Balanced => "balanced",
            Self::UltraEco => "ultra-eco",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::UltraEco => "Ultra Eco",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|m| *m == self).unwrap_or(1)
    }

    pub fn budgets(self) -> Budgets {
        match self {
            Self::Performance => Budgets {
                thumbnail_concurrency: 8,
                thumbnail_cache_bytes: 512 * 1024 * 1024,
            },
            Self::Balanced => Budgets {
                thumbnail_concurrency: 4,
                thumbnail_cache_bytes: 256 * 1024 * 1024,
            },
            Self::UltraEco => Budgets {
                thumbnail_concurrency: 2,
                thumbnail_cache_bytes: 96 * 1024 * 1024,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budgets {
    pub thumbnail_concurrency: usize,
    pub thumbnail_cache_bytes: u64,
}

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
    fn mode_parsing_roundtrip() {
        for mode in PerformanceMode::ALL {
            assert_eq!(PerformanceMode::parse(mode.key()), Some(mode));
        }
        assert_eq!(PerformanceMode::parse("bogus"), None);
        assert_eq!(PerformanceMode::default(), PerformanceMode::Balanced);
    }

    #[test]
    fn budgets_shrink_toward_eco() {
        let perf = PerformanceMode::Performance.budgets();
        let balanced = PerformanceMode::Balanced.budgets();
        let eco = PerformanceMode::UltraEco.budgets();
        assert!(perf.thumbnail_concurrency > balanced.thumbnail_concurrency);
        assert!(balanced.thumbnail_concurrency > eco.thumbnail_concurrency);
        assert!(perf.thumbnail_cache_bytes > balanced.thumbnail_cache_bytes);
        assert!(balanced.thumbnail_cache_bytes > eco.thumbnail_cache_bytes);
        assert!(eco.thumbnail_cache_bytes > 0);
        assert!(eco.thumbnail_concurrency > 0);
    }

    #[test]
    fn mode_index_matches_all_order() {
        for (i, mode) in PerformanceMode::ALL.iter().enumerate() {
            assert_eq!(mode.index(), i);
        }
    }
}
