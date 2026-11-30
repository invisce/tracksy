# Remaining work

Requested October 23, 2026. No screen-access tools. Local previews precede major deployment. This checklist preserves the full backlog; a completed part does not complete the whole goal.

## 1. Statistics and customization

- [x] Statistics redesign implemented: artwork-led rankings, hourly bars, concise labels, guarded refresh/retry and accessible artist navigation. Static review available at `design/statistics-and-appearance.html`; visual acceptance is not claimed.
- [x] Other-track pooled preference prior implemented and re-evaluated on the frozen history. Same five held-out cases: Brier 0.068 versus old model 0.175 and global baseline 0.034. The sample is too small for general accuracy; automatic queue changes stay off.
- [x] Saved accent, density, motion and glow controls implemented and persistence tested. System reduced motion takes priority; zero glow stops shader animation. Static visual review remains available for the user.
- [ ] Representative preference validation with diverse real outcomes. No accuracy or superiority claim from the current five-case holdout.
- [ ] Startup/resume/memory measurements and analytics performance work against the original targets.

## 2. Musical analysis and playback gestures

- [ ] 1: Alt-held audition bus with cancellation and independent listening accounting.
- [ ] 5: Fork and return with exact queue occurrence and processing restoration.
- [ ] 6, 3, 8: cached energy, tempo/key confidence, queue ordering and optional beat-aligned overlap.
- [ ] 2: optional constellation lens with an accessible list alternative.
- [ ] 9: extend existing free-time loops with optional analyzed beat alignment.

## 3. Audio studio

- [ ] 12: rate/pitch/tempo/saturation recipes, without modifying originals.
- [ ] 7: mastering A/B with preparation, alignment and optional loudness matching.
- [ ] 10: exclusive native-rate DAC output with capability/fallback and hardware validation.
- [ ] 14: opt-in call ducking with exclusions and reliable restoration.
- [ ] Physical output switching, crossfeed and mid/side listening acceptance.

## 4. Library and portability

- [ ] 18: CUE chapters on a continuous decoder timeline.
- [ ] 15: reviewed local matches with fingerprints and disconnected-drive fallback.
- [x] 19: versioned playlist capsule import/export implemented with reviewed matches, unresolved references, cue pins and separately saved recipes. Native file-picker and visual acceptance remain unverified; see `verification/PLAYLIST_CAPSULES.md`.
- [ ] 17: sourced and cached credit relationships with ambiguity handling.
- [ ] 22: loop WAV export and native drag-out.
- [ ] 23: opt-in bounded moment capture with explicit save/retention controls.

## 5. Listening insights

- [ ] 24: intentional rewind heatmap, distinct from loops and scrubbing.
- [ ] 25: explained burnout suggestions and explicit reversible cooldown.
- [ ] 26: album coverage and edition-aware completion.
- [ ] 27: recorded discovery milestones.
- [ ] 29: taste/date-window changes and ordinary playlist suggestions.
- [ ] 30: measured dynamics and loudness with honest source coverage.
- [ ] 31: output-device/listen-before-skip summaries with evidence counts.
- [ ] 32: date-range recap and local share-card preview/export.

## 6. Network audio and delivery

- [ ] Actual-phone PocketStage pairing/control acceptance.
- [ ] 21: explicit audio receiver/casting support, beyond the existing phone controller.
- [ ] 20: authenticated listening rooms, source identity, clock/drift and latency verification.
- [ ] Replace the mock Spotify provider and verify authorized live playback.
- [ ] Final Windows packaging and release audit. No publication without user authorization.

Existing delivered expansion: 4 (now playlist drop targets), 11 (mid/side focus), 13 (crossfeed), 28 (Artist Gateway), and free-time portion of 9. Idea 16, Smart Crates, is superseded by the user's removal request. Audio X-Ray and listening-session UI stay removed. The source proposal remains in FEATURE_EXPANSION.md, subject to these later decisions.

Hardware, account and data dependencies must be recorded honestly; automated checks cannot substitute for acoustic/device acceptance or a representative learning dataset.

Part 1 checks: 128 frontend tests passed, one explicit review generator skipped by default. The generator separately passed and wrote actual component markup with production CSS and illustrative history. Svelte check passes. Native library tests passed 100 with one explicit benchmark ignored when run serially; the earlier concurrent-build run had one audio timing failure, and its isolated recheck passed. That load sensitivity remains recorded in `verification/remaining-part1-native-tests.log` for follow-up. No screen-access tools were used.
