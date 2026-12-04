# UltraTube - Autonomous Engineering Goals

> **Purpose:** This is the single source of truth for coding agents working on UltraTube. Inspect the actual repository, identify gaps, make focused improvements, measure outcomes, and report evidence. Never treat a target as an achieved result.

## 1. Product North Star

**UltraTube = Search + Explore + Watch + Listen.**

Build a **minimal, fast, reliable, privacy-conscious native YouTube desktop client**.

- **Platforms:** macOS ARM64, Windows x64, Linux x64.
- **Core:** Rust; **UI:** Slint; **playback:** existing native integration/libmpv where feasible and authorized.
- **Look:** dark mode default, English (en-US) default, Midnight Navy `#101820`, Turquoise `#2DE2C5`, white text; follow existing UltraTube logo.
- **Guest-first:** search and public browsing without login where supported. Optional Google OAuth for subscriptions and playlists; no proprietary account backend.
- **No WebView** is a design preference, not a justification for breaking playback, security, or platform rules.
- **Scope exclusions:** Facebook, TikTok, social feeds, downloads, offline media extraction, AI recommendations, cloud sync, unnecessary services and plugins.

## 2. Engineering Priorities

In descending order:

1. **Correctness, authorized playback, security and user trust.**
2. **Reliable core workflows and cross-platform compatibility.**
3. **Low idle/playback RAM and CPU, responsive UI, fast startup.**
4. **Simple architecture, maintainability and accessibility.**
5. **Small distributed packages and efficient CI.**

Do not trade away correctness or supported codecs to reduce size. Do not optimize without a baseline or a specific proven bottleneck.

## 3. Measurable Targets

These are **aspirational targets**, not existing measurements. Record machine, OS, architecture, build profile, renderer, video source, resolution, and test method for every result.

| Area | Goal | How to verify |
|---|---|---|
| Startup | Cold launch to usable Home **< 1 s** where feasible | Repeated cold launches, median and p95 |
| Idle RAM | **< 80 MB** where feasible | Stable idle after startup, OS process memory metric specified |
| Idle CPU | **Near 0%** | 60-second idle sample, no active playback |
| Browsing RAM | **< 150 MB** where feasible | Representative feed, bounded thumbnail cache |
| UI | Smooth **60 FPS** on target display | Scroll/frame timing, no blocking network on UI thread |
| 1080p video | Smooth, correct A/V sync | Frame drops, CPU/GPU, seek and fullscreen |
| 4K video | Smooth on capable hardware | Hardware decode and dropped-frame measurements |
| Music | Stable audio, no unnecessary video work where permitted | Long-play and track-switch tests |
| Memory lifecycle | No sustained growth over repeated open/close | 20 playback cycles; inspect retained resources |
| CI | Fast PR feedback without redundant release builds | Duration per step and cache hit evidence |
| Release | Valid DMG/ZIP with working dependencies | Clean-system launch and smoke tests |
| Package size | Smallest practical **without regressions** | Installed/bundle and compressed size by OS |

If a target is infeasible, document the reason, actual baseline, and best verified alternative. Never game metrics by disabling required functionality.

## 4. Product Acceptance Criteria

### Search & Explore
- Search public content and display title, channel, thumbnail and pagination where available.
- Cancel obsolete requests; handle API errors, rate limits, offline/empty states.
- Reuse components and a bounded thumbnail cache. Do not claim personalized recommendations without a supported source.

### Watch
- Play/pause, seek, volume, fullscreen, back, visible loading/error states.
- One active playback session; cleanly release decoder/buffers on close or switch.
- Preserve hardware acceleration and necessary codecs where available.
- **Feasibility gate:** YouTube Data API v3 returns metadata, not direct stream URLs. Verify an authorized playback mechanism and applicable terms before claiming Watch works. Do not implement unauthorized extraction, DRM/ad circumvention or fake playback events.

### Listen
- Minimal music-focused UI; track metadata, playback controls, small in-memory queue, next/previous and repeat.
- Share the existing playback controller; no second decoder stack.
- Audio-only/background playback only if technically supported and permitted. If blocked, document it rather than inventing a workaround.

### Optional Google Sign-in
- Guest is default; no login prompt on startup.
- OAuth 2.0 Authorization Code + PKCE in system browser, state validation, least-privilege scopes.
- Secure OS credential storage, no plaintext tokens or logging, reliable sign-out and expiry handling.
- Subscriptions and owned playlists load on demand; login does not grant extra media-stream rights.

### UI/UX
- Dark-only initial theme, English strings, consistent typography/spacing/focus states.
- Home with Videos/Music modes, reusable Search, Video Player, Music Player/mini-player, compact Settings/Account menu.
- Minimal navigation, no permanent sidebar, no unnecessary animations; keyboard access and HiDPI/resizing.
- Avoid blocking UI thread, unbounded image decoding, excessive redraws and heavy dependencies.

### Privacy
- No telemetry or tracking by default.
- Optional lightweight filtering only for requests the app controls, and only if it does not break essential media/API traffic.
- Never claim to block YouTube ads without verified authorized behavior.

## 5. Architecture & Resource Rules

- Prefer **one Rust core**, one HTTP client, one bounded thumbnail cache, one playback controller, one active decoder.
- Lazy-initialize playback, account services and inactive views.
- Cancel requests on search/navigation changes; release resources on stop/close.
- Do not add backend, database, new GUI framework, proxy, daemon or abstraction layer without a demonstrated need.
- Review Cargo features, transitive dependencies, Slint renderer, libmpv/FFmpeg libraries and duplicate assets.
- Benchmark `opt-level=3/s/z`, LTO, stripping and panic strategy before changing release profile.
- Compare actual app bundle sizes, not just Rust executable size.

## 6. CI & Release Definition

### `.github/workflows/ci.yml`
- Run on PR and push to `main` with concurrency cancellation.
- Linux: format, Clippy, unit tests, native-playback feature validation.
- macOS ARM64 and Windows x64: appropriate compile/tests; add native-playback coverage when dependencies are provisioned. *(Status 2026-12: `ci.yml` runs Linux-only quality + audit jobs; macOS/Windows are compile-validated by the tag-triggered `release.yml` — test jobs remain an open goal.)*
- Use supported runners/actions and Rust caches; no release packaging on every push.
- Keep meaningful tests enabled. Timeouts are safeguards, **not fixes** for hanging tests.

### Known CI issue to investigate first

Evidence supplied from a prior CI run:
- Compilation finished in about **1m27s**.
- `ultratube-auth` had **33 tests**.
- `tokens::tests::access_token_without_refresh_token_ends_session` and `tokens::tests::access_token_without_session_fails_as_expired` were reported running for **over 60 seconds**.

Agent must reproduce the two tests individually and in suite, inspect lock/await behavior, refresh logic and accidental network calls, fix the **root cause**, and add regression coverage. Do not assume deadlock until verified; do not disable tests to make CI green.

**RESOLVED (2026-12).** Root cause verified: `force_refresh` called `clear()` while
still holding the non-reentrant `std::sync::Mutex` guard — every
`access_token()` caller that hit an unrecoverable session deadlocked. The guard
is now dropped before `clear()`, both tests reproduce in ~0.05 s individually and
0.28 s in suite, and bounded-timeout regression coverage was added
(`concurrent_access_token_with_unrecoverable_session_never_deadlocks`,
`clear_during_refresh_wait_completes` in `crates/auth/src/tokens.rs`). No
accidental network calls were involved.

### `.github/workflows/release.yml`
- Release on valid `vX.Y.Z`/prerelease tags with Cargo version match.
- Produce `UltraTube-vX.Y.Z-macos-arm64.dmg`, `UltraTube-vX.Y.Z-windows-x64.zip`, `UltraTube-vX.Y.Z-linux-x64.zip` and SHA-256 files.
- Build supported native playback features; validate dynamic dependencies and architecture.
- macOS: app bundle, signing/notarization status accurately disclosed.
- Windows: package required DLLs; no reduced-functionality build silently published.
- Linux: document external shared-library requirements; ZIP is **not automatically portable**.
- Publish only when required jobs and checksum validation pass. No partial releases.
- Never push commits, create tags or publish releases without explicit user authorization.

## 7. Autonomous Agent Workflow

Run this loop for each issue, starting with P0:

1. **Inspect:** Read repository files and tests; identify current behavior and constraints. Do not assume target architecture already exists.
2. **Baseline:** Run the smallest reproducible check/benchmark. Record command, environment, duration, memory/CPU/size if relevant.
3. **Diagnose:** State root cause with file/line evidence. Distinguish **VERIFIED / INFERRED / NOT VERIFIED**.
4. **Plan:** Choose the smallest safe fix; estimate risk and tests needed. Prefer existing patterns.
5. **Implement:** Make focused changes, preserve public behavior and avoid unrelated refactors.
6. **Verify:** Run format, relevant Clippy, targeted tests, then broader tests; cross-platform checks when available.
7. **Benchmark:** Compare before/after under equivalent conditions. Revert optimizations that regress critical metrics.
8. **Report:** Summarize changed files, evidence, test results, measured impact, remaining risks and next priority.
9. **Repeat:** Continue to next verified high-priority issue within available time/resources; stop on blockers rather than fabricate success.

### Priority Queue

**P0 - Must fix**
- Hanging OAuth/token tests and any broken CI checks.
- Authorized, functional video playback and honest failure states.
- Authentication/token security, memory leaks, crashes, broken native dependency loading.
- Release packages that fail on clean target systems.

**P1 - High value**
- Lazy startup and playback lifecycle, bounded thumbnails, network cancellation.
- Consistent minimal Slint UI, keyboard navigation, English/dark brand theme.
- Music Mode if feasible; optional login and authorized subscriptions/playlists.
- Efficient CI cache and native-feature coverage.

**P2 - Nice to have**
- Further size reduction, micro-optimizations, subtle UI polish, optional shuffle/privacy counter.

## 8. Guardrails

- **Code changes allowed** for verified issues and agreed core scope.
- Do **not** push, tag, publish, deploy, or change credentials/secrets.
- Do not delete tests, ignore failures, increase timeouts as a substitute for fixing hangs, or suppress warnings without justification.
- Do not invent metrics, API permissions, stream URLs or successful platform tests.
- Do not change UI framework or playback engine based on popularity; require reproducible evidence and comparative benchmark.
- No Facebook/TikTok scope, no WebView by default, no extra backend.
- Respect platform terms, licenses, OAuth security and third-party redistribution requirements.
- If external access, hardware, secrets or supported APIs are missing, clearly label the blocked acceptance criterion.

## 9. Agent Report Format

For each iteration, output:

```text
Goal / Priority:
Current status: PASS | FAIL | BLOCKED | NOT VERIFIED
Evidence (file:line, command, log):
Root cause:
Changes made:
Tests run + results:
Before / After metrics (or NOT MEASURED):
Risks / limitations:
Next highest-impact task:
```

## 10. Definition of Done

Do not call UltraTube production-ready until:

- Search/Explore work with robust errors and bounded resource use.
- Watch is verified end-to-end with a permitted playback source.
- Listen works where permitted, or its limitation is clearly documented.
- Guest mode works; optional OAuth is secure and non-blocking.
- No known P0 hangs, critical leaks or crashes.
- Required CI checks pass on supported OS targets.
- Release artifacts are verified on clean environments; dependencies and licenses are accounted for.
- Performance baseline and after-change measurements are recorded.
- Remaining gaps are explicitly listed rather than hidden.

**North Star: One app. Two modes. Minimal resources. Reliable native experience.**
