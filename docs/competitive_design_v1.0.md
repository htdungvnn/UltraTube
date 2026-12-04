# UltraTube — Competitive Differentiation & Performance Design

**Document:** `docs/competitive_design_v1.0.md` · Version 1.0
**Base spec:** `docs/implement_v1.0.md` (constraints, phases, DoD) · Read that first.
**Status (2026-12):** performance-mode budgets and the diagnostics UI are **implemented** (Performance/Balanced/Ultra Eco with per-mode cache caps and thumbnail concurrency in `crates/core/src/config.rs`, opt-in RSS diagnostics per ADR-008). Benchmark results on target hardware are still pending (`docs/benchmarks.md`, `benches/` stay empty until measured). Everything below is the design those features follow.

**Philosophy:** Performance First, Zero WebView, Native Everything.
**Priority order:** PERFORMANCE > MEMORY EFFICIENCY > STABILITY > SIMPLICITY > FEATURES (security, licensing, platform compatibility are constraints, not trade-offs).

---

## 1. Product vision

Ultra-lightweight, high-performance, open-source YouTube desktop client that competes on **measurable efficiency**, not feature count.

**Differentiators:** ultra-low memory · hardware-accelerated 4K · near-instant startup · zero-WebView architecture · built-in diagnostics · public reproducible benchmarks · native macOS/Windows.

**Competitors:** Chrome/Edge (browser playback), FreeTube (Electron), Serein (Rust+Slint+libmpv), Stream Tube (Rust+GPUI+libmpv), yt-rust (Rust+egui+libmpv). No superiority claim without verified benchmark results.

---

## 2. Architecture & constraints

Same architecture as the base spec (`implement_v1.0.md` §3): Slint UI → Rust controller → discovery (metadata only) → resolver interface → libmpv → SQLite.

**Hard constraints (restated because they gate every feature here):** no Electron/WebView/Chromium/JS runtime · no background services or unbounded allocations · event-driven over polling · one active playback engine · lazy init · stream resolution stays behind the optional adapter · no DRM bypass, no assumption every video is playable.

**Adaptive Performance Engine** (resource monitor + policy + optimization controllers) is a *design target only* — see §7 implementation rule.

---

## 3. Performance targets

All values are engineering targets requiring validation; measure per OS and hardware class; measure playback memory separately from idle/search; include subprocess and GPU/media buffers.

| Metric | Baseline | Stretch |
|---|---|---|
| Cold startup | < 1 s | < 500 ms |
| Warm startup | < 500 ms | < 250 ms |
| Idle RAM | < 80 MB | < 50 MB |
| Search/Explore RAM | < 150 MB | < 100 MB |
| Idle CPU | < 1% | < 0.5% |
| UI scrolling | 60 FPS | 120 FPS |
| 1080p / 4K playback | Smooth | Hardware accelerated |
| Dropped frames | < 1% | < 0.1% |
| Background activity | Minimal | Near zero |

Methodology, scenarios (S1–S10), and result files: `benches/methodology.md` and `docs/benchmarks.md`.

---

## 4. Ultra-low memory architecture

**Objective:** minimize memory across startup, browsing, playback, shutdown.

**Requirements:** lazy init · bounded caches · virtualized lists · lazy thumbnail decode · single active decoder · explicit cleanup · no needless cloning/duplicate buffers · no retaining off-screen decoded images.

**Cache strategy:** memory cache holds visible + nearby thumbnails, video metadata, temporary search results — limits configurable and measured; never unbounded.

**Memory-pressure response, in order:** evict off-screen thumbnails → reduce prefetch concurrency → release unused metadata → shrink nonessential caches → stop background tasks → **always preserve active playback stability.** Never lower video quality just because RAM rises.

---

## 5. Native 4K playback

**Pipeline:** source → resolver → libmpv → hardware decoder (macOS VideoToolbox / Windows D3D11VA) → GPU render → native surface.

**Requirements:** prefer hardware decode, keep software fallback · avoid GPU↔CPU copies and redundant conversion · reuse playback resources · bound buffering where safe · release decoder resources on shutdown.

**Codec strategy:** detect hardware capability per codec (H.264, HEVC, VP9, AV1); select formats the source offers that the device accelerates; never assume a codec is hardware-decodable everywhere.

**Native rendering validation (highest risk):** prove Slint + libmpv coexistence — GPU context, window embedding, resize, fullscreen, frame sync, latency, memory transfers — before building on it. No extra rendering layers without measured benefit.

---

## 6. Performance modes (static budgets first)

Three user-facing modes mapping to **static resource budgets**:

| Mode | Prioritizes |
|---|---|
| **Performance** | Playback smoothness, max quality, responsive nav, higher thumbnail prefetch |
| **Balanced** | Stable playback, moderate memory, efficient networking, low background activity |
| **Ultra Eco** | Minimum background CPU, reduced prefetch and metadata cache, minimal UI rendering and network |

**Never** lower playback quality automatically without explicit user consent.

**Implementation rule (binding):** do not build adaptive behavior before reliable baselines exist. Ship static budgets (per-mode prefetch concurrency + cache caps, applied live); add the Adaptive Performance Engine (monitoring, hysteresis, one-variable-at-a-time changes) only when benchmark sessions demonstrate benefits. Adaptive rules: event-driven updates, no aggressive continuous monitoring, hysteresis against mode flapping, preserve user quality preferences.

---

## 7. Battery saver

Reduce power during laptop playback: prefer hardware decode · avoid background networking and CPU wakeups · pause thumbnail downloads in fullscreen playback · stop inactive timers · reduce nonessential UI updates, animations, and diagnostics sampling · keep playback quality unless the user changes it.

**No battery-life claims without power measurements.**

---

## 8. Built-in performance diagnostics

**Metrics:** app (RAM, CPU, GPU when available, startup duration, active background tasks) · playback (resolution, codec, decoder status, FPS, dropped frames, buffering events, latency).

**Rules:** disabled by default, enabled on demand · low-frequency sampling, no measurable playback overhead · no unlimited history of samples · unavailable metrics labeled "unavailable", **never estimated values displayed as measured**.

**Developer mode:** performance overlay, playback statistics, memory diagnostics, structured debug logs, benchmark export.

---

## 9. Public benchmark system

**Goal:** reproducible comparisons against Chrome, Edge, FreeTube, Serein, Stream Tube.

**Scenarios (S1–S10):** cold startup · idle · search (fixed count) · continuous scrolling · 1080p · 4K · 20 video switches · 30-minute playback · background idle · shutdown cleanup. Full definitions: `benches/methodology.md`.

**Controls:** identical hardware, OS, video, resolution, codec (where possible), duration, network. Record median startup latency, peak/steady RAM, CPU/GPU utilization, dropped frames, buffering, power where measurable. Include child processes.

**Output:** `benches/<platform>/*.json` + `benches/methodology.md`. Publish actual results only — never fabricate measurements.

---

## 10. Minimalist product experience

**Principles:** fast access, minimal navigation, no accounts, no distracting animations, no background autoplay.

**Screens:** Explore · Search · Player · History · Favorites · Settings.

**Excluded from v1.0:** account/cloud sync, comments, AI recommendations, plugins, multi-account, downloads, social features. Playback quality and efficiency beat feature count.

**Cross-platform:** v1.0 = macOS (Apple Silicon + Intel), Windows x64. Future (separate adapters + validation, desktop code not reused unchanged): Windows ARM64, Linux (libmpv + supported hwdec), Android (Media3), iOS (AVPlayer).

---

## 11. Additional agent rules

Beyond the base rules in `implement_v1.0.md` §12:

1. Follow this spec's static-budgets-first rule; no Adaptive Engine ahead of baselines.
2. Benchmark before/after every optimization; never fabricate results.
3. Use native hardware acceleration where available; keep allocations bounded.
4. Report per phase: features, files, build/test status, RAM/CPU measurements, limitations, remaining bottlenecks, next gate. No success claims without validation.
