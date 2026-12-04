# UltraTube: Native Desktop Implementation Specification v1.0

**Document path:** `docs/implement_v1.0.md`  
**Status:** Implementation-ready design; platform integration and performance targets require validation. This is the **base spec**: it supersedes the archived WebView-era design (`docs/archive/original-design-spec.md`) and is extended by `docs/competitive_design_v1.0.md` and `docs/personalization_v1.0.md`.  
**Platforms:** macOS (Apple Silicon, Intel), Windows 10/11 (x64; ARM64 conditional on dependency support).  
**Product:** Open-source YouTube discovery and native media playback desktop client.

## 1. Objective and non-negotiable constraints

Build the fastest, lightest *practical* UltraTube client with a native Rust application, Slint UI, and libmpv playback. Prioritize measurable memory and startup performance while preserving reliable 1080p/4K playback.

- **Zero WebView:** no WKWebView, WebView2, browser engine, iframe, Electron, React, or Node.js runtime.
- **Native playback only:** libmpv/FFmpeg with platform hardware decoding where available.
- **Shared codebase:** Rust application logic and Slint UI; minimal OS-specific surface and packaging adapters.
- **On-demand work:** no player, stream resolver, database migration, or heavy network task on cold startup unless essential.
- **Open source:** document dependencies, licenses, limitations, and reproducible release builds.
- **Security baseline:** no DRM circumvention, credential theft, or unauthorized content redistribution.

### Fundamental YouTube limitation

**YouTube Data API v3 returns metadata, not direct playable stream URLs.** The official YouTube embedded player is web-based and **cannot be used in this zero-WebView design**. A native playback path for YouTube therefore depends on a non-official resolver such as `yt-dlp`; it may break, be restricted, or conflict with YouTube terms. Open-source status does not remove these obligations. Never claim universal YouTube playback, guaranteed legal compliance, or support for DRM-protected videos. Provide clear user-facing errors and maintain a separate native playback path for local files and authorized direct URLs.

## 2. Technology decisions

| Concern | Choice | Notes |
|---|---|---|
| Language | Stable Rust | Pin toolchain and lockfile |
| UI | Slint | Native UI; verify renderer/backend per platform |
| Async I/O | Tokio (minimal features) | One shared runtime; no background busy loops |
| HTTP / JSON | reqwest + serde | Reuse client, timeouts, cancellation |
| Discovery | YouTube Data API v3 | Search, popular videos, channels, pagination |
| Stream resolution | `yt-dlp` subprocess adapter | Optional external dependency; invoke only on playback; non-official |
| Video/audio | libmpv | Native playback; no custom decoder |
| macOS decode | VideoToolbox | Confirm active decode path at runtime |
| Windows decode | D3D11VA | Confirm codec/driver support |
| Persistence | SQLite | Small schema; open lazily |
| Logging | tracing | Disabled/minimal in release; never log secrets |
| CI/release | GitHub Actions | Build/test separately on macOS and Windows |

**Keep the resolver behind an interface.** It must not be coupled to UI, playback engine, or discovery API. Support graceful degradation when unavailable.

## 3. Architecture

```text
UltraTube
├── Slint Native UI
│   ├── Explore / Search (virtualized, lazy thumbnails)
│   ├── Player / Controls (native surface)
│   ├── History / Favorites
│   └── Settings / Diagnostics
├── Rust App Controller
│   ├── State + events + cancellation
│   ├── Bounded image / metadata caches
│   └── Lazy service lifecycle
├── Discovery
│   └── YouTube Data API v3 (metadata only)
├── Playback
│   ├── Source Resolver interface
│   │   ├── Local file / authorized URL
│   │   └── yt-dlp adapter (optional, non-official)
│   └── libmpv
│       ├── macOS VideoToolbox
│       └── Windows D3D11VA
└── SQLite (history, favorites, settings)
```

### Playback pipeline

1. User selects a video or opens a local file.
2. App resolves the source asynchronously; cancel stale requests on navigation.
3. Resolver returns an expiring playable source (and headers if required) or a typed failure.
4. Create or reuse **one** libmpv instance; configure hardware decoding with safe fallback.
5. Render through a verified native surface; avoid CPU frame readback/copies where practical.
6. Release network tasks, media resources, and temporary source data on stop/shutdown.

**Rendering integration is the highest-risk engineering task.** First prove that Slint and libmpv can coexist with correct surface ownership, resize, fullscreen, focus, event dispatch, and GPU context handling on both OSes. Do not assume direct embedding or zero-copy is available. If it fails, evaluate a native child-window player surface before considering a different Slint renderer. Never introduce WebView as a fallback.

## 4. Repository layout

```text
ultratube/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
├── LICENSE
├── CONTRIBUTING.md
├── SECURITY.md
├── docs/
│   ├── implement_v1.0.md          # this document (base spec)
│   ├── competitive_design_v1.0.md # extension: performance & benchmarks
│   ├── personalization_v1.0.md    # extension: accountless personalization
│   ├── architecture-decisions.md  # ADRs with implementation status
│   ├── compliance.md
│   ├── benchmarks.md
│   └── archive/                   # superseded material (read-only)
├── crates/
│   ├── app/             # main.rs, build.rs, app state / UI bindings
│   ├── auth/            # optional Google OAuth (PKCE) + token manager + keyring
│   ├── core/            # models, errors, configuration, privacy, ranker
│   ├── discovery/       # YouTube API, pagination, quota handling
│   ├── resolver/        # source trait, local/URL, optional yt-dlp
│   ├── playback/        # libmpv wrapper and player state
│   ├── platform/        # macOS / Windows native surface adapters
│   └── storage/         # SQLite (settings, history, favorites, preference profile), bounded cache
├── ui/
│   ├── app.slint
│   ├── components/      # video_card, player_controls
│   └── pages/           # home (search + explore + first-run key), player
├── tests/
├── benches/
└── .github/workflows/
    ├── ci.yml
    └── release.yml
```

Keep crate boundaries pragmatic. Merge tiny crates if complexity exceeds their value; no plugin system or generic dependency injection framework in v1.

## 5. Core interfaces and lifecycle

```rust
pub enum MediaSource {
    LocalFile(std::path::PathBuf),
    AuthorizedUrl(String),
    YouTubeVideoId(String),
}

pub enum PlayerCommand {
    Play,
    Pause,
    SeekSeconds(f64),
    SetVolume(f32),
    Stop,
}

pub enum PlaybackState {
    Idle,
    Resolving,
    Buffering,
    Playing,
    Paused,
    Ended,
    Failed(String),
}
```

- Model resolver outcomes as typed results with cancellation, expiry, and meaningful errors.
- All blocking subprocess, filesystem, SQLite, and libmpv interactions must stay off the Slint UI thread.
- Marshal UI state updates through Slint's supported event-loop mechanism.
- Do not spawn one thread/runtime per video card or request.
- Single active player; terminate orphaned resolver subprocesses on cancellation/shutdown.
- Do not persist ephemeral stream URLs, cookies, or authentication tokens in history.

## 6. Features (v1)

### Search and Explore

- Search public videos by keyword; paginated results, loading/empty/error states.
- Explore popular videos by region/category when supported by the API.
- Show title, thumbnail, channel, duration, and available metadata.
- Request additional pages only when needed; debounce input and cancel obsolete requests.
- Do not invent personalized recommendations; related content only if an available permitted source supports it.
- YouTube Data API quota is finite; avoid repeated search calls, batch metadata retrieval where appropriate, and show quota errors clearly.

### Player

- Play/pause, seek, volume, fullscreen, playback state, keyboard shortcuts.
- 1080p/4K when a playable source and hardware/codec permit; expose available quality options only if actually supported.
- Hardware decode preference with observable software fallback; surface codec/decode diagnostics.
- No autoplay in search grids or thumbnail previews.
- Clearly explain unavailable/private/age-restricted/DRM-protected content without attempting DRM bypass.

### Local features

- SQLite history, favorites, settings; schema migrations and indexed queries.
- Explicit clear-history and clear-cache actions.
- No account/login requirement in v1 (guest is default; optional Google
  sign-in shipped later per `docs/login.md` and never gates guest features).
- Local file and authorized direct URL playback should work even when YouTube resolution fails.

## 7. Performance budgets and measurement

**Targets are hypotheses, not promises.** Measure per OS and hardware class, separately for UI-only and playback states.

| Metric | MVP baseline | Stretch goal |
|---|---:|---:|
| Cold start to interactive UI | < 1 s | < 500 ms |
| Idle app RAM (no player) | < 80 MB | < 50 MB |
| Search/Explore RAM | < 150 MB | < 100 MB |
| Idle CPU | < 1% | < 0.5% |
| Scrolling | 60 FPS | 120 FPS on supported displays |
| 1080p | Smooth | Hardware decode if supported |
| 4K | Smooth if supported | Hardware decode if supported |
| Dropped frames during steady playback | < 1% | < 0.1% |
| Background activity | Minimal | Near zero |

**Measurement rules:**

- Record process-tree memory including `yt-dlp` subprocesses, plus app-only RSS/working set and GPU/media buffers where measurable.
- Benchmark idle, search with a fixed result count, 1080p, 4K, 30-minute playback, 20 video switches, and shutdown cleanup.
- Compare with Chrome/Edge on same hardware, codec, resolution, video, duration, and network conditions.
- Report median and worst observed startup time, RAM peaks, CPU, GPU, dropped frames, and buffering.
- Do not report “X times lighter” without measured results and methodology.
- Separate network/stream-resolution latency from UI startup and playback initialization.

### Optimization policy

1. Start with a measured baseline and profile the actual bottleneck.
2. Lazy-init playback, database, and resolver; preload only essential UI data.
3. Virtualize video lists; decode thumbnails close to display size; cap image count and bytes.
4. Bound concurrent HTTP downloads and queue sizes; cancel offscreen work.
5. Reuse one HTTP client and one player; avoid busy polling and repeated UI invalidations.
6. Prefer GPU decode/render paths; validate rather than assume zero-copy.
7. Benchmark `lto = "thin"`, `codegen-units = 1`, `strip = true`, and alternative optimization levels; keep only improvements.

```toml
[profile.release]
opt-level = "s"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = true
```

## 8. YouTube API and resolver boundaries

- Use YouTube Data API v3 **only for supported metadata/discovery operations**.
- Never commit API keys; allow user configuration. Desktop-distributed keys cannot be treated as secrets.
- Document quota costs, attribution, caching, and retention obligations.
- `yt-dlp` is a **non-official optional resolver** and may be unavailable, rate-limited, blocked, or inconsistent across regions/accounts.
- Run resolver only when needed; set timeouts, cancellation, concurrency limit, and bounded stdout/stderr; sanitize logs.
- Validate video IDs and URLs; reject arbitrary executable paths or untrusted command arguments; invoke subprocess with argument arrays, never shell interpolation.
- Keep resolver output in memory only as long as necessary. Treat temporary URLs and headers as sensitive.
- Do not bypass DRM, distribute copyrighted files without authorization, or claim open-source licensing makes all uses lawful.
- Document possible YouTube Terms of Service conflicts before public release; contributors and users must understand the limitations.

## 9. Security, privacy, and licenses

- Validate all network input and constrain supported URL schemes.
- Do not execute arbitrary commands from metadata or remote content.
- Restrict local file access to user-selected paths.
- Keep logs free of API keys, cookies, and stream authorization headers.
- Run `cargo audit` or equivalent dependency checks in CI.
- Review Slint's applicable licensing terms for the intended distribution model.
- Audit libmpv, FFmpeg, codec dependencies, and bundled binary redistribution obligations; do not assume one blanket license.
- Include LICENSE, THIRD_PARTY_NOTICES (if needed), CONTRIBUTING, SECURITY, and clear limitations in README.
- Do not embed credentials or imply affiliation with YouTube.

## 10. Cross-platform builds and CI

- Build and test on real macOS and Windows runners; do not claim a platform is verified without a passing build/test.
- Start with macOS arm64 and Windows x64; add macOS x64 and Windows ARM64 after confirming dependencies/toolchains.
- CI: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo build --release`.
- Test native surface, fullscreen, hardware decoding, and shutdown behavior manually or via platform-specific integration tests.
- Release: macOS `.app`/`.dmg`, Windows portable ZIP (exe + bundled DLLs), Linux x64 ZIP, checksums, auto-generated release notes, and third-party notices.
- Add signing/notarization when distribution credentials are available; document unsigned build limitations honestly.

## 11. Implementation sequence and acceptance gates

### Phase 0: Risk-reduction POC (must complete first)

- Build a minimal Rust + Slint window.
- Play a local 1080p/4K test file using libmpv on macOS and Windows.
- Validate native video surface integration, resize, fullscreen, audio, input, and hardware decode status.
- Measure baseline idle and playback RAM/CPU.

**Gate:** Real video renders in a native window on both tested platforms. If integration fails, document findings and evaluate alternative native surfaces without adding WebView.

### Phase 1: Foundation

- Initialize workspace, shared models, logging, config, UI navigation, CI.
- Add lifecycle and cancellation plumbing; no player or resolver at idle.

**Gate:** Cross-platform UI builds, launches, and closes cleanly; startup baseline recorded.

### Phase 2: Native playback

- Implement libmpv wrapper, player controls, local/authorized URL sources, hardware decode preference, and cleanup.
- Validate switching, seek, fullscreen, errors, and repeated start/stop.

**Gate:** Stable playback and bounded resources on both tested platforms.

### Phase 3: YouTube discovery

- Implement YouTube Data API search, explore, metadata, pagination, errors, quota handling.
- Add virtualized grid and bounded thumbnail cache.

**Gate:** Real API data renders smoothly with measured search RAM.

### Phase 4: Optional YouTube resolution

- Add isolated `yt-dlp` adapter, availability checks, cancellation, timeouts, and expiring URL handling.
- Clearly disclose non-official nature and failure modes; keep local playback independent.

**Gate:** Supported public videos resolve and play where permitted/available; failures are safe and understandable. No DRM bypass.

### Phase 5: Persistence and polish

- SQLite history/favorites/settings, keyboard shortcuts, diagnostics, cache controls.

**Gate:** Data persists; user can clear it; no significant idle regression.

### Phase 6: Optimization and public release

- Profile and address real bottlenecks, compare with browser baseline, audit licenses/security.
- Build packages, document limitations, publish release artifacts when ready.

**Gate:** CI passes, supported-platform tests documented, benchmark methodology/results published, licenses reviewed.

## 12. AI coding agent operating instructions

You are the lead Rust desktop engineer implementing UltraTube.

1. Inspect existing repository and preserve working code; place this document at `docs/implement_v1.0.md`.
2. Follow the **zero-WebView** constraint without exceptions or hidden fallbacks.
3. **Begin with Phase 0**, not a complete UI or API scaffold; validate the hardest integration first.
4. Verify current upstream documentation, APIs, dependency versions, and licenses before choosing bindings.
5. Implement small, compiling increments with tests and clear acceptance criteria.
6. Do not silently substitute mocks for working playback, search, or platform integrations.
7. Measure performance on target hardware; distinguish estimates from measurements.
8. Keep background activity, dependencies, thread counts, caches, and subprocesses bounded.
9. If an OS cannot be tested, record it as unverified and rely on CI where possible.
10. If a feature conflicts with zero-WebView or available authorized playback paths, document the limitation instead of changing architecture silently.
11. Never claim official YouTube playback or legal clearance for a non-official resolver.
12. At each phase, report changed files, commands/tests run, actual results, remaining risks, and next acceptance gate.

## 13. Definition of done

- [ ] No WebView, browser engine, Electron, or Node.js runtime in app or playback.
- [ ] Slint native UI runs on tested macOS and Windows targets.
- [ ] libmpv local playback works; hardware decode state is observable.
- [ ] Search/Explore uses real YouTube Data API data with quota/error handling.
- [ ] Optional non-official resolver is isolated, documented, and fails safely.
- [ ] 1080p/4K tested on supported hardware/codecs without universal guarantees.
- [ ] History, favorites, settings persist locally.
- [ ] No unbounded cache, orphan subprocess, or detectable sustained memory growth in stress tests.
- [ ] Cold-start, idle/search/playback, and browser comparison benchmarks published.
- [ ] CI, platform builds, security review, and third-party license review completed.
- [ ] Public release packages and documentation prepared.

**Final engineering priority:** **Measured performance > bounded memory > stability > simplicity > features**, with security and licensing treated as constraints, not optional optimizations.
