# tests/

End-to-end tests that need a display, a YouTube API key, or a real windowing
system live conceptually here. Because the workspace root is a virtual
manifest, headless integration tests live inside each crate instead:

- `crates/core` — model validation and formatting.
- `crates/youtube` — Data API response fixture parsing, ISO-8601 durations,
  quota accounting.
- `crates/storage` — SQLite history/favorites/settings round-trips, bounded
  thumbnail cache behavior.
- `crates/playback` — embed URL building, official IFrame command protocol,
  loopback embed server over real TCP.

Manual/performance test checklists (display, playback, memory) are documented
in `benches/`.
