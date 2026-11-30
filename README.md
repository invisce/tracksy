# Tracksy

Local Windows music player workspace built with Svelte 5 and Tauri 2.

## Run locally

```powershell
npm install
npm run dev
```

Open http://127.0.0.1:1420/. The browser version is an explicitly labeled design preview with fictional tracks and illustrative waveforms. It does not play audio. Add `?stress` to exercise a separate 10,000-track preview without overwriting the normal preview's workspace.

`npm run desktop` starts the Tauri development application. `npm run desktop:build` builds a local Windows debug executable with embedded production assets at `target/debug/tracksy.exe`, without an installer. The project selects the MSVC Rust toolchain through `rust-toolchain.toml`; Windows C++ build tools and WebView2 are required. Local FLAC, MP3 and WAV imports use the Rust audio engine. Library metadata and workspace state are saved in the application's local SQLite database; a JSON recovery copy preserves the workspace and embedded artwork is cached as WebP. No publication or installer is configured.

## Appearance

Settings saves Cherry Blossom, Coral, Lilac, Mint, or **Cover + Volume** adaptive accents; comfortable/compact library density; full/reduced/off motion; and cover-glow strength. When **Cover + Volume** is active, the accent color and glow adapt live to the current track's cover palette and playback volume/energy; static accents keep artwork colors independent of the interface accent. System reduced motion takes priority. The local static review is [design/statistics-and-appearance.html](design/statistics-and-appearance.html), using illustrative history and inactive controls.

## Controls

- F1: collection layout; F2: library and now playing; F3: song fullscreen; F4: toggle fullscreen lyrics. Escape closes a panel or exits fullscreen.
- Click search or press Ctrl+K: expand the top search field and open results in a drawer. Arrow keys select, Enter runs, Escape collapses.
- Cover and lyrics buttons enter Windows fullscreen, covering the taskbar. Each stage keeps one exit button and restores the prior fullscreen state on exit. F11, the top window button and title-bar double-click share the same fullscreen controller. Minimize leaves fullscreen first. F11 toggles fullscreen for the whole app; Escape exits it when no panel or stage is open.
- Lyrics mode includes the waveform seek bar and fades its header, source label, seek bar, transport, and cursor after 3.5 seconds of inactivity. Pointer movement, clicks, or keyboard input restore controls. The lyrics source/status sits beneath the song details, outside the lyric viewport. Untimed lyrics use a scrollable reading column with keyboard focus. Player controls reserve layout space. Hidden controls cannot receive focus; Escape returns to music.
- Space or K: play/pause, including after focusing a button. Shift+Space stops and resets playback. Text fields, variable controls and composition retain their own keys; held keys do not repeat actions.
- Ctrl+Left/Right: previous/next track. Alt+Left/Right: seek 5 seconds. Ctrl+Up/Down: change volume by 5%. Seek and volume changes are clamped to their valid range.
- Ctrl+B: expand/collapse the sidebar. B: bookmark the current position. `?` or the Shortcuts button opens the in-app key list.
- Local phrase loop: right-drag the bottom waveform, or click Loop and enter A/B times in its inline editor. Click Release or seek to resume normal playback. Switching tracks clears the loop. Timing is free, without beat snapping; loops are temporary and do not alter the source file.
- Library rows: play, favorite, queue, drag onto the queue button, or right-click for track actions.
- Import audio selects individual files. Import folder selects one or more folders and includes nested FLAC, MP3 and WAV files. Overlapping selections are deduplicated; symbolic links are skipped. A batch supports up to 10,000 audio files and scans at most 100,000 entries before any import begins. Unreadable paths are reported while other files continue.
- Up next: the bottom queue button expands the right column across the lyrics area. Play, remove, or reorder with drag/drop or up/down buttons. Click again to collapse.
- Statistics opens its own in-app view with hourly bars, playable track rankings, artist history and experimental listening estimates. Audio X-Ray has been removed.
- Playlist rail: collapse/expand; queue divider: drag or use left/right arrows.

The current interface accent is Cherry Blossom Pink (`#FFB7C5`); cover halos use the artwork's own sampled colors. Track details sit above the lyrics, and the bottom bar includes a title/artist summary. The updated local preview is `design/cherry-now-playing-preview.png`.

The selected visual reference is `design/studio-approved.png`. The source tag stays borderless. Browser audio settings are explicitly labeled as previews.

## Interaction rule

No app popups, modal dialogs, floating context menus, or toast overlays. Search results, queue controls, track actions, and status messages live in the workspace layout. Panels do not trap keyboard focus. Search, queue and workspace layouts share a 380 ms morph, with quick reversals and reduced-motion support. Platforms without View Transitions keep the same interactions without animation. The crossfade label and bracket have a separate lane above the waveform. Workspace snapshots are clipped above the playback deck; queue rows animate in place, and lyric focus keeps stable font metrics. The Focus collection button has been removed.

Updated local previews: `design/search-drawer-live.jpg`, `design/queue-expanded-live.jpg`, `design/audio-xray-live.jpg`, and `design/statistics-live.jpg`, and `design/lyrics-immersive-idle.jpg`.

Soundstage uses a fine 8 px grid with 40 px guide lines, replacing the elliptical rings. Pointer movement and tone mapping remain continuous; the grid is visual only. Preview: `design/expansion-grid-and-loop.png`. The 32 requested feature ideas and their technical corrections are tracked in [FEATURE_EXPANSION.md](FEATURE_EXPANSION.md).

## Collection and audio tools

Audio studio includes **Stereo room**: headphone crossfeed and mid/side focus, each with an independent on/off switch and amount reset. Crossfeed blends a low-pass-filtered, delayed fraction of the opposite channel; mid/side focus moves between wide-only, original stereo and center-only. It changes centered instruments too and does not extract vocal stems. Both effects ramp smoothly, run independently of EQ power, and are saved in sound profiles and workspace sessions. Older settings leave both effects off. Browser controls are silent design previews.

- Group tracks by album or artist; collapse groups and switch between compact and technical rows. Collection/group totals show duration and known file sizes.
- Use the leftmost selection checkboxes on library rows to select tracks for batch editing, ratings, or saving to playlists. The compact playlist editor lets you create, rename, and edit playlists independently of the playback queue.
- Smart Crates and listening-session restoration UI have been removed. Legacy rule-based lists materialize into ordinary playlists without deleting saved entries.
- Open Bookmarks from the rail or Ctrl+K to name saved timestamps, add notes, seek, or remove entries. Existing timestamp-only bookmarks remain supported.
- Track details edits library metadata by default. In the native app, the explicit file-tag checkbox writes verified copies of WAV/FLAC/MP3 tags and artwork, preserves original backups in the app-data `tag-backups` folder, and reports per-track failures. Browser edits are preview-only and persist in the preview workspace.
- Audio studio has a 10-band peaking EQ, Flat/Warm/Vocal presets, preamp, stereo balance, and track/album ReplayGain. Native imports read embedded ReplayGain tags; missing tags use unity gain, and album mode falls back to track tags. Previously imported files can be re-imported to refresh tags. EQ boosts reserve automatic headroom; changes ramp over 10 ms. Existing master volume and 48 kHz stereo output remain in place.
- The equalizer shows a live tonal-shape curve, slim faders, preset selection, and an On/Off control. Preamp and balance use numeric controls. Each band, preamp, balance, and ReplayGain has its own default-reset button. The curve illustrates the band gains, rather than a measured frequency response.
- Hover over the overlap dot to expand its marker. Click it to examine two preview lanes and scrub the visual blend. The On/Off switch keeps saved settings; the gear opens Timing, Shape, and Levels sections for duration, incoming cue, volume curve, bass-handoff mode/point, and separate track-level trims. Each parameter has an individual default reset. Native mix settings affect subsequent audio transitions; the browser remains a silent preview.
- Native tag-writing checks use temporary copies and verify read-back fields/artwork, original-byte backups, and unchanged duration/sample rate. DSP checks validate filter response, bypass, gain transitions, balance, track changes, and ReplayGain peak protection without requiring an audio device.

Previews: `design/aimp-grouped-collection.jpg`, `design/aimp-audio-studio.jpg`.

## Current boundaries

Phase 3 checks embedded file lyrics first, then uses native LRCLIB lookup with an offline SQLite cache, word-synced and line-timed highlighting (using source word timing when available), lyric-line seeking, and localized WebGL visuals driven by real 20–120 Hz stereo PCM energy. Lyrics lookup sends the selected track's title, artist, album and duration to LRCLIB; cached records require no request. Line-only lyrics receive no invented word timestamps. Plain and instrumental records have explicit states. Failures remain inline. Details and verification limits: [PHASE3_STATUS.md](PHASE3_STATUS.md).

Native waveforms use one low-priority packet-decoding worker, a 64-entry memory cache and fingerprinted 4,640-byte disk entries. Restored/imported local recordings are analyzed in the background. The frontend blends waveforms over 360 ms and guards late results. A bounded next-track PCM lookahead reduces warm switching delays; arbitrary cold selections still need decoding. The seek clock stays at zero during preparation and advances only after consumed audio frames begin moving, with 100 ms native feedback.

The browser remains an explicitly labeled silent preview using fictional timed lyrics and illustrative energy. Native playback now includes dual-deck crossfading with linear/equal-power curves, incoming cues, independent trims and a stereo bass handoff. EQ, balance and tagged ReplayGain run in the native callback. Listening history uses a private SQLite worker; the current workspace restores separately. Physical listening and device tests remain open; see [PHASE4_STATUS.md](PHASE4_STATUS.md).

Statistics shows actual consumed listening time, qualifying plays, direct hourly bars, artwork-led track rankings and artist discovery history. Experimental estimates pool other tracks' recorded outcomes while retaining each track's own evidence. They are not ratings or measured accuracy; automatic queue changes stay off. Listening-session UI is removed. See [REMAINING_WORK.md](REMAINING_WORK.md) for the current backlog.

Frontend checks: `npm run check`, `npm test`, `npm run build`. Source and acceptance details are in [verification/REMAINING_PART1.md](verification/REMAINING_PART1.md) (note: `verification/` is gitignored as a local verification directory).

Native checks: `cargo test --manifest-path src-tauri/Cargo.toml --features desktop --lib -- --test-threads=1` and `cargo clippy --manifest-path src-tauri/Cargo.toml --features desktop -- -D warnings`. Tests exercise the engine, DSP, metadata, persistence, waveform and history paths. Hardware and release certification are separate.

Phase 2 implementation, evidence and remaining native timing/listening limits are recorded in [PHASE2_STATUS.md](PHASE2_STATUS.md). `npm run verify:phase2` runs a 10,000-track source benchmark using Node 24. Add `?stress&measure` to the development preview for opt-in scrolling frame evidence. Source-function timings and browser hydration do not certify native launch performance.

Artwork provenance and generation brief: `design/ASSETS.md`.


## Phase 4 controls

- Audio studio: the response curve matches the native 48 kHz peaking filters. Soundstage shapes all ten bands with two axes; arrow keys adjust it and Home resets it. Manual curves show their nearest tonal shape.
- Save sound keeps EQ, preamp, balance, ReplayGain and mix settings together. A selected profile can bind to the current album, playlist or Windows output; playlist wins over album, then output. Manual edits remain available. Device changes retain the PCM/DSP pipeline.
- The overlap dot expands on hover or focus; click to inspect both real waveforms. The gear opens inline timing, shape and level controls. Changes affect the next blend; unavailable incoming PCM skips a blend rather than interrupting the outgoing audio.
- Compact player reuses the current window and stays above other windows. Hover or keyboard focus reveals lyrics and transport. Escape returns; Ctrl+K returns and opens search. Dragging does not apply magnetic position changes.
- PocketStage is off until Connect a phone is clicked in Audio studio. Scan the QR on trusted Wi-Fi. Phone controls include lyrics, transport and a two-finger sound pad. Stop sharing revokes the pairing link; links expire after two hours. No cloud account, file access or automatic firewall changes.
- Statistics counts a play after 30 seconds of consumed audio. Seeking/paused time does not count. Mixed intros contribute to track qualification without doubling overall listening time. Resume session restores the saved queue occurrence/order, position and sound; missing library files are skipped. Normal app close waits for the final ledger write.
