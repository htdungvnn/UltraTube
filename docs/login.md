# UltraTube - Optional Google Login & Personalized YouTube Experience

## Objective

Design and implement optional Google authentication
for UltraTube while preserving its lightweight,
native, and privacy-first architecture.

Core principle:

**Guest First. Login Optional. Zero Unnecessary Overhead.**

Technology:

- Rust: Application core
- Slint: Native UI
- Google OAuth 2.0: Authentication
- YouTube Data API v3: Authorized user data

Supported platforms:

- macOS ARM64
- Windows x64
- Linux x64

---

# PART 1: Authentication Strategy

## 1.1 Guest Mode (Default)

UltraTube must work without requiring login.

Guest users can:

- Search videos.
- Explore public content.
- Watch supported videos.
- Use Music Mode where supported.
- Access basic playback controls.

Requirements:

- No login screen during startup.
- No account creation requirement.
- No authentication network requests.
- No OAuth initialization until needed.
- No unnecessary background authentication tasks.

Default experience:

Open UltraTube
    |
    v
Home
    |
    v
Search / Explore / Watch / Listen

## 1.2 Optional Google Login

Provide:

"Sign in with Google"

Authentication is required only when accessing
features that need user authorization.

After successful login, enable:

- Subscribed Channels.
- My Playlists.
- Personalized subscription-based content.
- Account information.
- Sign Out.

Do not assume OAuth provides access to
YouTube's personalized recommendation feed.

Do not implement a separate UltraTube account system.

---

# PART 2: OAuth 2.0 Architecture

## 2.1 Authentication Flow

Use:

OAuth 2.0 Authorization Code Flow with PKCE.

Expected flow:

User Clicks Sign In
    |
    v
Open System Browser
    |
    v
Google Authorization
    |
    v
User Grants Permissions
    |
    v
Receive Authorization Code
    |
    v
Validate OAuth State
    |
    v
Exchange Code for Tokens
    |
    v
Securely Store Credentials
    |
    v
Load Authorized User Features

Requirements:

- Use the system browser.
- Do not embed Google Login in WebView.
- Use PKCE with S256.
- Generate cryptographically secure state values.
- Validate callback state.
- Use an approved desktop OAuth redirect method.
- Request only necessary scopes.
- Never collect Google passwords.
- Never log access or refresh tokens.

## 2.2 Token Management

Requirements:

- Secure credential storage.
- Automatic token refresh when necessary.
- Handle expired or revoked tokens.
- Handle network failures gracefully.
- Avoid unnecessary refresh requests.
- Clear local credentials on Sign Out.

Platform storage:

macOS:
Keychain

Windows:
Windows Credential Manager

Linux:
Secret Service / supported system keyring

Avoid storing tokens in plaintext configuration files.

Do not introduce a database solely for authentication.

---

# PART 3: YouTube API Integration

## 3.1 Authorized Features

Use YouTube Data API v3 for:

- Current account/channel information.
- Subscribed channels.
- User-owned playlists.
- Playlist metadata.
- Authorized subscription operations if implemented.

Verify required OAuth scopes against
the current official API documentation.

Use the principle of least privilege.

## 3.2 Subscriptions

Display:

- Channel thumbnail.
- Channel name.
- Available channel videos.

Requirements:

- Lazy-load subscription data.
- Paginate results.
- Avoid excessive API requests.
- Cache metadata only when justified.
- Respect YouTube API quotas.

Do not implement unnecessary background polling.

## 3.3 My Playlists

Display:

- Playlist thumbnail.
- Playlist title.
- Video count when available.

Required:

- View playlists.
- Open playlist.
- Browse playlist videos.
- Play supported content.

Avoid initially:

- Complex playlist editing.
- Playlist sharing management.
- Bulk operations.
- Cloud synchronization outside YouTube.

## 3.4 Personalized Home

Use authorized subscription information
to provide a lightweight personalized experience.

Do not introduce an AI recommendation engine.

Do not claim to reproduce YouTube's
official personalized recommendation algorithm.

---

# PART 4: Minimal UI/UX

## 4.1 Design System

Follow the existing UltraTube branding.

Colors:

Primary Background:
#101820

Secondary Background:
#16232D

Elevated Surface:
#1D2C36

Primary Accent:
#2DE2C5

Primary Text:
#FFFFFF

Secondary Text:
#A8B7C2

Requirements:

- Dark Mode by default.
- English UI by default.
- Minimal controls.
- No unnecessary animations.
- No additional UI framework.
- Native Rust + Slint rendering.

## 4.2 Guest UI

Header:

UltraTube    Search...    [Sign In]

Main navigation:

- Videos
- Music

Do not display empty authenticated sections
to guest users.

## 4.3 Signed-In UI

Header:

UltraTube    Search...    [Avatar]

Navigation:

- Videos
- Music
- Subscriptions
- My Playlists

Only show authenticated navigation items
when authorization succeeds.

## 4.4 Account Menu

Clicking the avatar opens:

Account
----------------
Profile Name
Email (if authorized)

Subscriptions
My Playlists

Sign Out

Requirements:

- Compact popover.
- No dedicated account dashboard.
- No unnecessary profile settings.
- No complex account management screens.

## 4.5 Authentication States

Handle:

- Guest
- Signing In
- Authenticated
- Token Refreshing
- Session Expired
- Authorization Denied
- Network Error

Use clear English messages.

Examples:

"Sign in with Google"

"Signing in..."

"Your session has expired."

"Sign in again"

"Continue as Guest"

Authentication failures must not prevent
guest features from working.

---

# PART 5: Performance Optimization

## 5.1 Lazy Authentication

Requirements:

- Do not initialize OAuth during guest startup.
- Do not load account data before login.
- Do not preload subscriptions unnecessarily.
- Do not initialize unused account UI components.
- Avoid unnecessary background tasks.

## 5.2 Memory Optimization

Requirements:

- Reuse existing HTTP client.
- Avoid duplicate API clients.
- Use bounded metadata caching.
- Release unused account data.
- Avoid unnecessary allocations.
- Avoid duplicate thumbnail caches.

## 5.3 Networking Optimization

Requirements:

- Reuse HTTP connections.
- Respect API quotas.
- Paginate subscriptions and playlists.
- Cancel obsolete requests.
- Handle rate limits.
- Avoid unnecessary token refresh.
- Avoid continuous account polling.

## 5.4 Performance Targets

| Metric | Target |
|--------|--------|
| Guest Startup Impact | Near zero |
| Guest Idle RAM Impact | Near zero |
| Additional Dependencies | Minimal |
| Authentication CPU | Minimal |
| Background Polling | None unless required |
| Account Data Loading | On demand |
| UI Responsiveness | No blocking operations |

These are engineering targets,
not verified benchmark results.

---

# PART 6: Security & Privacy

Requirements:

1. Use official Google OAuth endpoints.
2. Use Authorization Code + PKCE.
3. Validate OAuth state.
4. Use minimal OAuth scopes.
5. Store tokens securely.
6. Never log credentials.
7. Never store Google passwords.
8. Never embed private OAuth client secrets.
9. Support token revocation and Sign Out.
10. Handle expired sessions safely.
11. Avoid unnecessary collection of personal data.
12. Do not introduce analytics or tracking.

Review Google's current OAuth verification,
consent screen, and API access requirements
before public distribution.

Do not claim authorization provides
additional playback permissions.

---

# PART 7: Architecture

Target conceptual structure:

UltraTube
├── Rust Core
│   ├── Networking
│   ├── Search
│   ├── Explore
│   ├── Playback Controller
│   ├── Authentication
│   │   ├── OAuth Client
│   │   ├── Token Manager
│   │   └── Secure Storage
│   └── YouTube API
│       ├── Public Content
│       ├── Subscriptions
│       └── Playlists
│
├── Slint UI
│   ├── Home
│   ├── Video Player
│   ├── Music Player
│   ├── Account Menu
│   ├── Subscriptions
│   └── My Playlists
│
└── Native Playback Integration

Requirements:

- Reuse existing Rust modules.
- Reuse existing networking infrastructure.
- Reuse existing playback controller.
- Avoid unnecessary abstraction layers.
- Avoid duplicate authentication state.
- Keep guest and authenticated flows separate.
- Preserve existing playback functionality.

---

# PART 8: Implementation Priority

## P0 - Essential

1. Preserve Guest Mode.
2. Review existing architecture.
3. Verify official Google OAuth requirements.
4. Design secure authentication flow.
5. Implement Sign In / Sign Out.
6. Implement secure token storage.
7. Handle authentication errors safely.

## P1 - High Value

1. Subscribed Channels.
2. My Playlists.
3. Subscription-based Home content.
4. Lazy account data loading.
5. API quota optimization.

## P2 - Optional

1. Minor account UI polish.
2. Additional playlist interactions.
3. Improved account data caching.

Do not introduce unrelated features.

---

# PART 9: Testing

## Authentication

Verify:

- Guest startup.
- Successful Google Login.
- OAuth cancellation.
- Invalid OAuth state.
- Token expiration.
- Token refresh.
- Token revocation.
- Sign Out.
- Network failure.
- Missing permissions.

## User Experience

Verify:

- Guest Mode remains functional.
- Login does not block UI.
- Account menu displays correctly.
- Subscriptions load correctly.
- Playlists load correctly.
- Switching Guest/Authenticated state is safe.
- No unnecessary authentication prompts.

## Cross-Platform

Test on:

- macOS ARM64.
- Windows x64.
- Linux x64.

Verify secure credential storage
on each supported platform.

---

# PART 10: Repository Review & Implementation

## Step 1: Inspect Repository

Review:

- Cargo.toml
- Existing Rust modules
- Slint UI components
- HTTP client
- YouTube API integration
- Application state management
- Existing configuration
- Existing tests

## Step 2: Identify Reusable Components

Avoid duplicate implementations.

## Step 3: Implement Minimal Authentication

Use official OAuth mechanisms.

Do not create a custom authentication server
unless technically required.

## Step 4: Integrate Authorized Features

Add subscriptions and playlists incrementally.

## Step 5: Validate

Run applicable:

- cargo fmt
- cargo clippy
- cargo test
- cargo check

Validate on supported operating systems.

## Step 6: Benchmark

Measure:

- Guest startup before/after.
- Guest idle RAM before/after.
- Authenticated idle RAM.
- Account data loading time.
- API request count.
- Additional binary size.

Do not fabricate measurements.

---

# Final Constraints

- MODIFY CODE: YES.
- Inspect the actual repository first.
- Preserve Guest Mode as default.
- Google Login must remain optional.
- Use official OAuth 2.0.
- No embedded login WebView.
- No custom account database.
- No unnecessary backend.
- No unnecessary dependencies.
- No duplicate HTTP clients.
- No duplicate playback engines.
- No unrelated refactoring.
- No unauthorized playback mechanisms.
- No hardcoded credentials.
- No plaintext token storage.
- No fabricated test results.
- Do not push commits.
- Do not create Git tags.
- Do not publish releases.

## Definition of Done

- UltraTube launches without login.
- Guest features remain functional.
- Google Login works securely.
- OAuth credentials are stored safely.
- Sign Out clears local credentials.
- Subscriptions work with authorized API access.
- My Playlists work with authorized API access.
- Authentication does not significantly degrade performance.
- CI passes on supported platforms.
- Remaining limitations are documented.

## Final Goal

UltraTube should provide:

Guest Mode:
Search + Explore + Watch + Listen

Optional Google Login:
Subscriptions + My Playlists

No mandatory account.
No unnecessary complexity.
No significant guest-mode overhead.

**Open. Search. Watch. Listen.**

**Sign in only when you need more.**

---

# Implementation Status (auto-notes, December 2026)

The features above are implemented in this repository as follows.

## Where things live

| Spec area | Code |
|-----------|------|
| OAuth client (PKCE, loopback redirect, code exchange, revocation) | `crates/auth/src/oauth.rs` |
| Token manager (in-memory session, auto-refresh, expiry margin 60 s) | `crates/auth/src/tokens.rs` |
| Secure storage (OS keyring; in-memory fallback) | `crates/auth/src/secure.rs` |
| Authorized YouTube Data API calls (channel/subscriptions/playlists/playlistItems) | `crates/auth/src/youtube.rs` |
| Authorized HTTP path on the shared API client (single connection pool) | `crates/discovery/src/client.rs` (`get_json_authorized`) |
| App wiring (sign-in/out, account menu data, loaders, session restore) | `crates/app/src/main.rs` (account area) |
| UI (header sign-in/avatar/account menu, Subscriptions, My Playlists pages, Settings client-ID card) | `ui/components/app_header.slint`, `ui/pages/subscriptions.slint`, `ui/pages/playlists.slint`, `ui/pages/settings.slint` |

## Scopes requested

`openid email https://www.googleapis.com/auth/youtube.readonly` - read-only,
least privilege. No subscribe/unsubscribe, no playlist editing.

## OAuth client ID (user setup)

The app never embeds a client secret. A Google Cloud "Desktop app" OAuth
client ID must be provided either via `ULTRATUBE_GOOGLE_CLIENT_ID` or in
Settings (stored locally in the app database). Without it, the Sign in
button explains what is missing; guest features are unaffected.

## Storage

- macOS: Keychain (`ultratube` / `google_oauth` entry, one JSON document).
- Windows: Credential Manager.
- Linux: Secret Service (GNOME Keyring / KWallet via the standard D-Bus API).
- If no system store is reachable, sign-in still works for the current run
  (memory-only session) and the status bar says credentials were not kept.
- Tokens are redacted in `Debug` output and never logged.

## Guest startup

Guest startup performs zero OAuth work: no keyring read happens until sign-in,
restore or sign-out; no network request is made; no authed UI is initialized.
A returning signed-in user's session is restored from the local keyring on a
background task right after launch (local I/O only, non-blocking), then the
account display name is refreshed with one `channels.list?mine=true` call.

## Known limitations

- Playlists and subscriptions are read-only (spec PART 3.3: no editing).
- Personalized Home: Explore remains trending + the local (offline) ADR-009
  ranking; subscription content lives in the Subscriptions page. No
  recommendation engine and no claim of reproducing YouTube's feed (spec 3.4).
- Subscription upload feeds load on demand per channel (lazy, paginated,
  25/page); there is no background polling (spec 5.3).
- Authorized API calls share the app quota tracker; they bill the OAuth
  client's Google Cloud project, so the Settings estimate is a conservative
  view when the API key project differs.
- The platform keyring may prompt/unlock on first use (desktop keychain UX).
- `webbrowser` opening depends on a desktop environment being present; on
  headless systems sign-in cannot complete (no browser, by design no WebView).
