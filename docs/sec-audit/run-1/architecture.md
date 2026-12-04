# UltraTube — Architecture and Trust Boundaries (run-1)

## Product
UltraTube is a single-user desktop YouTube client (Rust, Slint UI, libmpv playback,
tokio + reqwest). Operators: the local desktop user. Trust-sensitive actions: Google
OAuth sign-in (PKCE, loopback redirect, system keyring), authorized YouTube Data API
reads, yt-dlp subprocess resolution of stream URLs, local SQLite history/profile
storage, thumbnail HTTP downloads. No server component; everything runs on the
user's machine.

## Comparable baseline
Comparable software: FreeTube / youtube-music desktop clients. They accept the same
trade-offs: local plaintext of non-secret settings, an external resolver subprocess
(yt-dlp) trusted with stream-URL selection, and a local DB of watch history. This
calibrates severity: local, same-principal effects are not boundary crossings; the
interesting boundaries are (a) network input → app state, (b) subprocess stdout →
player, (c) OAuth callback → token store, (d) URL → HTTP client.

## Stack
- `crates/app` (2,949 LoC): Slint wiring, playback orchestration, settings.
- `crates/auth`: oauth.rs (PKCE flow, loopback listener), tokens.rs (TokenManager),
  secure.rs (keyring / memory store), youtube.rs (authorized API calls).
- `crates/discovery`: client.rs (reqwest, rustls, quota tracker, privacy gate),
  search/explore/metadata (serde models).
- `crates/resolver`: ytdlp.rs (tokio subprocess, bounded stdout), local.rs, source.rs.
- `crates/playback`: mpv.rs (libmpv FFI), engine.rs.
- `crates/storage`: rusqlite (bundled), cache.rs (BoundedDiskCache), history/profile/
  favorites/settings.
- `crates/core`: config (env), privacy filter, models, recommend.
- Offline build/test limits: no vendored deps; `cargo test` would fetch from crates.io,
  so target-controlled execution is out of scope for this run (recorded in metadata).

## Entry surfaces (lower-trust inputs)
1. YouTube Data API v3 responses (serde into Video/Channel/Playlist models) — search,
   explore, subscriptions, playlists, playlistItems, videos, channels.
2. yt-dlp stdout JSON (`-J`) → `url` / `requested_formats[].url` → mpv `loadfile`.
3. OAuth loopback callback query (`/callback?code&state&error`) from the system browser
   or any loopback process; Google token-endpoint JSON responses.
4. Thumbnail URLs from API responses → `Client::download_bytes` → disk cache →
   `slint::Image::load_from_path`.
5. UI text: search box, API key field, OAuth client-ID field; env vars
   (`ULTRATUBE_YOUTUBE_API_KEY`, `ULTRATUBE_GOOGLE_CLIENT_ID`, `ULTRATUBE_REGION`,
   `ULTRATUBE_PRIVACY_FILTER`, `ULTRATUBE_YTDLP_BIN`); SQLite settings rows.
6. Dependency/CI surface: 673 crates (all crates.io), GitHub Actions workflows.

## Trust boundaries and strongest source-visible control
- B1 Network → HTTP client: `client.rs:133` https-prefix check + privacy filter
  classify; reqwest/rustls with default certificate verification; `without_url()` log
  scrubbing (`client.rs:234`).
- B2 API response → data model: serde with `#[serde(default)]`, no `unwrap` on
  foreign data; durations parsed with a hand-rolled ISO-8601 reader (`client.rs:267`).
- B3 Subprocess → player: video-ID regex gate (`models.rs:47`) before URL build
  (`ytdlp.rs:100`); arg-array spawn, no shell; bounded stdout (8 MB) / stderr (64 KB).
- B4 Resolved URL → libmpv: none — `ResolvedSource.video_url` is passed to
  `loadfile` unvalidated (`mpv.rs:199-216`); trust inherited from yt-dlp + TLS.
- B5 Browser/loopback → OAuth flow: listener binds 127.0.0.1 ephemeral, peer-loopback
  check (`oauth.rs:232`), 2,048-byte read cap, 16 KB head cap, state compared via
  digests, PKCE S256; verifier and state are 32/64 bytes of `getrandom::fill`.
- B6 Tokens at rest: keyring-only (`secure.rs`); no plaintext fallback file; memory
  `Debug` redaction; refresh serialized behind an async mutex with post-wait re-check.
- B7 URL → filesystem: cache key is a 64-bit FNV hex digest (`cache.rs:139`), fixed
  16-char names, no user-controlled path components.
- B8 SQL: all data-bearing statements parameterized (`history.rs`, `profile.rs`,
  `favorites.rs`, `settings.rs`); only fixed internal table/key names are `format!`-ed
  (`profile.rs:23,181`).
- B9 Secrets at rest: the YouTube Data API key is intentionally a client-embedded,
  user-supplied key but is stored plaintext in the SQLite `settings` table
  (`main.rs:782-788`); tokens are not.

## Entry → sink paths that matter
- Search text → `SearchParams.query` → reqwest `.query()` (percent-encoded) → Google.
- API `thumbnails.high.url` → `download_bytes` → `BoundedDiskCache.put` (hash name) →
  `slint::Image::load_from_path`.
- yt-dlp `stdout` → `parse_info` → `MpvEngine.load` (`loadfile`, `audio-file`,
  `user-agent`, `referrer` properties).
- Callback `code` → `exchange_code` → `TokenManager.set_tokens` → keyring.
- `page_token` values (Google-issued) round-trip back into `.query()`.
- Error strings (Google API envelope, yt-dlp stderr last line ≤200 chars) → Slint
  `status_text` (plain-text rendering).

## Starting paths
`crates/auth/src/{oauth,tokens,secure,youtube,lib,error}.rs`,
`crates/discovery/src/{client,search,explore,metadata}.rs`,
`crates/resolver/src/{ytdlp,source,local}.rs`, `crates/playback/src/{mpv,engine}.rs`,
`crates/storage/src/{cache,lib,history,profile,favorites,settings}.rs`,
`crates/core/src/{config,privacy,models,recommend,errors}.rs`,
`crates/app/src/main.rs`, `Cargo.toml`, `Cargo.lock`, `.github/workflows/{ci,release}.yml`.

## Companion selection
- WEB-PROTOCOL-AND-AUTH.md — B1/B5/B6: OAuth/OIDC (Federated-identity), API keys
  (API-key and mTLS), HTTP client behavior (HTTP framing).
- DESKTOP-MOBILE-AND-LOCAL-IPC.md — B3/B4/B5: loopback listener = local IPC;
  subprocess + local file resolution (Privileged-helper and local-file).
- RESOURCE-EXHAUSTION-AND-AVAILABILITY.md — bounded stdout, disk cache cap,
  thumbnail download unbounded-read question, quota tracker.
- SUPPLY-CHAIN-AND-RELEASE.md — Cargo.lock + release workflow (signing/notarization).
- MEMORY-SAFETY-AND-BINARY.md — libmpv FFI boundary (mpv.rs raw pointers, Send impl).
- Excluded: CLIENT-SIDE (no browser/JS), AI-AND-LLM (no model integration),
  CLOUD-AND-DEPLOYMENT (no infra), PROTOCOLS-RPC-AND-MESSAGING (no custom protocol),
  DATA-ISOLATION-AND-LIFECYCLE (single-user local DB, no tenants).

## Prior coverage
No prior runs; no compatible prior ledger or findings exist.
