# Benchmarks

Methodology and measured results for the performance budgets in
`docs/implement_v1.0.md` section 7 and the competitive benchmark system in
`docs/competitive_design_v1.0.md` section 9.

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

Development-host measurements (2026-12-04). Environment: containerized Linux
x86_64, 2 vCPU, Xvfb virtual display with software GL (llvmpipe) — no real
GPU or audio. Build: `cargo build --release -p ultratube --features
native-playback`, `opt-level = "s"`, fat LTO, stripped. These numbers are
indicative only (virtual display, shared CPU); target-platform sessions are
still required.

| Date | Commit | Platform | Scenario | Metric | Median | Worst | Notes |
|---|---|---|---|---|---|---|---|
| 2026-12-04 | 73d74da + fixes | Linux x64 (Xvfb, llvmpipe) | S1 cold launch to window | window-up latency | 0.37 s | 0.69 s | 3 runs; `xdotool` poll, release build; below the <1 s target |
| 2026-12-04 | 73d74da + fixes | Linux x64 (Xvfb, llvmpipe) | Idle after startup | app RSS | ~192 MB | 195 MB | software-GL framebuffers inflate this; `<80 MB` remains NOT VERIFIED on real GPUs |
| 2026-12-04 | 73d74da + fixes | Linux x64 | Executable size (native-playback) | stripped binary | 20.6 MB | — | `opt-level = "s"`; all shared libs external (Linux ZIP is not portable by design) |
| 2026-12-04 | 73d74da + fixes | Linux x64 | Executable size (native-playback) | stripped binary | 19.1 MB | — | `opt-level = "z"` comparison build; ~7% smaller executable; rejected — size-only win, no UI-render speed evidence, decode lives in native FFmpeg/libmpv regardless |

Idle CPU was not sampled meaningfully under Xvfb: without vsync the femtovg
renderer redraws unthrottled, so any idle-CPU figure from this environment
would misrepresent the app. Requires a real display session (S2).

## Release-profile checks performed so far

- The release profile is `opt-level = "s"`, `lto = "fat"`, `codegen-units = 1`,
  `panic = "abort"`, `strip = true`. 2026-12-04: `opt-level = "z"` was built
  and compared (see results table): 19.1 MB vs 20.6 MB executable. Kept `"s"`:
  the ~7% executable saving is minor next to the bundled libmpv/FFmpeg
  runtime, and no S1/S3/S5 runtime comparison was run on target hardware.
  Any change to these knobs must come with before/after numbers from
  S1/S3/S5 on the same machine; the knobs are not tuned by intuition.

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
