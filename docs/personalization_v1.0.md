# UltraTube — Accountless Experience & Personalized Discovery

**Document:** `docs/personalization_v1.0.md` · Version 1.0
**Base spec:** `docs/implement_v1.0.md` (constraints, phases, DoD) · Read that first.
**Status (2026-12):** **Phase 3 implemented** — SQLite v2 schema (`videos`, `watch_history`, `favorites`), watch recording with position/completion, favorite star toggle, History/Favorites tabs with clear controls, plus the recommendation engine: SQLite v3 preference tables (`topic_preferences`, `channel_preferences`, `recommendation_feedback`), the rule-based ranker (`crates/core/src/recommend.rs`) wired into Explore, and the personalization toggle + profile reset in Settings. Still planned: SponsorBlock (phase 4); the SQLite data model below is the live schema the migrations realize.

**Principles:** Zero Account · Zero WebView · Privacy First · Ultra Performance.

---

## 1. Objective

Lightweight, accountless YouTube discovery + playback with **fully local** personalization: no Google login, no cloud backend, no telemetry, no ML/cloud recommendation model — plus optional SponsorBlock.

**Hard constraints:** no WebView/Electron/JS UI runtime · no mandatory Google OAuth · no remote user tracking · no cloud recommendations · no DRM circumvention · no unauthorized downloading · no unnecessary background processing.

YouTube playback via non-official resolvers may be unreliable or conflict with YouTube ToS; open-source distribution does not remove that risk (see `docs/compliance.md`).

---

## 2. Accountless experience

**Requirements:** works without Google login — search public videos, explore public content, play supported public videos · history/favorites/preferences stay local and persist across restarts.

**Playback rules:** resolve streams only when playback is requested · never require credentials by default · fail gracefully on inaccessible videos · hardware decode when available · never retain temporary stream URLs · cancel resolver processes on navigation/shutdown. Some videos require auth or are restricted — never bypass DRM or authentication.

---

## 3. Sponsor handling

**Advertisements:** native direct-stream playback does not render the official YouTube advertising player — but do **not** guarantee ad-free playback, do not defeat access restrictions, do document ToS conflicts, keep playback behavior independent of ad-removal mechanics.

**SponsorBlock (optional):** fetch community-reported segments once per playback start (no polling, cache within permitted limits), consume via playback position events, never block or fail playback when the service is unavailable.

| Mode | Behavior |
|---|---|
| Disabled | Never skip |
| **Manual** (default) | Show skip button during active segments |
| Automatic | Skip selected categories |

Categories restricted to what the service actually provides: sponsor, intro, outro, selfpromo, interaction, preview (+ future service categories). Users can disable per category.

---

## 4. Local preference profile

`PreferenceProfile` (implemented at `crates/core/src/recommend.rs`): topic weights · channel weights · language preferences · watch patterns · disliked topics · hidden channels · discovery preferences.

**Rules:** stored in SQLite · updated **incrementally** (never rebuild per interaction) · bounded size · complete reset supported · never uploaded anywhere.

**Explicit feedback** (stronger than behavioral signals): interested · not interested · favorite channel · hide channel · hide topic · reset recommendations.

**Cold start (no history):** show popular videos, optional topic selection, preferred language/region, diverse results, personalize gradually. No onboarding gate before browsing.

---

## 5. Recommendation engine

Rule-based only — **no ML in v1.0**. Pipeline: candidate retrieval → metadata normalization → filtering → preference matching → ranking → diversity adjustment → Personalized Explore.

**Candidate sources (permitted only):** popular videos · topic search · favorite channels · recent search topics · user-selected interests. Never assume the Data API provides personalized recommendations.

**Ranking formula** (weights are initial config, not validated optima; normalize signals to a common range):

```text
RecommendationScore =
    0.30 × TopicRelevance
  + 0.20 × ChannelPreference
  + 0.15 × WatchHistorySimilarity
  + 0.15 × Freshness
  + 0.10 × DiscoveryBonus
  + 0.10 × ExplicitFeedback
```

**Filter out:** hidden channels · disliked topics · dismissed videos · duplicates · known-unavailable content.

**Diversity:** mix familiar/new, cap repeated channels, no duplicates, reserve a configurable share of results for discovery.

---

## 6. Watch-behavior tracking

Track only what local features need. Events: VideoStarted/Paused/Resumed/Completed/Stopped/Favorited/Dismissed, SearchPerformed, TopicSelected, ChannelHidden.

```text
CompletionRate = UniqueWatchedDuration / VideoDuration
```

Clamp to 0..1 · don't count re-seeking as watch time · ignore invalid durations · don't treat every short session as negative feedback.

**Storage:** persist meaningful events asynchronously; never write per playback frame; batch/debounce noncritical updates.

---

## 7. Personalized Explore UI

**Sections:** Recommended For You · Continue Watching · Favorite Topics · Favorite Channels · Trending · Discover Something New.

**Video card:** thumbnail, title, channel, duration, metadata + favorite / not-interested actions.

**UX:** virtualized scrolling · lazy thumbnails · no autoplay in grids · minimal animation · keyboard navigation · dark mode default.

**User controls:** preferred topics · hide channels · disable personalization · clear watch history · reset recommendations · disable/configure SponsorBlock.

---

## 8. SQLite data model (target schema)

```text
videos(video_id, title, channel_id, duration, metadata_updated_at)
watch_history(video_id, last_watched_at, playback_position,
              unique_watched_duration, completion_rate)
favorites(video_id, created_at)
topic_preferences(topic_id, weight, updated_at)
channel_preferences(channel_id, weight, hidden, updated_at)
recommendation_feedback(video_id, feedback_type, created_at)
settings(key, value)                     -- exists today
```

**Rules:** versioned migrations · prepared statements · indexed frequent queries · minimal joins · bounded metadata cache · respect API retention policies · clearing all personal data must remove every row above.

---

## 9. Performance targets

Same baselines as the base spec (cold start < 1 s, idle RAM < 80 MB, explore RAM < 150 MB, idle CPU < 1%, 60 FPS scrolling). Personalization-specific:

| Metric | Baseline | Stretch |
|---|---|---|
| Recommendation ranking | < 50 ms | < 20 ms |
| Recommendation UI update | < 100 ms | < 50 ms |

Ranking latency excludes external retrieval. **Rules:** compute on demand · no background ranking loop · incremental weight updates · bounded candidate pool and caches · never load full history into memory · indexed queries · ranking off the UI thread.

---

## 10. Privacy requirements

**Principles:** local-first · no mandatory account · no telemetry · no external behavioral profiling · no cloud recommendation model.

**Users must be able to:** disable watch-history recording · disable search-history recording · disable personalization · clear all history · reset the profile · delete all local data.

**Transparency:** explain what is stored, why, how recommendations are generated, and how to delete everything. Discovery/playback requests still reveal network information (IP, timing) to Google and media hosts — **never claim complete anonymity**.

---

## 11. Additional agent rules

Beyond `implement_v1.0.md` §12:

1. Never require Google login for core functionality; keep personalization entirely local and rule-based.
2. Implement in this order: accountless playback → local history → personalized Explore → SponsorBlock → performance tuning (phases below).
3. Phase gates: playback works without login & resolver fails safely → history persists with bounded writes → recommendations respond to local preferences, no cloud AI → SponsorBlock works when available, playback continues when not → no unbounded growth, measurements documented.
4. Keep SponsorBlock optional; document non-official integration limits; never fabricate benchmarks.
