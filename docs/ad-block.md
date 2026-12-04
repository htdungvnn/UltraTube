# UltraTube - Native AdBlock & Privacy Protection Design

> **Status (2026-12):** P0+P1 scope **implemented** — `PrivacyFilter`
> (`crates/core/src/privacy.rs`): allow-by-default domain filter (7 verified
> tracker hosts, subdomain-suffix match, O(1) set + zero-alloc fast path),
> integrated into the shared HTTP client's `download_bytes`, enabled by
> default (`ULTRATUBE_PRIVACY_FILTER=off` to disable), session-only blocked
> counter (see ADR-012). Not implemented (P2): Settings toggle + visible
> counter — no Settings page exists yet. **No YouTube ad blocking is claimed
> or implemented** (§3.1/§3.2 constraints hold: ad traffic is served by the
> playback path, which this filter does not touch).

## Objective

Design a lightweight native ad-blocking and privacy
protection system for UltraTube.

Core principles:

- 100% native Rust architecture.
- No WebView.
- No browser extension.
- No local proxy server.
- No background daemon.
- Minimal CPU and RAM overhead.
- No unnecessary dependencies.
- Cross-platform: macOS, Windows, Linux.

Primary goal:

Reduce unnecessary network requests and tracking
without compromising playback functionality.

---

# PART 1: AdBlock Architecture

## 1.1 Target Architecture

UltraTube
├── Rust Core
│   ├── Networking
│   ├── Privacy Filter
│   └── Playback Controller
│
├── Slint UI
│   └── Settings
│
└── Native Playback
    └── libmpv

Requirements:

- Integrate filtering into the existing HTTP client.
- Avoid introducing a separate network stack.
- Avoid global system proxy configuration.
- Avoid intercepting unrelated applications.
- Avoid unnecessary background processing.

## 1.2 Filtering Strategy

Use lightweight domain-based filtering.

Supported operations:

- ALLOW
- BLOCK

Filter only requests controlled by UltraTube.

Do not modify system-wide DNS or networking.

---

# PART 2: Privacy Filtering

## 2.1 Tracker Blocking

Identify unnecessary third-party tracking requests.

Requirements:

- Maintain a minimal tracker-domain list.
- Use efficient in-memory lookups.
- Avoid regex-heavy filtering.
- Avoid large browser-style filter engines.
- Avoid duplicate filtering logic.

Use HashSet or equivalent efficient data structures.

## 2.2 Request Classification

Classify requests into:

- Essential API requests.
- Media playback requests.
- Thumbnail requests.
- Optional telemetry requests.
- Known third-party tracking requests.

Rules:

- Always preserve essential application functionality.
- Do not block required playback endpoints.
- Do not block authentication or API endpoints
  required for authorized operation.
- Block only verified unnecessary requests.

Default behavior:

ALLOW unless a request is explicitly classified
as an unnecessary tracker.

## 2.3 Privacy Defaults

Requirements:

- No application telemetry by default.
- No user behavior tracking.
- No unnecessary device identifiers.
- No third-party analytics SDKs.
- No background tracking requests.

Prefer removing unnecessary tracking integrations
over blocking requests after they are generated.

---

# PART 3: Advertisement Handling

## 3.1 Playback Compatibility

Review the existing playback implementation.

Determine:

- How media sources are obtained.
- Whether advertisements are managed by
  the authorized playback implementation.
- Which network requests UltraTube controls.
- Which requests are essential for playback.

Important:

Do not assume YouTube advertisements can be
identified reliably through domain filtering.

Do not block shared media delivery endpoints
that may also serve legitimate content.

## 3.2 Ad Handling Constraints

Do not implement:

- Unauthorized stream extraction.
- Advertisement segment manipulation.
- Playback restriction bypasses.
- DRM circumvention.
- Fake playback events.
- Ad-completion spoofing.
- Modified third-party playback protocols.

If an authorized playback implementation
requires advertisements, preserve its behavior.

Report unsupported ad-blocking scenarios clearly.

---

# PART 4: Performance Optimization

## 4.1 Filtering Performance

Requirements:

- O(1) average domain lookup where practical.
- Minimal per-request allocations.
- No unnecessary string cloning.
- No synchronous disk reads per request.
- No additional network calls for filtering.
- No expensive regular expressions.

## 4.2 Memory Optimization

Requirements:

- Small in-memory rule set.
- No browser-scale filtering database.
- No unnecessary persistent storage.
- No background rule-processing threads.

## 4.3 Startup Optimization

Requirements:

- Avoid blocking application startup.
- Load only required filtering rules.
- Avoid unnecessary initialization.
- Reuse existing networking infrastructure.

---

# PART 5: Minimal UI

Avoid introducing a dedicated AdBlock screen.

If configuration is necessary, use:

Settings
└── Privacy Protection
    ├── Enable / Disable
    └── Blocked Requests Count

Requirements:

- Default privacy protection enabled.
- Minimal settings.
- No complex filter management UI.
- No unnecessary animations.
- No background statistics collection.

The blocked-request counter should be
session-only and optional.

---

# PART 6: Cross-Platform

Support:

- macOS ARM64.
- Windows x64.
- Linux x64.

Requirements:

- Reuse the same Rust implementation.
- Avoid platform-specific networking hooks.
- Avoid system-level packet interception.
- Avoid elevated permissions.
- Avoid additional native libraries.

---

# PART 7: Testing

Verify:

1. Search works.
2. Explore works.
3. Video playback works.
4. Music Mode works where supported.
5. Thumbnails load correctly.
6. Essential API requests are not blocked.
7. Known unnecessary tracker requests are blocked.
8. Filtering does not introduce noticeable latency.
9. Memory consumption remains bounded.
10. No unnecessary background threads are created.

Test across all supported operating systems.

---

# PART 8: Performance Targets

| Metric | Target |
|--------|--------|
| Additional Dependencies | Prefer zero |
| Additional Background Threads | Zero |
| Network Filtering | Minimal overhead |
| Additional Idle CPU | Near zero |
| Additional Idle RAM | Minimal |
| Startup Impact | Negligible |
| Playback Impact | None |

Targets must be validated through benchmarks.

---

# PART 9: Implementation Priority

## P0

1. Inspect existing networking architecture.
2. Identify unnecessary tracking requests.
3. Verify playback integration constraints.
4. Evaluate applicable platform requirements.

## P1

1. Implement lightweight privacy filtering
   where justified.
2. Integrate with existing HTTP client.
3. Add essential filtering tests.
4. Measure performance impact.

## P2

1. Optional privacy toggle.
2. Optional session-only blocked-request counter.

---

# PART 10: Review Instructions

1. Inspect the actual UltraTube repository.
2. Review existing HTTP clients.
3. Review playback integration.
4. Identify unnecessary tracking requests.
5. Determine which requests UltraTube controls.
6. Evaluate filtering feasibility.
7. Review compatibility and policy risks.
8. Identify reusable infrastructure.
9. Recommend the smallest viable implementation.
10. Estimate performance and dependency impact.

For every recommendation include:

- File/module.
- Current implementation.
- Proposed change.
- Technical justification.
- Expected impact.
- Potential risks.
- Verification method.

Clearly distinguish:

- VERIFIED.
- INFERRED.
- NOT VERIFIED.

---

# Final Constraints

- REVIEW ONLY.
- DO NOT modify code.
- DO NOT install dependencies.
- DO NOT introduce a browser engine.
- DO NOT introduce a proxy server.
- DO NOT implement unauthorized stream extraction.
- DO NOT bypass playback restrictions.
- DO NOT interfere with required media requests.
- DO NOT introduce unnecessary complexity.
- DO NOT claim advertisements are blocked
  without actual verification.

## Final Goal

UltraTube should provide:

- Minimal video playback.
- Minimal music playback.
- Lightweight privacy protection.
- Minimal resource consumption.

**One App. Two Modes. Privacy by Default.**