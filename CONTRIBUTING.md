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
| Loopback official-embed server | implemented + tested | same | same |
| WKWebView / WebView2 embedding | n/a | integration pending (playback phase) | integration pending (playback phase) |
| libmpv native playback (feature `native-playback`) | compiles only with feature + system libmpv | verify on target | verify on target |

If you cannot test a platform, keep CI configured for it, document the
unverified behavior here, and do not claim it works.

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
