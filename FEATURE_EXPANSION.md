# Tracksy feature expansion

Requested October 21, 2026. This is an implementation sequence for all 32 ideas in the user's attached list, not a claim that they are implemented. Existing Phase 4 remains complete within the limits recorded in PHASE4_STATUS.md. No external deployment is authorized by this plan.

## Local implementation status, October 22

- **9: available as free-time A–B loops.** Beat analysis and beat snapping remain pending.
- **13: headphone crossfeed implemented.** Independent on/off, saved strength, 700 Hz one-pole opposite-channel feed with a 12-frame delay at 48 kHz, normalized blend, and 10 ms control ramps. Bypass returns to the original stereo signal. No fatigue or clinical benefit is claimed.
- **11: implemented as mid/side focus.** Independent on/off and a Wide–Original–Center control; both control directions attenuate content rather than adding gain. Centered instruments change along with vocals. This is deliberately not labeled vocal isolation or stem separation.
- **4: implemented as an inline crate drop shelf.** Dragging a library row or vinyl spine reveals Quick Crate and the first two manual crates in saved order. Dragging a selected row copies the selected batch; other rows copy only themselves. Smart Crates are excluded. Targets remain inside the collection and use the platform's drag threshold, with no floating cursor menu or snapping.
- **28: Artist Gateway implemented.** Open any top artist in Statistics for the first recorded visit that reached 30 seconds, its exact local date/time, and a chronological catalog tree with album branches. Catalog pages contain at most 100 discoveries. Missing library tracks remain in the historical tree with playback disabled.
- **All other numbered ideas remain pending.** The sections below describe their planned implementation, not delivered functionality.

Both new effects run before channel balance/EQ in the native processor, with fixed storage and no new per-frame allocations or locks. They are independent of EQ power and included in workspace snapshots, sound profiles and profile bindings. Older saved profiles/session settings default to both effects off. Each amount has a reset control. Audio X-Ray reports enabled effects. Browser controls remain silent design previews.

Validation: 84 frontend tests in the full suite plus one focused profile-save regression, 75 desktop Rust unit tests, 81 backend integration tests and 35 headless unit tests passed. Svelte check and Clippy with warnings denied are clean. Native tests cover center/side cancellation, opposite-ear delay, high-frequency attenuation, mono level, bounded peaks, rapid ramp reversals, bypass, channel balance, invalid settings and older-profile migration. Credential integration fixtures now use unique temporary Windows Credential Manager targets with cleanup, fixing test collisions without clearing the application's login. Rapid edits cannot be overwritten by older replies, failed edits restore the last accepted sound, and profiles cannot be saved while processing changes are pending. The local desktop debug build succeeded with embedded frontend assets and no installer. Physical headphone listening has not been verified. The last browser refresh was blocked on its failed-load page; the local preview server was restarted, but the latest CSS layout still needs a live visual recheck after the tab is refreshed.

### Latest delivery: crate gestures and Artist Gateway

The crate shelf accepts only the active internal library payload, copies valid IDs once, and leaves playback and source files untouched. Drop, drag end, Escape and window blur dismiss it. Existing selection controls provide the keyboard alternative. Existing missing crate references are retained so disconnected music is not silently removed. The reveal uses a CSS grid expansion with reduced-motion support; long crate names are visually truncated while accessible names remain complete.

Artist history is queried on the ledger worker, outside audio and window threads. An additive artist/time index supports exact, parameterized identities. Only visits with at least 30 seconds of actual recorded consumption, including heard overlap, qualify. Repeated plays contribute to totals without duplicating discoveries; each discovery retains metadata from its first qualifying visit. Stable timestamp/track-ID cursors handle tied discovery times. The tree does not infer events before recording began or fabricate browser-preview history. Loading, empty, retry, missing-track and keyboard-return states are explicit.

Current checks: **93 frontend tests and 78 desktop Rust unit tests passed**, with one existing explicit benchmark ignored. Svelte reports zero errors/warnings; Clippy passes with warnings denied. Tests cover batch drops, invalid/foreign payloads, duplicate prevention, cancellation, saved workspace state, exact qualification boundaries, Unicode/quoted artist identities, tied and multi-page chronology, current-visit flushing, ledger-worker requests, retries and keyboard focus restoration. Logs use `verification/gateway-*.log`. The local debug desktop build succeeded; executable hash and delivery boundaries are recorded in `verification/gateway-delivery.json`. Live browser visual inspection remains unavailable because the preview tab is still on a failed-load page that browser policy prevents the tool from controlling. No installer or external deployment is included.

## Part 1: Playback gestures

- **9. A–B phrase loops:** select a free-time range on the ribbon, repeat in the native PCM producer, show brackets and an inline release control. Keyboard-accessible start/end controls accompany right-drag. Beat snapping waits for Part 2; it never applies to the Soundstage grid.
- **4. Cursor Crates:** expose the three most useful crate drop targets during a drag, with explicit drop acceptance. Keep them inside the collection surface; avoid obstructing the pointer or introducing a popup menu.
- **5. Fork & Return:** preserve queue order, duplicate occurrence, original position and processing while a short detour plays. Restore only after the detour finishes; allow an explicit cancel. Device latency prevents promising an exact audible millisecond.
- **1. Alt Needle Drop:** a separate preloaded audition bus, 30% main-track ducking, two-second excerpts, quick fades, and unconditional restoration on Alt release, window blur, failed decode or track change. Until structural analysis exists, call the excerpt a loud passage, not a detected chorus. Preview listening must not count as a normal play.

**First delivery:** Soundstage nano-grid and native free-time loops. Other items above remain queued until their paths and checks are complete.

Delivered locally: elliptical rings replaced by an 8 px grid with 40 px guides on desktop and Pocket Stage; continuous desktop tone coordinates now match the native mapping. Sound updates are throttled during dragging rather than postponed until dragging stops. Local A–B loops repeat decoded PCM without seeking at each wrap, suppress normal overlap/queue promotion, and have short edge tapers. Range, track identity and local-source checks guard the engine boundary. Seeking or changing tracks releases the loop; loops are temporary. The ribbon and paired phone extrapolate within the loop bounds. Keyboard users can enter millisecond times in the inline Loop editor; right-drag is the pointer shortcut.

Evidence: 78 frontend tests passed in the full run, then 15 affected tests, a separate preview-release regression and all four paired-phone frontend tests passed after the final refinements. Svelte check reports zero errors/warnings. Native desktop tests: 68 passed, one explicit benchmark ignored; existing backend integration tests: 81 passed, with 29 additional headless unit tests. Clippy passes with warnings denied. The local debug desktop build succeeded. Logs are in `verification/expansion-*.log`; visual preview is `design/expansion-grid-and-loop.png`. Physical audio, phone-device behavior and subjective click audibility have not been verified on hardware. No beat detection or beat snapping is included in this delivery.

## Part 2: Cached analysis and musical navigation

- Background local analysis with file-fingerprint invalidation, bounded memory/CPU, priorities for current/next tracks, persisted results and algorithm versions. Expose unknowns and confidence instead of invented measurements.
- **6. Sonic Arc:** energy-curve ordering and key-lock with stable ties, an undo path and no interruption of the active track.
- **3. Harmonic Thread:** key/BPM compatibility as a suggestion with confidence, not a verdict that music will clash. Do not rely on color alone.
- **8. Beat-aligned overlap:** optional silence trimming, analyzed downbeats, audible preview and manual override. Keep the existing freely adjustable overlap available.
- **2. Sonic Constellation:** an optional spatial lens with labeled dimensions, accessible list alternative, bounded visible detail, reduced motion and refresh-rate-aware rendering. Tempo and energy are different measurements; choose one horizontal dimension rather than quietly combining them. Queue a path only on an explicit completed gesture. No universal 120 FPS claim.

## Part 3: Audio studio

- **13. Crossfeed:** optional frequency-shaped, delayed stereo blending with bypass and level checks. Do not promise elimination of fatigue.
- **11. Mid/Side Focus:** label it stereo center/width processing. It affects centered drums/bass as well as vocals and cannot reliably extract stems or remove a fixed percentage of vocals.
- **12. Pitch/tempo/saturation recipes:** integrate with this project's Symphonia/CPAL engine; there is no Rodio pipeline here. Separate linked playback-rate change from independent pitch/time stretching. A 432 Hz preset assumes a 440 Hz reference and is a musical choice, not an accuracy or health claim. Store recipes without editing originals.
- **7. Mastering A/B:** prebuffer and align versions, optionally match loudness and switch with a short click-free ramp. Zero-millisecond switching is not a credible promise for arbitrary local/streaming versions. Real streaming playback is a prerequisite; the current provider is a mock.
- **10. Exclusive DAC mode:** separately implement native-rate exclusive output with explicit device capability checks and fallback. The present 48 kHz f32 shared path cannot become bit-perfect via a UI toggle. Bit-perfect mode bypasses EQ, ReplayGain, volume processing, crossfeed, time/pitch effects and crossfade. Test format changes and device loss on hardware before making a bit-perfect claim.
- **14. Call ducking:** opt-in Windows session signals plus manual override and exclusion rules. An active capture session does not reliably reveal another app's mute button. Restore music after all qualifying sessions end; never change another app's volume.

## Part 4: Library, identity and portability

- **16. Advanced Smart Crates:** extend the existing rule model with measured features and ledger predicates; define unknown values, time zones, denominator for skip rate and minimum evidence. No fabricated BPM for unanalysed tracks.
- **18. CUE chapters:** explicit CUE boundaries first, retaining a single continuous decoder timeline. Inferred transient chapters are optional suggestions, not authoritative track boundaries.
- **15. Local shadow matches:** duration, identifiers and fingerprint confidence, manual confirmation/override and disconnected-drive fallback. A FLAC extension or 24-bit tag alone does not prove a better master. Spotify playlist sync needs a real authorized provider first.
- **19. .crate capsules:** versioned manifests, bounded input, identifiers/fingerprints, cue pins and processing recipes. Export references, not music or credentials. Automatic alternate-release resolution needs verified matches and a reviewable fallback.
- **17. Credit graph:** cache sourced MusicBrainz relationships with provenance and ambiguity handling. Sample relationships may be missing; do not invent credits. Network lookups remain off the playback path.
- **22. Loop WAV export/drag-out:** local sources only, explicit temporary-file lifetime and PCM format, safe filenames and bounded duration. A stereo excerpt is a loop bounce, not an isolated instrument stem. OS drag-out is a separate native integration from export.
- **23. Moment capture:** opt-in bounded rolling audio buffer, configurable global shortcut conflict handling, explicit save destination and retention. Thirty seconds must already be buffered; metadata-only bookmarks cannot retrospectively reconstruct what was actually processed.

## Part 5: Private listening insights

Extend the existing SQLite ledger with backward-seek and play coverage events, output-device context and versioned analysis references. Use real recorded history; do not backfill events that were never observed. Every derived card shows its date range and minimum-evidence/empty state.

- **24. Rewind heatmap:** distinguish intentional seek-back from loops, scrubbing, automatic transitions and clock corrections. Offer a reviewed highlight queue.
- **25. Burnout Shield:** explain rolling play/skip signals; user-approved five-day cooldown with undo, never automatic removal of favorites.
- **26. Album integrity:** coverage and ordered completion across album editions; distinguish “unheard here” from “never heard.” Offer unheard-track queues.
- **27. Discovery funnel:** define and disclose each milestone; forgotten full listens require recorded coverage.
- **28. Artist gateway:** first recorded qualifying listen, not the unknowable first time someone heard an artist.
- **29. Taste drift/era crates:** measured changes with unknown-feature coverage shown; generate crates from actual date-window history.
- **30. Dynamics ledger:** measured crest factor and standards-based LUFS are distinct metrics. Bit depth, file format and crest factor do not establish mastering quality or identify an uncompressed original. Track source hours honestly.
- **31. Device/patience matrix:** recorded device names and listen-before-skip distributions, with sample counts. Genre analysis waits for reliable tags. Correlation does not establish device preference or attention capacity.
- **32. Date-range recap/radar:** editable, explainable listening descriptors, reduced-motion mode, local share-card export with preview. “Lyric-first” cannot be inferred just from playing a track; collect relevant interaction evidence or leave that axis unknown. No universal 60 FPS promise.

## Part 6: Network audio and listening rooms

- **21. Wireless receiver/casting:** Pocket Stage currently controls playback; it does not transport audio. Add explicit receiver discovery, supported protocols, authentication, buffering, device selection and disconnect recovery. “One click” follows pairing rather than replacing it.
- **20. Listening rooms:** authenticated encrypted control, queue identity resolution, clock-offset estimation, drift correction and measured latency bounds. Peers must have their own playable sources. NAT traversal may require signaling and relay infrastructure, so “serverless” and 20 ms across arbitrary cities cannot be guaranteed.

## Checks required at each delivery

No popup UI; preserve existing music and workspace data. Provide a local UI preview before any major deployment. Check the smallest affected frontend and Rust paths, add regression coverage for new audio/state logic, and identify hardware/acoustic evidence separately from tests. Large analysis, networking and disk work stay off the real-time callback. Do not install a heavy dependency or claim a benchmark improvement without evidence.
