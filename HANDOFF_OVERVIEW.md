# Tracksy: Project Status, Architecture & Handoff Overview

**Date**: October 18, 2026  
**Repository Path**: `d:\Coding\tracksy`  
**Current Milestone State (October 19 update)**: Milestone 1 PASSED | Milestone 2 implementation complete | Milestone 3 implemented locally. Native timing/listening release checks remain open. See [PHASE2_STATUS.md](PHASE2_STATUS.md) and [PHASE3_STATUS.md](PHASE3_STATUS.md).

The October 18 handoff below is retained as historical context. The user subsequently authorized Phase 2 and Phase 3 and directed the current inline UI. Its hard-stop and zero-frontend statements no longer describe the current workspace. Phase 4 remains outside the current request.

---

## 1. Executive Summary & Vision

**Tracksy** is an audiophile-grade, distraction-free desktop music player engineered specifically for Windows using **Tauri v2**, **Rust**, and **Svelte 5**. 

It eliminates the memory bloat, sluggish startup, and algorithmic clutter of the official Chromium Embedded Framework (CEF) Spotify desktop client. Tracksy delivers:
- Sub-second startup and sub-100ms warm resume.
- Seamless hybrid queueing mixing Spotify Premium 320 kbps Vorbis streams with local lossless files (FLAC, MP3, WAV).
- Syllable-level synchronized karaoke lyrics with dynamic depth-of-field focus.
- 20–120 Hz bass-reactive localized WebGL fragment shaders.
- Integrated 10-band IIR parametric equalizer studio and dual-buffer crossfader.
- Private, 100% offline listening statistics ledger in SQLite.

---

## 2. Technical Stack & System Architecture

```mermaid
graph TD
    subgraph UI Layer ["Frontend UI Layer (Windows WebView2 / Svelte 5)"]
        UI_VTable["Virtualized Track Table (10,000+ items @ 120 FPS)"]
        UI_Lyrics["Syllable-Level Karaoke Stage (DoF blur + Orbs)"]
        UI_Shader["Localized WebGL Bass Shaders (20-120 Hz)"]
        UI_DSP["10-Band Parametric EQ & Crossfade Curve Editor"]
        UI_Cmd["Global Command Palette (Ctrl+K in <16ms)"]
    end

    subgraph Bridge ["Tauri v2 IPC & Asset Protocol"]
        IPC["Versioned Monotonic Commands & Non-Blocking Events"]
        AssetProto["asset:// Protocol (Async WebP Disk Streaming)"]
    end

    subgraph Audio Engine ["Rust Audio Core (CPAL + Symphonia + librespot)"]
        WASAPI["CPAL Persistent 48kHz Stereo Master Stream"]
        Ringbuf["rtrb Wait-Free SPSC Ringbuffers"]
        Decoders["Symphonia Decoders (FLAC, MP3, WAV, Ogg Vorbis)"]
        Queue["Unified Hybrid Queue (Active Pin Shuffle, Repeat, Lookahead)"]
        SMTC["Windows WinRT SMTC Interop (Media Keys)"]
        Keyring["Windows Credential Manager (Keyring)"]
    end

    subgraph Storage ["Local Storage & Offline Ledger"]
        SQLite["SQLite (Listening Ledger >30s, Lyrics Cache, Metadata)"]
        StateJSON["session_state.json (Instant Warm Resume Cache)"]
    end

    UI Layer <--> Bridge
    Bridge <--> Audio Engine
    Audio Engine <--> Storage
```

---

## 3. Accomplished Work: Milestone-by-Milestone

### Phase 0: Survey, Architecture & Contracts (100% Complete)
- **Specifications Authored**:
  - [`PROJECT.md`](file:///d:/Coding/tracksy/PROJECT.md): Complete architecture specification, 4-tier threading model, and exact interface contracts.
  - [`TEST_INFRA.md`](file:///d:/Coding/tracksy/TEST_INFRA.md): 28-feature inventory with category-partition, boundary value, and combinatorial test designs.
- **Track A (Independent E2E Test Suite)**:
  - Authored **182 opaque-box tests** in `tests/` covering Feature Contracts (Tier 1), Boundary Cases (Tier 2), Combinations (Tier 3), and Real-World Workloads (Tier 4).

### Milestone 1: Headless Audio Engine & Unified Queue (100% Complete & Re-Audited)
The core backend in `src-tauri` has been fully implemented, subjected to adversarial review, remediated, and approved by an independent forensic audit (**81/81 backend tests passing with 0 compiler warnings and 0 clippy warnings**):

1. **CPAL / WASAPI Master Audio Stream**:
   - Continuous 48,000 Hz stereo `f32` master stream retained inside `AudioEngineHandle` via `Arc<Mutex<Option<cpal::Stream>>>`.
   - Prevents WASAPI device re-initialization pops, thread starvation, and audio cutoffs.
2. **Lock-Free Concurrency Pipeline**:
   - 4-tier thread separation: Tier 1 Async Tokio IPC, Tier 2 Queue Coordinator, Tier 3 Real-time CPAL callback, Tier 4 Network streaming.
   - Wait-free `rtrb` SPSC ringbuffers decoupling audio decoding from hardware consumption.
   - Non-blocking `crossbeam_channel::unbounded::<AudioEvent>()` eliminating coordinator deadlocks.
3. **Genuine Lossless & Streaming Decoders**:
   - Native Symphonia decoding for local **FLAC**, **MP3**, and **WAV** with sample padding trimming and linear resampling to 48 kHz.
   - Authentic Ogg Vorbis stream probing and packet decompression for Spotify streams.
   - **Zero Synthetic Tones**: All carrier sine waves (`440 Hz`, `261.63 Hz`, `sin(`) completely eradicated during remediation.
4. **Unified Hybrid Playback Queue**:
   - Uniform `QueueTrack` model managing local and streaming tracks identically.
   - Non-interruptive Fisher-Yates shuffle pinning active track at index `0`.
   - Repeat modes (`Off`, `All`, `One`) and 3-second lookahead prefetching.
   - Corrupted/un-decodable audio bailout logic preventing thread freezing.
5. **Monotonic Versioned Concurrency**:
   - `EngineState { inner: AudioPlaybackState, version: u64 }` with versioned commands (`VersionedPlay`, `VersionedPause`, `VersionedStop`) to permanently eliminate out-of-order execution, state races, and double-toggle bugs.
6. **Windows Native Platform Integration**:
   - Real WinRT COM Interop (`ISystemMediaTransportControlsInterop::GetForWindow`) connecting hardware keyboard media keys directly to the audio engine.
   - Windows Credential Manager integration for Spotify Developer client ID and secret.

---

## 4. Current State: Mandatory Hard-Stop Gate in Effect

In strict accordance with user directives:
> *"before we start phase2 and milestone 2 you HAVE to inform me ok?? i must have full control over it"*

- **Zero frontend code has been written** (no UI components, CSS stylesheets, or visual structures have been initialized).
- All autonomous background processes and worker swarms are **idle and halted**.
- Detailed UI layout options, design systems, and typography choices have been prepared in [`UI_DESIGN_PROPOSAL.md`](file:///d:/Coding/tracksy/.agents/teamwork/orchestrator_3/UI_DESIGN_PROPOSAL.md) awaiting written user steering.

---

## 5. Upcoming Milestones & Roadmap

| Milestone | Scope & Deliverables | Status |
| :--- | :--- | :---: |
| **Milestone 1** | Headless Audio Engine, Symphonia Decoders, Unified Queue, WinRT SMTC | **PASSED (100%)** |
| **Milestone 2** | Svelte 5 Runes Shell, 10,000+ Track Virtual Table, `Ctrl+K` Palette, Warm Resume | **NEXT (Awaiting User UI Review)** |
| **Milestone 3** | Syllable-Level Karaoke Stage, LRCLIB API, WebGL Bass-Reactive Shaders | **Queued** |
| **Milestone 4** | 10-Band Biquad Parametric EQ, Dual-Buffer Crossfader, SQLite Listening Ledger | **Queued** |
| **Victory Audit** | Full E2E verification, cross-crate integration, Windows packaging | **Queued** |

---

## 6. UI/UX Design Proposals on the Table (Choose or Direct Hybrid)

When resuming for **Milestone 2**, the user has full authority over the design:

### Layout Options
- **Option A: Studio Bento Deck (Audiophile Hardware Inspired)**:
  - Left library navigation rail (collapsed 64px / expanded 220px).
  - Center stage: $O(1)$ virtualized track table with bitrate/codec/dynamic-range badges.
  - Right dock (320px): Bento stack with active cover art, 20–120 Hz energy bar, 3-band quick tone dials, and docked lyrics card.
  - Persistent bottom dock (80px): Waveform scrubber, 44x44px touch targets, volume slider.
- **Option B: Minimalist Monolith (Apple Music / macOS Elegance)**:
  - Left acrylic/Mica blurred sidebar (240px).
  - Full-bleed virtualized track canvas with editorial spacing.
  - Floating island player pill detached from screen edges with frosted backdrop filter.
- **Option C: Stage & Canvas (Lyrics & Visualizer Forward)**:
  - 50/50 split between track library and ambient album art / WebGL fluid shaders / live syllable karaoke.
  - Smooth 250ms expansion into full-screen Theater view.

### Theme Palettes
1. **Obsidian Void**: `#08090C` True Black, `#12141A` Deep Slate, Electric Sky Blue accent.
2. **Warm Studio Charcoal**: `#0F1115` Warm Charcoal, `#181B22` Graphite, Analog VU Gold accent.
3. **Cyber Velvet / Midnight**: `#0A0A12` Midnight Indigo, Neon Violet accent.
4. **Scandinavian Monolith**: `#111215` Neutral Dark Ash, Pure Monochrome White accent.

### Typography
- Primary: **Plus Jakarta Sans**, **Inter Variable**, or **Geist Sans**.
- Monospace/Numerics: **JetBrains Mono** or **Geist Mono** with `.tabular-nums` for jitter-free timestamps and bitrates.

---

## 7. How to Resume the Project

To resume execution:
1. Provide your desired UI layout selection (Option A, B, C, or a custom combination).
2. Choose your color palette and typography preferences.
3. Specify any custom controls or view densities you want.
4. Issue the command: **"Resume Milestone 2"** or **"Proceed"**.
