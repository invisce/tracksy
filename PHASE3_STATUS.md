# Phase 3: lyrics and reactive stage

October 19, 2026. Version 0.3.0. This is a local implementation and preview; no external deployment or installer publication is authorized or performed.

## Implemented

- LRCLIB lookup by title, artist, album and duration. Only the selected recording is requested. Requests are serialized and throttled, honor `Retry-After`, time out after 12 seconds, and abort when the track changes. Response size and content type are checked.
- Persistent SQLite lyrics cache keyed by the recording signature. A cached recording works without a network request. Metadata changes select a new signature. Lyrics text is rendered as text, never HTML.
- Standard LRC, enhanced LRC and LRCLIB Lyricsfile YAML timing. Repeated timestamps, offsets, blank instrumental sections and malformed data are handled. Word/syllable highlighting uses supplied timestamps; line-only lyrics remain line-synced. Plain lyrics are readable and explicitly untimed. Missing, instrumental, loading and retry states stay inside the stage.
- Binary-search line selection, timed word fill, line-click seeking, depth-of-field focus, smooth line repositioning and reduced-motion support. The existing separate song/lyrics modes, single exits, seek bar and 3.5-second idle fade remain in place.
- Playback clock anchored to consumed audio frames, refreshed every 100 ms. The frontend waits for actual audio advancement before interpolating, caps interpolation at 120 ms, and holds at zero while the selected recording is being prepared. Loaded audio identity is checked independently of queue selection; an obsolete decode cannot replace a newer selected track. Buffered PCM is discarded on seeks and manual track changes using a generation/acknowledgement protocol. The producer skips writes until the callback has discarded the old samples; the callback never waits for the coordinator.
- Native stereo PCM tap after EQ/master gain, a lossy SPSC visualization ring, and a separate FFT worker. A 2,048-frame Hann window measures 20–120 Hz energy in both channels, including opposite-polarity stereo. Audio output never waits for visualization. No synthetic carrier or browser analyzer is used for native bass energy.
- Localized cover-colored WebGL aura behind the cover and a restrained halo inside fullscreen lyrics. Attack/release smoothing, hidden/offscreen suspension, reduced-motion behavior, resource disposal and a static fallback are included. A lost WebGL context uses the static fallback until the stage is remounted.

The browser preview remains silent, uses original fictional lyrics with explicit preview timing, and uses the existing illustrative waveform for its demonstration energy. Native tracks use LRCLIB timing and measured PCM energy. A missing hardware output is reported to the visual path as unavailable, producing a static glow.

## October 19 smoothness fixes

- All navigation captures one clipped workspace surface above the playback deck. Collection snapshots no longer escape over the transport. Rapid navigation discards obsolete transition callbacks. The Focus collection button is removed; the existing keyboard workspace presets remain.
- Queue rows move using keyed position animations; the compact queue also fades new entries in. Scrolling the virtual queue suppresses position animations. Expanded queue grid rows reserve the Now playing stage's actual height.
- Lyric focus keeps stable font sizes and word nodes, measures natural line heights, and moves/scales lines without relayout. The old conflicting fullscreen active-font rule is removed. Attribution stays above the fullscreen seek controls.
- One low-priority native waveform worker streams decoded packets instead of allocating full-song PCM. It backfills imported/restored local tracks, deduplicates requests, prioritizes the selected song, and yields background analysis between packets. Only foreground requests emit waveform events.
- Native waveform memory keeps 64 recent 384-bin results (about 300 KB); the frontend keeps 32 recent results. Persistent binary entries are 4,640 bytes per recording and validate file size, modification time, dimensions and finite sample values. Corrupt or stale entries are recomputed. Disk hits are not rewritten.
- Waveforms interpolate over 360 ms at fixed sample positions. Pending analysis dims the previous shape; a late result for another recording cannot replace the current waveform. Failed requests clear the stale shape and report inline.
- Large queue replacement uses one library query instead of one query per track. A separate one-recording PCM lookahead reuses decoded samples by reference for the next local track. Its retained entry is limited to 128 MiB; long/unknown recordings bypass lookahead. Cold arbitrary selections still require decoding.

## Artwork, local lyrics and layout update

- Cherry Blossom Pink (`#FFB7C5`) is the interface accent. The obsidian surfaces remain in place. The cover halo independently samples two colors from the cached artwork; neutral covers remain neutral. WebGL colors ease between tracks, and the CSS fallback uses the same colors.
- Track details occupy the top of the reading column beside the cover, with lyrics beneath. The footer includes a text-only title and artist summary. The library still shares the main scroll, and the existing inline drawers and fullscreen modes remain.
- Selected local recordings are checked for embedded lyrics before any LRCLIB memory/disk lookup or request. FLAC/Vorbis lyric tags, ID3 unsynchronized lyrics, embedded LRC, and millisecond ID3 SYLT are supported. Source-provided SYLT word timestamps are retained. MPEG-frame timestamps fall back to embedded plain text rather than invented timing.
- Native metadata/cover results use the existing SQLite cache with source-file and artwork size/mtime fingerprints. Tag parsing runs off the IPC thread and skips cover-art payloads; palette extraction reads the small cached cover. Existing imports work without re-importing, and later tag changes select a new cache entry. Audio files are never rewritten by this lookup.
- Browser inspection verified pink controls, changing cover palettes, WebGL rendering, lyrics below details, and the title/artist footer at the normal preview size and at 960 x 680. X-Ray expansion preserves the shared workspace/deck boundary.
- Cached covers register their exact canonical files with Tauri during restore, import and cover edits. This handles Windows app-data virtualization without exposing unrelated files. Missing images show the existing initial fallback. A native renderer check confirmed the previously rejected redirected cover loads; focused cache-boundary and fallback tests pass.

## Verification

- Frontend regression tests cover parsing/precision, unsafe text, missing/instrumental/plain states, actual seek-time selection, stale lookup cancellation, request errors/cooldown, cache behavior, clock freeze/drift, shader cleanup and the existing Phase 2 interactions.
- One heavily concurrent build/check run hit frontend test timeouts and a pre-existing 50 ms corrupt-file test assumption. The corrupt-file test now awaits its error event with a bounded deadline; serialized frontend/native runs passed without changing production timing.
- Native checks cover FFT band isolation, opposite-polarity stereo, bounded visualization backpressure, queued-PCM resets, rapid seek targets, cache validation, and the existing engine suite.
- The actual frontend network/parser path fetched LRCLIB's public documentation example and returned 47 synced lines. A later request timed out; both observations are retained in [verification/phase3-live-api.json](verification/phase3-live-api.json). No copyrighted lyric body is stored in that verification report.
- Browser inspection confirmed WebGL compiled, enhanced word spans follow seeking, the fullscreen stage has no overflow at the inspected viewport, and idle state makes the seek/transport footer inert and fades it out.
- `npm test -- --maxWorkers=1 --testTimeout=15000`: 64 tests passed across 17 files. Added coverage includes obsolete transition callbacks, stable lyric nodes, native waveform event/reply races, stale/error results, bounded waveform caches, and stalled playback clocks.
- `npm run check`: zero errors or warnings. The production frontend build passed.
- `cargo clippy -p tracksy --features desktop -- -D warnings`: passed.
- `cargo test --features desktop -- --test-threads=1`: 107 passed, comprising 26 library tests and 81 engine regression tests. Added coverage includes streaming waveform/cache recovery, cache bounds, background completion without event floods, shared PCM lookahead, large queue lookup, and new-track clock readiness.
- `npm run desktop:build`: built version 0.3.0 at `target/debug/tracksy.exe`, with production assets embedded and no installer.
- The initial Phase 3 executable launch evidence is retained in [verification/phase3-native-launch.json](verification/phase3-native-launch.json). The smoothness update's executable and cache observations are recorded in [verification/smoothness-native-launch.json](verification/smoothness-native-launch.json).

## Integration limits

The automated checks and browser observation do not prove acoustic alignment on the user's output device. A native listening check with a real imported song, live lyrics, hardware pause/seek and a device change remains outstanding. The provider can have missing records or intermittent timeouts. Word-level timing is available only for recordings whose source supplies it.

Phase 2's native startup/performance release targets remain unverified. Phase 4 now implements crossfade audio processing, the mini-player and listening history; see PHASE4_STATUS.md. A trained ML model and broader customization remain deferred.

API contract: [LRCLIB documentation](https://lrclib.net/docs). Format parsing uses the `yaml` package rather than a custom YAML parser.
