# Contributing to UltraTube

Thanks for your interest in improving UltraTube. This document covers the
engineering workflow and the current platform status.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
```

CI runs exactly these commands on Linux, plus build/test on macOS and
Windows. A PR that fails any of them will not be merged.

## Setting up an API key

UltraTube uses the official YouTube Data API v3. Create a key in Google Cloud
Console, then either:

- paste it in the app's first-run field on the Home page (stored locally in
  SQLite), or
- set `ULTRATUBE_YOUTUBE_API_KEY` in the environment.

Never commit API keys. Issues or logs must never contain them.

## Platform status (honesty rule)

Performance and platform claims in this project are only made from
measurements. The following is the status of each platform-specific piece:

| Component | Linux (dev host) | macOS | Windows |
|---|---|---|---|
| Workspace build, tests, CI | verified | CI | CI |
| Slint native UI | compiles, not displayed headless | builds | builds |
| YouTube Data API v3 (search/explore/metadata) | implemented, unit-tested against fixtures | same | same |
| Resolver (local files, authorized https URLs) | implemented + tested | same | same |
| yt-dlp adapter (optional, non-official) | implemented; availability probe + typed failures tested | same | same |
| libmpv FFI wrapper (feature `native-playback`) | compiles + links against libmpv-dev; playback not displayed headless | verify on target | verify on target |
| Native video surface (`wid` embedding) | n/a (headless) | Phase 0 validation pending | Phase 0 validation pending |
| Music Mode (audio-only resolve, queue, repeat) | implemented; playback unverified headless | verify on target | verify on target |
| Privacy filter (tracker-domain list, in HTTP client) | implemented + unit-tested (allow-by-default) | same | same |
| Settings page (privacy, quota, cache, modes, diagnostics) | implemented | same | same |
| Performance modes (static budgets) | implemented; effect unmeasured | verify on target | verify on target |
| Diagnostics (RSS sampler, opt-in) | implemented (Linux RSS; others labeled unavailable) | verify on target | verify on target |
| History / favorites (SQLite v2, star toggle, clear) | implemented + unit-tested | same | same |
| Personalization engine, SponsorBlock | not implemented (spec'd in `docs/personalization_v1.0.md`) | — | — |

If you cannot test a platform, keep CI configured for it, document the
unverified behavior here, and do not claim it works.

## Privacy rules (non-negotiable)

- No accounts, no telemetry, no cloud recommendation service, no behavioral
  data leaves the device.
- The only persisted data is the YouTube Data API key and the bounded
  thumbnail cache; both are clearable (cache via the cache directory, key via
  the first-run field or by clearing app data).

## YouTube policy rules (non-negotiable)

- Playback uses the official embedded player only.
- No stream extraction, no DRM circumvention, no ad blocking.
- Do not obscure the player's own controls or branding.
- Respect API quotas; the in-app quota tracker must stay accurate.

## Submitting changes

1. Keep PRs focused; one feature or fix per PR.
2. Add or update tests for behavior changes.
3. Update `SECURITY.md` contact if you are a maintainer.
4. Performance-sensitive changes: include before/after measurements.
