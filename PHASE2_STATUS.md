# Phase 2 acceptance record

Updated October 19, 2026. The approved Phase 2 implementation is complete. Native release certification remains open for startup timing and an end-to-end listening check. Nothing has been published or installed system-wide.

## Delivered

| Area | Implemented behavior | Evidence |
| --- | --- | --- |
| Desktop shell | Svelte 5 workspace in Tauri 2 / WebView2, custom window controls, original local artwork and fonts | Frontend build; Windows desktop build |
| Collection | Shared scrolling including Now Playing, bounded track and vinyl-spine rendering, grouping, technical rows, ratings, manual and Smart Crates | Frontend regression tests; browser reached track 10,000 with 14 track rows rendered |
| Navigation | Inline expanding search/results, queue replacing the lyrics column, anchored Audio X-Ray, dedicated Statistics view; no app popup windows | Component tests and saved UI previews |
| Immersive views | Separate cover and lyrics modes, one exit per mode, lyrics seek bar and controls fade after 3.5 seconds | Keyboard, idle/wake and navigation regression tests |
| Search | Cached normalized index, literal punctuation, accent folding, token and fuzzy matching; keyboard command actions | Source benchmark on 10,000 tracks; browser `prcln` finds Porcelain |
| Native bridge | Real local imports, stable file identities, embedded tags, cached WebP artwork, real three-band FFT waveform, engine queue/control/events | Native tests include an actual tagged WAV import and artwork decode/read-back |
| Persistence | SQLite library and workspace, recovery JSON copy, queue/active track/seek/volume/layout/scroll/settings restoration, close-time flush | Native corruption/recovery test and frontend restoration tests |
| Startup | Inline waveform morph into the ribbon on cold boot; restored sessions skip the splash animation; reduced motion supported | Boot tests and browser hydration observations |
| Audio tools already approved | EQ, preamp, balance and tagged ReplayGain wired to native processing; numeric preamp/balance controls and individual resets | Native DSP tests and frontend interaction tests |
| Overlap editor | Dot-to-marker expansion, inline examination, gear/settings sections, On/Off and per-parameter resets | Frontend tests; explicitly visual-only until crossfader implementation |

The user's later UI decisions supersede the earlier handoff's orbiting artwork, radial menus and overlay ideas. Statistics remains a collection summary with an unavailable listening-history state. Its redesign and ML-assisted insights are deferred by user direction.

## Verification

- `npm test`: 43 tests passed in 9 files.
- `npm run check`: no errors or warnings.
- `npm run build`: production frontend built successfully.
- `cargo test -p tracksy --features desktop -- --test-threads=1`: 93 tests passed, comprising 12 library tests and 81 engine integration/regression tests.
- `cargo clippy -p tracksy --features desktop -- -D warnings`: passed.
- `npm run desktop:build`: Windows debug application with embedded production assets, without an installer. Executable: `target/debug/tracksy.exe`.
- Native launch smoke check: the executable remained responsive, produced no stderr output, created its SQLite store, and saved a version-1 JSON workspace through the real frontend/native IPC path. The probe was then stopped. Hash and observations: [verification/phase2-native-launch.json](verification/phase2-native-launch.json).
- `npm run verify:phase2`: reproducible source-function benchmark; Node 24 required. Raw results: [verification/phase2-core.json](verification/phase2-core.json).
- Rendered browser observations: [verification/phase2-browser.json](verification/phase2-browser.json). These are distinct from the legacy opaque-box tests' independent harness models.

The project pins the installed Windows MSVC Rust toolchain in `rust-toolchain.toml`. This resolved the prior GNU desktop test executable's Windows loader failure without changing the machine's global Rust default. Vite ignores Rust source/build folders to avoid watching compiler output.

## Performance boundaries

The latest 10,000-track source benchmark measured search p95 below 4.5 ms across its queries. Index construction plus the first query took about 27.9 ms; that cold cost is reported separately. Session-model restoration p95 was about 1.1 ms. These are Node measurements, not end-to-end native startup claims.

One rendered scrolling sample had a 16.7 ms median, 16.8 ms p95, and no frame over 33.4 ms, with at most 19 track rows rendered. A later sample under variable compiler load had slower frames; the raw report retains it. Reaching the end left 14 rendered track rows, including the final track (ARIA row 10,005 includes five group headings).

After the final frontend optimization, two production-browser warm hydration observations were 128.1 ms and 52.5 ms. Timing starts at Svelte mount and excludes operating-system launch, WebView creation and module loading. Earlier observations under compilation load were slower and remain in the report. This does **not** establish a dependable sub-100 ms native warm resume or sub-500 ms native cold boot. Those release targets remain unverified.

## Remaining outside this phase

Live lyric sourcing/timing, bass-reactive shaders, audible crossfading and bass handoff, mini-player behavior, listening ledger and ML insights remain later-phase work. Browser audio is intentionally silent and labeled as a design preview. Native automated checks do not replace a human listening check or prove live Spotify authentication/streaming. Packaging and external deployment have not been performed.
