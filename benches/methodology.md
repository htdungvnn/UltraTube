# Benchmark Methodology

This document defines how UltraTube performance numbers are measured. Per the
competitive design spec (`docs/competitive_design_v1.0.md` section 10), only
actual, reproducible results may be published; nothing in this repository
contains fabricated measurements.

## Competitors

- Google Chrome
- Microsoft Edge
- FreeTube
- Serein (Rust + Slint + libmpv)
- Stream Tube (Rust + GPUI + libmpv)
- UltraTube

## Scenarios

| ID | Scenario |
|---|---|
| S1 | Cold startup (first launch after boot, no cached state) |
| S2 | Idle application (no media, no network) |
| S3 | Search with a fixed result count (25) after debounce settles |
| S4 | Continuous scrolling through ≥100 list rows |
| S5 | 1080p playback, 10 minutes |
| S6 | 4K playback, 10 minutes (if display + codec permit) |
| S7 | 20 consecutive video switches |
| S8 | 30-minute playback session |
| S9 | Background idle while a video plays in the background |
| S10 | Application shutdown and resource release |

## Controlled variables

Every compared run must use identical:

- Hardware (CPU, RAM, GPU, storage model)
- Operating system and version
- Video source, resolution, codec, and bitrate
- Playback duration
- Network conditions (or a fully local file for S5/S6/S8)

## Recorded metrics

- Median and worst startup latency
- Peak and steady-state RAM (process tree, including `yt-dlp` subprocesses
  while active, plus GPU/media buffers where measurable)
- CPU utilization (idle and during each scenario)
- GPU utilization where measurable
- Dropped frames and buffering events (from mpv's own counters — measured,
  never estimated)
- Power consumption where measurable

## Output layout

```text
benches/
├── macos/
│   ├── startup.json
│   ├── idle.json
│   ├── 1080p.json
│   └── 4k.json
├── windows/
│   ├── startup.json
│   ├── idle.json
│   ├── 1080p.json
│   └── 4k.json
└── methodology.md
```

Each JSON file records: date, commit hash, machine spec, scenario ID, and the
metric rows above. A run without its environment metadata is invalid.

## Rules

1. Never report "X times lighter/faster" without measured results and the
   methodology above.
2. Separate network/stream-resolution latency from UI startup and playback
   initialization.
3. Change one optimization variable at a time when diagnosing regressions.
4. Results directories stay empty until real measurement sessions happen on
   the target platforms (macOS, Windows). The headless Linux CI host cannot
   produce these numbers and no values are claimed from it.
