# UltraTube

> **Native Video. Minimal Resources. Maximum Performance.**

Ultra-lightweight, open-source YouTube **discovery** and native **media playback** desktop client. Rust + Slint UI + libmpv — zero WebView, no accounts, no telemetry, all personal data local.

## Feature status (honest)

| Area | Status |
|---|---|
| Search / Explore (YouTube Data API v3, quota-aware) | **implemented** |
| Local files & https direct-URL playback (libmpv) | **implemented** (`native-playback` feature) |
| Music Mode (audio-only path, in-memory queue, prev/next/repeat) | **implemented** (mini player + shuffle pending) |
| Privacy filter (tracker-domain blocking on own requests) | **implemented**, on by default (`ULTRATUBE_PRIVACY_FILTER=off`); no YouTube ad blocking — see `docs/compliance.md` |
| Optional yt-dlp resolver for public YouTube videos | **implemented** (non-official; used whenever a public YouTube video is played — no in-app toggle yet) |
| Bounded thumbnail cache + debounced, cancellable requests | **implemented** |
| Settings persistence (SQLite) | **implemented** |
| Settings page (privacy toggle + blocked counter, quota display, cache clear, performance mode, diagnostics) | **implemented** |
| Performance modes (Performance / Balanced / Ultra Eco static budgets) | **implemented** (live cache cap + prefetch concurrency, persisted) |
| Diagnostics (opt-in RSS sampling, decode path) | **implemented** (RSS on Linux; macOS/Windows labeled unavailable until validated) |
| Watch history / favorites | **implemented** (SQLite v2 migration, star toggle in player, clear controls) |
| Local personalized Explore (rule-based ranker, dismiss feedback, toggle + reset in Settings) | **implemented** (`docs/personalization_v1.0.md`; SponsorBlock still planned — `docs/competitive_design_v1.0.md`) |
| Optional Google sign-in (OAuth 2.0 + PKCE, subscriptions & playlists) | **implemented** (spec: `docs/login.md`; guest-first, never required) |
| macOS / Windows packaging & native-surface validation | Release pipelines build; on-device verification pending |

Performance targets are hypotheses, not claims — no measurements until `docs/benchmarks.md` has result rows.

## Build & run

Prerequisites: Rust stable (see `rust-toolchain.toml`), plus on Linux `libfontconfig1-dev` and `pkg-config` (Slint requirement); for native playback also `libmpv-dev`.

```bash
cargo build --release                      # UI + discovery
cargo build --release --features native-playback   # + libmpv playback
cargo run --release --features native-playback
cargo test --workspace
```

YouTube access needs a Data API v3 key (free tier): paste it in the app's first-run field, or set `ULTRATUBE_YOUTUBE_API_KEY`. Region: `ULTRATUBE_REGION` (2-letter code, default `US`). Keys are stored in local SQLite only and never logged.

Playback without a resolver: open local files or `https://` direct URLs. Public YouTube videos additionally require the optional `yt-dlp` binary on PATH (non-official; may break or conflict with YouTube ToS — see `docs/compliance.md`).

## Architecture

```text
ultratube/
├── crates/
│   ├── app/         # binary: state, UI bindings, thumbnail pipeline
│   ├── auth/        # optional Google OAuth (PKCE), token manager, keyring
│   ├── core/        # models, config, errors, privacy filter, local ranker
│   ├── discovery/   # YouTube Data API v3 + quota tracking
│   ├── resolver/    # MediaSource -> ResolvedSource (local / yt-dlp)
│   ├── playback/    # libmpv FFI wrapper (feature native-playback)
│   ├── platform/    # native surface adapters (per-OS)
│   └── storage/     # SQLite (settings/history/favorites/profile) + bounded disk cache
├── ui/              # Slint: app.slint, components/, pages/
├── benches/         # benchmark methodology (results on target hardware)
├── tests/           # integration tests
└── .github/         # ci.yml, release.yml, dependabot.yml
```

One lazily-created libmpv instance, event-driven UI updates, bounded caches/threads everywhere. Full rationale: `docs/architecture-decisions.md`.

## Documentation map

| Document | Role |
|---|---|
| `docs/GOALS.md` | **Engineering goals** — measurable targets, priority queue, agent workflow. Governs all changes. |
| `docs/implement_v1.0.md` | **Base spec** — architecture, features, budgets, phases, definition of done. |
| `docs/competitive_design_v1.0.md` | Extension — performance targets, 4K path, performance modes, diagnostics, public benchmarks. |
| `docs/personalization_v1.0.md` | Extension — accountless experience, local recommendation engine, SponsorBlock, privacy controls. |
| `docs/login.md` | Extension — optional Google sign-in spec (OAuth 2.0 + PKCE, keyring storage, account pages). |
| `docs/music.md` | Extension — Music Mode design (P1 scope implemented; shuffle pending). |
| `docs/ad-block.md` | Extension — native privacy-filter design (P1 implemented; no ad-blocking claims). |
| `docs/ui-ux.md` | UI/UX spec — theme tokens, layout, interaction, keyboard/accessibility targets. |
| `docs/architecture-decisions.md` | ADRs — decisions, rationale, consequences, implementation status. |
| `docs/compliance.md` | YouTube/API/codec licensing boundaries; what we do and refuse to do. |
| `docs/benchmarks.md` | Measurement rules + results (target-hardware sessions pending). |
| `docs/final-review.md` | One-off review report with remediation checklist. |
| `CONTRIBUTING.md` | Dev workflow, API key, platform verification matrix, hard rules. |
| `SECURITY.md` | Reporting, security model, network contact surface. |
| `docs/archive/` | Superseded/historical material (original WebView-era design spec, one-off review prompt). |

## Hard constraints (non-negotiable)

- **Zero WebView** — no WKWebView, WebView2, browser engine, Electron, or Node.js runtime; playback is libmpv only.
- **No DRM circumvention**, no ad blocking, no unauthorized stream extraction; yt-dlp integration is optional and disclosed as non-official.
- **Privacy**: no accounts, no telemetry, no cloud backend; resolved stream URLs never persisted or logged.
- **Priority order**: measured performance > bounded memory > stability > simplicity > features.

Full specification: `docs/implement_v1.0.md` (supersedes the archived original design).

## License

MIT — see `LICENSE` (includes third-party notes for Slint and libmpv; verify your distribution model qualifies).
