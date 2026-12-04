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
  key stored in the local SQLite database or provided via environment.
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

Everything the app persists is local SQLite in the user's data directory plus
the bounded thumbnail cache. Today that is settings (API key, region) and
cached thumbnails; the personalization spec adds watch history (with position
and completion rate), favorites, search history, recommendation feedback, and
topic/channel preference weights — none of which is persisted yet. No resolved
stream URLs, cookies, or auth tokens are ever persisted. A "Clear all local
data" control ships with the planned Settings page; until then all persisted
data lives in the two locations above and can be removed by deleting the app
data directory. There is no telemetry.

## Out of scope

- Bypassing YouTube platform restrictions, DRM, or advertisement policies.
- Reports about YouTube/Google service behavior outside this client.
