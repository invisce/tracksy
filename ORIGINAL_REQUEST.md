# Original User Request

## Initial Request — 2026-10-17T19:47:12Z

A native-speed, distraction-free desktop music player for Windows built with Tauri v2, Rust, and Svelte 5, pairing Spotify Premium streaming and local lossless audio playback with syllable-synced lyrics, bass-reactive WebGL shaders, a 10-band DSP studio, and a local listening statistics vault.

Working directory: d:\Coding\tracksy
Integrity mode: development

## Requirements

### R1. Headless Audio Engine & Unified Hybrid Queue
- Implement a multi-threaded Rust audio core using Rodio, CPAL, and librespot for Spotify Premium 320 kbps stream decryption alongside Symphonia / Rodio local file decoding (FLAC, MP3, WAV).
- Treat streaming tracks and local disk files identically in a unified playback queue with shuffle, repeat, and gapless transitions.
- Integrate Windows System Media Transport Controls (SMTC) via Souvlaki for hardware media keys (Play/Pause, Next, Prev) and thumbnail/title OS integration.
- Provide a secure onboarding flow for user-supplied Spotify Developer Client ID / Secret with local credential storage via Windows Credential Manager / keyring.

### R2. Instant Vault Shell & High-Performance UI
- Build a fine-grained reactive UI using Svelte 5 (Runes) and Tailwind CSS inside Windows WebView2 rendering at 120 FPS.
- Virtualize track tables capable of scrolling 10,000+ songs smoothly without DOM lag.
- Implement warm-resume state persistence: save the active view, queue, and color palettes to SQLite / disk to launch in under 100 milliseconds.
- Implement a keyboard-first command palette (Ctrl+K) for instant navigation across playlists, audio devices, and equalizer presets.
- Serve cached WebP album thumbnails through a custom Tauri local asset protocol (`asset://`).

### R3. Syllable-Level Karaoke Stage & Localized Shaders
- Integrate the LRCLIB API to fetch and parse syllable-level, word-level, and line-level synced lyrics with local SQLite caching.
- Synchronize lyrics via clock-driven timing events (emitted on play/pause/seek, interpolated client-side) to eliminate IPC bridge saturation.
- Implement dual-mode display: a Docked Right-Hand Card and a smooth 250ms transitioning Full-Window Theater View with depth-of-field blur on non-active lines and instrumental break countdown orbs.
- Extract real-time 20–120 Hz low-frequency energy via Rust FFT and feed it into localized WebGL fragment shaders in the Now Playing card and Theater background.

### R4. Audiophile DSP Studio, Mini-Player & Local Stats Vault
- Implement a 10-band parametric equalizer in Rust (biquad IIR filter bank) with customizable Q-factor and pre-configured presets, surfaced via an interactive frontend curve editor.
- Implement dual-buffer software crossfading with custom user-drawn fade curves across both local and streaming tracks.
- Build an edge-snapping, always-on-top desktop mini-player window that contracts on cursor leave and expands playback controls on hover.
- Record every playback exceeding 30 seconds into a private SQLite listening ledger, powering a local "Wrapped" analytics dashboard (top artists, listening heatmaps, local vs streaming ratio).

## Acceptance Criteria

### Audio & Playback Core
- [ ] `cargo check` and `cargo test` pass with zero compilation errors and zero warnings across the Rust backend crates.
- [ ] Local FLAC, MP3, and WAV files load, decode, and play continuously without stuttering or audio artifacts.
- [ ] Spotify authentication successfully establishes a librespot session using personal developer credentials and streams 320 kbps audio.
- [ ] Hybrid queue seamlessly transitions from a local file to a Spotify stream and vice versa without audio thread deadlocks or crashes.
- [ ] Windows SMTC correctly reflects playing state, track title, artist, and responds to keyboard Play/Pause/Next/Prev keys.

### UI & Performance
- [ ] Frontend builds without TypeScript or bundling errors (`npm run build`).
- [ ] Track table renders 10,000 virtual items maintaining 60+ FPS during rapid mouse-wheel scrolling.
- [ ] Global command palette opens on `Ctrl+K`, filters actions/playlists within 16ms, and executes selections immediately.
- [ ] App cold boot waveform splash transitions into the bottom playback bar in under 500ms; warm boot resumes previous queue state instantly.

### Lyrics & Shaders
- [ ] Synced lyrics parser accurately interprets line and syllable timestamps from LRCLIB format.
- [ ] Active syllable highlights trigger with sub-50ms visual sync accuracy relative to audio playback position.
- [ ] WebGL fragment shader runs strictly localized inside designated containers without GPU memory leaks or full-window redraw overhead.

### DSP & Analytics
- [ ] 10-band EQ adjustments produce audible and measurable frequency response changes in real time.
- [ ] Playbacks over 30s are recorded into the SQLite database with timestamp, track ID, source type, and duration.
- [ ] Statistics dashboard displays top tracks, play counts, and listening heatmaps querying SQLite with sub-100ms response time.

## User Directives & Constraints (Permanent)
- **Full UI Control**: The user explicitly requires full control over how the UI is made. The team must NOT make unilateral UI design/architectural decisions. All wireframes, component layouts, visual styling, typography, and interaction patterns must be presented to and approved by the user interactively before being locked in.
- **GitHub Access Authorized**: The user explicitly authorized GitHub repository dependencies. Cargo is configured with `git-fetch-with-cli = true` in `.cargo/config.toml` to route all repository clones through system `git.exe`.
- **Project Halted Awaiting User UI/UX Design**: The user explicitly commanded: "lets halt for now. i will let you know about the ui/ux design". All work is completely frozen. Do NOT proceed to Milestone 2 or write frontend code until the user provides the UI/UX design specifications.



## 2026-10-17T20:17:02Z

ADJUSTMENT DIRECTIVE FOR ORCHESTRATOR & WORKER_M1:

Issue:
`worker_m1` is encountering Cargo stalls caused by Git repository dependencies:
`warning: spurious network error: SSL peer certificate or SSH remote key was not OK (schannel: SEC_E_UNTRUSTED_ROOT (0x80090325))` when attempting to fetch `https://github.com/librespot-org/librespot.git`.

Mandatory Resolution:
1. Do NOT use git repository sources (`git = "https://github.com/..."`) in `Cargo.toml`.
2. Use standard published crates from crates.io (e.g. `librespot = "0.4"` or `"0.5"`) or locally cached crates from `~/.cargo/` (which worker_m1 already mapped in `cached_crates.txt`).
3. Decouple Spotify stream transport behind a clean Rust trait (`StreamSource` / `SpotifyStreamProvider`) with a functional local mock/stub fallback alongside the librespot implementation, so that `cargo check` and `cargo test` pass offline with 0 network calls and 0 git clones.
4. Remove git-locked entries from `Cargo.lock` if they trigger network retries during `cargo check`.


## 2026-10-17T20:22:55Z

USER PERMISSION GRANTED FOR GITHUB ACCESS:

The user has explicitly granted full permission to use GitHub dependencies and git sources.
Network and Git connectivity have been verified (git ls-remote and GitHub API return 200 OK).
`d:\Coding\tracksy\.cargo\config.toml` has been established with:
```toml
[net]
git-fetch-with-cli = true
```
This routes all Cargo git operations through the system's verified `git.exe` instead of Schannel libgit2, resolving the previous certificate error.

`worker_m1` and all subagents are hereby authorized to use GitHub repository sources (e.g. librespot from git) or published crates as best suited for the architecture. Proceed at full speed.


## 2026-10-17T20:49:49Z

MANDATORY SKILL ARSENAL ACTIVATION DIRECTIVE:

The user has explicitly confirmed and requested that all agents and workers actively leverage the full skill arsenal:

1. Curated UI/UX & Design Skills (Mandatory for Milestone 2 & beyond):
   - `frontend-design`: Distinctive, thoughtful, non-generic typography, layouts, and art direction.
   - `apple-hig`: 44x44px minimum touch targets, fluid active states, and ergonomic controls.
   - `impeccable-design-polish`: Pixel-perfect spacing, fluid micro-interactions, tabular numbers, zero layout shift.
   - `ui-styling` & `minimalist-skill`: Clean utility architecture, uncluttered Bento layouts, dark slate elegance without harsh gradients.

2. Engineering & Code Discipline:
   - `ponytail` & `zero-hallucination-coder`: Subtraction over addition, fact-grounded APIs, minimal diffs, rock-solid edge-case handling.
   - `graphify`: Maintain architecture dependency clarity.

3. Dynamic AAS Catalog (`aas-core`):
   - Workers should actively consult `search_skills` / `get_skill` / `read_skill_file` for specialized WebGL shaders, Svelte 5 runes, virtualized tables, and audio DSP patterns.

Ensure `orchestrator_1` loads these skills into all worker briefings immediately, starting with the Milestone 2 UI design proposals.


## 2026-10-17T20:53:48Z

MANDATORY HARD-STOP GATE BEFORE MILESTONE 2:

The user has explicitly mandated:
"before we start phase2 and milestone 2 you HAVE to inform me ok?? i must have full control over it"

Protocol Enforcement:
1. Upon completing the Milestone 1 audit gate, do NOT dispatch worker_m2.
2. Do NOT write or commit any frontend code.
3. Instead, prepare the UI layout alternatives, wireframe options, component architecture, and styling proposals, and notify me / the user.
4. Execution must HALT until the user explicitly reviews, steers, and gives written approval on the UI design.

## 2026-10-18T02:41:58Z

lets halt for now. i will let you know about the ui/ux design


## 2026-10-18T02:44:53Z

lets halt for now. i will let you know about the ui/ux design
