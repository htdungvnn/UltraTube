# Security Policy

## Supported versions

Security fixes are applied to the latest release on the `main` branch.

## Reporting a vulnerability

Please report vulnerabilities privately via GitHub Security Advisories
("Report a vulnerability" on the repository's Security tab). Include a
description, reproduction steps, and affected versions. Do not open public
issues for security reports.

## Security model

UltraTube is free of WebViews by design. Network contact is limited to:

- `googleapis.com` — YouTube Data API v3, authenticated with a user-supplied
  key stored in the local SQLite database or provided via environment (or, for
  authorized calls, with the signed-in user's OAuth bearer token).
- `oauth2.googleapis.com` — optional Google sign-in only: token exchange,
  refresh and revocation over TLS; the PKCE verifier never leaves memory
  except in the token exchange. `accounts.google.com` is opened in the
  system browser for consent, never contacted by the app itself.
- `i.ytimg.com` and other YouTube thumbnail hosts — public cover images only.
- Optionally, `www.youtube.com` — reached by the yt-dlp subprocess (if the
  user installed it and left it enabled) to resolve a playable source, and by
  libmpv to fetch the resolved media streams. The application itself never
  opens sockets to YouTube for playback.

Hardening rules enforced in code:

- There is no WebView, iframe, or browser engine anywhere in the dependency
  tree or runtime; playback is libmpv only.
- Video IDs are validated (`validate_video_id`); direct URLs are restricted
  to the `https://` scheme; local playback is restricted to user-provided
  paths.
- The optional yt-dlp resolver runs a fixed argument array (never a shell),
  with a 20 s timeout, bounded stdout (8 MB) / stderr (64 KB) reads, and
  `kill_on_drop` so cancellation and timeouts terminate the subprocess.
- Resolved stream URLs are held in memory only: never persisted to history,
  favorites, or settings, never logged, never shown in the UI.
- API keys are never logged; HTTP error messages are scrubbed of URLs so the
  key in the query string cannot leak into logs.
- Only `https://` thumbnail URLs are downloaded, into a bounded on-disk cache
  the user can clear from Settings.
- `cargo audit` runs in CI against the dependency tree.

## Local data

Everything the app persists stays on the device: local SQLite in the user's
data directory (settings, watch history with position/completion, favorites,
recommendation feedback, and topic/channel preference weights for
personalization), the bounded thumbnail cache, and — only if the user signs
in to Google — the OAuth session in the OS keyring (macOS Keychain, Windows
Credential Manager, Linux Secret Service), never in a plaintext file. Search
history is not recorded. No resolved stream URLs, cookies, or auth tokens are
ever persisted to SQLite or logs. The Settings page ships clear controls
(history, favorites, thumbnail cache, personalization profile reset, sign
out); all SQLite data can also be removed by deleting the app data directory.
There is no telemetry.

## Out of scope

- Bypassing YouTube platform restrictions, DRM, or advertisement policies.
- Reports about YouTube/Google service behavior outside this client.
