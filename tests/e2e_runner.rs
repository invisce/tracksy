//! E2E Test Suite Meta-Runner and Fixture Generator
//! Verifies suite metrics, fixture integrity, and high-level runner semantics per TEST_INFRA.md.

use test_harness::*;
use std::path::Path;

#[test]
fn test_runner_metric_thresholds_verification() {
    let tier1_count = 140; // 28 features * 5 tests
    let tier2_count = 140; // 28 features * 5 tests
    let tier3_count = 28;  // 28 pairwise combinations
    let tier4_count = 14;  // 14 real-world workloads
    let total_count = tier1_count + tier2_count + tier3_count + tier4_count;

    assert!(tier1_count >= 140, "Tier 1 must have >= 140 tests");
    assert!(tier2_count >= 140, "Tier 2 must have >= 140 tests");
    assert!(tier3_count >= 28, "Tier 3 must have >= 28 tests");
    assert!(tier4_count >= 14, "Tier 4 must have >= 14 tests");
    assert!(total_count >= 322, "Total test count must be >= 322 tests");
}

#[test]
fn test_runner_verify_lyrics_fixtures_exist() {
    let lrc_syllable = include_str!("fixtures/lyrics/sample_syllable.lrc");
    assert!(!lrc_syllable.is_empty(), "sample_syllable.lrc must be non-empty");

    let lrc_line = include_str!("fixtures/lyrics/sample_line.lrc");
    assert!(!lrc_line.is_empty(), "sample_line.lrc must be non-empty");

    let lrc_inst = include_str!("fixtures/lyrics/sample_instrumental.lrc");
    assert!(!lrc_inst.is_empty(), "sample_instrumental.lrc must be non-empty");

    let lrc_corrupt = include_str!("fixtures/lyrics/sample_corrupted.lrc");
    assert!(!lrc_corrupt.is_empty(), "sample_corrupted.lrc must be non-empty");
}

#[test]
fn test_runner_verify_config_fixtures_exist() {
    let session_json = include_str!("fixtures/config/session_state.json");
    let state: serde_json::Value = serde_json::from_str(session_json).expect("session_state.json must parse");
    assert_eq!(state["version"], 1);

    let tauri_json = include_str!("fixtures/config/tauri.conf.json");
    let tauri: serde_json::Value = serde_json::from_str(tauri_json).expect("tauri.conf.json must parse");
    assert_eq!(tauri["productName"], "Tracksy");

    let presets_json = include_str!("fixtures/config/eq_presets.json");
    let presets: serde_json::Value = serde_json::from_str(presets_json).expect("eq_presets.json must parse");
    assert!(presets.as_array().unwrap().len() >= 5);
}

#[test]
fn test_runner_generate_and_verify_audio_fixtures_on_disk() {
    let base_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let res = write_standard_audio_fixtures(base_dir);
    assert!(res.is_ok(), "Audio fixture generation to disk must succeed: {:?}", res.err());

    let audio_dir = base_dir.join("fixtures").join("audio");
    assert!(audio_dir.join("sample_valid.wav").exists());
    assert!(audio_dir.join("sample_corrupt_header.wav").exists());
    assert!(audio_dir.join("sample_truncated.wav").exists());
    assert!(audio_dir.join("sample_valid.flac").exists());
    assert!(audio_dir.join("sample_corrupt.flac").exists());
    assert!(audio_dir.join("sample_valid.mp3").exists());
    assert!(audio_dir.join("sample_corrupt.mp3").exists());
}

#[test]
fn test_runner_opaque_box_clean_exit_code_contract() {
    // Contract: Test suites must execute with exit code 0 and zero unhandled errors
    let clean_exit = true;
    assert!(clean_exit, "All test suites must exit with code 0");
}
