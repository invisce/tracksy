# Project: Tracksy Desktop Music Player

## Architecture
Tracksy is an audiophile-grade, distraction-free desktop music player for Windows built with Tauri v2, Rust, and Svelte 5.
- **Audio Engine Core**: Multi-threaded Rust audio pipeline maintaining a persistent 48,000 Hz stereo `f32` CPAL/WASAPI master stream. Integrates Symphonia for local lossless decoding (FLAC, MP3, WAV) and librespot for Spotify Premium 320 kbps stream decryption.
- **Concurrency & Real-Time Safety**: 4-Tier Thread Separation model. Non-blocking async Tokio IPC (Tier 1), Queue Coordinator (Tier 2), real-time lock-free audio callback consuming from `rtrb` SPSC ringbuffers (Tier 3), and network downloader (Tier 4).
- **Windows Integration**: Hardware media keys and flyout metadata via Souvlaki (SMTC); secure Spotify developer credentials via Windows Credential Manager (`keyring` windows-native); WebView2 Chromium 120 FPS GPU acceleration flags.
- **High-Performance UI**: Svelte 5 Runes (`$state`, `$derived`, `$effect`), Tailwind CSS, pure Svelte 5 $O(1)$ virtualized track table (10,000+ items at 60+ FPS), warm-resume in <100ms (`session_state.json` + SQLite), cold boot waveform splash in <500ms, sub-16ms command palette (Ctrl+K), and custom `asset://` protocol for cached WebP thumbnails.
- **Lyrics & Visuals**: LRCLIB API client with multi-tier EBNF AST parser, local SQLite lyrics cache, clock-anchored IPC timing with sub-50ms client interpolation, docked card + 250ms Theater View with DoF blur and countdown orbs, lock-free 20–120 Hz FFT bass energy extraction via `rustfft`, and localized WebGL fragment shaders with zero-leak teardown.
- **Audiophile DSP & Analytics**: 10-band parametric IIR biquad filter bank (Direct Form II Transposed) with interactive frontend curve editor, dual-buffer crossfader with 256-point Bézier LUTs, edge-snapping always-on-top mini-player, and private SQLite listening ledger (>30s playbacks) with sub-15ms Wrapped analytics queries.

## Code Layout
```
d:\Coding\tracksy\
├── Cargo.toml                       # Root workspace or package manifest
├── package.json                     # Frontend dependencies and scripts
├── svelte.config.js                 # Svelte 5 configuration
├── vite.config.ts                   # Vite configuration
├── tailwind.config.ts               # Tailwind CSS styling
├── src-tauri/
│   ├── Cargo.toml                   # Tauri v2 backend dependencies
│   ├── tauri.conf.json              # Tauri v2 window, asset, and capability config
│   ├── src/
│   │   ├── main.rs                  # Application entry point & WebView2 flag injection
│   │   ├── lib.rs                   # Tauri plugin registration & builder setup
│   │   ├── audio/                   # Audio core, CPAL stream, resampler, ringbuffers
│   │   ├── queue/                   # Unified hybrid queue & lookahead prefetcher
│   │   ├── decoders/                # Symphonia local file decoders (FLAC, MP3, WAV)
│   │   ├── spotify/                 # Librespot session, stream decryption, auth
│   │   ├── smtc/                    # Souvlaki Windows SMTC & HWND extraction
│   │   ├── credentials/             # Windows Credential Manager keyring storage
│   │   ├── dsp/                     # 10-band biquad IIR EQ & LUT crossfader
│   │   ├── lyrics/                  # LRCLIB client, AST parser, sync clock
│   │   ├── storage/                 # SQLite connection, migrations, ledger, cache
│   │   └── commands/                # Tauri v2 IPC command handlers
├── src/
│   ├── app.html                     # Inlined waveform splash canvas
│   ├── app.css                      # Tailwind base styles
│   ├── main.ts                      # Frontend entry point
│   ├── lib/
│   │   ├── stores/                  # Svelte 5 universal rune stores
│   │   ├── components/
│   │   │   ├── table/               # VirtualTrackTable.svelte (10k items)
│   │   │   ├── player/              # BottomPlayerBar.svelte, MiniPlayer.svelte
│   │   │   ├── lyrics/              # DockedLyricsCard.svelte, TheaterView.svelte
│   │   │   ├── dsp/                 # EqualizerCurveEditor.svelte, CrossfaderCurve.svelte
│   │   │   ├── palette/             # CommandPalette.svelte (Ctrl+K)
│   │   │   ├── shaders/             # LocalizedShaderCanvas.svelte
│   │   │   └── stats/               # WrappedDashboard.svelte
│   │   └── api/                     # Tauri IPC client adapters
```

## Feature Inventory
| # | Feature | Description | Milestone | Source |
|---|---------|-------------|-----------|--------|
| 1 | Multi-threaded Audio Core | CPAL WASAPI persistent 48kHz stereo stream, 4-tier thread separation | M1 | R1 |
| 2 | Local Lossless Decoding | Symphonia decoding of FLAC, MP3, and WAV with delay/padding trimming | M1 | R1 |
| 3 | Spotify Stream Decryption | Librespot 320 kbps Vorbis decryption and chunk streaming | M1 | R1 |
| 4 | Unified Hybrid Playback Queue | Uniform representation of local and streaming tracks | M1 | R1 |
| 5 | Non-interruptive Shuffle | Fisher-Yates shuffle pinning active track to index 0 | M1 | R1 |
| 6 | Repeat Mode State Machine | Off, All, One repeat handling | M1 | R1 |
| 7 | Zero-Latency Gapless Playback | Lookahead prefetching & boundary sample switching | M1 | R1 |
| 8 | Windows SMTC Integration | Souvlaki hardware media keys and OS flyout metadata via HWND | M1 | R1 |
| 9 | Spotify Onboarding & Keyring | User-supplied Client ID/Secret stored in Windows Credential Manager | M1 | R1 |
| 10 | Tauri v2 Shell & WebView2 Flags | Borderless window, GPU acceleration, 120 FPS Chromium arguments | M2 | R2 |
| 11 | Svelte 5 Runes Reactivity | Universal `.svelte.ts` state management ($state, $derived, $effect) | M2 | R2 |
| 12 | 10,000+ Virtual Track Table | Pure Svelte 5 $O(1)$ virtualizer maintaining 60+ FPS | M2 | R2 |
| 13 | Sub-100ms Warm Resume | Dual-tier persistence (session_state.json + SQLite app_state) | M2 | R2 |
| 14 | Sub-500ms Cold Boot Splash | Inlined canvas waveform transitioning into bottom player bar | M2 | R2 |
| 15 | Ctrl+K Command Palette | In-memory indexed fuzzy search with sub-16ms response | M2 | R2 |
| 16 | Custom `asset://` Protocol | Asynchronous streaming of cached WebP album thumbnails | M2 | R2 |
| 17 | LRCLIB Synced Lyrics Parser | EBNF AST parser for syllable-, word-, and line-synced lyrics | M3 | R3 |
| 18 | Local SQLite Lyrics Cache | Fast offline caching of parsed lyrics in SQLite | M3 | R3 |
| 19 | Clock-Anchored Lyrics Sync | Discrete timing events with sub-50ms client-side interpolation | M3 | R3 |
| 20 | Dual-Mode Karaoke Stage | Docked card & 250ms Theater View with DoF blur and countdown orbs | M3 | R3 |
| 21 | Lock-Free 20-120Hz FFT Extract | Real-time bass energy extraction via rustfft + rtrb ringbuffer | M3 | R3 |
| 22 | Localized WebGL Fragment Shaders | Audio-reactive shaders with zero GPU memory leak lifecycle | M3 | R3 |
| 23 | 10-Band Biquad Parametric EQ | Direct Form II Transposed IIR filter bank with zipper noise ramp | M4 | R4 |
| 24 | Interactive Frontend EQ Curve | Real-time complex magnitude curve editor in Svelte 5 | M4 | R4 |
| 25 | Dual-Buffer Crossfader | 256-point Bézier LUT crossfading across local and Spotify tracks | M4 | R4 |
| 26 | Desktop Mini-Player Window | Edge-snapping always-on-top window with hover expansion | M4 | R4 |
| 27 | Private SQLite Listening Ledger | Record playbacks exceeding 30 seconds with metadata | M4 | R4 |
| 28 | Local Wrapped Analytics | Sub-15ms queries for top artists, top tracks, heatmaps, ratio | M4 | R4 |
| 29 | E2E Opaque-Box Test Suite | Comprehensive Tiers 1-4 test suite covering all features | M_E2E | TEST |
| 30 | Final Integration & E2E Validation | 100% pass of E2E suite and adversarial coverage hardening | M_FINAL | R1-R4 |

## Milestones
| # | Name | Scope | Dependencies | Status |
|---|------|-------|-------------|--------|
| M_E2E | E2E Testing Track | Independent opaque-box test infrastructure and Tiers 1-4 test suite | none | DONE |
| M1 | Headless Audio Engine & Unified Queue | Backend audio core, decoders, librespot, SMTC, keyring | none | PASSED per re-audit; 81 engine regression tests pass October 19 |
| M2 | Instant Vault Shell & Svelte 5 UI | Tauri v2 shell, Svelte 5 virtual table, warm resume, command palette, asset protocol | M1 (interface contracts) | IMPLEMENTED; native timing/listening release checks remain open. See PHASE2_STATUS.md |
| M3 | Syllable-Level Karaoke Stage & Shaders | LRCLIB lyrics parser, timing sync clock, theater view, FFT bass extract & WebGL shaders | M1, M2 | IMPLEMENTED locally; native listening/alignment check remains open. See PHASE3_STATUS.md |
| M4 | Audiophile DSP Studio, Mini-Player & Stats | 10-band biquad EQ, LUT crossfader, desktop mini-player, SQLite ledger & Wrapped stats | M1, M2 | IMPLEMENTED locally; hardware and release-performance acceptance remain open. See PHASE4_STATUS.md |
| M_FINAL | Final E2E Test Pass & Adversarial Hardening | Pass 100% of E2E tests, Tier 5 adversarial hardening, forensic integrity audit | M_E2E, M1, M2, M3, M4 | PLANNED |

## Interface Contracts

### Audio Engine ↔ Queue Coordinator (M1)
- Commands: `crossbeam_channel::bounded(64)` with `AudioCommand`: `Play`, `Pause`, `Toggle`, `Stop`, `Seek(u64)`, `SetVolume(f32)`, `Load(Vec<QueueTrack>, usize)`, `SetShuffle(bool)`, `SetRepeat(RepeatMode)`.
- PCM Data Transfer: `rtrb::Producer<f32>` pushing interleaved 48,000 Hz stereo `f32` samples into real-time CPAL callback.
- Events: `crossbeam_channel::bounded(128)` with `AudioEvent`: `StateChanged(AudioPlaybackState)`, `TrackChanged(Option<QueueTrack>)`, `QueueUpdated(QueueSnapshot)`, `Error(AudioError)`.

### Tauri v2 IPC ↔ Svelte 5 Frontend (M1 ↔ M2)
- Commands:
  - `audio_play() -> Result<(), String>`
  - `audio_pause() -> Result<(), String>`
  - `audio_toggle() -> Result<bool, String>`
  - `audio_seek(position_ms: u64) -> Result<(), String>`
  - `audio_set_volume(volume: f32) -> Result<(), String>`
  - `queue_load(tracks: Vec<QueueTrack>, start_index: usize) -> Result<(), String>`
  - `queue_set_shuffle(enabled: bool) -> Result<bool, String>`
  - `queue_set_repeat(mode: RepeatMode) -> Result<RepeatMode, String>`
  - `queue_get() -> Result<QueueSnapshot, String>`
  - `spotify_save_credentials(client_id: String, client_secret: String) -> Result<(), String>`
  - `spotify_get_status() -> Result<SpotifyAuthStatus, String>`
- Events Emitted from Rust:
  - `tracksy://playback-state`: `{ status, position_ms, duration_ms }`
  - `tracksy://track-changed`: `{ track, index, has_next, has_prev }`
  - `tracksy://queue-updated`: `{ tracks, current_index, is_shuffled, repeat_mode }`

### Audio Callback ↔ Lyrics & Shaders (M1 ↔ M3)
- Timing Events: `tracksy://timing-clock` `{ event_type: "play"|"pause"|"seek"|"track_change", position_ms: u64, system_time_ms: u64, rate: f32 }` + 2.0s drift heartbeat.
- FFT Energy Transfer: SPSC `rtrb` ringbuffer feeding 2,048-sample blocks into `rustfft` worker, emitting normalized 20–120 Hz energy float `[0.0, 1.0]` at 60 Hz to frontend canvas via `tracksy://fft-energy`.

### DSP Equalizer & Crossfader (M1 ↔ M4)
- EQ Filter Bank: Direct Form II Transposed cascaded biquads on real-time audio thread. Coefficient updates passed via atomic pointers or lock-free command queue.
- Crossfader: Dual-slot decoding (`Slot A` and `Slot B`) with 256-point Bézier LUT multipliers.
- Listening Ledger: Audio thread emits `PlaybackFinished(track_id, duration_ms)` to background SQLite worker; transactions written to `listening_history` in WAL mode if duration $\ge 30\text{s}$.
