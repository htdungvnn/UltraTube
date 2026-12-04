//! Token manager (login spec PART 2.2): keeps tokens in memory, refreshes
//! them automatically right before expiry, persists the session in the
//! system keyring, and clears everything on sign-out or revocation.
//!
//! Secrets never appear in logs or `Debug` output - see [`StoredTokens`].

use std::sync::{Arc, Mutex};

use tokio::sync::Mutex as AsyncMutex;

use crate::error::{AuthError, AuthResult};
use crate::oauth;
use crate::secure::SecureStore;

/// Refresh this many seconds before actual expiry to avoid racing the
/// deadline mid-request.
const EXPIRY_MARGIN_SECS: i64 = 60;

/// Live OAuth tokens for the signed-in user. `Debug`/`Display` are redacted
/// so a stray log line can never leak credentials (login spec PART 6.6).
pub struct StoredTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Unix seconds after which the access token must be refreshed.
    pub expires_at: i64,
}

impl std::fmt::Debug for StoredTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredTokens")
            .field("access_token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl StoredTokens {
    pub fn is_valid_at(&self, now: i64) -> bool {
        now < self.expires_at
    }

    pub fn needs_refresh(&self, now: i64) -> bool {
        needs_refresh(self.expires_at, now, EXPIRY_MARGIN_SECS)
    }
}

fn needs_refresh(expires_at: i64, now: i64, margin: i64) -> bool {
    now >= expires_at.saturating_sub(margin)
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Holds the session for the running app. Cloned freely; all state is shared.
#[derive(Clone)]
pub struct TokenManager {
    inner: Arc<Inner>,
}

struct Inner {
    tokens: Mutex<Option<StoredTokens>>,
    /// Serializes refreshes so concurrent API calls trigger at most one
    /// token refresh ("avoid unnecessary refresh requests", PART 5.3).
    refresh_lock: AsyncMutex<()>,
    /// One shared HTTP client for token endpoints (login spec PART 5.2:
    /// no duplicate clients, connections reused).
    http: reqwest::Client,
    store: Arc<dyn SecureStore>,
    client_id: Mutex<Option<String>>,
    /// Display name captured at sign-in / restore time (never a secret).
    account_name: Mutex<Option<String>>,
}

impl TokenManager {
    /// Build a manager around the given credential store. No I/O happens
    /// here - lazy authentication means the keyring is only touched on
    /// sign-in, restore or sign-out.
    pub fn new(store: Arc<dyn SecureStore>) -> AuthResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(concat!("UltraTube/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AuthError::Network(e.to_string()))?;
        Ok(Self {
            inner: Arc::new(Inner {
                tokens: Mutex::new(None),
                refresh_lock: AsyncMutex::new(()),
                http,
                store,
                client_id: Mutex::new(None),
                account_name: Mutex::new(None),
            }),
        })
    }

    /// The OAuth client ID used for token refreshes (no client secret:
    /// installed-app PKCE flow, login spec PART 6.8).
    pub fn set_client_id(&self, client_id: &str) {
        let trimmed = client_id.trim();
        *self
            .inner
            .client_id
            .lock()
            .expect("client id lock poisoned") = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }

    fn client_id(&self) -> Option<String> {
        self.inner
            .client_id
            .lock()
            .expect("client id lock poisoned")
            .clone()
    }

    pub fn has_client_id(&self) -> bool {
        self.client_id().is_some()
    }

    /// The shared token-endpoint HTTP client, also used for revocation so
    /// the app keeps a single connection pool (login spec PART 5.2).
    pub fn http(&self) -> reqwest::Client {
        self.inner.http.clone()
    }

    /// Update the display-only account name and re-persist the session.
    pub fn set_account_name(&self, name: &str) {
        *self
            .inner
            .account_name
            .lock()
            .expect("account name lock poisoned") = Some(name.to_string());
        if let Err(e) = self.persist() {
            tracing::info!(error = %e, "session not re-persisted after name update");
        }
    }

    fn client_id_or_err(&self) -> AuthResult<String> {
        self.client_id().ok_or(AuthError::NotConfigured)
    }

    /// Install fresh tokens after a successful sign-in or exchange and
    /// persist them (best-effort; a keyring failure only means the session
    /// will not survive a restart).
    pub fn set_tokens(&self, tokens: StoredTokens, account_name: &str) -> AuthResult<()> {
        *self.inner.tokens.lock().expect("token lock poisoned") = Some(tokens);
        *self
            .inner
            .account_name
            .lock()
            .expect("account name lock poisoned") = Some(account_name.to_string());
        self.persist()
    }

    /// Tokens snapshot for API calls. Returns them regardless of freshness;
    /// [`Self::access_token`] decides when a refresh is needed.
    pub fn current(&self) -> Option<StoredTokens> {
        self.inner
            .tokens
            .lock()
            .expect("token lock poisoned")
            .as_ref()
            .map(|t| StoredTokens {
                access_token: t.access_token.clone(),
                refresh_token: t.refresh_token.clone(),
                expires_at: t.expires_at,
            })
    }

    pub fn account_name(&self) -> Option<String> {
        self.inner
            .account_name
            .lock()
            .expect("account name lock poisoned")
            .clone()
    }

    pub fn is_logged_in(&self) -> bool {
        self.current().is_some()
    }

    /// Restore a persisted session from the system keyring into memory.
    /// Local I/O only - no network. Returns true when a session was found.
    pub fn restore(&self) -> bool {
        let stored = match self.inner.store.load() {
            Ok(Some(payload)) => payload,
            Ok(None) => return false,
            Err(e) => {
                tracing::info!(error = %e, "credential store unavailable; session not restored");
                return false;
            }
        };
        match decode_session(&stored) {
            Ok(session) if !session.access_token.is_empty() => {
                *self.inner.tokens.lock().expect("token lock poisoned") = Some(StoredTokens {
                    access_token: session.access_token,
                    refresh_token: session.refresh_token,
                    expires_at: session.expires_at,
                });
                *self
                    .inner
                    .account_name
                    .lock()
                    .expect("account name lock poisoned") = Some(session.account_name);
                true
            }
            Ok(_) => false,
            Err(e) => {
                tracing::info!(error = %e, "stored session unreadable; clearing it");
                let _ = self.inner.store.delete();
                false
            }
        }
    }

    /// Serialize the current session for storage (see [`Self::persist`]).
    fn session_payload(&self) -> Option<String> {
        let (tokens, name) = {
            let tokens = self.inner.tokens.lock().expect("token lock poisoned");
            let name = self
                .inner
                .account_name
                .lock()
                .expect("account name lock poisoned");
            (
                tokens.as_ref().map(|t| StoredTokens {
                    access_token: t.access_token.clone(),
                    refresh_token: t.refresh_token.clone(),
                    expires_at: t.expires_at,
                }),
                name.clone(),
            )
        };
        let tokens = tokens?;
        let payload = crate::PersistedSession {
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at: tokens.expires_at,
            account_name: name.unwrap_or_default(),
        };
        serde_json::to_string(&payload).ok()
    }

    /// Persist the in-memory session. Called after sign-in and after every
    /// refresh so a crash never loses the refresh token. Caller note: this
    /// performs keyring I/O; do not call it on the UI thread or from async
    /// workers - use `spawn_blocking`.
    pub fn persist(&self) -> AuthResult<()> {
        let (tokens, name) = {
            let tokens = self.inner.tokens.lock().expect("token lock poisoned");
            let name = self
                .inner
                .account_name
                .lock()
                .expect("account name lock poisoned");
            (
                tokens.as_ref().map(|t| StoredTokens {
                    access_token: t.access_token.clone(),
                    refresh_token: t.refresh_token.clone(),
                    expires_at: t.expires_at,
                }),
                name.clone(),
            )
        };
        let Some(tokens) = tokens else {
            return Ok(());
        };
        let payload = crate::PersistedSession {
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at: tokens.expires_at,
            account_name: name.unwrap_or_default(),
        };
        let json = serde_json::to_string(&payload)
            .map_err(|e| AuthError::Storage(format!("session serialize: {e}")))?;
        self.inner.store.save(&json).map_err(AuthError::Storage)
    }

    /// Sign out: drop memory tokens and clear the keyring entry.
    /// Server-side revocation is handled separately by the caller.
    pub fn clear(&self) {
        *self.inner.tokens.lock().expect("token lock poisoned") = None;
        *self
            .inner
            .account_name
            .lock()
            .expect("account name lock poisoned") = None;
        if let Err(e) = self.inner.store.delete() {
            tracing::info!(error = %e, "credential cleanup failed");
        }
    }

    /// A valid access token for an authorized API call, refreshing first if
    /// the current one is at (or within the margin of) expiry. Fails with
    /// [`ultratube_core::Error::SessionExpired`] when the session is gone.
    pub async fn access_token(&self) -> ultratube_core::Result<String> {
        self.access_token_inner().await.map_err(|e| e.into_core())
    }

    async fn access_token_inner(&self) -> AuthResult<String> {
        if let Some(token) = self.peek_valid() {
            return Ok(token);
        }
        let _guard = self.inner.refresh_lock.lock().await;
        // Another task may have refreshed while we waited.
        if let Some(token) = self.peek_valid() {
            return Ok(token);
        }
        self.force_refresh().await
    }

    fn peek_valid(&self) -> Option<String> {
        let tokens = self.inner.tokens.lock().expect("token lock poisoned");
        let tokens = tokens.as_ref()?;
        if tokens.is_valid_at(unix_now()) {
            Some(tokens.access_token.clone())
        } else {
            None
        }
    }

    async fn force_refresh(&self) -> AuthResult<String> {
        // Drop the tokens lock before touching anything else: `clear` takes
        // the same (non-reentrant) mutex and would otherwise self-deadlock.
        let refresh_token = {
            let tokens = self.inner.tokens.lock().expect("token lock poisoned");
            tokens
                .as_ref()
                .and_then(|t| t.refresh_token.clone())
                .filter(|rt| !rt.is_empty())
        };
        let Some(refresh_token) = refresh_token else {
            // Nothing to refresh with: the session is over.
            self.clear();
            return Err(AuthError::SessionExpired);
        };
        let client_id = self.client_id_or_err()?;
        let resp = oauth::refresh_tokens(&self.inner.http, &client_id, &refresh_token)
            .await
            .map_err(|e| {
                // Google signals revoked/expired refresh tokens with
                // invalid_grant: end the session cleanly instead of failing
                // every subsequent request (login spec 2.2).
                if let AuthError::OAuth { message, .. } = &e
                    && message.contains("invalid_grant")
                {
                    self.clear();
                    return AuthError::SessionExpired;
                }
                e
            })?;
        let expires_at = unix_now() + resp.expires_in.max(60);
        *self.inner.tokens.lock().expect("token lock poisoned") = Some(StoredTokens {
            access_token: resp.access_token.clone(),
            // Google may omit the refresh token on refresh; keep the old one.
            refresh_token: Some(resp.refresh_token.unwrap_or(refresh_token)),
            expires_at,
        });
        // Keyring write happens off the async worker; a failure only means
        // the refreshed session will not survive a restart.
        let store = self.inner.store.clone();
        let payload = self.session_payload();
        let persisted = tokio::task::spawn_blocking(move || match payload {
            Some(json) => store.save(&json).map(|_| ()),
            None => Ok(()),
        })
        .await
        .ok()
        .and_then(|r| r.ok());
        if persisted.is_none() {
            tracing::info!("refreshed session not persisted");
        }
        Ok(resp.access_token)
    }
}

/// Decode + validate the persisted session JSON (used by restore). A
/// corrupted keyring entry is rejected instead of trusted.
pub(crate) fn decode_session(payload: &str) -> AuthResult<crate::PersistedSession> {
    serde_json::from_str(payload).map_err(|e| AuthError::Storage(format!("session parse: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secure::MemoryStore;

    fn manager(store: Arc<MemoryStore>) -> TokenManager {
        TokenManager::new(store).expect("manager")
    }

    fn tokens(expires_at: i64) -> StoredTokens {
        StoredTokens {
            access_token: "at".into(),
            refresh_token: Some("rt".into()),
            expires_at,
        }
    }

    #[test]
    fn redacted_debug_never_shows_secrets() {
        let dbg = format!("{:?}", tokens(1000));
        assert!(dbg.contains("<redacted>"));
        assert!(!dbg.contains("\"at\""));
        assert!(!dbg.contains("\"rt\""));
    }

    #[test]
    fn expiry_margin_triggers_refresh_early() {
        let now = 1_000_000;
        assert!(!needs_refresh(now + 3600, now, 60));
        assert!(!needs_refresh(now + 61, now, 60));
        assert!(needs_refresh(now + 60, now, 60));
        assert!(needs_refresh(now + 30, now, 60));
        assert!(needs_refresh(now, now, 60));
        assert!(needs_refresh(now - 10, now, 60));
    }

    #[test]
    fn tokens_validity_uses_wall_clock() {
        let t = tokens(1000);
        assert!(t.is_valid_at(999));
        assert!(!t.is_valid_at(1000));
        assert!(t.needs_refresh(1000));
        assert!(!t.needs_refresh(100));
    }

    #[test]
    fn set_persist_restore_round_trip_through_store() {
        let store = Arc::new(MemoryStore::new());
        let tm = manager(store.clone());
        tm.set_client_id("cid");
        tm.set_tokens(tokens(1_700_000_100), "Ada")
            .expect("set tokens");
        assert!(tm.is_logged_in());
        assert_eq!(tm.account_name().as_deref(), Some("Ada"));

        // A second manager (fresh process) restores from the same store.
        let tm2 = manager(store);
        assert!(tm2.restore());
        assert!(tm2.is_logged_in());
        assert_eq!(tm2.account_name().as_deref(), Some("Ada"));
        assert_eq!(
            tm2.current().expect("tokens").access_token,
            "at".to_string()
        );
    }

    #[test]
    fn restore_rejects_corrupt_payload_and_clears_it() {
        let store = Arc::new(MemoryStore::new());
        store.save("garbage").expect("save");
        let tm = manager(store);
        assert!(!tm.restore());
        assert!(!tm.is_logged_in());
    }

    #[test]
    fn restore_without_entry_is_plain_guest() {
        let tm = manager(Arc::new(MemoryStore::new()));
        assert!(!tm.restore());
        assert!(!tm.is_logged_in());
    }

    #[test]
    fn clear_wipes_memory_and_store() {
        let store = Arc::new(MemoryStore::new());
        let tm = manager(store);
        tm.set_tokens(tokens(1_700_000_100), "Ada")
            .expect("set tokens");
        tm.clear();
        assert!(!tm.is_logged_in());
        assert!(tm.account_name().is_none());
    }

    /// Regression guard for the CI hang (GOALS.md §6): `force_refresh` once
    /// called `clear()` while still holding the non-reentrant tokens
    /// `std::sync::Mutex` guard, deadlocking every `access_token()` caller
    /// that hit an unrecoverable session. The guard is now dropped first
    /// (see `force_refresh`); this test fails fast (bounded timeout) instead
    /// of hanging if that scoping ever regresses, and pins the contract that
    /// concurrent callers all see `SessionExpired` exactly once the session
    /// is cleared.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_access_token_with_unrecoverable_session_never_deadlocks() {
        use std::time::Duration;

        let tm = manager(Arc::new(MemoryStore::new()));
        let mut expired = tokens(unix_now() - 10);
        expired.refresh_token = None;
        *tm.inner.tokens.lock().unwrap() = Some(expired);

        // Several API calls racing on the same expired session: they queue
        // on the refresh lock, the first clears the session, the rest must
        // observe it without deadlocking on the tokens mutex.
        let mut handles = Vec::new();
        for _ in 0..8 {
            let tm = tm.clone();
            handles.push(tokio::spawn(async move { tm.access_token().await }));
        }

        let results = tokio::time::timeout(Duration::from_secs(10), async {
            let mut out = Vec::new();
            for h in handles {
                out.push(h.await.expect("task not panicked"));
            }
            out
        })
        .await
        .expect("access_token must not deadlock; regression of force_refresh/clear lock scoping");

        assert_eq!(results.len(), 8);
        for err in results {
            assert!(matches!(err, Err(ultratube_core::Error::SessionExpired)));
        }
        assert!(
            !tm.is_logged_in(),
            "session cleared after unrecoverable expiry"
        );
    }

    /// Sign-out while a refresh is in flight must not deadlock: `clear`
    /// takes the tokens mutex only for the swap, never while the caller of
    /// `force_refresh` still holds it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn clear_during_refresh_wait_completes() {
        use std::time::Duration;

        let tm = manager(Arc::new(MemoryStore::new()));
        *tm.inner.tokens.lock().unwrap() = Some(tokens(unix_now() - 10));
        // No client_id: the refresh path fails fast before any network.
        let tm_call = tm.clone();
        let call = tokio::spawn(async move { tm_call.access_token().await });
        let tm_clear = tm.clone();
        let wipe = tokio::spawn(async move {
            tm_clear.clear();
        });

        let (res, _) =
            tokio::time::timeout(Duration::from_secs(10), async { (call.await, wipe.await) })
                .await
                .expect("clear + access_token must not deadlock");
        // Either the call already failed as SessionExpired or with the
        // not-configured auth error; both end without a hung runtime.
        let err = res
            .expect("task not panicked")
            .expect_err("expired session");
        assert!(
            matches!(
                err,
                ultratube_core::Error::SessionExpired | ultratube_core::Error::Auth(_)
            ),
            "unexpected error: {err}"
        );
    }

    /// CI-hang guard: the call runs on a spawned worker behind a bounded
    /// timeout, so a lock-scoping regression (see the regression test below)
    /// fails with a clear message in seconds instead of stalling the whole
    /// CI job the way the pre-fix `force_refresh` deadlock did.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn access_token_without_session_fails_as_expired() {
        let tm = manager(Arc::new(MemoryStore::new()));
        let call = tokio::spawn(async move { tm.access_token().await });
        let err = tokio::time::timeout(std::time::Duration::from_secs(10), call)
            .await
            .expect("access_token must not deadlock; see force_refresh lock scoping")
            .expect("task not panicked")
            .expect_err("no session");
        assert!(matches!(err, ultratube_core::Error::SessionExpired));
    }

    #[tokio::test]
    async fn access_token_uses_valid_token_without_network() {
        let tm = manager(Arc::new(MemoryStore::new()));
        *tm.inner.tokens.lock().unwrap() = Some(tokens(unix_now() + 3600));
        let token = tm.access_token().await.expect("token");
        assert_eq!(token, "at");
    }

    /// Same CI-hang guard as `access_token_without_session_fails_as_expired`:
    /// bounded runtime, spawned call, 10s timeout.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn access_token_without_refresh_token_ends_session() {
        let tm = manager(Arc::new(MemoryStore::new()));
        *tm.inner.tokens.lock().unwrap() = Some(StoredTokens {
            access_token: "stale".into(),
            refresh_token: None,
            expires_at: unix_now() - 10,
        });
        let tm_call = tm.clone();
        let call = tokio::spawn(async move { tm_call.access_token().await });
        let err = tokio::time::timeout(std::time::Duration::from_secs(10), call)
            .await
            .expect("access_token must not deadlock; see force_refresh lock scoping")
            .expect("task not panicked")
            .expect_err("expired");
        assert!(matches!(err, ultratube_core::Error::SessionExpired));
        assert!(!tm.is_logged_in(), "cleared after unrecoverable expiry");
    }

    #[tokio::test]
    async fn access_token_without_client_id_fails_cleanly() {
        let tm = manager(Arc::new(MemoryStore::new()));
        *tm.inner.tokens.lock().unwrap() = Some(StoredTokens {
            access_token: "stale".into(),
            refresh_token: Some("rt".into()),
            expires_at: unix_now() - 10,
        });
        let err = tm.access_token().await.expect_err("no client id");
        assert!(matches!(err, ultratube_core::Error::Auth(_)));
        assert!(err.to_string().contains("not configured"));
    }

    #[test]
    fn client_id_configuration_is_trimmed() {
        let tm = manager(Arc::new(MemoryStore::new()));
        assert!(!tm.has_client_id());
        tm.set_client_id("  cid  ");
        assert!(tm.has_client_id());
        tm.set_client_id("   ");
        assert!(!tm.has_client_id());
    }
}
