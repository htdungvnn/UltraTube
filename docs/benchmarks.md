# Benchmarks

Methodology and measured results for the performance budgets in
`docs/implement_v1.0.md` section 7 and the competitive benchmark system in
`docs/competitive_design_v1.0.md` section 10.

The full controlled methodology (scenarios S1–S10, competitors, metric list,
output format) lives in `benches/methodology.md`; result files belong in
`benches/<platform>/` and stay empty until real measurement sessions run on
target hardware.

## Rules

1. Targets are hypotheses, not promises. Nothing below is claimed as measured
   unless it has a row in the results table with a platform and commit.
2. Record process-tree memory (including `yt-dlp` subprocesses while active),
   app-only RSS/working set, and GPU/media buffers where measurable.
3. Separate network/stream-resolution latency from UI startup and playback
   initialization.
4. Compare against Chrome/Edge and the native competitors listed in the
   competitive design on identical hardware, video, resolution, codec,
   duration, and network conditions.
5. Report median and worst observed values.
6. Never display estimated metrics as measured values in the UI; diagnostics
   that cannot be measured on a platform are labeled unavailable.

## Environment

To be filled per measurement: OS version, CPU, RAM, GPU, display refresh rate,
network type, app build (`cargo build --release` commit hash), baseline
browser version.

## Results

No results are recorded yet: the current development host is a headless Linux
CI environment without a display, GPU, or audio output, and the target
platforms (macOS, Windows) have not had a measurement session. Per the
spec's measurement rules, no performance claims are made.

| Date | Commit | Platform | Scenario | Metric | Median | Worst | Notes |
|---|---|---|---|---|---|---|---|
| — | — | — | — | — | — | — | — |

## Release-profile checks performed so far

- The release profile (`opt-level = 3`, `lto = "thin"`, `codegen-units = 1`,
  `panic = "abort"`, `strip = true`) is the spec-mandated baseline. Any change
  to these knobs must come with before/after numbers from S1/S3/S5 on the same
  machine; the knobs are not tuned by intuition.

## Recommendation latency (personalization spec targets)

The personalization spec sets targets of < 50 ms baseline / < 20 ms stretch
for on-demand ranking (excluding external retrieval) and < 100 ms / < 50 ms
for the UI update. The ranker is pure CPU over a bounded candidate pool
(~50 items) measured only in a real session; no values are claimed before
then. Ranking runs on `spawn_blocking`, never on the UI thread.

## Adaptive performance policy

Per the competitive design's implementation rule, the Adaptive Performance
Engine is NOT implemented ahead of baselines. What exists today is a set of
static resource budgets selected by the user-facing performance mode
(Performance / Balanced / Ultra Eco, see `crates/core/src/config.rs`), applied
to thumbnail prefetch concurrency and the bounded thumbnail cache. Adaptive
policies are added only when benchmark sessions demonstrate benefits
(competitive design Phase 6).
