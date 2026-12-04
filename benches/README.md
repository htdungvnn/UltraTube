# benches/

Benchmark methodology and results for the performance budgets in
`docs/implement_v1.0.md` section 7 and the competitive benchmark system in
`docs/competitive_design_v1.0.md` section 10.

- `methodology.md` — controlled scenarios (S1–S10), competitors, metrics, and
  output format.
- `macos/`, `windows/` — per-platform result files. They stay empty until real
  measurement sessions happen on target hardware; the Linux CI host is
  headless and cannot produce platform KPI numbers, and no results are
  fabricated for it.

## Rule

Never claim a performance improvement without a measurement recorded in the
results directories. Never report estimated metrics as measured values.
