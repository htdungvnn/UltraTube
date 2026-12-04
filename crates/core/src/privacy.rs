use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Outcome of checking a URL against the privacy filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Classification {
    Allowed,
    Blocked,
}

/// Minimal domain-based privacy filter (`docs/ad-block.md`).
///
/// Allow-by-default: only hosts on the tracker list are blocked, and only for
/// requests UltraTube itself issues through its HTTP client. Playback traffic
/// (yt-dlp subprocess, libmpv) is out of scope by design — there is no proxy,
/// no system-wide hook, and no claim that YouTube advertisements are blocked.
#[derive(Debug, Default)]
pub struct PrivacyFilter {
    enabled: AtomicBool,
    blocked_count: AtomicU64,
}

/// Verified-unnecessary tracking/advertising hosts for the requests this app
/// makes (API metadata + thumbnails). Subdomains match via suffix. Shared
/// media delivery hosts must never be added here (`docs/ad-block.md` §3.1).
const TRACKER_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "google-analytics.com",
    "analytics.google.com",
    "googletagmanager.com",
    "adservice.google.com",
    "ads.youtube.com",
];

impl PrivacyFilter {
    /// Enabled by default (privacy by default).
    pub const fn new() -> Self {
        Self {
            enabled: AtomicBool::new(true),
            blocked_count: AtomicU64::new(0),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Session-only counter; never persisted.
    pub fn blocked_count(&self) -> u64 {
        self.blocked_count.load(Ordering::Relaxed)
    }

    pub fn classify(&self, url: &str) -> Classification {
        if !self.enabled() {
            return Classification::Allowed;
        }
        match host_of(url) {
            Some(host) if is_tracker(&host) => {
                self.blocked_count.fetch_add(1, Ordering::Relaxed);
                Classification::Blocked
            }
            _ => Classification::Allowed,
        }
    }
}

impl PartialEq for PrivacyFilter {
    fn eq(&self, other: &Self) -> bool {
        self.enabled() == other.enabled() && self.blocked_count() == other.blocked_count()
    }
}

fn is_tracker(host: &str) -> bool {
    if TRACKER_DOMAINS
        .iter()
        .any(|domain| matches_domain(host, domain))
    {
        return true;
    }
    // Slow path only when the host is not already lowercase.
    if host.chars().any(|c| c.is_ascii_uppercase()) {
        let lowered = host.to_ascii_lowercase();
        return TRACKER_DOMAINS
            .iter()
            .any(|domain| matches_domain(&lowered, domain));
    }
    false
}

/// Exact or subdomain match: `a.doubleclick.net` matches `doubleclick.net`,
/// `evildoubleclick.net` does not.
fn matches_domain(host: &str, domain: &str) -> bool {
    match host.strip_suffix(domain) {
        Some(rest) => rest.is_empty() || rest.ends_with('.'),
        None => false,
    }
}

/// Extract the host from an http(s) URL without regex. Unparseable or
/// non-http URLs classify as allowed (allow-by-default rule).
fn host_of(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?; // drop userinfo if present
    let host = if let Some(stripped) = host.strip_prefix('[') {
        stripped.split(']').next()? // IPv6 literal
    } else {
        host.split(':').next()? // drop port
    };
    if host.is_empty() {
        return None;
    }
    Some(host.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_known_trackers_and_subdomains() {
        let filter = PrivacyFilter::new();
        for url in [
            "https://ads.youtube.com/ping",
            "https://www.doubleclick.net/x",
            "https://pagead2.googlesyndication.com/pagead",
            "https://analytics.google.com/collect",
        ] {
            assert_eq!(filter.classify(url), Classification::Blocked, "{url}");
        }
        assert_eq!(filter.blocked_count(), 4);
    }

    #[test]
    fn allows_essential_and_unknown_hosts() {
        let filter = PrivacyFilter::new();
        for url in [
            "https://www.googleapis.com/youtube/v3/search",
            "https://i.ytimg.com/vi/abc/hqdefault.jpg",
            "https://youtube.com/watch?v=abc",
            "https://yt3.ggpht.com/avatar.jpg",
        ] {
            assert_eq!(filter.classify(url), Classification::Allowed, "{url}");
        }
        assert_eq!(filter.blocked_count(), 0);
    }

    #[test]
    fn suffix_boundary_is_enforced() {
        let filter = PrivacyFilter::new();
        assert_eq!(
            filter.classify("https://evildoubleclick.net/x"),
            Classification::Allowed
        );
        assert_eq!(
            filter.classify("https://doubleclick.net.evil.com/x"),
            Classification::Allowed
        );
    }

    #[test]
    fn case_insensitive_without_fast_path_match() {
        let filter = PrivacyFilter::new();
        assert_eq!(
            filter.classify("https://Ads.YouTube.com/ping"),
            Classification::Blocked
        );
    }

    #[test]
    fn handles_ports_userinfo_and_ipv6() {
        let filter = PrivacyFilter::new();
        assert_eq!(
            filter.classify("https://ads.youtube.com:8443/ping"),
            Classification::Blocked
        );
        assert_eq!(
            filter.classify("https://user@ads.youtube.com/ping"),
            Classification::Blocked
        );
        assert_eq!(
            filter.classify("https://[2001:db8::1]:443/ping"),
            Classification::Allowed
        );
    }

    #[test]
    fn disabled_filter_allows_everything() {
        let filter = PrivacyFilter::new();
        filter.set_enabled(false);
        assert_eq!(
            filter.classify("https://ads.youtube.com/ping"),
            Classification::Allowed
        );
        assert_eq!(filter.blocked_count(), 0);
        filter.set_enabled(true);
        assert_eq!(
            filter.classify("https://ads.youtube.com/ping"),
            Classification::Blocked
        );
    }

    #[test]
    fn non_http_and_unparseable_urls_are_allowed() {
        let filter = PrivacyFilter::new();
        assert_eq!(
            filter.classify("ftp://ads.youtube.com/x"),
            Classification::Allowed
        );
        assert_eq!(filter.classify("https:///path"), Classification::Allowed);
        assert_eq!(filter.classify("not a url"), Classification::Allowed);
    }
}
