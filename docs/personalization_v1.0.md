# UltraTube - Accountless Experience & Personalized Discovery

**Document:** `docs/personalization_v1.0.md`
**Version:** 1.0
**Architecture:** Rust + Slint + libmpv
**Platforms:** macOS / Windows
**Principles:** Zero Account, Zero WebView, Privacy First, Ultra Performance

---

## 1. Objective

Build a lightweight, accountless YouTube discovery and playback experience with fully local personalization.

### Core Features

1. No Google account required for supported public videos.
2. No mandatory login or cloud backend.
3. Native video playback through libmpv.
4. Optional SponsorBlock integration.
5. Personalized Explore based on local user behavior.
6. Local watch history and favorites.
7. User-controlled interests and recommendations.
8. Minimal RAM, CPU, and battery consumption.
9. No LLM, cloud AI, or heavyweight recommendation model.

### Constraints

- No WebView.
- No Electron.
- No JavaScript UI runtime.
- No mandatory Google OAuth.
- No remote user tracking.
- No cloud recommendation service.
- No DRM circumvention.
- No unauthorized video downloading.
- No unnecessary background processing.

YouTube playback through non-official stream resolvers may be unreliable or conflict with YouTube Terms of Service.

Open-source distribution does not eliminate these risks.

---

## 2. Architecture

```text
UltraTube
│
├── Rust Core
│   ├── Application State
│   ├── Event System
│   └── Resource Management
│
├── Slint Native UI
│   ├── Personalized Explore
│   ├── Search
│   ├── Video Player
│   ├── History
│   ├── Favorites
│   └── Preferences
│
├── YouTube Integration
│   ├── Discovery Provider
│   ├── Search
│   ├── Metadata
│   └── Optional Stream Resolver
│
├── Native Playback
│   └── libmpv
│       ├── Hardware Decoding
│       └── Playback Events
│
├── Local Recommendation Engine
│   ├── Behavior Collector
│   ├── Preference Profile
│   ├── Candidate Retrieval
│   ├── Ranking Engine
│   └── Feedback Processor
│
├── Optional SponsorBlock
│   ├── Segment Retrieval
│   ├── Segment Matching
│   └── Skip Controller
│
└── SQLite
    ├── Watch History
    ├── Search History
    ├── Favorites
    ├── Preferences
    └── Recommendation Feedback
```

---

## 3. Accountless Experience

### Requirements

- Application works without Google login.
- Users can search public videos.
- Users can explore available public content.
- Users can play supported public videos.
- History and favorites remain local.
- Preferences persist across application restarts.

### Playback

Use an optional non-official stream resolver such as yt-dlp.

Requirements:

- Resolve streams only when playback is requested.
- Never require Google credentials by default.
- Handle inaccessible videos gracefully.
- Support hardware decoding when available.
- Avoid retaining temporary stream URLs.
- Cancel unnecessary resolver processes.

Some videos may require authentication or be unavailable due to platform restrictions.

Do not bypass DRM or authentication controls.

---

## 4. Advertisement and Sponsor Handling

### YouTube Advertisements

Native direct-stream playback does not use the official YouTube advertising player.

However:

- Do not guarantee advertisement-free playback.
- Do not implement DRM circumvention.
- Do not attempt to defeat authentication or access restrictions.
- Document potential YouTube Terms of Service conflicts.
- Keep playback behavior independent of advertisement-removal mechanisms.

### SponsorBlock Integration

SponsorBlock support must be optional.

Features:

- Detect community-reported sponsor segments.
- Skip supported segment categories.
- Allow users to disable automatic skipping.
- Support manual skipping.
- Allow category-specific preferences.

### Segment Categories

- Sponsor.
- Intro.
- Outro.
- Self-promotion.
- Interaction reminders.
- Other supported categories.

Only use categories actually provided by the service.

### Skip Modes

| Mode | Behavior |
|---|---|
| Disabled | Never skip |
| Manual | Show skip button |
| Automatic | Skip selected categories |

Default to Manual.

### Performance Requirements

- Fetch segments asynchronously.
- Cache results within permitted limits.
- Avoid continuous polling.
- Use playback position events.
- Keep segment lookup efficient.
- Do not block video playback if SponsorBlock fails.

---

## 5. Personalized Explore Engine

### Objective

Build a privacy-first recommendation system without Google account synchronization.

Personalization must run locally.

### Input Signals

```text
User Behavior
├── Watch History
├── Search History
├── Favorites
├── Watch Duration
├── Completion Rate
├── Skipped Videos
├── Preferred Channels
├── Preferred Topics
├── Preferred Language
└── Explicit Feedback
```

### Explicit Feedback

Support:

- Interested.
- Not Interested.
- Favorite Channel.
- Hide Channel.
- Hide Topic.
- Reset Recommendations.

Explicit user preferences should have stronger influence than weak behavioral signals.

---

## 6. Local User Preference Profile

Maintain a lightweight local preference model.

### Profile

```text
UserPreferenceProfile
├── Topic Weights
├── Channel Weights
├── Language Preferences
├── Watch Patterns
├── Disliked Topics
├── Hidden Channels
└── Discovery Preferences
```

### Requirements

- Store preferences in SQLite.
- Update incrementally.
- Avoid rebuilding the entire profile after every interaction.
- Keep profile size bounded.
- Support complete profile reset.
- Do not upload user behavior to external analytics services.

### Cold Start

When no user history exists:

1. Display popular videos.
2. Allow optional topic selection.
3. Use preferred language and region.
4. Provide diverse recommendations.
5. Gradually personalize as interactions accumulate.

Do not require onboarding before users can browse.

---

## 7. Recommendation Engine

### Strategy

Use lightweight rule-based ranking.

Do not introduce machine learning models in v1.0.

### Recommendation Pipeline

```text
Discovery Providers
        ↓
Candidate Retrieval
        ↓
Metadata Normalization
        ↓
Filtering
        ↓
Preference Matching
        ↓
Ranking
        ↓
Diversity Adjustment
        ↓
Personalized Explore
```

### Candidate Retrieval

Candidate sources:

- Popular videos.
- Topic-based search.
- Favorite channels.
- Recently searched topics.
- User-selected interests.
- Available related-video sources.

Only use supported and permitted discovery methods.

Do not assume YouTube Data API provides personalized recommendations.

### Ranking Formula

```text
RecommendationScore =
    0.30 × TopicRelevance
  + 0.20 × ChannelPreference
  + 0.15 × WatchHistorySimilarity
  + 0.15 × Freshness
  + 0.10 × DiscoveryBonus
  + 0.10 × ExplicitFeedback
```

Weights are initial configuration values, not validated optimal weights.

Normalize signals to a common range.

Adjust weights based on testing and feedback.

### Filtering

Exclude:

- Hidden channels.
- Disliked topics.
- Previously dismissed videos.
- Duplicate results.
- Invalid or unavailable content when known.

### Diversity

Avoid showing only one topic or channel.

Requirements:

- Mix familiar and new topics.
- Limit repeated channels.
- Avoid duplicate recommendations.
- Reserve a configurable portion of results for discovery.

---

## 8. Watch Behavior Tracking

Track only information needed for local functionality.

### Events

```text
VideoStarted
VideoPaused
VideoResumed
VideoCompleted
VideoStopped
VideoFavorited
VideoDismissed
SearchPerformed
TopicSelected
ChannelHidden
```

### Watch Completion

```text
CompletionRate =
    UniqueWatchedDuration / VideoDuration
```

Requirements:

- Clamp completion rate to 0..1.
- Do not count repeated seeking as additional watched time.
- Ignore invalid durations.
- Avoid treating every short viewing session as negative feedback.

### Storage

Persist meaningful events asynchronously.

Avoid writing to SQLite on every playback frame.

Batch or debounce noncritical updates.

---

## 9. Personalized Explore UI

### Sections

1. Recommended For You.
2. Continue Watching.
3. Favorite Topics.
4. Favorite Channels.
5. Trending.
6. Discover Something New.

### Video Card

Display:

- Thumbnail.
- Title.
- Channel.
- Duration.
- Available metadata.
- Favorite action.
- Not Interested action.

### UX Requirements

- Virtualized scrolling.
- Lazy thumbnail loading.
- No autoplay in video grids.
- Minimal animations.
- Keyboard navigation.
- Responsive layout.
- Dark mode by default.

### User Controls

Allow users to:

- Select preferred topics.
- Hide unwanted channels.
- Disable personalization.
- Clear watch history.
- Reset recommendations.
- Disable SponsorBlock.
- Configure SponsorBlock categories.

---

## 10. SQLite Data Model

### Tables

```text
videos
├── video_id
├── title
├── channel_id
├── duration
└── metadata_updated_at

watch_history
├── video_id
├── last_watched_at
├── playback_position
├── unique_watched_duration
└── completion_rate

favorites
├── video_id
└── created_at

topic_preferences
├── topic_id
├── weight
└── updated_at

channel_preferences
├── channel_id
├── weight
├── hidden
└── updated_at

recommendation_feedback
├── video_id
├── feedback_type
└── created_at

settings
├── key
└── value
```

### Requirements

- Use SQLite migrations.
- Use prepared statements.
- Index frequently queried fields.
- Avoid unnecessary joins.
- Keep metadata cache bounded.
- Respect external API data-retention policies.
- Support clearing all personal data.

---

## 11. Performance Requirements

### Targets

| Metric | Baseline | Stretch |
|---|---|---|
| Cold Startup | < 1s | < 500ms |
| Idle RAM | < 80MB | < 50MB |
| Explore RAM | < 150MB | < 100MB |
| Idle CPU | < 1% | < 0.5% |
| Scrolling | 60 FPS | 120 FPS |
| Recommendation Ranking | < 50ms | < 20ms |
| Recommendation UI Update | < 100ms | < 50ms |
| 1080p Playback | Smooth | Hardware Decode |
| 4K Playback | Smooth | Hardware Decode |
| Background Activity | Minimal | Near Zero |

These are engineering targets, not guaranteed measurements.

Recommendation latency excludes external network retrieval.

### Optimization Rules

- Compute recommendations on demand.
- Reuse normalized metadata.
- Avoid continuous background ranking.
- Update preference weights incrementally.
- Bound candidate pool size.
- Bound thumbnail caches.
- Avoid loading full watch history into memory.
- Use indexed SQLite queries.
- Keep recommendation calculations off the UI thread.

---

## 12. Privacy Requirements

### Principles

- Local-first.
- No mandatory account.
- No telemetry by default.
- No external behavioral profiling.
- No cloud recommendation model.
- No unnecessary personal information.

### User Controls

Users must be able to:

- Disable watch history.
- Disable search history.
- Disable personalization.
- Clear all history.
- Reset preference profile.
- Delete all local application data.

### Transparency

Explain:

- What data is stored.
- Why data is stored.
- How recommendations are generated.
- How users can delete their data.

External video discovery and playback requests still reveal network information to the relevant services.

Do not claim complete anonymity.

---

## 13. Implementation Roadmap

### Phase 1 - Accountless Playback

- Integrate native libmpv playback.
- Integrate optional stream resolver.
- Handle public videos.
- Implement playback controls.
- Validate hardware decoding.

Acceptance:
- Supported videos play without mandatory login.
- No WebView.
- Resolver errors handled safely.

### Phase 2 - Local History

- Implement SQLite storage.
- Track watch progress.
- Persist favorites.
- Implement clear-history controls.

Acceptance:
- History persists.
- Data remains local.
- No excessive database writes.

### Phase 3 - Personalized Explore

- Implement local preference profile.
- Implement candidate retrieval.
- Implement ranking engine.
- Implement recommendation sections.
- Add explicit feedback.

Acceptance:
- Recommendations respond to local preferences.
- No Google account required.
- No cloud AI dependency.

### Phase 4 - SponsorBlock

- Integrate SponsorBlock API.
- Retrieve supported segments.
- Implement manual skip.
- Implement optional automatic skip.
- Add category preferences.

Acceptance:
- Segment skipping works when metadata is available.
- Playback continues when SponsorBlock is unavailable.
- Feature can be disabled.

### Phase 5 - Performance Optimization

- Profile memory.
- Profile CPU.
- Optimize recommendation ranking.
- Optimize SQLite access.
- Optimize thumbnail loading.
- Benchmark against browser-based alternatives.

Acceptance:
- No unbounded memory growth.
- No unnecessary background activity.
- Performance measurements documented.

---

## 14. AI Coding Agent Instructions

You are the lead Rust engineer implementing UltraTube.

### Required Documents

Read:

1. `docs/implement_v1.0.md`
2. `docs/competitive_design_v1.0.md`
3. `docs/personalization_v1.0.md`

### Mandatory Rules

1. Preserve Zero WebView architecture.
2. Never require Google login for core functionality.
3. Keep personalization entirely local.
4. Use lightweight recommendation algorithms.
5. Avoid unnecessary machine learning dependencies.
6. Avoid unnecessary background services.
7. Keep memory and caches bounded.
8. Preserve existing playback functionality.
9. Implement features incrementally.
10. Test on macOS and Windows.
11. Measure performance before optimizing.
12. Never fabricate benchmark results.
13. Never bypass DRM or authentication restrictions.
14. Keep SponsorBlock optional.
15. Document non-official YouTube integration limitations.

### Implementation Strategy

- Inspect the repository first.
- Reuse existing architecture.
- Do not duplicate services.
- Implement the smallest functional version.
- Add unit and integration tests.
- Validate real behavior.
- Fix regressions before adding features.

### Definition of Done

- [ ] Accountless public-video browsing.
- [ ] Native video playback.
- [ ] Local watch history.
- [ ] Local favorites.
- [ ] Personalized Explore.
- [ ] Explicit recommendation feedback.
- [ ] Topic and channel preferences.
- [ ] Optional SponsorBlock.
- [ ] User-controlled privacy settings.
- [ ] No mandatory cloud backend.
- [ ] No WebView.
- [ ] Bounded memory usage.
- [ ] Cross-platform builds verified.
- [ ] Performance benchmarks documented.

---

## 15. Final Objective

Build UltraTube as a:

**Native, Accountless, Privacy-First, Personalized YouTube Client.**

Core competitive advantages:

1. Ultra-low resource consumption.
2. Native hardware-accelerated playback.
3. No mandatory Google account.
4. Local personalized recommendations.
5. Optional sponsor skipping.
6. Complete control over local user data.
7. Minimal background processing.

### Final Engineering Principle

**Personalization must improve video discovery without sacrificing UltraTube's primary advantage: speed, memory efficiency, and simplicity.**