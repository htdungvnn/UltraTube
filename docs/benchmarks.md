# Benchmarks

Methodology and measured results for the performance budgets in
`docs/implement_v1.0.md` section 7.

## Rules

1. Targets are hypotheses, not promises. Nothing below is claimed as measured
   unless it has a row in the results table with a platform and commit.
2. Record process-tree memory (including `yt-dlp` subprocesses while active),
   app-only RSS/working set, and GPU/media buffers where measurable.
3. Separate network/stream-resolution latency from UI startup and playback
   initialization.
4. Compare against Chrome/Edge on identical hardware, video, resolution,
   codec, duration, and network conditions.
5. Report median and worst observed values.

## Scenarios

| ID | Scenario |
|---|---|
| S1 | Cold start to interactive UI (no API key configured) |
| S2 | Cold start with Explore prefetch disabled (idle UI) |
| S3 | Search with fixed result count (25) after debounce |
| S4 | Explore page scrolled through 100 items |
| S5 | 1080p local file playback, 30 minutes |
| S6 | 4K local file playback, 10 minutes (if display/codec permit) |
| S7 | 20 consecutive video switches, then shutdown |
| S8 | Shutdown cleanup (process tree exits, RAM returns to system baseline) |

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
