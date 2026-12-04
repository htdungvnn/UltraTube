# Architecture Decision Records

Status: living document. Each entry records the decision, the reason, and the
consequences observed so far. **Implementation status** is stated per entry:
*implemented* · *partial* · *planned* (decision accepted, not in code yet).

| ADR | Decision | Status |
|---|---|---|
| 001 | Zero-WebView playback architecture | implemented |
| 002 | libmpv as the only playback engine | implemented (feature `native-playback`; surface/hwdec verified on target only) |
| 003 | Resolver interface + optional isolated yt-dlp adapter | implemented (Settings toggle planned) |
| 004 | Bounded resources everywhere | implemented |
| 005 | Slint UI with thread-local model slots | implemented (home/search/history/favorites models) |
| 006 | Crate layout | implemented |
| 007 | Performance modes as static budgets | implemented (no adaptive engine, per §6 rule) |
| 008 | Diagnostics opt-in, event-driven, honestly labeled | implemented (RSS on Linux; macOS/Windows adapters pending) |
| 009 | Local rule-based recommendation engine | planned (phase-2 storage: history/favorites/metadata cache done) |
| 010 | Optional SponsorBlock integration | planned |
| 011 | Music Mode on the shared playback engine | implemented |
| 012 | Allow-by-default privacy filter in the HTTP client | implemented (UI toggle/counter pending) |

## ADR-001: Zero-WebView playback architecture

**Decision.** The application contains no WebView of any kind: no WKWebView,
no WebView2, no browser engine, no iframe, no Electron, no Node.js runtime.
All playback goes through libmpv rendering into a native surface.

**Why.** WebViews dominate memory and startup cost. The original design
(official YouTube IFrame embed in a WebView — `docs/archive/original-design-spec.md`)
was superseded by `docs/implement_v1.0.md`, which forbids WebView outright.

**Consequences.** YouTube playback can no longer use the official embedded
player. Metadata/discovery still comes from YouTube Data API v3; playable
sources require either local files, authorized direct URLs, or the optional
non-official `yt-dlp` adapter (ADR-003). The former loopback embed server and
platform WebView adapters were removed from the codebase.

## ADR-002: libmpv as the only playback engine

**Decision.** One lazily-created libmpv instance serves the whole app
("single active player"). Hardware decoding is requested with `hwdec=auto-safe`
(VideoToolbox on macOS, D3D11VA on Windows) with automatic software fallback.
Player state reaches the UI exclusively through mpv property events
(`time-pos`, `duration`, `pause`, `hwdec-current`) on a dedicated event thread,
forwarded to the Slint event loop via `invoke_from_event_loop`. No polling.

**Why.** mpv/FFmpeg provide battle-tested demuxing, decoding, and rendering;
writing our own decoder would be overengineering. Event-driven properties keep
idle CPU near zero.

**Consequences.** The mpv FFI is hand-written (`crates/playback/src/mpv.rs`)
to avoid a stale binding dependency; it links against system libmpv only when
the `native-playback` feature is enabled. Surface integration (`wid` child
window) and hardware-decode behavior are **verified only on target platforms**
(macOS/Windows) and recorded as unverified elsewhere; the Linux CI host is
headless.

## ADR-003: Resolver interface with an optional, isolated yt-dlp adapter

**Decision.** Playback sources are modeled as `MediaSource`:
`LocalFile`, `AuthorizedUrl` (https only), or `YouTubeVideoId`. The
`SourceResolver` trait converts a source into a `ResolvedSource`. Two
implementations exist:

- `LocalResolver` — user-selected files and https direct URLs.
- `YtDlpResolver` — optional, non-official. Invokes the `yt-dlp` binary as an
  argument-array subprocess (never shell interpolation), with a fixed program
  name (optionally overridden via `ULTRATUBE_YTDLP_BIN`), a 20 s timeout, a
  bounded 8 MB stdout / 64 KB stderr read, `kill_on_drop` so cancellation and
  timeouts terminate the subprocess, and typed failure classification
  (private / age-restricted / DRM / geo-blocked / unavailable).

**Why.** YouTube Data API v3 returns metadata only. Rather than scattering
resolution logic, it stays behind an interface with graceful degradation:
when yt-dlp is absent, disabled, or fails, the user gets a typed error and
local/authorized playback keeps working.

**Consequences.** yt-dlp is a non-official resolver that may break or conflict
with YouTube's Terms of Service; this is disclosed in `docs/compliance.md`, and
an opt-out Settings toggle is planned (today the resolver runs whenever a
public YouTube video is played). Resolved URLs live in memory only, are never
logged, and are never persisted to history. DRM-protected content fails with
an explicit message; DRM is never bypassed.

## ADR-004: Bounded resources everywhere

**Decision.** Thumbnail cache is a bounded on-disk LRU (default 256 MB) with
file eviction; concurrent thumbnail downloads are capped by a semaphore
(default 4); the HTTP client is a single shared reqwest instance with
timeouts; search results are debounced (300 ms) and stale requests are
cancelled through a oneshot token; the tokio runtime has exactly 2 worker
threads; per-list models hold at most ~200 rows in memory.

**Why.** The product's first priority is measured performance and bounded
memory; unbounded caches and background work are the usual desktop-app
memory leaks.

## ADR-005: Slint UI with thread-local model slots

**Decision.** Each Slint list model (today: home/explore and search;
history and favorites follow with their spec'd features) is an `Rc<VecModel>`
behind a thread-local slot. Background
tasks return `Send` data through `invoke_from_event_loop` and mutate the
models on the UI thread. Per-row thumbnail updates use `set_row_data` so
updates do not reset list scroll positions.

**Why.** Slint models are not `Send`; the thread-local slot pattern is the
documented way to bridge async results into the UI without exposing the whole
app state to background threads.

## ADR-006: Crate layout

**Decision.** Crates: `app` (binary, UI bindings), `core` (models, config,
errors), `discovery` (YouTube Data API v3), `resolver` (source resolution),
`playback` (libmpv wrapper), `platform` (native surface adapters),
`storage` (SQLite + bounded cache). The earlier `youtube` crate was renamed to
`discovery` to make the metadata-only scope explicit.

**Why.** Spec section 4 mandates this layout while keeping boundaries
pragmatic ("merge tiny crates if complexity exceeds their value") — none of
these crates is tiny enough to merge without losing the resolver/playback
seams that matter for testing.

## ADR-007: Performance modes as static budgets (no adaptive engine yet)

**Status.** Implemented (2026-12): the mode selector lives in Settings, maps
to per-mode thumbnail concurrency (8/4/2) and cache caps (512/256/96 MB),
applies the cache cap live via `BoundedDiskCache::set_max_bytes`, and persists
the choice in SQLite (`performance_mode`). In Ultra Eco, new thumbnail
downloads are skipped while the player page is visible.

**Decision.** The user-facing performance mode selector (Performance /
Balanced / Ultra Eco) maps to static resource budgets — thumbnail prefetch
concurrency (8/4/2) and the bounded thumbnail cache cap (512/256/96 MB) —
applied live to the disk cache and read per request by the thumbnail loader.
In Ultra Eco, thumbnail downloads are skipped entirely while the player page
is visible.

**Why.** `docs/competitive_design_v1.0.md` section 6 explicitly forbids
building complex adaptive behavior before reliable performance baselines
exist. Static budgets deliver the user-visible resource control without a
monitoring/policy loop that would itself consume resources and add risk.
The mode choice is persisted in SQLite and applied on startup.

**Consequences.** No CPU/GPU/battery monitoring is performed, and no battery
claims are made (competitive design section 7 requires power measurements
first). The Adaptive Performance Engine (resource monitor, policy controller,
optimization controller) is deferred to Phase 6 and only after benchmark
sessions demonstrate benefits.

## ADR-008: Diagnostics are opt-in, event-driven, and honestly labeled

**Status.** Implemented (2026-12): the decode-path label ships on the player
page and the opt-in diagnostics card in Settings runs a 5-second RSS sampler
only while that page is visible (stopped on navigation), reading
`/proc/self/status` on Linux and labeling the metric unavailable elsewhere
(`crates/platform::resident_memory_bytes` returns `None` until macOS/Windows
adapters are implemented and validated on target hardware).

**Decision.** Playback diagnostics (codec, resolution, fps, dropped frames)
come from libmpv property-change events observed on the existing event thread
— no polling thread is added. Application RSS is sampled by a 5-second Slint
timer that runs only while diagnostics are enabled AND the Settings page is
visible; the timer stops on navigation. Metrics that cannot be measured on the
current platform are labeled "unavailable" and never estimated.

**Why.** The competitive design requires diagnostics to be disabled by
default, enabled on demand, low-frequency, and free of playback overhead.
mpv's own counters are measurements, not estimates.

**Consequences.** RSS uses `/proc/self/status` on Linux (verified on the dev
host); macOS/Windows RSS adapters return `None` until they are implemented and
validated on target hardware, and the UI says so. No diagnostic history is
retained (bounded: one line of current state).

## ADR-009: Local rule-based recommendation engine

**Status.** Recommendation engine still planned; the phase-2 storage it sits
on is done (2026-12): SQLite v2 migration with `videos` metadata cache,
`watch_history` (position/completion) and `favorites`, recorded on watch and
user-clearable. No `recommend.rs` yet; the design below is binding for the
implementation.

**Decision.** Personalized Explore is computed entirely on-device with a
rule-based ranker (planned at `crates/core/src/recommend.rs`) implementing the
scoring
formula from `docs/personalization_v1.0.md` section 5
(0.30 topic + 0.20 channel + 0.15 watch-history similarity + 0.15 freshness +
0.10 discovery + 0.10 explicit feedback; weights are initial configuration,
not validated optima). Candidates are the popular-videos page the app already
fetches — no extra quota spend per refresh — filtered against hidden
channels, disliked topics, dismissed videos and duplicates, then ranked with
a per-channel cap (3) and a 10% discovery reserve. Ranking runs in
`spawn_blocking`, on demand only.

**Why.** The personalization spec forbids ML models and cloud recommendation
services in v1.0, requires a bounded incremental local profile, and demands
the recommendation path stay quota-aware. Reranking the existing discovery
response costs zero extra API units and keeps ranking < 50 ms trivially
(bounded candidate pool of ~50 items).

**Consequences.** Topics are YouTube category IDs (search results do not
carry categories; topic signals accrue from Explore/watch metadata paths).
The preference profile lives in SQLite (`topic_preferences`,
`channel_preferences`, `recommendation_feedback`, `search_history`) via the
v2 migration, bounded to 200 entries per table, resettable from Settings.
Behavioral signals (watch feedback, channel/topic weight bumps on open) are
small incremental upserts — never a profile rebuild. When personalization is
disabled or the profile has no signal, Explore falls back to raw trending
order (cold start behavior per spec section 4).

## ADR-010: Optional SponsorBlock integration

**Status.** Planned — decision accepted, not implemented yet.

**Decision.** SponsorBlock support is optional and off-path by default:
segments are fetched once per YouTube playback start (never polled), held in
a bounded in-memory controller, and consumed through the existing playback
position events. Three skip modes exist — Disabled / Manual (default, shows a
skip button when a segment is active or within 5 s) / Automatic (seeks past
active segments). Playback never blocks or fails because SponsorBlock is
unavailable; failures simply leave no segments.

**Why.** `docs/personalization_v1.0.md` section 3 requires optional
integration, manual default, event-driven consumption without polling, and
caching "within permitted limits" — one in-flight request per playback start
is the minimal footprint.

**Consequences.** Direct-stream playback does not interact with the official
YouTube advertising player; we do not guarantee ad-free playback and do not
bypass DRM or authentication (see `docs/compliance.md`). Segment categories
are restricted to the service's actual set (sponsor, intro, outro, selfpromo,
interaction, preview); unknown categories from the API are stored but only
the configured set is acted upon.

## ADR-011: Music Mode on the shared playback engine

**Decision.** Music Mode reuses the single libmpv engine and the yt-dlp
resolver unchanged; it differs only in what is requested and rendered. The
resolver asks for an audio-only format (`bestaudio/best`) and the engine sets
mpv's `vid=no` for the session, so no video frames are decoded or rendered —
the player page shows the track's thumbnail instead. Home gains a
Videos/Music switch backed by the same search infrastructure and result
components. Opening a track snapshots the visible list into a bounded
in-memory queue (200 entries max) that drives Previous/Next; repeat modes are
Off / One / All. Repeat One restarts the in-memory resolved stream directly
(never persisted); advancing to another track re-resolves because resolved
URLs expire.

**Why.** `docs/music.md` requires one playback controller, one active
session, and no second engine; audio-only output is the minimal way to cut
decode and memory cost while staying within the same (non-official,
disclosed) resolution path — it does not claim or imply additional legality
beyond the existing yt-dlp integration (`docs/compliance.md`).

**Consequences.** Music Mode inherits yt-dlp availability and failure modes;
audio-only fails exactly like video resolution fails (typed errors). The
mini-player and shuffle are not implemented. Music RAM/CPU targets in the
spec remain unmeasured until a benchmark session runs.

## ADR-012: Allow-by-default privacy filter in the shared HTTP client

**Decision.** A tiny in-process filter (`crates/core/src/privacy.rs`) classifies
URLs UltraTube itself fetches: exact-or-subdomain match against a fixed,
hand-maintained list of seven verified tracking/advertising hosts
(doubleclick.net, googlesyndication.com, google-analytics.com,
analytics.google.com, googletagmanager.com, adservice.google.com,
ads.youtube.com). Everything else is allowed — including all essential API,
thumbnail, and media hosts. The filter lives inside the shared reqwest client
(`Client::download_bytes`), is enabled by default
(`ULTRATUBE_PRIVACY_FILTER=off` opt-out), and keeps a session-only blocked
counter that is never persisted or shown yet.

**Why.** `docs/ad-block.md` P1 requires lightweight in-client filtering with
no proxy, no background daemon, no regex engine, and no new dependencies. The
blocklist covers hosts that can only ever appear as tracking endpoints in
discovered URLs; shared media delivery hosts are deliberately excluded so
playback and thumbnails can never be broken (§2.2/§3.1).

**Consequences.** The filter does not and cannot block YouTube in-stream
advertisements: those are part of the media stream handled by libmpv/yt-dlp,
which the filter deliberately does not touch, and no ad-blocking claim is
made anywhere (`docs/compliance.md`). Blocked requests fail with a generic
error (URL never echoed into logs). Settings UI + visible counter are P2,
pending the Settings page.
