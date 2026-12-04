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

- paste it in the in-app Settings page (stored locally in SQLite), or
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
| Local recommendation engine (rule-based, tested) | verified | same | same |
| Preference profile + feedback (SQLite v2 migrations) | verified | same | same |
| SponsorBlock client + skip modes | client tested against fixtures; live API unverified | verify on target | verify on target |

If you cannot test a platform, keep CI configured for it, document the
unverified behavior here, and do not claim it works.

## Privacy rules (non-negotiable)

- Personalization is local-only: no accounts, no telemetry, no cloud
  recommendation service, no behavioral data leaves the device.
- Watch-history and search-history recording must respect the user toggles.
- Any new stored data must be clearable ("Clear all local data") and documented
  in `docs/compliance.md`.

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
