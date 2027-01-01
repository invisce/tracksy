# Tracksy

A fast, local Windows music player built with Svelte 5 and Tauri 2.

## Features

- **Local Audio Engine**: Native FLAC, MP3, and WAV playback with waveform seeking, ReplayGain, and local phrase looping.
- **10-Band EQ & Crossfade**: Studio-grade 10-band peaking equalizer, Stereo Room (crossfeed & mid/side focus), sound profiles, and dual-deck crossfading.
- **Word-Synced Lyrics**: Embedded lyrics and LRCLIB lookup with offline SQLite caching, word-level timing, and lyric-line seeking.
- **Cover + Volume Adaptive Theme**: Dynamic accent color and glow driven live by album artwork and playback volume/energy, alongside static accents (Cherry Blossom, Coral, Lilac, Mint).
- **Playlists & Library**: Album/artist grouping, leftmost selection checkboxes for batch actions, and a compact playlist editor independent of the playback queue.
- **PocketStage Phone Remote**: Optional local Wi-Fi QR pairing for transport, lyrics, and sound control from your phone.

## Download & Install

1. Open the [Releases](../../releases) page on GitHub.
2. Under the latest release, download one of:
   - `Tracksy.exe` (portable app, runs directly without installing), or
   - `Tracksy_*_x64-setup.exe` (NSIS installer, recommended), or
   - `Tracksy_*_x64_en-US.msi` (MSI installer).
3. Run the downloaded file and launch **Tracksy**.

## Build from Source

Requires Windows 10/11 (WebView2), [Node.js](https://nodejs.org/), and the [Rust MSVC toolchain](https://rustup.rs/) (pinned in `rust-toolchain.toml`).

```powershell
npm install
npm run desktop
npm run build:installer
```

- `npm run desktop` launches the Tauri desktop app in development mode.
- `npm run build:installer` builds the release Windows `.exe` and `.msi` installers under `target/release/bundle/`.
- `npm run dev` opens a silent browser UI preview at `http://127.0.0.1:1420/`.

## Checks

```powershell
npm run check
npm test
cargo clippy --manifest-path src-tauri/Cargo.toml --features desktop -- -D warnings
```
