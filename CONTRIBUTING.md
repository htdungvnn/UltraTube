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

CI runs exactly these commands on Linux (plus the same checks with
`--all-features` to validate the `native-playback` build) on every PR and
push. macOS and Windows are compile-validated by the tag-triggered release
workflow; test jobs for them are not provisioned yet, so do not claim
cross-platform test coverage. A PR that fails any of them will not be merged.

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
| Workspace build, tests, CI | verified | release build only | release build only |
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
| Personalization engine (rule-based local ranker) | implemented + wired (Explore ranking, toggle + reset in Settings) | same | same |
| SponsorBlock | not implemented (spec'd in `docs/personalization_v1.0.md`) | — | — |

If you cannot test a platform, keep CI configured for it, document the
unverified behavior here, and do not claim it works.

## Privacy rules (non-negotiable)

- Guest-first: sign-in is optional (Google OAuth, `docs/login.md`) and never
  gates guest features. No telemetry, no cloud recommendation service, no
  behavioral data leaves the device.
- Persisted data stays local: settings, watch history, favorites and the
  personalization profile in SQLite; the OAuth session (if the user signs in)
  in the OS keyring; plus the bounded thumbnail cache. All clearable from
  Settings or by deleting app data.

## YouTube policy rules (non-negotiable)

- Discovery/metadata uses the official YouTube Data API v3 only, within quota.
- Public-video playback uses the optional, user-installed yt-dlp resolver —
  disclosed as non-official in-app and in `docs/compliance.md`; it may break
  or conflict with YouTube ToS, and it is never a requirement for local-file
  or direct-URL playback.
- No DRM circumvention, no ad blocking, no private or age-restricted bypass
  (these fail with explicit, typed error messages).
- Respect API quotas; the in-app quota tracker must stay accurate.

## Submitting changes

1. Keep PRs focused; one feature or fix per PR.
2. Add or update tests for behavior changes.
3. Update `SECURITY.md` contact if you are a maintainer.
4. Performance-sensitive changes: include before/after measurements.
