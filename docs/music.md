# UltraTube - Music Mode & Complete Performance Optimization

> **Status (2026-12):** Music Mode P1 scope **implemented** — Videos/Music
> switch on Home, shared engine with audio-only path (yt-dlp `bestaudio` +
> mpv `vid=no`), bounded in-memory queue (200), Previous/Next, Repeat
> Off/One/All, track-art player view (see ADR-011). Not implemented:
> mini player, shuffle (P2). Performance targets remain unmeasured until a
> benchmark session runs (`docs/benchmarks.md`).

## 1. Project Vision

UltraTube is a lightweight, native, cross-platform
YouTube video and music application.

Core experience:

UltraTube = Search + Explore + Watch + Listen

Technology:

- Rust: Application core
- Slint: Native UI
- libmpv: Native playback engine where supported
- YouTube Data API v3: Search and metadata
- Cargo: Build system
- GitHub Actions: CI/CD

Supported platforms:

- macOS ARM64
- Windows x64
- Linux x64

Primary goals:

1. Minimal RAM usage.
2. Minimal CPU usage.
3. Fast application startup.
4. Smooth video and audio playback.
5. Small distribution packages.
6. Minimal dependencies.
7. Simple, intuitive UI.
8. Reliable cross-platform support.

Core principle:

Profile → Identify Bottleneck → Optimize → Benchmark

Do not optimize without evidence.

---

# PART 1: Minimal Product Features

## 1.1 Core Features

Keep only four core capabilities:

### Search

- Search YouTube content.
- Display title, thumbnail, and channel.
- Support pagination.
- Reuse existing search infrastructure.

### Explore

- Discover available videos.
- Display popular content where supported.
- Reuse Search UI components.
- Avoid unnecessary recommendation engines.

### Watch

- Video playback.
- Play / Pause.
- Seek.
- Volume.
- Fullscreen.
- Quality selection when supported.

### Listen

- Music-focused playback.
- Minimal player interface.
- Audio-only playback when supported and permitted.
- Basic playback controls.
- Minimal in-memory queue.

Do not add unrelated features.

## 1.2 Features to Avoid

Do not introduce:

- Authentication.
- User accounts.
- Cloud synchronization.
- Social features.
- Comments.
- Likes and dislikes.
- Notifications.
- Video downloads.
- Music downloads.
- Offline playback.
- AI recommendations.
- Complex playlists.
- Databases.
- Background services.
- Plugin systems.
- Analytics tracking.
- Unnecessary customization.
- Additional backend services.

Preserve only features required for
the core user experience.

---

# PART 2: Music Mode Design

## 2.1 Playback Modes

UltraTube supports two playback modes:

### Video Mode

Purpose:

Watch YouTube videos.

Features:

- Video rendering.
- Playback controls.
- Fullscreen.
- Video quality selection where supported.

### Music Mode

Purpose:

Listen to music with minimal UI overhead.

Features:

- Music search.
- Track information.
- Play / Pause.
- Next / Previous.
- Seek.
- Volume.
- Repeat.
- Minimal in-memory queue.

Optional:

- Shuffle.

Avoid:

- Equalizer.
- Lyrics.
- Audio visualization.
- Music downloads.
- Offline caching.
- Cloud playlists.

## 2.2 Music Mode Feasibility

IMPORTANT:

YouTube Data API v3 provides metadata,
not direct video or audio stream URLs.

Before implementing Music Mode:

1. Verify the existing playback source.
2. Verify applicable YouTube API requirements.
3. Verify whether audio-only playback is permitted.
4. Verify background playback restrictions.
5. Verify native playback integration feasibility.
6. Verify distribution and licensing requirements.

Do not assume that disabling video rendering
automatically makes audio-only playback compliant.

Do not implement unauthorized stream extraction,
scraping, or playback restriction bypasses.

If audio-only playback is not supported or permitted,
report the limitation and recommend compliant
alternatives.

Do not compromise product correctness or compliance
solely to preserve the no-WebView requirement.

---

# PART 3: Minimal Native UI

## 3.1 Navigation

Use the smallest practical navigation structure.

Home
├── Videos
└── Music

Player
├── Video Mode
└── Music Mode

Avoid unnecessary screens.

Reuse existing Slint components.

## 3.2 Home Screen

Home contains:

- Search bar.
- Videos / Music switch.
- Search results.
- Explore content.
- Thumbnails.
- Content titles.

Music and Video should share the same
search infrastructure.

## 3.3 Video Player

Required:

- Video surface.
- Play / Pause.
- Seek.
- Volume.
- Fullscreen.
- Back navigation.

Avoid unnecessary controls.

## 3.4 Music Player

Required:

- Track thumbnail.
- Track title.
- Channel / artist metadata.
- Playback progress.
- Play / Pause.
- Previous / Next.
- Volume.
- Repeat.

Avoid:

- Fullscreen music visualization.
- Complex animations.
- Additional rendering engines.

## 3.5 Mini Player

Use one reusable Mini Player component.

Display:

[Thumbnail] Track Title
            Channel

[Previous] [Play/Pause] [Next]

Requirements:

- Compact layout.
- Minimal UI redraws.
- Shared playback state.
- No duplicate playback engine.

---

# PART 4: Playback Architecture

## 4.1 Target Architecture

UltraTube
├── Rust Core
│   ├── Search
│   ├── Explore
│   ├── Networking
│   ├── Playback Controller
│   │   ├── Video Mode
│   │   └── Music Mode
│   └── In-Memory Queue
│
├── Slint Native UI
│   ├── Home
│   ├── Video Player
│   ├── Music Player
│   └── Mini Player
│
├── YouTube Integration
│   └── Data API v3
│
└── Native Playback
    └── libmpv where feasible and permitted

## 4.2 Shared Playback Engine

Requirements:

- One playback controller.
- One active playback session.
- Shared playback state.
- Shared error handling.
- Shared media metadata.
- Shared resource management.

Do not create separate video and music
playback engines.

## 4.3 Playback Lifecycle

Application Startup
    |
    v
Initialize Slint UI
    |
    v
Initialize Lightweight Networking
    |
    v
Display Home

User Selects Content
    |
    v
Initialize Shared Playback Engine
    |
    v
Start Authorized Playback
    |
    v
Update Player UI

User Stops Playback
    |
    v
Stop Decoder
    |
    v
Release Playback Buffers
    |
    v
Release Unused Resources

Requirements:

- Lazy initialization.
- No unnecessary decoder initialization.
- No unnecessary background threads.
- No leaked playback resources.
- Correct cleanup when switching content.

---

# PART 5: Runtime & Memory Optimization

## 5.1 Startup Optimization

Review:

- Application initialization.
- Slint component loading.
- Networking initialization.
- Playback initialization.
- Native library loading.
- Background threads.
- Asset loading.

Requirements:

- Initialize only essential components.
- Defer expensive operations.
- Avoid loading unused assets.
- Avoid initializing playback before needed.
- Avoid unnecessary network requests.

Target:

Cold startup < 1 second.

This is an aspirational target.

## 5.2 Memory Optimization

Review:

- Heap allocations.
- Buffer ownership.
- Image decoding.
- Thumbnail caching.
- Video buffers.
- Audio buffers.
- Temporary objects.
- Background tasks.

Requirements:

- Avoid unnecessary allocations.
- Reuse buffers where beneficial.
- Release unused resources.
- Avoid unnecessary cloning.
- Use bounded caches.
- Prevent memory leaks.

## 5.3 Music Mode Optimization

When audio-only playback is supported:

- Avoid unnecessary video rendering.
- Avoid allocating video textures.
- Avoid decoding unused video frames.
- Minimize UI updates.
- Use reasonable audio buffering.
- Avoid unnecessary background polling.

Preserve any components required by
the authorized playback implementation.

## 5.4 Resource Cleanup

Verify:

- Closing Player releases decoder resources.
- Switching tracks does not leak memory.
- Stopping playback releases unused buffers.
- Background threads terminate correctly.
- Repeated playback does not cause sustained RAM growth.

---

# PART 6: Thumbnail & Slint UI Optimization

## 6.1 Thumbnail Loading

Requirements:

- Lazy-load visible thumbnails.
- Prefetch a small number of upcoming thumbnails.
- Cancel obsolete requests.
- Resize images appropriately.
- Avoid decoding oversized images.
- Use bounded image caching.
- Release unused image resources.

## 6.2 UI Performance

Review:

- Component hierarchy.
- Reactive bindings.
- UI redraw frequency.
- List rendering.
- Scrolling performance.
- Unnecessary animations.
- Image decoding.
- UI thread blocking.

Requirements:

- Target smooth 60 FPS scrolling.
- Keep expensive work off the UI thread.
- Minimize unnecessary redraws.
- Reuse UI components.
- Avoid excessive navigation layers.
- Preserve native rendering.

Do not introduce WebView or additional UI frameworks
unless required by a verified playback constraint.

---

# PART 7: Networking Optimization

Review:

- HTTP client initialization.
- Connection reuse.
- Request timeouts.
- Request cancellation.
- Pagination.
- Concurrent requests.
- Response parsing.
- Error handling.
- API quota management.

Requirements:

- Reuse HTTP connections.
- Avoid duplicate requests.
- Cancel outdated search requests.
- Limit unnecessary concurrency.
- Avoid blocking the UI thread.
- Handle API errors gracefully.
- Respect API rate limits.
- Avoid unnecessary background polling.

Music and Video must share networking infrastructure.

---

# PART 8: Native Playback Optimization

## 8.1 Video Playback

Requirements:

- Preserve hardware acceleration.
- Support smooth 1080p playback.
- Support 4K where supported.
- Minimize dropped frames.
- Preserve audio/video synchronization.
- Avoid excessive buffering.
- Release resources correctly.

## 8.2 Music Playback

Requirements:

- Stable audio playback.
- Minimal playback interruptions.
- Efficient buffer management.
- Minimal UI overhead.
- Shared playback controller.

## 8.3 libmpv Optimization

Review:

- Decoder initialization.
- Hardware acceleration.
- Codec dependencies.
- Native library duplication.
- Playback buffering.
- Thread usage.
- Resource cleanup.

Do not implement a custom video decoder.

Do not remove codecs required by supported content.

---

# PART 9: Build Size Optimization

## 9.1 Rust Dependencies

Review:

- Unused crates.
- Duplicate dependencies.
- Unnecessary default features.
- Heavy transitive dependencies.
- Platform-specific dependencies.
- Unnecessary async runtimes.

Remove dependencies only when safe.

## 9.2 Release Configuration

Evaluate:

- opt-level = "3"
- opt-level = "s"
- opt-level = "z"
- LTO
- codegen-units
- panic strategy
- Symbol stripping

Compare:

- Binary size.
- Startup time.
- Runtime CPU.
- Memory usage.
- Playback performance.

Do not sacrifice runtime performance
solely to reduce binary size.

## 9.3 Native Libraries

Review:

- libmpv.
- FFmpeg dependencies.
- Duplicate native libraries.
- Unused codecs.
- Platform-specific libraries.
- Bundled resources.

Requirements:

- Preserve essential codec compatibility.
- Preserve hardware acceleration.
- Avoid duplicate libraries.
- Bundle required runtime dependencies.
- Respect third-party licenses.

Optimize total distributed package size,
not only the Rust executable.

---

# PART 10: Cross-Platform Optimization

Supported platforms:

- Linux x64.
- macOS ARM64.
- Windows x64.

Review:

- Native dependencies.
- Runtime library loading.
- Startup behavior.
- Memory consumption.
- Hardware acceleration.
- File paths.
- Playback compatibility.
- Packaging.

Distribution:

Linux:
UltraTube-vX.Y.Z-linux-x64.zip

macOS:
UltraTube-vX.Y.Z-macos-arm64.dmg

Windows:
UltraTube-vX.Y.Z-windows-x64.zip

Requirements:

- Preserve native performance.
- Avoid unnecessary platform-specific duplication.
- Validate application startup.
- Validate playback initialization.
- Validate required runtime libraries.

Important:

Linux ZIP is not automatically self-contained.

Verify required shared libraries on clean systems.

---

# PART 11: GitHub Actions Optimization

Maintain two workflows:

- ci.yml
- release.yml

## 11.1 CI

Supported runners:

- Ubuntu 24.04.
- macOS 15 ARM64.
- Windows 2022 x64.

Required checks:

- Formatting.
- Clippy.
- Unit tests.
- Cross-platform compilation validation.

Requirements:

- Run independent jobs in parallel.
- Cache Rust dependencies.
- Cancel outdated CI runs.
- Avoid redundant compilation.
- Avoid unnecessary artifact uploads.
- Do not build optimized release packages
  on every commit.

## 11.2 Release

Trigger:

Git version tags.

Required artifacts:

- Linux ZIP.
- macOS DMG.
- Windows ZIP.
- SHA-256 checksums.

Requirements:

- Build with supported native playback.
- Validate runtime dependencies.
- Validate application packages.
- Avoid duplicate native libraries.
- Publish only after required jobs succeed.
- Generate GitHub Release notes automatically.

## 11.3 CI Performance

Review:

- Workflow duration.
- Compilation time.
- Cache effectiveness.
- Runner initialization.
- Dependency installation.
- Duplicate jobs.
- Artifact sizes.

Recommend measurable improvements only.

---

# PART 12: Performance Benchmarking

## 12.1 Initial Engineering Targets

| Metric | Target |
|--------|--------|
| Cold Startup | < 1 second |
| Idle RAM | < 80 MB |
| Idle CPU | Near 0% |
| UI Scrolling | 60 FPS |
| 1080p Playback | Smooth |
| 4K Playback | Smooth where supported |
| Music Playback | Stable |
| Music Mode RAM | Lower than Video Mode where feasible |
| Music Mode CPU | Lower than Video Mode where feasible |
| Dropped Frames | Minimal |
| Memory Leaks | No sustained growth |
| Binary Size | Smallest practical |
| Package Size | Smallest practical |

These are aspirational engineering targets,
not verified performance results.

## 12.2 Required Measurements

Measure:

1. Cold startup time.
2. Idle RAM.
3. Idle CPU.
4. Search latency.
5. Thumbnail memory usage.
6. UI scrolling performance.
7. Video playback RAM.
8. Video playback CPU.
9. Music playback RAM.
10. Music playback CPU.
11. Dropped video frames.
12. Binary size.
13. Distribution package size.

Compare before and after optimization.

Use comparable hardware and test conditions.

Do not fabricate measurements.

---

# PART 13: Optimization Priorities

## P0 - Critical

1. Verify YouTube playback feasibility and compliance.
2. Verify Music Mode audio-only feasibility.
3. Identify memory leaks.
4. Optimize playback resource lifecycle.
5. Validate native dependencies.
6. Verify release packages on clean systems.

## P1 - High Impact

1. Design shared Video/Music playback controller.
2. Implement minimal Music UI.
3. Implement minimal in-memory music queue.
4. Optimize thumbnail loading.
5. Implement bounded image caching where needed.
6. Improve lazy initialization.
7. Optimize networking.
8. Reduce unnecessary native dependencies.

## P2 - Optional

1. Shuffle.
2. Minor UI polish.
3. Additional binary size optimization.
4. Further CI execution optimization.
5. Additional performance automation.

---

# PART 14: Review Instructions

1. Inspect the actual UltraTube repository.
2. Identify the current architecture.
3. Review existing implementation.
4. Review playback integration.
5. Verify Music Mode feasibility.
6. Identify reusable components.
7. Identify measurable performance bottlenecks.
8. Review memory and resource lifecycle.
9. Review native dependencies.
10. Review build size.
11. Review cross-platform compatibility.
12. Review CI/CD efficiency.
13. Recommend the smallest viable implementation.
14. Prioritize recommendations by measurable impact.

For each recommendation provide:

- File or module.
- Current implementation.
- Identified problem.
- Technical evidence.
- Proposed change.
- Expected benefit.
- Potential risks.
- Verification method.
- Priority.

Clearly distinguish:

- VERIFIED.
- INFERRED.
- NOT VERIFIED.

---

# Final Constraints

- REVIEW ONLY.
- DO NOT modify code.
- DO NOT delete files.
- DO NOT install dependencies.
- DO NOT introduce unrelated features.
- DO NOT duplicate playback engines.
- DO NOT introduce unnecessary frameworks.
- DO NOT implement unauthorized stream extraction.
- DO NOT bypass YouTube playback restrictions.
- DO NOT sacrifice playback compatibility.
- DO NOT sacrifice runtime performance for binary size.
- DO NOT invent benchmark results.
- DO NOT over-engineer.

Base all findings on the actual repository.

## Final Deliverables

Provide:

1. Architecture review.
2. Minimal Music Mode design.
3. Shared playback architecture.
4. Runtime performance review.
5. Memory optimization opportunities.
6. Video and music playback optimization.
7. UI and thumbnail optimization.
8. Networking optimization.
9. Build size optimization.
10. Cross-platform compatibility risks.
11. CI/CD optimization opportunities.
12. Prioritized implementation roadmap.

## Final Goal

Build the simplest, fastest, and lightest
practical native UltraTube application.

WATCH:
Minimal native video experience.

LISTEN:
Minimal native music experience.

Both experiences must reuse the same
application core and playback infrastructure.

**One App. Two Modes. Minimal Resources.**

**Profile → Identify Bottleneck → Optimize → Benchmark**