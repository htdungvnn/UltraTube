# Compliance Notes

UltraTube integrates with third-party platforms and codecs. This document
states what the project does, what it will not do, and what remains
unverified.

## YouTube Data API v3 (discovery)

- Used only for metadata/discovery: search, popular videos, categories,
  channels, pagination.
- API keys are user-provided (Settings page or `ULTRATUBE_YOUTUBE_API_KEY`
  environment variable) and stored locally in SQLite. Keys are never embedded
  in the binary, never committed, and never logged; HTTP error text is
  scrubbed of request URLs so the key cannot leak through log messages.
- Quota costs are tracked in-app (search.list = 100 units, videos.list /
  channels.list / videoCategories.list = 1 unit) and shown in the UI.
- Caching/retention: only thumbnails (public CDN images) are cached on disk,
  in a bounded cache the user can clear from Settings. Metadata is held in
  memory only.

## YouTube playback (non-official, optional)

- The official YouTube embedded player is web-based and cannot be used in a
  zero-WebView application. YouTube playback therefore relies on the optional
  `yt-dlp` resolver, which is **non-official**: it may break without notice,
  may be rate-limited or blocked, and its use may conflict with YouTube's
  Terms of Service in some jurisdictions. Open-source licensing does not make
  every use lawful.
- The resolver is disabled by setting the toggle in Settings; it is probed
  only when playback is requested, never at startup.
- The application never claims universal YouTube playback, never claims
  official playback, and never implies affiliation with YouTube.
- **DRM-protected content is not supported and DRM is never bypassed.**
  Private, age-restricted, and geo-blocked content fail with explicit,
  human-readable messages.
- Resolved stream URLs, cookies, and authorization headers are treated as
  sensitive: kept in memory only, never written to history, favorites,
  settings, or logs, and never displayed in the UI.

## Local media

- Local files play through libmpv; access is restricted to paths the user
  explicitly provides (typed path in the player page; a native file-picker
  dialog is a planned improvement).
- Direct URLs are restricted to the `https://` scheme.
- No telemetry, no accounts, no background network activity beyond
  user-triggered discovery, thumbnail, and resolution requests.

## Codecs and hardware decoding

- Decoding is performed by libmpv/FFmpeg. Hardware acceleration is requested
  with `hwdec=auto-safe` (VideoToolbox on macOS, D3D11VA on Windows) with
  software fallback; the active decode path is displayed in the player
  ("decode: hardware (…)" or "decode: software (CPU)").
- Hardware decode behavior is verified only on target platforms; see
  `CONTRIBUTING.md` for the platform verification matrix.

## Dependencies and licenses

- Slint: used under its royalty-free desktop license terms; integrators must
  verify their distribution model qualifies (see `LICENSE` notes).
- libmpv/FFmpeg: dynamically linked only when the `native-playback` feature is
  enabled; typical mpv builds are GPLv2+, which can affect the combined work
  when a build bundles or links them. The project does not bundle mpv
  binaries; users install their own.
- `cargo audit` runs in CI to catch known vulnerabilities in the Rust
  dependency tree.

## Before any public release

- Re-verify YouTube API Terms/Developer Policies for metadata clients.
- Re-read yt-dlp's documentation for its own legal notices.
- Complete the third-party license review checklist in the release checklist
  (`docs/benchmarks.md` covers only measurements; licensing gates are in
  `CONTRIBUTING.md` and the spec's definition of done).
