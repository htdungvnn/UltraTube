# Compliance Notes

UltraTube integrates with third-party platforms and codecs. This document
states what the project does, what it will not do, and what remains
unverified. Items marked *(planned)* are spec'd but not in code yet — see the
status table in `README.md` and the ADR statuses.

## YouTube Data API v3 (discovery)

- Used only for metadata/discovery: search, popular videos, categories,
  channels, pagination.
- API keys are user-provided (Settings page or `ULTRATUBE_YOUTUBE_API_KEY`
  environment variable) and stored locally in SQLite. Keys are never embedded
  in the binary, never committed, and never logged; HTTP error text is
  scrubbed of request URLs so the key cannot leak through log messages.
- Quota costs are tracked in-app (search.list = 100 units, videos.list /
  channels.list / videoCategories.list = 1 unit) and enforced against a
  configurable limit; remaining quota is displayed on the Settings page.
- Caching/retention: only thumbnails (public CDN images) are cached on disk,
  in a bounded cache the user can clear from Settings. Discovered metadata is
  held in memory; local watch/favorite metadata lives in the user-clearable
  SQLite database.

## YouTube playback (non-official, optional)

- The official YouTube embedded player is web-based and cannot be used in a
  zero-WebView application. YouTube playback therefore relies on the optional
  `yt-dlp` resolver, which is **non-official**: it may break without notice,
  may be rate-limited or blocked, and its use may conflict with YouTube's
  Terms of Service in some jurisdictions. Open-source licensing does not make
  every use lawful.
- An opt-out toggle in Settings is *(planned)*; today the resolver is probed
  only when playback of a public YouTube video is requested, never at startup.
- Music Mode requests audio-only formats (`bestaudio`) from the same
  non-official resolver and disables video decoding in the player; this is an
  output-format choice, not a compliance claim — the ToS notes above apply
  unchanged.
- Privacy filter (`crates/core/src/privacy.rs`): blocks a fixed list of
  verified tracker/ad hosts for requests UltraTube itself issues (default on,
  `ULTRATUBE_PRIVACY_FILTER=off` to disable). It does **not** block, skip, or
  manipulate YouTube advertisements — in-stream ads are part of the media
  stream and are left untouched; no ad-free guarantee is made (see below).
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
  explicitly provides. *(Status: the local-file/URL resolver and playback
  engine support this, but the app UI ships no path or URL entry point yet;
  a native file-picker dialog is a planned improvement.)*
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
  when a build bundles or links them. The release bundles ship libmpv
  alongside the app (the macOS DMG packages `libmpv.dylib` via
  dylibbundler and the Windows ZIP packages the libmpv DLL), so the GPLv2+
  obligations apply to those distributions. Linux users install libmpv from
  their distribution.
- `cargo audit` runs in CI to catch known vulnerabilities in the Rust
  dependency tree.

## Before any public release

- Re-verify YouTube API Terms/Developer Policies for metadata clients.
- Re-read yt-dlp's documentation for its own legal notices.
- Complete the third-party license review checklist in the release checklist
  (`docs/benchmarks.md` covers only measurements; licensing gates are in the
  spec's definition of done).

## Personalization and local data (accountless experience)

*(Status, 2026-12: history/favorites are recorded in SQLite v2 and clearable
from the History/Favorites tabs and the Settings page. The recommendation
engine is implemented — SQLite v3 preference tables, rule-based ranker run on
`spawn_blocking` — and the rules below bind it as designed.)*

- UltraTube requires no Google account and has no cloud backend. All
  personalization is computed on-device from local data (rule-based ranking,
  no ML, no LLM).
- What will be stored locally (SQLite, user-clearable): watch history with
  position and completion rate, favorites, search history, explicit
  recommendation feedback (not-interested / hidden-channel / favorite),
  incremental topic and channel weights, and app settings.
- What is never stored or transmitted: resolved stream URLs, cookies,
  authentication tokens, any behavioral profile outside this device, any
  telemetry. There is no analytics service.
- User controls today (Settings + tabs): clear watch history, clear
  favorites, clear the thumbnail cache, toggle the privacy filter, disable
  the diagnostics sampler, disable personalization, and reset the
  recommendation profile. *(Planned: disable watch-history recording and
  search-history recording.)*
- Transparency: recommendations come only from local watch/favorite/feedback
  signals applied to the discovery results the app already fetched. External
  discovery and playback requests still reveal network information (IP
  address, request timing) to Google and to the resolver/media hosts; we do
  not claim complete anonymity.

## SponsorBlock

*(Planned — not implemented yet; rules below bind the implementation.)*

- Optional, disabled-path integration with the community API at
  `sponsor.ajay.app`: one segment lookup per YouTube playback start, no
  polling, no persistent segment cache.
- Skipping modes: Disabled / Manual (default) / Automatic, restricted to the
  categories the service actually provides (sponsor, intro, outro, selfpromo,
  interaction, preview).
- SponsorBlock is community-submitted data; UltraTube makes no accuracy
  guarantees and treats the service as best-effort: playback proceeds
  normally whenever the request fails.
- Note on advertisements: native direct-stream playback does not render the
  official YouTube advertising player, but we do not guarantee ad-free
  playback, do not bypass DRM, and do not defeat access restrictions. The
  non-official resolver used for YouTube playback may conflict with YouTube's
  Terms of Service (see above); SponsorBlock use is subject to its own terms.
