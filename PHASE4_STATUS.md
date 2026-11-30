# Phase 4 — local implementation and acceptance

Date: October 21, 2026. The DSP, profiles, companion controls, compact player and listening ledger are implemented locally. This is a debug build for user testing, without an installer or external publication. Customization choices remain deferred.

## Implemented

- The coordinator blends two prepared stereo PCM decks through 256-point linear/equal-power envelopes. Timing, incoming cue, per-deck trims and a complementary 180 Hz bass handoff use the existing mix controls. Queue promotion waits for consumed outgoing PCM; the incoming clock includes its audible overlap. Pause retains the blend; seek/stop discard pending audio. An unprepared incoming deck skips the overlap rather than blocking the current deck.
- The ten-band native EQ retains its ramped processing and headroom protection. Its visual response is calculated from the actual 48 kHz, Q=1.4 filters. A keyboard-accessible two-axis pad shapes bass/tonal tilt; phone and desktop positions follow effective gains. Saved EQ/mix profiles live in SQLite, with crate > album > output binding precedence and manual overrides.
- A one-second default-output watcher reopens the hardware stream while retaining the PCM consumer and DSP state. Silent fallback advances no listening counters. The library scan, profile persistence, waveform requests and command dispatch run away from the window thread; frontend transport/queue requests preserve user order.
- Compact playback reuses the main window. It retains/restores its Win32 placement, size constraints, maximized/fullscreen and always-on-top state. Edge snapping and hover expansion use the monitor work area, including taskbars, scaled displays and negative coordinates.
- PocketStage is explicitly opt-in on a private LAN address. It serves local phone assets, lyrics, transport and two-finger tone controls. Pairing uses a fresh expiring token, validated Host/Origin, bounded requests, rate limits and a four-stream cap. Stop ends streams and revokes the link. Metadata/lyrics are rendered as text; local paths and the library are not exposed. No account, cloud service or firewall modification is added.
- The SQLite worker records actual consumed frames. A 30-second track audibility threshold qualifies plays; manual skips before 15 seconds feed three-consecutive-skip insights. Incoming overlap helps track qualification without doubling wall-clock totals. Generation boundaries retain first/final audio buffers, including hardware navigation. Seeking and paused time add no listening time.
- Statistics provides local totals, hourly listening, top tracks/artists, explained replay/skip/inactivity patterns and sessions separated by 30 minutes of inactivity. Session restoration preserves queue order and duplicate occurrence, position, volume, shuffle/repeat, EQ and mix. Normal close awaits a final ledger flush. No genre/BPM data or trained ML results are invented.

## Evidence

- Frontend: the full suite passed 75 tests; the native-request-order regression also passed in a focused run. Svelte check: zero errors/warnings. Final full-suite evidence is stored in `verification/phase4-frontend-tests.log`.
- Native: 65 desktop library tests passed; the explicit benchmark is separately ignored by normal test runs. All 81 existing backend integration tests passed under the headless feature configuration. Clippy with `-D warnings` passed for the desktop library.
- Coverage includes genuine PCM mixing, consumed-boundary handoff, pause/seek/stop, corrupt/unprepared incoming audio, saved shuffled order, hardware skip markers, exact 30-second accounting, overlap attribution, schema migration, session snapshots, profile validation/priority, LAN authentication/denial/stop, phone text safety/gestures and compact window geometry.
- Browser inspection checked the studio, tone controls, separate statistics view and compact layout at its 420 × 164 window size. Browser previews remain silent and use fictional music. Screenshots are in `design/phase4-*.png`.
- The local Windows debug executable built successfully and was launched for testing. Launch process state, log sizes and binary hash are recorded in `verification/phase4-final.json`. Native window visual inspection was unavailable through the current computer-use surfaces.

## Remaining acceptance limits

- Native acoustic quality/alignment, physical headphone switching, OS compact-window transitions and pairing from an actual phone remain manual acceptance checks. Automated processing tests and browser rendering do not prove these hardware behaviors.
- The 20,000-play, 1,000-track, 40-artist, 500-session SQLite benchmark measured roughly 217–244 ms for the complete uncached summary in a debug build. Its queries run on the ledger worker, away from playback and the window. The original sub-15 ms analytics target is not certified; see `verification/phase4-history-benchmark.json`.
- Native startup/resume and memory release targets from earlier phases remain unverified. Abrupt process termination may lose the most recent partial-second ledger update; normal close flushes it. Very rapid multiple track changes between observations can exceed the retained single prior-generation boundary.
- Spotify still uses the repository's existing mock provider. Live Spotify Premium playback is not certified by this work. Word timing depends on the supplied lyric metadata/provider. Later visual customization, trained ML and the final Windows packaging/audit are outside this phase.
