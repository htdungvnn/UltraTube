> **SUPERSEDED (2026-12):** archived verbatim. The WebView-based playback design below
> was replaced by `docs/implement_v1.0.md` (zero-WebView, libmpv) and extended by
> `docs/competitive_design_v1.0.md` and `docs/personalization_v1.0.md`. Kept for
> historical context; do not implement from this file.

# UltraTube (original design spec, superseded)

> **Implementation status (2026-12-04):** UltraTube ships the minimal scope
> from `docs/ultratube_review.md`: **Search + Explore + Watch** on two screens
> (Home with inline search results, Player). The WebView playback architecture
> described below was superseded by zero-WebView native libmpv playback with
> an optional yt-dlp resolver. History, Favorites, Settings screens,
> personalization, and SponsorBlock were removed in the simplification pass;
> this document is kept as the original design specification, with the
> binding engineering constraints still applying.

## 1. Objective

Build UltraTube, an ultra-lightweight, high-performance, open-source YouTube desktop client.

### Supported Platforms
- macOS (Apple Silicon / Intel)
- Windows 10/11 (x64, ARM64 where supported)

### Priorities
1. Minimum RAM consumption.
2. Maximum startup and runtime performance.
3. Minimum CPU/GPU overhead.
4. Smooth 1080p/4K playback.
5. Native desktop experience.
6. Cross-platform shared codebase.
7. YouTube Search, Explore, History, Favorites.
8. Legal and policy-compliant YouTube integration.
9. Small binary size.
10. Minimal dependencies.

### Constraints
- No Electron.
- No bundled Chromium.
- No React/Next.js.
- No Node.js runtime.
- No unnecessary background processes.
- No unauthorized YouTube stream extraction.
- No DRM or advertisement bypass.

---

## 2. Technology Stack

| Layer | Technology |
|---|---|
| Language | Rust Stable |
| UI | Slint |
| Async Runtime | Tokio |
| HTTP | reqwest |
| Serialization | serde |
| YouTube Data | YouTube Data API v3 |
| YouTube Playback | Official Embedded Player |
| macOS WebView | WKWebView |
| Windows WebView | WebView2 |
| Native Playback | libmpv |
| macOS Hardware Decode | VideoToolbox |
| Windows Hardware Decode | D3D11VA |
| Database | SQLite |
| Logging | tracing |
| CI/CD | GitHub Actions |

Use platform-native components wherever possible.

Verify dependency compatibility, maintenance status, and licensing before integration.

---

## 3. Architecture

```text
UltraTube
│
├── Rust Core
│   ├── Application State
│   ├── Async Networking
│   ├── Configuration
│   └── Resource Management
│
├── YouTube Integration
│   ├── Search
│   ├── Explore
│   ├── Metadata
│   └── Pagination
│
├── Slint Native UI
│   ├── Home
│   ├── Explore
│   ├── Search
│   ├── Player
│   ├── History
│   ├── Favorites
│   └── Settings
│
├── Playback
│   ├── YouTube Official Player
│   │   ├── macOS: WKWebView
│   │   └── Windows: WebView2
│   │
│   └── Native Player
│       └── libmpv
│           ├── macOS: VideoToolbox
│           └── Windows: D3D11VA
│
└── Storage
    ├── SQLite
    └── Bounded Cache
```

### Architecture Principles

- Shared Rust business logic.
- Shared Slint UI.
- Platform-specific adapters only where necessary.
- Event-driven architecture.
- Lazy initialization.
- Single active playback engine.
- Bounded memory usage.
- Explicit resource cleanup.
- No blocking operations on the UI thread.
- Avoid premature abstractions and unnecessary workspace crates.

---

## 4. Project Structure

```text
ultratube/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── README.md
├── LICENSE
├── CONTRIBUTING.md
├── SECURITY.md
│
├── crates/
│   ├── app/
│   │   ├── Cargo.toml
│   │   ├── build.rs
│   │   └── src/
│   │       └── main.rs
│   │
│   ├── core/
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── models.rs
│   │       ├── config.rs
│   │       └── errors.rs
│   │
│   ├── youtube/
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── client.rs
│   │       ├── search.rs
│   │       ├── explore.rs
│   │       └── metadata.rs
│   │
│   ├── playback/
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── engine.rs
│   │       ├── youtube.rs
│   │       └── mpv.rs
│   │
│   ├── platform/
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── macos.rs
│   │       └── windows.rs
│   │
│   └── storage/
│       └── src/
│           ├── lib.rs
│           ├── history.rs
│           ├── favorites.rs
│           └── settings.rs
│
├── ui/
│   ├── app.slint
│   ├── components/
│   │   ├── sidebar.slint
│   │   ├── search_bar.slint
│   │   ├── video_card.slint
│   │   └── player_controls.slint
│   └── pages/
│       ├── home.slint
│       ├── search.slint
│       ├── player.slint
│       ├── history.slint
│       └── favorites.slint
│
├── assets/
├── tests/
├── benches/
│
└── .github/
    └── workflows/
        ├── ci.yml
        └── release.yml
```

---

## 5. UI/UX Requirements

### Design Philosophy

- Minimalist.
- Fast.
- Native.
- Responsive.
- Keyboard-friendly.
- Dark mode by default.
- Minimal animations.
- No unnecessary visual effects.

### Navigation

- Home / Explore
- Search
- History
- Favorites
- Settings

### Search

Features:
- Search videos by keyword.
- Debounced input.
- Paginated results.
- Video thumbnails.
- Channel names.
- Video duration when available.
- Loading/error/empty states.

### Explore

Features:
- Popular videos.
- Region-based discovery.
- Video categories.
- Paginated browsing.

Do not fabricate personalized YouTube recommendations.

### Playback

Features:
- Play/Pause.
- Seek.
- Volume.
- Fullscreen.
- Quality selection when supported by the official player.
- Keyboard shortcuts.
- Playback state management.

Do not obscure official player controls, advertisements, or branding.

---

## 6. Performance Engineering

Performance is the primary engineering priority.

### Target KPIs

| Metric | Target |
|---|---|
| Cold Startup | < 1 second |
| Idle RAM | < 80 MB |
| Search/Explore RAM | < 150 MB |
| Idle CPU | Near 0% |
| UI Scrolling | 60 FPS |
| 1080p Playback | Smooth |
| 4K Playback | Smooth |
| Dropped Frames | Minimal |
| Background Activity | Minimal |

These are experimental engineering targets, not guaranteed performance.

### Memory Optimization

- Lazy-load components.
- Initialize WebView only when needed.
- Initialize libmpv only when needed.
- Keep one active player.
- Release inactive player resources.
- Avoid unnecessary cloning.
- Use bounded caches.
- Limit concurrent downloads.
- Release off-screen decoded thumbnails.
- Avoid unbounded channels.
- Avoid unnecessary allocations.

### Network Optimization

- Async HTTP requests.
- Connection reuse.
- Search debounce.
- Request cancellation.
- Pagination.
- Request timeouts.
- Bounded concurrency.
- Avoid duplicate API requests.

### UI Optimization

- Virtualized video lists.
- Lazy image loading.
- Minimal component updates.
- Avoid unnecessary re-rendering.
- No polling-based UI updates.
- No autoplay in video grids.

### Build Optimization

Measured on Linux x64, release build, default features (2026-12-04):

| Profile | Binary size | Note |
|---|---|---|
| `opt-level = 3`, `lto = "thin"` | 25.27 MB | previous profile |
| `opt-level = "s"`, `lto = "fat"` | 18.60 MB | **applied** (−26.4%) |
| `opt-level = "z"`, `lto = "fat"` | 17.48 MB | −30.8%, rejected: only 1.1 MB smaller than `"s"` but disables loop vectorization/unrolling |

`panic = "abort"` and `strip = true` are enabled; `codegen-units = 1`.
Video decoding runs in libmpv and is unaffected by these settings.

---

## 7. YouTube Integration

Use YouTube Data API v3.

### Required Features

- Search videos.
- Explore popular videos.
- Retrieve video metadata.
- Retrieve channel metadata.
- Pagination.
- API error handling.
- Quota-aware requests.

### API Security

- Never commit API keys.
- Support user-provided credentials where appropriate.
- Do not treat desktop-embedded credentials as secrets.
- Respect YouTube API quotas.
- Follow API data caching and retention policies.

### Compliance

- Use official YouTube playback.
- Respect embedded-player requirements.
- Preserve required advertisements and branding.
- Do not extract unauthorized direct streams.
- Do not bypass DRM.
- Do not implement unauthorized downloading.
- Follow YouTube API Services Terms and Developer Policies.

---

## 8. Playback Architecture

Implement separate playback adapters.

### YouTube Playback

Use official embedded player.

macOS:
- WKWebView.

Windows:
- WebView2.

Requirements:
- Lazy initialization.
- Single reusable player.
- Correct origin and HTTP Referer handling.
- Supported player API integration.
- Proper lifecycle management.
- Hardware acceleration where available.
- Fullscreen support.

IMPORTANT:

Prototype Slint + native WebView integration before building
the complete playback interface.

Verify:
- Native window embedding.
- Focus handling.
- Window resizing.
- Fullscreen transitions.
- Input events.
- Player cleanup.
- Cross-platform compatibility.

Do not assume identical integration behavior on macOS and Windows.

### Native Playback

Use libmpv only for:
- Local video files.
- Licensed direct streams.
- Sources authorized for native playback.

Hardware decoding:
- macOS: VideoToolbox.
- Windows: D3D11VA.

Requirements:
- Hardware decoding when available.
- Software fallback.
- Proper resource cleanup.
- Playback error handling.
- 1080p/4K support where hardware and codecs permit.

---

## 9. Local Storage

Use SQLite.

### Store

- Watch history.
- Favorites.
- Settings.
- Playback preferences.

### Requirements

- Minimal schema.
- Indexed queries.
- Prepared statements.
- Background database operations.
- No unnecessary polling.
- User-controlled data deletion.
- No unnecessary personal information.

---

## 10. Cross-Platform Engineering

### macOS

Support:
- Apple Silicon.
- Intel where practical.
- WKWebView.
- VideoToolbox.
- Native application bundle.

### Windows

Support:
- Windows 10/11.
- x64.
- ARM64 where supported.
- WebView2.
- D3D11VA.
- Native installer.

### Shared Code

Keep platform-independent:
- Application state.
- YouTube API.
- Search/Explore.
- Storage.
- UI components.
- Playback abstractions.

Use conditional compilation for platform-specific integrations.

---

## 11. Security

Requirements:

- Validate user input.
- Validate video IDs and URLs.
- Restrict WebView navigation.
- Prevent arbitrary local file access from web content.
- Avoid exposing native APIs to untrusted webpages.
- Never log credentials.
- Keep dependencies updated.
- Audit dependencies.
- Handle network errors safely.

---

## 12. Open-Source Requirements

Prepare for public GitHub distribution.

Required:
- README.md
- LICENSE
- CONTRIBUTING.md
- SECURITY.md
- GitHub Actions CI/CD
- Release documentation
- Issue templates

Audit third-party licensing:
- Slint.
- libmpv.
- FFmpeg.
- WebView integration libraries.

Choose a compatible project license.

Do not assume third-party components permit unrestricted redistribution.

---

## 13. CI/CD

Use GitHub Actions.

### Continuous Integration

Run:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release
```

Build on:
- macOS.
- Windows.

### Release

Generate:
- macOS application bundle.
- macOS DMG.
- Windows executable.
- Windows installer.

Include:
- Version.
- Checksums.
- Release notes.

Support signing and notarization where applicable.

---

## 14. Benchmarking

Benchmark against Chrome/Edge.

Use identical:
- Hardware.
- Video.
- Resolution.
- Codec where possible.
- Playback duration.
- Network conditions.

Measure:
- Cold startup.
- Idle RAM.
- Search RAM.
- Playback RAM.
- Process-tree memory.
- CPU usage.
- GPU usage.
- Dropped frames.
- Buffering.
- Resource cleanup.

Test:
- Idle.
- Search/Explore.
- 1080p playback.
- 4K playback.
- Repeated video switching.
- Long playback sessions.

Record baseline and optimized results.

Never claim performance improvements without measurements.

---

## 15. Implementation Roadmap

### Phase 1 - Foundation

- Initialize Rust workspace.
- Configure Slint.
- Implement native window.
- Implement navigation.
- Configure logging.
- Configure CI.

Acceptance:
- Builds on macOS and Windows.
- Native UI works.
- No WebView initialized at startup.
- Baseline RAM and startup measurements recorded.

### Phase 2 - Search & Explore

- YouTube API client.
- Search.
- Explore.
- Pagination.
- Thumbnail loading.
- Bounded cache.

Acceptance:
- Real API integration works.
- Smooth scrolling.
- No unbounded memory growth.

### Phase 3 - YouTube Playback

- WKWebView adapter.
- WebView2 adapter.
- Official embedded player.
- Playback lifecycle.
- Fullscreen.
- Playback error handling.

Acceptance:
- Official YouTube playback works on both platforms.
- Player integration respects YouTube policies.
- 1080p playback tested.
- 4K availability and performance verified.

### Phase 4 - Native Playback

- Integrate libmpv.
- Local video playback.
- Licensed stream playback.
- Hardware decoding.
- Playback controls.

Acceptance:
- Native playback works.
- Resources are released correctly.
- 1080p/4K performance measured.

### Phase 5 - Local Features

- History.
- Favorites.
- Settings.
- Keyboard shortcuts.

Acceptance:
- Data persists.
- Users can clear local data.
- No significant idle memory regression.

### Phase 6 - Performance Optimization

Profile:
- Memory allocations.
- Startup time.
- CPU usage.
- GPU usage.
- Thumbnail decoding.
- WebView lifecycle.
- Video buffering.

Optimize only measured bottlenecks.

### Phase 7 - Public Release

- License audit.
- Security review.
- Cross-platform packaging.
- GitHub Releases.
- Documentation.

---

## 16. AI Agent Instructions

You are a senior Rust desktop engineer responsible for building UltraTube.

### Mandatory Rules

1. Inspect the existing repository before modifying code.
2. Preserve existing working functionality.
3. Follow this specification.
4. Implement incrementally.
5. Prioritize performance and memory efficiency.
6. Prefer simple, maintainable implementations.
7. Avoid overengineering.
8. Avoid unnecessary dependencies.
9. Verify dependency compatibility and licenses.
10. Compile and test after meaningful changes.
11. Fix compiler errors and warnings.
12. Use real integrations rather than mock-only features.
13. Never invent benchmark results.
14. Never bypass YouTube playback restrictions.
15. Keep macOS and Windows compatibility.

### When Integration Is Uncertain

1. Read official documentation.
2. Build a minimal proof of concept.
3. Verify on the target platform.
4. Measure performance.
5. Integrate only after validation.

### Execution Strategy

1. Start with Phase 1.
2. Implement the smallest working version.
3. Compile and test.
4. Record performance baseline.
5. Continue to the next phase.
6. Fix regressions before adding features.

Do not stop at planning or scaffolding.

Implement functional code and verify results.

If a platform cannot be tested in the current environment:
- Do not claim it works.
- Keep CI configured for that platform.
- Document the unverified behavior.
- Continue with independently testable work.

---

## 17. Definition of Done

UltraTube is complete when:

- [ ] macOS build works.
- [ ] Windows build works.
- [ ] Search works.
- [ ] Explore works.
- [ ] Official YouTube playback works.
- [ ] Local playback works through libmpv.
- [ ] 1080p playback is stable.
- [ ] 4K playback works on supported hardware.
- [ ] History persists.
- [ ] Favorites persist.
- [ ] Memory usage remains bounded.
- [ ] No unnecessary background processes.
- [ ] CI passes.
- [ ] Security review completed.
- [ ] License review completed.
- [ ] Performance benchmarks documented.
- [ ] GitHub release artifacts generated.

## Final Objective

Build the fastest and lightest practical open-source
YouTube desktop client for macOS and Windows.

Prioritize:

PERFORMANCE > MEMORY EFFICIENCY > STABILITY >
SIMPLICITY > FEATURES

Maintain security, legal compliance, and cross-platform
compatibility as mandatory constraints.

Start implementing Phase 1 immediately.