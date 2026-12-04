//! OAuth client: Authorization Code flow with PKCE over the system browser
//! (login spec PART 2.1). No embedded WebView, no client secret - installed
//! desktop apps authenticate with a client ID plus PKCE per RFC 8252.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use url::form_urlencoded::Serializer;

use crate::error::{AuthError, AuthResult};

pub const AUTH_ENDPOINT: &str = "https://accounts.google.com/o/oauth2/v2/auth";
pub const TOKEN_ENDPOINT: &str = "https://oauth2.googleapis.com/token";
pub const REVOKE_ENDPOINT: &str = "https://oauth2.googleapis.com/revoke";

/// Least-privilege scopes (login spec PART 6.4):
/// - `youtube.readonly`: read the channel, subscriptions and playlists.
/// - `openid` + `email`: display-only account identification, optional.
pub const SCOPES: &[&str] = &[
    "openid",
    "email",
    "https://www.googleapis.com/auth/youtube.readonly",
];

pub const REDIRECT_PATH: &str = "/callback";
/// How long the local redirect listener waits for the browser round-trip.
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// PKCE pair (RFC 7636). The verifier stays in memory only; the challenge
/// travels in the authorization URL.
#[derive(Debug, Clone)]
pub struct Pkce {
    pub verifier: String,
    pub challenge: String,
}

/// Cryptographically strong random bytes (login spec 2.1: "cryptographically
/// secure state values"). Uses the OS entropy source.
fn random_bytes(len: usize) -> AuthResult<Vec<u8>> {
    let mut buf = vec![0u8; len];
    getrandom::getrandom(&mut buf).map_err(|e| AuthError::Internal(format!("entropy: {e}")))?;
    Ok(buf)
}

/// BASE64URL without padding, shared by verifier/challenge/state encoding.
fn b64url(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

pub fn generate_pkce() -> AuthResult<Pkce> {
    // 64 random bytes -> 86 base64url chars, inside the RFC 43..128 range.
    let verifier = b64url(&random_bytes(64)?);
    Ok(Pkce {
        challenge: pkce_challenge(&verifier),
        verifier,
    })
}

/// S256 challenge: BASE64URL(SHA256(ASCII(verifier))).
pub fn pkce_challenge(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

/// Opaque state value carried through the browser round-trip and validated
/// on the way back (CSRF protection, login spec PART 2.1).
pub fn generate_state() -> AuthResult<String> {
    Ok(b64url(&random_bytes(32)?))
}

/// Constant-time state comparison via digests; avoids leaking how many
/// leading characters matched.
fn states_match(a: &str, b: &str) -> bool {
    let (da, db) = (Sha256::digest(a.as_bytes()), Sha256::digest(b.as_bytes()));
    da.as_slice() == db.as_slice()
}

/// Build the Google authorization URL. `redirect_uri` is the loopback
/// callback bound below.
pub fn build_auth_url(client_id: &str, redirect_uri: &str, state: &str, challenge: &str) -> String {
    let mut q = Serializer::new(String::from(AUTH_ENDPOINT))
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", &SCOPES.join(" "))
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        // Offline access so the session can be refreshed without a browser;
        // consent keeps the user in control of granted scopes.
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .finish();
    // form_urlencoded writes a leading "?" only when the base has none.
    if !q.contains('?') {
        q.insert(AUTH_ENDPOINT.len(), '?');
    }
    q
}

/// Bind the OAuth redirect listener on the IPv4 loopback (RFC 8252 7.3:
/// `http://127.0.0.1:{port}` with an ephemeral port; no custom URL scheme).
pub fn bind_loopback() -> AuthResult<(TcpListener, String)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| AuthError::Internal(format!("loopback bind: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| AuthError::Internal(format!("loopback addr: {e}")))?
        .port();
    Ok((listener, format!("http://127.0.0.1:{port}{REDIRECT_PATH}")))
}

#[derive(Debug)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: i64,
    pub id_token: Option<String>,
}

/// Extract a display-only email from the `id_token` JWT payload. The token
/// arrives directly from Google over TLS; the claim is used purely to render
/// the account menu and is never trusted for authorization.
pub fn parse_id_token_email(id_token: &str) -> Option<String> {
    let payload_b64 = id_token.split('.').nth(1)?;
    let payload = STANDARD_NO_PAD
        .decode(payload_b64.trim_end_matches('='))
        .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(payload_b64))
        .ok()?;
    #[derive(Deserialize)]
    struct Claims {
        email: Option<String>,
    }
    serde_json::from_slice::<Claims>(&payload)
        .ok()
        .and_then(|c| c.email)
        .filter(|e| !e.is_empty())
}

// ---------------------------------------------------------------------------
// Local redirect listener
// ---------------------------------------------------------------------------

/// The browser lands here with `?code=...&state=...` (or `?error=...`).
struct CallbackQuery {
    code: Option<String>,
    error: Option<String>,
    state: Option<String>,
}

fn parse_callback_query(path_and_query: &str) -> Option<CallbackQuery> {
    let (path, query) = path_and_query.split_once('?')?;
    if path != REDIRECT_PATH {
        return None;
    }
    let mut out = CallbackQuery {
        code: None,
        error: None,
        state: None,
    };
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        let v = v.replace("%20", " ");
        match k {
            "code" => out.code = Some(v),
            "state" => out.state = Some(v),
            "error" => out.error = Some(v),
            _ => {}
        }
    }
    Some(out)
}

const CALLBACK_PAGE: &str = "<html><body style=\"background:#101820;color:#fff;\
font-family:sans-serif;display:grid;place-items:center;height:100vh\">\
<h2>Sign-in complete</h2><p style=\"color:#A8B7C2\">You can close this window \
and return to UltraTube.</p></body></html>";

fn reject_page() -> &'static str {
    "<html><body>Not found</body></html>"
}

fn write_response(stream: &mut TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// Read one bounded HTTP request head. Returns None for garbage/empty peers.
fn read_request_head(stream: &mut TcpStream) -> Option<String> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut buf = [0u8; 2048];
    let mut head = Vec::with_capacity(1024);
    loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        head.extend_from_slice(&buf[..n]);
        if head.len() > 16 * 1024 || head.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&head);
    Some(
        text.split("\r\n\r\n")
            .next()
            .unwrap_or_default()
            .to_string(),
    )
}

fn request_target(head: &str) -> Option<String> {
    let line = head.lines().next()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    if method != "GET" {
        return None;
    }
    parts.next().map(|t| t.to_string())
}

fn peer_is_loopback(stream: &TcpStream) -> bool {
    stream
        .peer_addr()
        .map(|a| a.ip().is_loopback())
        .unwrap_or(false)
}

/// A pending sign-in: state + PKCE verifier kept in memory, a loopback
/// listener waiting for the browser redirect, and the authorization URL.
pub struct SignInFlow {
    pub state: String,
    pub verifier: String,
    pub auth_url: String,
    pub redirect_uri: String,
    listener: TcpListener,
}

impl SignInFlow {
    /// Bind the loopback callback and assemble the authorization URL. No
    /// network traffic happens here; open the browser with [`Self::open`].
    pub fn begin(client_id: &str) -> AuthResult<Self> {
        if client_id.trim().is_empty() {
            return Err(AuthError::NotConfigured);
        }
        let (listener, redirect_uri) = bind_loopback()?;
        let state = generate_state()?;
        let pkce = generate_pkce()?;
        listener
            .set_nonblocking(true)
            .map_err(|e| AuthError::Internal(format!("nonblocking: {e}")))?;
        Ok(Self {
            auth_url: build_auth_url(client_id, &redirect_uri, &state, &pkce.challenge),
            state,
            verifier: pkce.verifier,
            redirect_uri,
            listener,
        })
    }

    /// Open the system browser (login spec 2.1: never an embedded WebView).
    pub fn open(&self) -> AuthResult<()> {
        webbrowser::open(&self.auth_url).map_err(|e| AuthError::Internal(format!("browser: {e}")))
    }

    /// Blocking wait for the redirect. Runs on a worker thread (the caller
    /// wraps it in `spawn_blocking`); polls so `cancel` can abort early.
    pub fn wait_callback(&self, cancel: &AtomicBool) -> AuthResult<String> {
        let deadline = Instant::now() + CALLBACK_TIMEOUT;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(AuthError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(AuthError::Timeout);
            }
            match self.listener.accept() {
                Ok((mut stream, _addr)) => {
                    if !peer_is_loopback(&stream) {
                        continue;
                    }
                    let Some(head) = read_request_head(&mut stream) else {
                        continue;
                    };
                    let Some(target) = request_target(&head) else {
                        write_response(&mut stream, "404 Not Found", reject_page());
                        continue;
                    };
                    match parse_callback_query(&target) {
                        Some(cb) => {
                            // One response, then the listener is done.
                            write_response(&mut stream, "200 OK", CALLBACK_PAGE);
                            let state = cb.state.as_deref().unwrap_or("");
                            if !states_match(state, &self.state) {
                                return Err(AuthError::StateMismatch);
                            }
                            if let Some(error) = cb.error {
                                tracing::info!(error = %error, "oauth consent not granted");
                                return Err(AuthError::Denied);
                            }
                            match cb.code {
                                Some(code) if !code.is_empty() => return Ok(code),
                                _ => return Err(AuthError::Denied),
                            }
                        }
                        None => {
                            // Stray request (favicon, scan); keep waiting.
                            write_response(&mut stream, "404 Not Found", reject_page());
                            continue;
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(AuthError::Internal(format!("accept: {e}"))),
            }
        }
    }
}

/// Exchange the authorization code for tokens. Sent to Google's token
/// endpoint over TLS; the verifier never leaves memory except in this call.
pub async fn exchange_code(
    http: &reqwest::Client,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    verifier: &str,
) -> AuthResult<TokenResponse> {
    let params = [
        ("code", code),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier),
    ];
    send_token_request(http, &params).await
}

/// Refresh an access token (login spec 2.2: automatic refresh, no unnecessary
/// calls - the caller only lands here when the token is at/near expiry).
pub async fn refresh_tokens(
    http: &reqwest::Client,
    client_id: &str,
    refresh_token: &str,
) -> AuthResult<TokenResponse> {
    let params = [
        ("client_id", client_id),
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ];
    send_token_request(http, &params).await
}

/// Encode token-endpoint parameters as `application/x-www-form-urlencoded`
/// (the `url` crate is already in the dependency tree; reqwest's `form()`
/// needs its default features which this workspace does not enable).
fn form_body(params: &[(&str, &str)]) -> String {
    let mut serializer = Serializer::new(String::new());
    for (key, value) in params {
        serializer.append_pair(key, value);
    }
    serializer.finish()
}

async fn send_token_request(
    http: &reqwest::Client,
    params: &[(&str, &str)],
) -> AuthResult<TokenResponse> {
    let resp = http
        .post(TOKEN_ENDPOINT)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(form_body(params))
        .send()
        .await
        .map_err(|e| AuthError::Network(scrub(e.to_string())))?;
    let status = resp.status();
    let body = resp
        .bytes()
        .await
        .map_err(|e| AuthError::Network(scrub(e.to_string())))?;
    if !status.is_success() {
        let message = serde_json::from_slice::<TokenErrorBody>(&body)
            .ok()
            .map(|e| {
                e.error_description
                    .unwrap_or_else(|| e.error.unwrap_or_default())
            })
            .unwrap_or_else(|| format!("HTTP {status}"));
        tracing::info!(status = status.as_u16(), "token endpoint error");
        return Err(AuthError::OAuth {
            status: status.as_u16(),
            message,
        });
    }
    let parsed: TokenWire = serde_json::from_slice(&body)
        .map_err(|e| AuthError::Internal(format!("token response: {e}")))?;
    if parsed.access_token.is_empty() {
        return Err(AuthError::Internal(
            "token response missing access_token".into(),
        ));
    }
    Ok(TokenResponse {
        access_token: parsed.access_token,
        refresh_token: parsed.refresh_token.filter(|t| !t.is_empty()),
        expires_in: parsed.expires_in.unwrap_or(3600).max(0),
        id_token: parsed.id_token,
    })
}

/// Revoke a token server-side (sign-out / token revocation, PART 6.9).
/// Best-effort: local credentials are cleared regardless of the outcome.
pub async fn revoke(http: &reqwest::Client, token: &str) -> Result<(), ultratube_core::Error> {
    let resp = http
        .post(REVOKE_ENDPOINT)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(form_body(&[("token", token)]))
        .send()
        .await
        .map_err(|e| ultratube_core::Error::Http(scrub(e.to_string())))?;
    // Google returns 200 on success; anything else is logged, not fatal.
    if !resp.status().is_success() {
        tracing::info!(status = resp.status().as_u16(), "token revoke failed");
    }
    Ok(())
}

fn scrub(message: String) -> String {
    // reqwest errors can embed the request URL (query strings here never
    // carry tokens, but stay defensive about log content).
    message
        .replace(TOKEN_ENDPOINT, "<token-endpoint>")
        .replace(REVOKE_ENDPOINT, "<revoke-endpoint>")
}

#[derive(Deserialize)]
struct TokenWire {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct TokenErrorBody {
    #[serde(default)]
    error: Option<String>,
    #[serde(rename = "error_description", default)]
    error_description: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const RFC7636_VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    const RFC7636_CHALLENGE: &str = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";

    #[test]
    fn pkce_s256_matches_rfc7636_vector() {
        assert_eq!(pkce_challenge(RFC7636_VERIFIER), RFC7636_CHALLENGE);
    }

    #[test]
    fn generated_verifier_is_in_rfc_range_and_charset() {
        let pkce = generate_pkce().expect("pkce");
        assert!(
            (43..=128).contains(&pkce.verifier.len()),
            "verifier length {}",
            pkce.verifier.len()
        );
        assert!(
            pkce.verifier
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        );
        // Round trip: challenge must derive from the verifier.
        assert_eq!(pkce.challenge, pkce_challenge(&pkce.verifier));
    }

    #[test]
    fn state_is_long_random_and_stable_compare() {
        let a = generate_state().expect("state");
        let b = generate_state().expect("state");
        assert_ne!(a, b);
        assert!(a.len() >= 32);
        assert!(states_match(&a, &a));
        assert!(!states_match(&a, &b));
        assert!(!states_match("", &b));
    }

    #[test]
    fn auth_url_carries_pkce_and_scopes() {
        let url = build_auth_url("cid", "http://127.0.0.1:9/callback", "st", "ch");
        assert!(url.starts_with(AUTH_ENDPOINT));
        assert!(url.contains("client_id=cid"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("code_challenge=ch"));
        assert!(url.contains("state=st"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("prompt=consent"));
        assert!(url.contains("youtube.readonly"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A9%2Fcallback"));
    }

    #[test]
    fn callback_query_parses_code_state_and_error() {
        let cb = parse_callback_query("/callback?code=abc&state=st").expect("callback");
        assert_eq!(cb.code.as_deref(), Some("abc"));
        assert_eq!(cb.state.as_deref(), Some("st"));
        assert!(cb.error.is_none());

        let cb = parse_callback_query("/callback?error=access_denied&state=st").expect("callback");
        assert_eq!(cb.error.as_deref(), Some("access_denied"));
        assert!(cb.code.is_none());

        assert!(parse_callback_query("/other?code=abc&state=st").is_none());
        assert!(parse_callback_query("/callback").is_none());
    }

    #[test]
    fn loopback_binds_ephemeral_port_with_callback_path() {
        let (listener, uri) = bind_loopback().expect("bind");
        assert!(uri.starts_with("http://127.0.0.1:"));
        assert!(uri.ends_with(REDIRECT_PATH));
        drop(listener);
    }

    #[test]
    fn id_token_email_is_display_only() {
        // {"email":"a@b.c"} as a JWT-ish token (no signature verification
        // happens here by design).
        let payload = STANDARD_NO_PAD.encode(br#"{"email":"a@b.c"}"#);
        let token = format!("header.{payload}.sig");
        assert_eq!(parse_id_token_email(&token).as_deref(), Some("a@b.c"));
        assert_eq!(parse_id_token_email("garbage"), None);
        assert_eq!(
            parse_id_token_email("header.aGVsbG8.sig"),
            None,
            "non-JSON payload must not panic"
        );
    }

    #[test]
    fn begin_requires_client_id() {
        assert!(matches!(
            SignInFlow::begin("  "),
            Err(AuthError::NotConfigured)
        ));
    }

    #[test]
    fn token_wire_parses_minimal_google_shape() {
        let json = r#"{"access_token":"at","expires_in":3599,"scope":"x","token_type":"Bearer","refresh_token":"rt","id_token":"it"}"#;
        let resp: TokenWire = serde_json::from_str(json).expect("parse");
        assert_eq!(resp.access_token, "at");
        assert_eq!(resp.refresh_token.as_deref(), Some("rt"));
        assert_eq!(resp.expires_in, Some(3599));
    }

    #[test]
    fn token_error_body_uses_description_when_present() {
        let json =
            r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#;
        let body: TokenErrorBody = serde_json::from_str(json).expect("parse");
        assert_eq!(
            body.error_description.as_deref(),
            Some("Token has been expired or revoked.")
        );
    }
}
