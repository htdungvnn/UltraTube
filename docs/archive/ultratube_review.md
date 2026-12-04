> **ARCHIVED (2026-12):** one-off review prompt, not living documentation. Its findings
> were absorbed into `docs/` and `CONTRIBUTING.md`. Kept verbatim for reference.

# UltraTube: Minimal Features, Build Optimization & GitHub Actions Review

## Mission

Review the **actual repository** and recommend the simplest practical, fastest, lightest **native** UltraTube desktop application for macOS and Windows.

**Core product: Search + Explore + Watch.**

**Mode: REVIEW ONLY.** Do not modify code, delete files, install dependencies, create workflows, trigger builds, or publish releases. Inspect existing configuration and evidence; mark unverified findings **NOT VERIFIED**. If measurements cannot be obtained without executing commands, provide exact suggested commands and a measurement plan instead of inventing results.

### Priorities

1. Correctness and working playback
2. Runtime performance and memory efficiency
3. Startup speed and UI responsiveness
4. Build/package size
5. Security, maintainability, and CI efficiency

Do not trade away playback compatibility or runtime performance for a few MB of binary size.

---

# PART 1: Feature Simplification Review

## 1. Minimal feature scope

**Keep only:**

- **Search:** search videos; show thumbnail, title, basic metadata; incremental loading/pagination.
- **Explore:** show discoverable/popular content where the integration supports it; reuse search-result components. Do not assume personalized recommendations without account data.
- **Watch:** play/pause, seek, volume, fullscreen, back; quality selection only if supported and reliable.

**Only two UI screens:**

1. **Home:** search bar, Explore feed, search results.
2. **Player:** video and essential controls.

Search results should render on Home; do not add a dedicated Search screen.

## 2. Remove or avoid unless technically required

- Login/accounts, subscriptions, comments, likes/dislikes, notifications.
- Downloads, history, playlists, cloud sync, AI recommendations.
- Analytics/tracking, theme customization, plugins.
- Embedded browser/WebView, backend services, database, background services.
- Excess navigation, UI animations, abstraction layers, duplicate modules.

**Review before removal:** classify each existing feature/module as **KEEP / SIMPLIFY / REMOVE / REQUIRED DEPENDENCY**. Trace references and test impact. Never remove components needed for search, discovery, playback, accessibility, platform integration, licensing, or safety.

## 3. Target architecture (conceptual, not assumed existing)

```text
UltraTube
├── Rust Core
│   ├── Search / Explore
│   └── Playback Controller
├── Slint Native UI
│   ├── Home
│   └── Player
├── YouTube Data API v3 (metadata)
└── Native Playback Integration (validate feasibility)
```

- Prefer small, focused modules and shared UI components.
- Avoid introducing a backend or persistent database unless required.
- No WebView as a product design constraint; explicitly report any feasibility or policy conflict.
- **Critical feasibility gate:** YouTube Data API v3 supplies metadata, **not direct video stream URLs**. Do not assume libmpv can play arbitrary YouTube videos. Verify the actual playback source, API terms, distribution rights, and whether the 100% native/no-WebView constraint is feasible. If not, report the blocker and compliant alternatives; do not propose unsupported scraping or stream extraction as a settled solution.

## 4. Feature review output

- Current feature inventory and entry points.
- KEEP / SIMPLIFY / REMOVE table with repository paths and rationale.
- Redundant UI, modules, dependencies and complexity.
- Minimal architecture recommendation, risks and migration order.
- Playback feasibility and compliance assessment, clearly separating verified facts from assumptions.

---

# PART 2: Build Size & Runtime Optimization Review

## 1. Release profile review

Inspect Cargo profiles and compare relevant candidates; **do not apply automatically**:

```toml
[profile.release]
opt-level = "z"
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
```

Compare `opt-level = "3"`, `"s"`, and `"z"` on equivalent builds. Assess binary size, startup, CPU, memory and playback. `panic = "abort"` changes unwinding behavior; validate compatibility. Account for longer link times with fat LTO.

## 2. Dependency and native library review

- Inspect direct/transitive Cargo dependencies, default features, duplicate crates, HTTP clients, serialization libraries, async runtimes and platform-specific dependencies.
- Inspect Slint backend/rendering features and unused assets.
- Inventory libmpv, FFmpeg and other shipped native libraries, codec support, decoder duplication and linking/packaging strategy.
- Avoid removing codecs or hardware acceleration needed for real supported content.
- Prefer evidence-based pruning over replacing stable libraries speculatively.

## 3. UI and runtime review

- Lazy-load thumbnails; use bounded image cache and release offscreen resources.
- Inspect scrolling, reactive bindings, redraws, allocations, background threads, network calls and buffering.
- Preserve hardware-accelerated decoding where available, A/V sync and essential format support.
- Review cleanup when navigating away from playback.
- Profile idle and playback scenarios separately on macOS and Windows.

## 4. Distribution size review

For each supported target (macOS ARM64, Windows x64; macOS x86_64 only if supported), report:

- Main executable size.
- Bundled native libraries and assets.
- Total installed application/bundle size.
- Compressed package/installer size.
- Debug symbols, duplicate files and unnecessary development artifacts.

Optimize the **distributed application**, not just the Rust executable.

## 5. Measurement plan

Suggested initial engineering goals, **not verified guarantees**:

| Metric | Aspirational target |
|---|---|
| Cold startup | < 1 second |
| Idle RAM | < 80 MB |
| Idle CPU | Near 0% |
| UI scrolling | 60 FPS |
| 1080p playback | Smooth |
| 4K playback | Smooth where supported |
| Dropped frames | Minimal |
| Binary and package size | Smallest practical without regressions |

Record baseline and proposed post-change comparisons for: executable/package size, startup, idle RAM/CPU, search latency, playback RAM/CPU, dropped frames, cache usage and test hardware. Never claim performance improvements without comparable measurements.

## 6. Optimization review output

- Dependency, assets and native-library inventory with sizes if available.
- Release-profile comparison plan.
- Suspected bottlenecks, evidence, impact estimate and risk.
- Ranked opportunities: high-impact, low-risk first.
- Exact reproducible benchmark commands if execution is out of scope.

---

# PART 3: GitHub Actions CI/CD Review

## 1. Minimal workflow design

Prefer **two workflows only**, unless repository evidence justifies more:

### `.github/workflows/ci.yml`

Triggers: pull requests to `main`, pushes to `main`, manual dispatch.

Checks:
- `cargo fmt --check`.
- `cargo clippy` with appropriate targets/features and warnings as errors.
- `cargo test` with applicable features/platform constraints.
- Slint compilation validation.
- Lightweight compile check and size report where meaningful.

Do not run full release packaging on every PR. Avoid redundant build steps and duplicated push/PR work. Use concurrency cancellation for superseded CI runs. Ensure required branch protection checks remain consistently reported if using path filters.

### `.github/workflows/release.yml`

Triggers: version tags (`v*`) and optional manual dispatch.

Steps:
1. Validate tag/version and required checks.
2. Build native macOS ARM64 and Windows x64 packages (macOS x86_64 only if supported).
3. Include required playback libraries, licenses and notices.
4. Validate architecture, package contents and executable launch where feasible.
5. Measure package sizes and generate SHA-256 checksums.
6. Upload release assets and publish GitHub Release **only after successful validation**.

Review code signing/notarization needs for macOS and signing strategy for Windows; distinguish optional signing from platform distribution requirements. Do not silently publish unverified artifacts.

## 2. Runner strategy

- Default to GitHub-hosted runners for predictable PR CI.
- Use OS-native runners for platform packaging and smoke tests.
- Treat self-hosted runners as optional, explicitly labeled and trusted.
- Do not run untrusted fork PR code on privileged self-hosted runners.
- **No automatic GitHub-hosted fallback** from unavailable self-hosted runners; fallback needs explicit routing/availability logic. Prefer hosted runners over complex fallback machinery unless necessary.
- Review runner minutes/cost and queue delays before adding a matrix.

## 3. Caching and execution efficiency

- Cache Cargo registry/git dependencies with target-aware keys.
- Cache compiled outputs only if cache size and hit rate justify it.
- Avoid caching huge release artifacts and unnecessary `target/` trees.
- Prefer incremental compile/checks in CI; review release incremental settings separately.
- Parallelize independent work without multiplying identical compilations.
- Cancel obsolete runs and avoid unnecessary uploads.

## 4. Size and performance regression monitoring

- Track executable, native library, bundle and compressed artifact sizes by OS/architecture/profile.
- Compare only equivalent builds and report absolute/percentage changes in job summaries.
- Make size thresholds configurable; flag meaningful regressions without failing on noise.
- Use controlled hardware for runtime benchmarks; hosted-runner timing is not a reliable strict performance baseline.
- Run cheap deterministic checks on PRs; schedule extended startup/RAM/playback benchmarks only when justified or on controlled release hardware.
- Never fabricate benchmark data.

## 5. Security and dependency hygiene

- Review `cargo audit` or equivalent vulnerability checking and Dependabot for Cargo/Actions.
- Use least-privilege `GITHUB_TOKEN`; grant release write permission only where required.
- Pin third-party Actions to immutable commits where practical.
- Do not expose secrets to untrusted PRs or run privileged PR code.
- Review dependency licenses and required notices.
- Avoid duplicate security scanners and excessive permissions.

## 6. Artifacts and release validation

Keep only final packages, checksums and essential release metadata. Avoid debug builds, intermediate objects, duplicate archives and excessive logs. Use short retention for temporary CI artifacts.

Validate:
- Executable and expected native libraries exist.
- Correct target architecture and bundle layout.
- App starts on target OS where feasible.
- Playback engine initializes; actual video playback requires a separate valid end-to-end test.
- Checksums and licenses are present.

## 7. Do not add without demonstrated need

Docker/Kubernetes, container registries, cloud deployments, database migrations, staging environments, nightly builds, elaborate orchestration, paid CI services or duplicate pipelines.

## 8. CI/CD review output

- Existing workflow inventory: triggers, jobs, permissions, runners, caches and artifacts.
- KEEP / SIMPLIFY / REMOVE / ADD ONLY IF NECESSARY.
- Recommended two-workflow design and job dependency graph.
- Runner and fallback decision with trade-offs.
- Build-size tracking and benchmark strategy.
- Security, release reliability and cost concerns.

---

# FINAL REVIEW INSTRUCTIONS

1. Inspect the actual repository and cite relevant paths/configuration in findings.
2. Establish the current feature set, architecture, playback feasibility and CI structure.
3. Identify redundant features, modules, dependencies, assets and workflows.
4. Review native playback legality/technical feasibility before recommending removal of any fallback.
5. Analyze release build, bundled libraries and packaging size.
6. Propose measurements before claiming runtime or size improvements.
7. Prioritize changes by impact, confidence, risk and effort.
8. Distinguish **VERIFIED**, **INFERRED** and **NOT VERIFIED**.
9. Do not execute or implement changes in this review.

## Required final report

### A. Feature Review
- KEEP / SIMPLIFY / REMOVE / BLOCKED, with evidence.

### B. Build & Dependency Review
- Candidate optimizations, measurable hypotheses and trade-offs.

### C. Performance Review
- Available baseline, gaps and benchmark plan.

### D. GitHub Actions Review
- Existing vs proposed workflows, runners, security and release checks.

### E. Priority Plan
- **P0:** Playback feasibility, correctness, security and broken builds.
- **P1:** High-impact simplification, memory/startup, packaging and CI efficiency.
- **P2:** Optional polish and low-impact size reductions.

For every recommendation include: **file/path, evidence, proposed change, expected benefit (estimate if unmeasured), risk, verification method and priority**.

**Hard constraints:** REVIEW ONLY; no edits, deletes, installs, builds, releases or speculative claims. Keep UltraTube focused on **Search + Explore + Watch**, with the smallest practical native app and CI pipeline that remain functional, compliant and maintainable.
