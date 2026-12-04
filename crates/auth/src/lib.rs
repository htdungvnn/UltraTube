//! Optional Google authentication for UltraTube (docs/login.md).
//!
//! Guest First. Login Optional. Zero Unnecessary Overhead:
//! nothing in this crate touches the network or the system keyring until the
//! user signs in. The module graph mirrors the login spec architecture:
//!
//! - [`oauth`] - OAuth client (Authorization Code flow with PKCE, loopback
//!   redirect, code exchange, revocation).
//! - [`tokens`] - Token manager (in-memory state, automatic refresh, safe
//!   expiry handling).
//! - [`secure`] - Secure storage (OS keyring via `keyring`; in-memory
//!   fallback for tests and degraded sessions).
//! - [`youtube`] - Authorized YouTube Data API v3 calls (channel,
//!   subscriptions, playlists).

pub mod error;
pub mod oauth;
pub mod secure;
pub mod tokens;
pub mod youtube;

pub use error::{AuthError, AuthResult};
pub use oauth::SignInFlow;
pub use secure::{KeyringStore, MemoryStore, SecureStore};
pub use tokens::{StoredTokens, TokenManager};
pub use youtube::my_channel;

use serde::{Deserialize, Serialize};

/// The signed-in user as shown in the account menu (spec PART 4.4).
/// `email` is populated only when the user granted the email scope.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountInfo {
    pub name: String,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub channel_id: String,
}

/// What is persisted in the system credential store: one JSON document under
/// service "ultratube", account "google_oauth". Kept minimal - only what a
/// later launch needs to restore the session without a browser round-trip.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedSession {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds after which `access_token` must be refreshed.
    pub expires_at: i64,
    /// Display name captured at sign-in time so the UI can restore the
    /// header avatar without an API call on cold start.
    pub account_name: String,
}

/// Redaction guard: token-bearing structs never print their secrets, so a
/// stray `tracing::debug!` or `unwrap` on them cannot leak credentials
/// (login spec PART 6: "Never log access or refresh tokens").
pub fn redact(value: &str) -> &'static str {
    if value.is_empty() {
        "<empty>"
    } else {
        "<redacted>"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_never_echoes_values() {
        assert_eq!(redact(""), "<empty>");
        assert_eq!(redact("ya29.super-secret"), "<redacted>");
    }

    #[test]
    fn persisted_session_round_trips_through_json() {
        let session = PersistedSession {
            access_token: "at".into(),
            refresh_token: Some("rt".into()),
            expires_at: 1234,
            account_name: "Ada".into(),
        };
        let json = serde_json::to_string(&session).expect("serialize");
        let back: PersistedSession = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.account_name, "Ada");
        assert_eq!(back.expires_at, 1234);
        assert_eq!(back.refresh_token.as_deref(), Some("rt"));
    }
}
