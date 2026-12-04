# UltraTube - Final Architecture, Performance & Release Audit

## Mission

Perform a complete repository audit, fix verified issues,
and optimize UltraTube for production-quality releases.

Project:

UltraTube - Lightweight Native Video & Music Player

Core experience:

Search + Explore + Watch + Listen

Technology:

- Rust: Application core
- Slint: Native UI
- libmpv: Native playback where feasible
- YouTube Data API v3: Search and metadata
- GitHub Actions: CI/CD

Supported platforms:

- macOS ARM64
- Windows x64
- Linux x64

Primary objective:

Build the simplest, fastest, lightest, and most reliable
practical native desktop application.

## Operating Principles

1. Inspect the actual repository before making changes.
2. Preserve existing working functionality.
3. Fix correctness and compatibility before optimizing.
4. Measure performance before and after optimization.
5. Prefer simple solutions over additional abstractions.
6. Reuse existing components and dependencies.
7. Avoid unnecessary features and infrastructure.
8. Never fabricate successful tests or benchmarks.
9. Do not introduce unauthorized playback mechanisms.
10. Keep changes focused, incremental, and verifiable.

Optimization priority:

Correctness > Security > Playback Reliability >
Memory > CPU > Startup > Build Size > CI Speed

---

# PART 1: Product & Architecture Review

## Required Features

Keep:

- Search
- Explore
- Video playback
- Music Mode
- Basic playback controls
- Minimal in-memory music queue
- Lightweight privacy protection

Avoid:

- Authentication unless required
- Cloud synchronization
- Social features
- Comments
- Downloads
- Offline media extraction
- AI recommendations
- Complex playlist management
- Databases without a clear need
- Plugin systems
- Background daemons
- Unnecessary frameworks

## Architecture

Target conceptual structure:

UltraTube
├── Rust Core
│   ├── Search
│   ├── Explore
│   ├── Networking
│   ├── Playback Controller
│   ├── Music Queue
│   └── Privacy Filter
├── Slint UI
│   ├── Home
│   ├── Video Player
│   ├── Music Player
│   └── Mini Player
└── Native Playback Integration

Requirements:

- One shared playback controller.
- One active playback session.
- Shared networking and metadata models.
- Reusable Slint components.
- Minimal module dependencies.
- No duplicated playback engines.
- No unnecessary backend.

Do not restructure working modules without
a clear technical benefit.

---

# PART 2: YouTube Playback Feasibility

## Critical Requirements

Verify:

1. Existing media source acquisition.
2. Playback initialization.
3. Video rendering.
4. Audio output.
5. Playback controls.
6. Hardware acceleration.
7. Cross-platform behavior.
8. Applicable YouTube API requirements.
9. Third-party licensing obligations.

Important:

YouTube Data API v3 provides metadata,
not direct video/audio stream URLs.

Do not assume libmpv can directly play arbitrary
YouTube content.

Do not introduce:

- Unauthorized stream extraction
- DRM circumvention
- Advertisement completion spoofing
- Playback restriction bypasses
- Unsupported scraping mechanisms

If native playback is incompatible with applicable
platform requirements, document the blocker and
recommend compliant alternatives.

Do not hide playback failures behind fallback UI.

---

# PART 3: Music Mode

## Objective

Provide a lightweight music-focused experience.

Required:

- Music search
- Track metadata
- Play / Pause
- Seek
- Volume
- Next / Previous
- Repeat
- Minimal session queue

Optional:

- Shuffle

Avoid:

- Equalizer
- Lyrics
- Audio visualization
- Downloads
- Offline playback
- Cloud playlists
- Separate music playback engine

## Performance

When audio-only playback is supported and permitted:

- Avoid unnecessary video decoding.
- Avoid allocating video textures.
- Minimize UI updates.
- Keep audio buffers bounded.
- Reuse the existing playback controller.

Verify audio-only and background playback permissions
before implementation.

---

# PART 4: Native UI Optimization

## Minimal Navigation

Home
├── Videos
└── Music

Player
├── Video
└── Music

Reuse the same navigation infrastructure.

## Slint Optimization

Review:

- Component hierarchy
- Reactive bindings
- Redraw frequency
- Scrolling
- Image decoding
- UI thread blocking
- Unnecessary animations

Requirements:

- Smooth scrolling.
- Minimal redraws.
- No blocking network operations on UI thread.
- No unnecessary UI frameworks.
- Preserve native rendering.

## Thumbnail Optimization

Implement where justified:

- Lazy loading
- Bounded memory cache
- Request cancellation
- Appropriate image dimensions
- Small prefetch window
- Resource cleanup

Avoid unlimited image caching.

---

# PART 5: Runtime & Memory Optimization

## Startup

Review:

- Rust initialization
- Slint initialization
- Native library loading
- Networking setup
- Playback initialization
- Background tasks

Requirements:

- Initialize only essential components.
- Defer expensive initialization.
- Do not initialize decoders before playback.
- Avoid unnecessary startup network requests.

## Memory

Review:

- Heap allocations
- Unnecessary cloning
- Image buffers
- Audio/video buffers
- Native resource ownership
- Background threads
- Memory leaks

Requirements:

- Release unused resources.
- Bound caches and buffers.
- Avoid unnecessary allocations.
- Prevent resource leaks.
- Keep idle RAM minimal.

## Playback Lifecycle

Verify:

- Opening playback initializes resources correctly.
- Switching media releases obsolete resources.
- Closing Player stops unused decoding.
- Playback errors clean up resources.
- Repeated playback does not cause sustained memory growth.

---

# PART 6: Networking Optimization

Review:

- HTTP client reuse
- Connection pooling
- Request timeouts
- Cancellation
- Pagination
- Concurrent requests
- Response parsing
- Error handling
- API quota usage

Requirements:

- Avoid duplicate requests.
- Cancel obsolete searches.
- Reuse existing HTTP connections.
- Bound concurrency.
- Avoid unnecessary polling.
- Keep network operations off the UI thread.

Do not introduce another networking framework
without demonstrated need.

---

# PART 7: Privacy & Ad Handling

## Privacy Protection

Review existing requests and telemetry.

Requirements:

- No unnecessary analytics.
- No user behavior tracking by default.
- No unnecessary device identifiers.
- No system-wide network interception.
- No local proxy server.
- No browser extension.
- No background filtering daemon.

Where justified:

- Use lightweight domain-based filtering.
- Filter only requests controlled by UltraTube.
- Preserve essential API and media requests.
- Keep rules minimal and memory-bounded.

## Advertisement Handling

Determine which advertisement-related behavior
is controlled by the authorized playback integration.

Do not assume domain filtering can reliably
remove YouTube advertisements.

Do not implement:

- Ad segment manipulation
- Fake playback events
- Ad completion spoofing
- DRM bypass
- Unauthorized stream extraction

Report unsupported ad-blocking scenarios honestly.

Privacy filtering must not break playback.

---

# PART 8: Native Playback Performance

Review:

- libmpv initialization
- Decoder selection
- Hardware acceleration
- Video buffering
- Audio buffering
- Thread usage
- Codec dependencies
- Resource cleanup

Requirements:

- Smooth 1080p playback.
- Smooth 4K where supported.
- Minimal dropped frames.
- Stable audio synchronization.
- Efficient playback memory usage.
- Correct decoder cleanup.

Do not write a custom decoder.

Do not remove required codecs.

Do not sacrifice hardware acceleration
to reduce binary size.

---

# PART 9: Rust Build Optimization

## Dependency Audit

Inspect:

- Direct dependencies
- Transitive dependencies
- Unused crates
- Duplicate crates
- Default features
- Platform-specific dependencies
- Native multimedia libraries

Remove only verified unnecessary dependencies.

## Release Profile

Benchmark:

- opt-level = 3
- opt-level = s
- opt-level = z
- LTO
- codegen-units
- panic strategy
- Symbol stripping

Compare:

- Executable size
- Package size
- Startup time
- CPU usage
- Memory usage
- Playback performance

Select the best practical trade-off.

Do not optimize binary size blindly.

---

# PART 10: Cross-Platform Compatibility

Required platforms:

Linux x64
macOS ARM64
Windows x64

Verify:

- Native library loading
- File paths
- Audio output
- Video rendering
- Hardware acceleration
- Application startup
- Runtime dependencies
- Resource cleanup

Avoid unnecessary platform-specific duplication.

---

# PART 11: GitHub Actions CI

File:

.github/workflows/ci.yml

## Required Platforms

- ubuntu-24.04
- macos-15
- windows-2022

## Required Checks

Linux:

- Rust formatting
- Clippy
- Unit tests
- Native playback feature validation

macOS:

- Compilation validation
- Unit tests

Windows:

- Compilation validation
- Unit tests

Requirements:

- No release builds on every commit.
- No unnecessary binary uploads.
- Run independent OS jobs in parallel.
- Cache Rust dependencies.
- Cancel outdated workflow runs.
- Avoid duplicate compilation where possible.
- Preserve useful cross-platform coverage.

## GitHub Actions Maintenance

Review all third-party Actions.

Specifically:

- Replace deprecated actions/checkout@v4
  with a maintained Node.js 24-compatible version.
- Review other Actions for deprecated runtimes.
- Use supported runner labels.
- Apply least-privilege permissions.
- Pin third-party Actions to immutable commits
  where practical.
- Keep workflows minimal.

Do not suppress warnings without understanding them.

---

# PART 12: GitHub Actions Release

File:

.github/workflows/release.yml

## Trigger

Release only from valid version tags.

Example:

v0.1.0
v0.1.0-rc.1

Validate the tag against the Cargo application version.

## Required Artifacts

macOS ARM64:

UltraTube-vX.Y.Z-macos-arm64.dmg

Windows x64:

UltraTube-vX.Y.Z-windows-x64.zip

Linux x64:

UltraTube-vX.Y.Z-linux-x64.zip

Generate SHA-256 checksums for all artifacts.

## macOS

Requirements:

- Supported ARM64 runner.
- Release build with native playback.
- Bundle required redistributable libraries.
- Verify dynamic library paths.
- Validate app bundle.
- Validate executable architecture.
- Support signing/notarization when configured.
- Do not claim unsigned builds are notarized.

## Windows

Requirements:

- Compatible Rust and native toolchains.
- Build with native playback.
- Bundle required runtime DLLs.
- Verify DLL dependencies.
- Validate executable architecture.
- Do not publish incomplete playback builds.

## Linux

Requirements:

- Build with native playback.
- Verify shared libraries.
- Clearly document external runtime dependencies.
- Do not claim ZIP is fully portable unless verified.
- Validate on a clean supported distribution.

## Publishing

Requirements:

- All required platform jobs must succeed.
- Validate artifact existence and checksums.
- Publish GitHub Release automatically.
- Generate release notes.
- Mark prerelease tags appropriately.
- Never publish partial or invalid releases.

Do not create Git tags or publish releases
without explicit authorization.

---

# PART 13: Performance Targets

These are aspirational targets,
not verified benchmark results.

| Metric | Target |
|--------|--------|
| Cold Startup | < 1 second |
| Idle RAM | < 80 MB |
| Idle CPU | Near 0% |
| UI Scrolling | 60 FPS |
| 1080p Playback | Smooth |
| 4K Playback | Smooth where supported |
| Music Playback | Stable |
| Dropped Frames | Minimal |
| Memory Leaks | No sustained growth |
| Binary Size | Smallest practical |
| Package Size | Smallest practical |
| CI Duration | Minimize without reducing required coverage |

## Required Benchmarks

Measure:

1. Cold startup.
2. Idle RAM.
3. Idle CPU.
4. Search latency.
5. Thumbnail memory.
6. UI scrolling FPS.
7. Video playback RAM.
8. Video playback CPU.
9. Music playback RAM.
10. Music playback CPU.
11. Dropped frames.
12. Executable size.
13. Package size.
14. CI duration.

Use comparable hardware and conditions.

Record baseline and post-change measurements.

Do not fabricate performance improvements.

---

# PART 14: Final Implementation Priorities

## P0 - Critical

1. Fix broken builds and tests.
2. Verify playback feasibility and compliance.
3. Fix native dependency loading.
4. Fix memory/resource leaks.
5. Validate release packages.
6. Fix deprecated GitHub Actions.
7. Prevent incomplete releases.

## P1 - High Impact

1. Optimize startup initialization.
2. Optimize thumbnail loading.
3. Implement bounded caches.
4. Optimize playback lifecycle.
5. Optimize networking.
6. Simplify shared Video/Music architecture.
7. Implement Music Mode where feasible.
8. Reduce unnecessary dependencies.

## P2 - Optional

1. Further binary size optimization.
2. Additional CI speed improvements.
3. Minor UI polish.
4. Optional shuffle.
5. Optional privacy settings.
6. Additional performance automation.

---

# PART 15: Execution Instructions

## Phase 1: Repository Audit

Inspect:

- Cargo.toml
- Cargo.lock
- Rust source files
- Slint UI files
- Native playback integration
- Network implementation
- GitHub Actions workflows
- Packaging scripts
- Existing tests

Produce a concise findings report.

Classify each finding:

- VERIFIED
- INFERRED
- NOT VERIFIED

Do not assume the current implementation
matches the target architecture.

## Phase 2: Fix Critical Issues

Fix verified P0 issues first.

Requirements:

- Minimal code changes.
- No unrelated refactoring.
- Preserve existing functionality.
- Add regression tests where appropriate.
- Validate each fix before proceeding.

## Phase 3: Performance Optimization

Establish baseline measurements.

Optimize only demonstrated bottlenecks.

For every optimization:

1. Record baseline.
2. Implement minimal change.
3. Run relevant tests.
4. Measure the result.
5. Check for regressions.
6. Keep or revert based on evidence.

## Phase 4: Music & Privacy

Review feasibility before implementation.

Implement only technically supported,
compliant, minimal functionality.

Reuse existing architecture.

Do not add unnecessary dependencies.

## Phase 5: CI/CD Validation

Verify:

- Linux CI.
- macOS CI.
- Windows CI.
- Release workflow syntax.
- Native dependency packaging.
- Version validation.
- Artifact checksums.

Do not publish releases automatically
during local validation.

## Phase 6: Final Verification

Run applicable checks:

- cargo fmt
- cargo clippy
- cargo test
- cargo check
- Native playback feature checks
- Platform-specific validations
- Package dependency checks

Run commands only where the environment supports them.

Clearly report checks that could not be executed.

---

# PART 16: Final Deliverables

Provide:

## A. Repository Audit

- Existing architecture.
- Verified issues.
- Unnecessary complexity.
- Compatibility risks.

## B. Implemented Fixes

For each fix:

- File changed.
- Problem.
- Solution.
- Technical justification.
- Risk.

## C. Performance Results

- Before measurements.
- After measurements.
- Improvement percentage.
- Test environment.
- Remaining bottlenecks.

Mark unavailable measurements as NOT VERIFIED.

## D. CI/CD Results

- Workflow changes.
- Deprecated Actions fixed.
- Build/test results.
- Release packaging status.
- Remaining platform-specific blockers.

## E. Remaining Work

Classify:

- P0
- P1
- P2

Do not claim unfinished work is complete.

---

# Final Constraints

- MODIFY CODE: YES.
- Fix verified issues.
- Optimize measurable bottlenecks.
- Preserve existing functionality.
- Do not introduce unrelated features.
- Do not over-engineer.
- Do not duplicate playback engines.
- Do not bypass playback restrictions.
- Do not fabricate test results.
- Do not fabricate performance improvements.
- Do not push commits.
- Do not create Git tags.
- Do not publish releases.
- Do not modify unrelated files.

If a requested feature conflicts with technical
or platform requirements, report the blocker
instead of implementing an unreliable workaround.

## Definition of Done

UltraTube is ready when:

- Core functionality works reliably.
- Supported playback methods are verified.
- Video and Music modes share infrastructure.
- No critical memory leaks remain.
- Native dependencies resolve correctly.
- CI passes on supported platforms.
- Release artifacts are validated.
- No critical security issues remain.
- Performance regressions are addressed.
- Remaining limitations are documented.

Do not mark the project production-ready
without supporting evidence.

## Final Goal

UltraTube = Search + Explore + Watch + Listen

Native.
Lightweight.
Fast.
Reliable.
Cross-platform.
Privacy-conscious.

**One App. Two Modes. Minimal Resources.**

**Audit → Fix → Profile → Optimize → Benchmark → Validate**