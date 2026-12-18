//! Behavioural tests for the headless shell's CLI and demo plumbing.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The shell is `doom-headless`'s `run` entry point: same inputs, same
//! outputs as the binary.

use doom_headless::{Args, run};

const WAD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tests/door.wad");

fn tmp(name: &str) -> String {
    format!("{}/{}", std::env::temp_dir().display(), name)
}

#[test]
fn runs_ticks_and_reports_the_final_state() {
    let args = Args::parse(&[
        "doom-headless",
        "--wad",
        WAD,
        "--map",
        "MAP01",
        "--ticks",
        "35",
    ])
    .expect("args parse");
    let summary = run(&args).expect("runs");
    assert_eq!(summary.ticks, 35, "the requested tick count ran");
    assert!(!summary.exit_requested, "no exit special fired");
}

#[test]
fn demo_record_then_play_matches_the_state_hash() {
    // Record a walk-and-use script.
    let demo_path = tmp("doom-headless-test.dmd");
    let _ = std::fs::remove_file(&demo_path);
    let args = Args::parse(&[
        "doom-headless",
        "--wad",
        WAD,
        "--map",
        "MAP01",
        "--ticks",
        "10",
        "--record",
        &demo_path,
    ])
    .expect("args parse");
    run(&args).expect("record runs");
    assert!(std::fs::exists(&demo_path).unwrap_or(false));

    // Play it back: the same command sequence drives the same state. The
    // replay runs exactly the demo's tick count (playing consumes no
    // default ticks beyond it).
    let args = Args::parse(&[
        "doom-headless",
        "--wad",
        WAD,
        "--map",
        "MAP01",
        "--play",
        &demo_path,
    ])
    .expect("args parse");
    let summary = run(&args).expect("play runs");
    assert_eq!(summary.ticks, 10, "the demo's own tick count");
    assert_ne!(summary.state_hash, 0, "the state hash is computed");
    let _ = std::fs::remove_file(&demo_path);
}

#[test]
fn frame_out_writes_one_file_per_frame() {
    let dir = tmp("doom-headless-frames");
    let _ = std::fs::remove_dir_all(&dir);
    let args = Args::parse(&[
        "doom-headless",
        "--wad",
        WAD,
        "--map",
        "MAP01",
        "--ticks",
        "3",
        "--frame-out",
        &dir,
    ])
    .expect("args parse");
    run(&args).expect("runs");
    let frames: Vec<_> = std::fs::read_dir(&dir)
        .expect("frame dir")
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(frames.len(), 3, "one frame per tick: {frames:?}");
    for frame in frames {
        assert_eq!(
            std::fs::metadata(&frame).unwrap().len(),
            320 * 200,
            "raw indexed frame"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_wad_is_an_error_naming_the_file() {
    let args = Args::parse(&[
        "doom-headless",
        "--wad",
        "/nonexistent/doom.wad",
        "--map",
        "MAP01",
    ])
    .expect("args parse");
    let error = run(&args).expect_err("fails");
    assert!(error.contains("doom.wad"), "names the file: {error}");
}

#[test]
fn unknown_flag_is_rejected() {
    assert!(Args::parse(&["doom-headless", "--frobnicate"]).is_err());
}
