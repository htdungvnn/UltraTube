# UltraTube - Competitive Differentiation & Performance Design

**Document:** `docs/competitive_design_v1.0.md`  
**Version:** 1.0  
**Platforms:** macOS, Windows  
**Architecture:** Rust + Slint + libmpv  
**Philosophy:** Performance First, Zero WebView, Native Everything

---

## 1. Product Vision

Build UltraTube as an ultra-lightweight, high-performance, open-source YouTube desktop client.

### Positioning

> Native Video. Minimal Resources. Maximum Performance.

UltraTube must compete through measurable efficiency rather than feature quantity.

### Core Differentiators

1. Ultra-low memory consumption.
2. Hardware-accelerated 4K playback.
3. Near-instant startup.
4. Adaptive Performance Engine.
5. Battery-efficient playback.
6. Zero WebView architecture.
7. Built-in performance diagnostics.
8. Public, reproducible benchmarks.
9. Native macOS and Windows support.

### Engineering Priorities

PERFORMANCE > MEMORY EFFICIENCY > STABILITY > SIMPLICITY > FEATURES

Security, licensing, and platform compatibility remain mandatory constraints.

---

## 2. Competitive Strategy

### Primary Competitors

- Serein: Rust + Slint + libmpv.
- Stream Tube: Rust + GPUI + libmpv.
- yt-rust: Rust + egui + libmpv.
- FreeTube: Electron-based desktop client.
- Chrome / Edge: Browser-based YouTube playback.

### Competitive Advantages

| Differentiator | UltraTube Strategy | Priority |
|---|---|---|
| Memory Efficiency | Strict memory budgets | P0 |
| 4K Efficiency | Hardware decoding + optimized rendering | P0 |
| Startup Performance | Lazy initialization | P0 |
| Native Architecture | Zero WebView | P0 |
| Cross-platform | Shared Rust + Slint | P0 |
| Adaptive Performance | Resource-aware optimization | P1 |
| Battery Saver | Power-efficient playback | P1 |
| Diagnostics | Transparent resource monitoring | P1 |
| Public Benchmarks | Reproducible performance comparisons | P1 |

Do not claim superiority without verified benchmark results.

---

## 3. Architecture

```text
UltraTube
│
├── Rust Core
│   ├── Application State
│   ├── Resource Manager
│   ├── Async Networking
│   └── Event System
│
├── Slint Native UI
│   ├── Search / Explore
│   ├── Virtualized Video Grid
│   ├── Native Video Surface
│   ├── Player Controls
│   └── Performance Dashboard
│
├── YouTube Integration
│   ├── YouTube Data API v3
│   ├── Search / Explore
│   ├── Metadata
│   └── Optional Stream Resolver
│
├── Playback Engine
│   └── libmpv
│       ├── Hardware Decoding
│       ├── Video Rendering
│       ├── Audio Playback
│       └── Playback Statistics
│
├── Adaptive Performance Engine
│   ├── Resource Monitor
│   ├── Memory Budget Controller
│   ├── Cache Controller
│   ├── Network Controller
│   └── Power Mode Controller
│
└── Local Storage
    ├── SQLite
    ├── History
    ├── Favorites
    └── Settings
```

### Architecture Constraints

- No Electron.
- No WebView.
- No Chromium.
- No JavaScript runtime.
- No unnecessary background services.
- No unbounded memory allocations.
- No continuous polling when event-driven alternatives exist.
- One active playback engine.
- Lazy initialization of expensive components.

YouTube stream resolution is non-official and must remain isolated behind an optional adapter.

Do not bypass DRM or assume all YouTube videos are playable.

---

## 4. Performance Targets

### Baseline and Stretch Goals

| Metric | Baseline | Stretch |
|---|---|---|
| Cold Startup | < 1s | < 500ms |
| Warm Startup | < 500ms | < 250ms |
| Idle RAM | < 80MB | < 50MB |
| Search/Explore RAM | < 150MB | < 100MB |
| Idle CPU | < 1% | < 0.5% |
| UI Scrolling | 60 FPS | 120 FPS |
| 1080p Playback | Smooth | Hardware accelerated |
| 4K Playback | Smooth | Hardware accelerated |
| Dropped Frames | < 1% | < 0.1% |
| Background Activity | Minimal | Near zero |

All values are engineering targets requiring validation.

Measure playback memory separately from idle/search memory.

Include subprocess memory and relevant GPU/media buffers in performance analysis.

---

## 5. Ultra-Low Memory Architecture

### Objective

Minimize memory consumption across startup, browsing, playback, and shutdown.

### Requirements

- Lazy initialization.
- Bounded caches.
- Virtualized video lists.
- Lazy thumbnail decoding.
- Minimal background allocations.
- Single active decoder.
- Explicit resource cleanup.
- Avoid unnecessary data cloning.
- Avoid duplicate video buffers.
- Avoid retaining off-screen decoded images.

### Cache Strategy

```text
Memory Cache
├── Visible Thumbnails
├── Nearby Thumbnails
├── Video Metadata
└── Temporary Search Results
```

Cache limits must be configurable and measured.

Do not use unlimited in-memory caches.

### Memory Pressure Handling

When memory pressure increases:

1. Evict off-screen thumbnails.
2. Reduce image prefetch concurrency.
3. Release unused metadata.
4. Reduce nonessential caches.
5. Stop unnecessary background tasks.
6. Preserve active playback stability.

Never reduce video quality solely because RAM usage increases.

---

## 6. Native 4K Playback Optimization

### Objective

Deliver smooth 1080p/4K playback with minimum CPU overhead.

### Playback Pipeline

```text
Video Source
    ↓
Stream Resolver
    ↓
libmpv
    ↓
Hardware Decoder
    ├── macOS: VideoToolbox
    └── Windows: D3D11VA
    ↓
GPU Rendering
    ↓
Native Video Surface
```

### Requirements

- Prefer hardware decoding when supported.
- Avoid GPU-to-CPU frame copies where possible.
- Avoid redundant frame conversion.
- Minimize rendering overhead.
- Reuse playback resources.
- Bound buffering where configurable and safe.
- Release decoder resources on shutdown.
- Support software decoding fallback.

### Codec Strategy

Detect supported hardware capabilities.

Evaluate:

- H.264
- HEVC
- VP9
- AV1

Select compatible playback formats when the source provides alternatives.

Do not assume every codec supports hardware decoding on every device.

### Native Rendering

Validate Slint + libmpv integration.

Test:

- GPU context compatibility.
- Native window embedding.
- Resize behavior.
- Fullscreen transitions.
- Frame synchronization.
- Rendering latency.
- CPU/GPU memory transfers.

Avoid introducing additional rendering layers without measurable benefits.

---

## 7. Adaptive Performance Engine

### Objective

Automatically optimize resource consumption based on device capabilities and runtime conditions.

### Architecture

```text
Adaptive Performance Engine
│
├── Resource Monitor
│   ├── Memory Pressure
│   ├── CPU Utilization
│   ├── GPU Utilization
│   ├── Battery State
│   └── Playback Statistics
│
├── Policy Controller
│   ├── Performance
│   ├── Balanced
│   └── Ultra Eco
│
└── Optimization Controller
    ├── Cache Budget
    ├── Request Concurrency
    ├── Thumbnail Prefetch
    ├── Rendering Activity
    └── Background Tasks
```

### Performance Modes

#### Performance Mode

Prioritize:
- Playback smoothness.
- Maximum supported video quality.
- Responsive navigation.
- Higher thumbnail prefetch budget.

#### Balanced Mode

Prioritize:
- Stable playback.
- Moderate memory consumption.
- Efficient networking.
- Low background activity.

#### Ultra Eco Mode

Prioritize:
- Minimum background CPU.
- Reduced thumbnail prefetch.
- Smaller metadata cache.
- Minimal unnecessary UI rendering.
- Reduced background network activity.

Do not automatically lower playback quality without explicit user consent.

### Adaptive Rules

- Use event-driven resource updates.
- Avoid aggressive continuous monitoring.
- Apply hysteresis to prevent repeated mode switching.
- Change one optimization variable at a time when diagnosing regressions.
- Preserve user-selected quality and playback preferences.

### Implementation Rule

Do not implement complex adaptive behavior before establishing reliable performance baselines.

Start with static resource budgets.

Add adaptive policies only when benchmarks demonstrate benefits.

---

## 8. Battery Saver Mode

### Objective

Reduce power consumption during playback on laptops.

### Requirements

- Prefer hardware video decoding.
- Avoid unnecessary background networking.
- Reduce nonessential UI updates.
- Pause thumbnail downloads during fullscreen playback.
- Minimize CPU wakeups.
- Stop inactive timers.
- Avoid continuous performance polling.

### Battery-Aware Behavior

When battery saver is enabled:

1. Reduce nonessential background work.
2. Minimize thumbnail prefetch.
3. Disable unnecessary animations.
4. Reduce diagnostics sampling frequency.
5. Preserve active video playback quality unless the user changes it.

Do not claim improved battery life without power measurements.

---

## 9. Built-in Performance Diagnostics

### Objective

Make resource consumption transparent to users and developers.

### Diagnostics Metrics

```text
UltraTube Diagnostics

Application
├── RAM Usage
├── CPU Usage
├── GPU Usage (when available)
├── Startup Duration
└── Active Background Tasks

Playback
├── Resolution
├── Codec
├── Hardware Decoder Status
├── Video FPS
├── Dropped Frames
├── Buffering Events
└── Playback Latency
```

### Requirements

- Diagnostics disabled by default.
- Enable on demand.
- Use low-frequency sampling.
- Avoid introducing measurable playback overhead.
- Do not retain unlimited historical samples.
- Clearly label unavailable metrics.

### Developer Mode

Support:

- Performance overlay.
- Playback statistics.
- Memory diagnostics.
- Structured debug logs.
- Benchmark export.

Do not display estimated metrics as measured values.

---

## 10. Public Benchmark System

### Objective

Establish UltraTube's competitive advantage using reproducible measurements.

### Benchmark Competitors

- Google Chrome.
- Microsoft Edge.
- FreeTube.
- Serein.
- Stream Tube.
- UltraTube.

### Benchmark Scenarios

1. Cold startup.
2. Idle application.
3. Search results with fixed result count.
4. Continuous scrolling.
5. 1080p playback.
6. 4K playback.
7. Repeated video switching.
8. 30-minute playback.
9. Background idle.
10. Application shutdown.

### Measurement Requirements

Use identical:

- Hardware.
- Operating system.
- Video source.
- Resolution.
- Codec where possible.
- Playback duration.
- Network conditions.

Record:

- Median startup latency.
- Peak RAM.
- Steady-state RAM.
- CPU utilization.
- GPU utilization.
- Dropped frames.
- Buffering events.
- Power consumption where measurable.

Include child processes when comparing total application resource usage.

### Benchmark Output

```text
benchmarks/
├── macos/
│   ├── startup.json
│   ├── idle.json
│   ├── 1080p.json
│   └── 4k.json
│
├── windows/
│   ├── startup.json
│   ├── idle.json
│   ├── 1080p.json
│   └── 4k.json
│
└── methodology.md
```

Publish actual benchmark results only.

Do not fabricate measurements.

---

## 11. Minimalist Product Experience

### Product Principles

- Fast access to videos.
- Minimal navigation.
- No unnecessary UI complexity.
- No account requirement.
- No distracting animations.
- No background autoplay.

### Primary Screens

1. Explore
2. Search
3. Player
4. History
5. Favorites
6. Settings

### Features Excluded from v1.0

- Account synchronization.
- Comments.
- AI recommendations.
- Cloud synchronization.
- Plugin marketplace.
- Multi-account support.
- Built-in video downloading.
- Unnecessary social features.

Prioritize playback quality and efficiency over feature count.

---

## 12. Cross-Platform Strategy

### v1.0

- macOS Apple Silicon.
- macOS Intel.
- Windows x64.

### Future Platforms

- Windows ARM64.
- Linux.
- Android.
- iOS.

### Platform-Specific Playback

| Platform | Playback |
|---|---|
| macOS | libmpv + VideoToolbox |
| Windows | libmpv + D3D11VA |
| Linux | libmpv + supported hardware decoding |
| Android | Native Media3 integration |
| iOS | Native AVPlayer integration |

Future mobile support requires separate playback adapters and validation.

Do not assume desktop playback code can be reused unchanged on mobile.

---

## 13. Implementation Roadmap

### Phase 0 - Native Playback Validation

Priority: P0

Tasks:
- Build minimal Rust + Slint application.
- Integrate libmpv.
- Render local 1080p/4K video.
- Enable hardware decoding.
- Validate macOS and Windows.
- Measure RAM and CPU.

Acceptance:
- Native playback works.
- No WebView.
- No unnecessary frame copies where technically feasible.
- Hardware decode status verified.
- Baseline measurements documented.

### Phase 1 - Core Application

Priority: P0

Tasks:
- Application state.
- Native navigation.
- Search UI.
- Explore UI.
- Playback controls.
- Resource lifecycle.

Acceptance:
- Native UI functional.
- Startup benchmark recorded.
- Idle memory measured.

### Phase 2 - YouTube Discovery

Priority: P0

Tasks:
- Search.
- Explore.
- Metadata.
- Pagination.
- Thumbnail loading.
- Bounded caching.

Acceptance:
- Real discovery data.
- Smooth scrolling.
- Controlled memory consumption.

### Phase 3 - YouTube Playback Integration

Priority: P0

Tasks:
- Implement optional non-official stream resolver.
- Integrate with libmpv.
- Handle expiring URLs.
- Implement cancellation.
- Handle unavailable videos.

Acceptance:
- Supported videos play.
- Resolver failures handled safely.
- No DRM circumvention.
- No WebView.

### Phase 4 - Local Features

Priority: P1

Tasks:
- SQLite history.
- Favorites.
- Settings.
- Keyboard shortcuts.

Acceptance:
- Persistent local data.
- Minimal background activity.

### Phase 5 - Performance Optimization

Priority: P0

Tasks:
- Profile memory.
- Profile CPU.
- Profile GPU.
- Optimize rendering.
- Optimize thumbnail caching.
- Optimize startup.
- Benchmark against browsers and native competitors.

Acceptance:
- Improvements supported by measurements.
- No stability regressions.

### Phase 6 - Adaptive Performance

Priority: P1

Tasks:
- Performance modes.
- Memory budget controller.
- Battery Saver.
- Resource-aware cache policies.

Acceptance:
- Measurable improvements.
- No playback quality regressions.
- No excessive monitoring overhead.

### Phase 7 - Diagnostics & Release

Priority: P1

Tasks:
- Diagnostics dashboard.
- Benchmark export.
- Security audit.
- License review.
- Cross-platform packaging.
- GitHub Releases.

Acceptance:
- Reproducible builds.
- Public benchmark methodology.
- Documented limitations.
- Stable release artifacts.

---

## 14. AI Coding Agent Instructions

You are the lead Rust systems and desktop performance engineer responsible for UltraTube.

### Mandatory Rules

1. Read `docs/implement_v1.0.md` before implementation.
2. Follow this competitive design specification.
3. Preserve existing functionality.
4. Maintain Zero WebView architecture.
5. Prioritize measurable performance improvements.
6. Avoid unnecessary dependencies.
7. Avoid unnecessary abstractions.
8. Use native hardware acceleration where available.
9. Keep memory allocations bounded.
10. Avoid blocking the UI thread.
11. Avoid unnecessary background work.
12. Validate macOS and Windows compatibility.
13. Benchmark before and after optimization.
14. Never fabricate performance results.
15. Never bypass DRM or misrepresent YouTube compatibility.

### Implementation Strategy

- Begin with Phase 0.
- Validate native playback first.
- Establish performance baselines.
- Implement features incrementally.
- Profile actual bottlenecks.
- Optimize only when supported by evidence.
- Fix performance regressions before adding complexity.

### Reporting Requirements

After each phase, report:

- Implemented features.
- Modified files.
- Build status.
- Test results.
- RAM measurements.
- CPU measurements.
- Known limitations.
- Remaining performance bottlenecks.
- Next implementation phase.

Do not claim success without validation.

---

## 15. Definition of Done

- [ ] Zero WebView architecture.
- [ ] Native Rust + Slint UI.
- [ ] libmpv playback functional.
- [ ] Hardware decoding verified.
- [ ] Search and Explore functional.
- [ ] History and Favorites functional.
- [ ] macOS build verified.
- [ ] Windows build verified.
- [ ] Startup performance benchmarked.
- [ ] Idle memory benchmarked.
- [ ] 1080p playback benchmarked.
- [ ] 4K playback benchmarked.
- [ ] Memory usage remains bounded.
- [ ] No unnecessary background processes.
- [ ] Adaptive Performance Engine validated.
- [ ] Battery Saver validated.
- [ ] Diagnostics implemented.
- [ ] Public benchmark methodology documented.
- [ ] Security and license reviews completed.
- [ ] GitHub release artifacts prepared.

---

## 16. Final Product Goal

UltraTube must deliver a minimal, native, resource-efficient video experience.

### Competitive Positioning

**UltraTube: Native Video. Minimal Resources. Maximum Performance.**

### Success Criteria

UltraTube should aim to demonstrate:

1. Lower RAM consumption than browser-based alternatives.
2. Lower CPU overhead where hardware acceleration permits.
3. Faster startup than heavyweight desktop clients.
4. Smooth 1080p/4K playback.
5. Minimal background resource consumption.
6. Stable cross-platform behavior.
7. Transparent, reproducible performance benchmarks.

All competitive claims require measured evidence.

### Final Engineering Principle

**Do not optimize for the number of features. Optimize for the amount of computing resources required to deliver an excellent video experience.**