# E2E Test Infra: Tracksy Desktop Music Player

## Test Philosophy
- Opaque-box, requirement-driven. No dependency on implementation internal modules or private structs.
- Methodology: Category-Partition + Boundary Value Analysis (BVA) + Pairwise Combinatorial Testing + Real-World Workload Testing.
- Opaque entry points: CLI runner / test runner executing test suites, querying public IPC interfaces, inspecting state outputs and file caches.

## Feature Inventory
| # | Feature | Source (requirement) | Tier 1 | Tier 2 | Tier 3 |
|---|---------|---------------------|:------:|:------:|:------:|
| 1 | Multi-threaded Audio Core | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 2 | Local Lossless Decoding (FLAC, MP3, WAV) | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 3 | Spotify Stream Decryption (librespot) | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 4 | Unified Hybrid Playback Queue | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 5 | Non-interruptive Shuffle | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 6 | Repeat Mode State Machine | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 7 | Zero-Latency Gapless Playback | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 8 | Windows SMTC Integration | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 9 | Spotify Onboarding & Keyring | ORIGINAL_REQUEST §R1 | 5 | 5 | ✓ |
| 10 | Tauri v2 Shell & WebView2 Flags | ORIGINAL_REQUEST §R2 | 5 | 5 | ✓ |
| 11 | Svelte 5 Runes Reactivity | ORIGINAL_REQUEST §R2 | 5 | 5 | ✓ |
| 12 | 10,000+ Virtual Track Table | ORIGINAL_REQUEST §R2 | 5 | 5 | ✓ |
| 13 | Sub-100ms Warm Resume | ORIGINAL_REQUEST §R2 | 5 | 5 | ✓ |
| 14 | Sub-500ms Cold Boot Splash | ORIGINAL_REQUEST §R2 | 5 | 5 | ✓ |
| 15 | Ctrl+K Command Palette | ORIGINAL_REQUEST §R2 | 5 | 5 | ✓ |
| 16 | Custom `asset://` Protocol | ORIGINAL_REQUEST §R2 | 5 | 5 | ✓ |
| 17 | LRCLIB Synced Lyrics Parser | ORIGINAL_REQUEST §R3 | 5 | 5 | ✓ |
| 18 | Local SQLite Lyrics Cache | ORIGINAL_REQUEST §R3 | 5 | 5 | ✓ |
| 19 | Clock-Anchored Lyrics Sync | ORIGINAL_REQUEST §R3 | 5 | 5 | ✓ |
| 20 | Dual-Mode Karaoke Stage | ORIGINAL_REQUEST §R3 | 5 | 5 | ✓ |
| 21 | Lock-Free 20-120Hz FFT Extract | ORIGINAL_REQUEST §R3 | 5 | 5 | ✓ |
| 22 | Localized WebGL Fragment Shaders | ORIGINAL_REQUEST §R3 | 5 | 5 | ✓ |
| 23 | 10-Band Biquad Parametric EQ | ORIGINAL_REQUEST §R4 | 5 | 5 | ✓ |
| 24 | Interactive Frontend EQ Curve | ORIGINAL_REQUEST §R4 | 5 | 5 | ✓ |
| 25 | Dual-Buffer Crossfader | ORIGINAL_REQUEST §R4 | 5 | 5 | ✓ |
| 26 | Desktop Mini-Player Window | ORIGINAL_REQUEST §R4 | 5 | 5 | ✓ |
| 27 | Private SQLite Listening Ledger | ORIGINAL_REQUEST §R4 | 5 | 5 | ✓ |
| 28 | Local Wrapped Analytics | ORIGINAL_REQUEST §R4 | 5 | 5 | ✓ |

## Test Architecture
- **Test Runner Location**: `tests/e2e_runner.rs` and `npm run test:e2e` (Vitest/Playwright).
- **Invocation**: `cargo test --test e2e_tests` and `npm test`.
- **Pass/Fail Semantics**: All test suites must exit with code 0 and 0 failures.
- **Directory Layout**:
  ```
  tests/
  ├── fixtures/                      # Sample FLAC, MP3, WAV, LRC, and state fixtures
  ├── e2e_tier1_features.rs          # Tier 1: Feature coverage tests
  ├── e2e_tier2_boundaries.rs        # Tier 2: Boundary and corner cases
  ├── e2e_tier3_combinations.rs      # Tier 3: Pairwise cross-feature interactions
  ├── e2e_tier4_workloads.rs         # Tier 4: Real-world application scenarios
  └── test_harness/                  # Mock endpoints, headless test drivers
  ```

## Real-World Application Scenarios (Tier 4)
| # | Scenario | Features Exercised | Complexity |
|---|----------|--------------------|------------|
| 1 | Audiophile Listening Session | FLAC 24-bit decode, 10-band EQ active, FFT shaders pulsating, >30s ledger record | High |
| 2 | Spotify Onboarding & Streaming Flow | Keyring save, PKCE session establish, 320 kbps Vorbis playback, SMTC sync | High |
| 3 | Mega-Library Virtual Scroll & Search | 10,000 tracks virtual table, Ctrl+K search filter <16ms, queue load | High |
| 4 | Karaoke Party Theater View | LRCLIB syllable parsing, clock drift slew, DoF blur, countdown orb on 12s break | High |
| 5 | Seamless Party DJ Crossfade | Local FLAC to Spotify stream crossfade with custom Bézier curve, gapless switch | High |
| 6 | Minimalist Desktop Workflow | Mini-player edge snap, hover expansion, background play, warm-resume restart | Medium |

## Coverage Thresholds
- **Tier 1 (Feature Coverage)**: ≥5 test cases per feature (28 features × 5 = 140 tests).
- **Tier 2 (Boundary & Corner)**: ≥5 test cases per feature (28 features × 5 = 140 tests).
- **Tier 3 (Cross-Feature Combinations)**: ≥28 tests covering major pairwise interactions.
- **Tier 4 (Real-World Workloads)**: ≥14 application-level realistic scenarios.
- **Total Minimum Target**: ≥322 test cases.
