# Security Policy

## Supported versions

Security fixes are applied to the latest release on the `main` branch.

## Reporting a vulnerability

Please report vulnerabilities privately via GitHub Security Advisories
("Report a vulnerability" on the repository's Security tab). Include a
description, reproduction steps, and affected versions. Do not open public
issues for security reports.

## Security model

UltraTube talks to exactly two remote services:

- `googleapis.com` — YouTube Data API v3, authenticated with a user-supplied
  key stored in the local SQLite database or provided via environment.
- `youtube-nocookie.com` / `youtube.com` — the official embedded player,
  rendered inside the platform WebView and served from a loopback-only
  (`127.0.0.1`) helper server that is started on demand and shut down when
  playback ends.

Hardening rules enforced in code:

- Video IDs and origins are validated before use (`validate_video_id`,
  origin allowlist in `build_embed_url`).
- The loopback player page ships a strict CSP (`default-src 'none'`,
  frame-src restricted to the official player domains, no script/IMG/connect).
- The embed helper binds to loopback only and answers only
  `GET /player/<11-char video id>`.
- API keys are never logged; HTTP error messages are scrubbed of URLs so the
  key in the query string cannot leak into logs.
- Only `https://` thumbnail URLs are downloaded, into a bounded on-disk cache.
- WebView navigation is restricted to the official player origin by the
  platform adapters (macOS/Windows builds).

## Out of scope

- Bypassing YouTube platform restrictions, DRM, or advertisement policies.
- Reports about YouTube/Google service behavior outside this client.
