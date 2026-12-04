# benches/

Benchmark harness and methodology for the performance KPIs in the README
(section 6 and 14).

## Rule

Never claim a performance improvement without a measurement recorded here.

## Methodology

Benchmark against a Chrome/Edge baseline with identical hardware, video,
resolution, codec, playback duration, and network conditions.

Measure:

- cold startup (time from exec to first painted frame)
- idle RAM / search RAM / playback RAM / process-tree memory
- idle CPU, GPU usage, dropped frames, buffering
- resource cleanup after closing a video (RAM returns to baseline)

Scenarios: idle, search/explore, 1080p playback, 4K playback, repeated video
switching, long sessions.

Recording: append rows to `results.tsv` with columns
`date, commit, platform, scenario, metric, value, notes`. A benchmark run is
only valid when the machine is idle and the same conditions as the baseline
are used.

## Current baseline

To be recorded on target hardware (macOS / Windows). The Linux dev host used
for CI cannot produce the platform KPI numbers (no GPU, no display, no
playback), so no baseline values are claimed here yet.
