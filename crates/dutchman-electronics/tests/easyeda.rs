#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "easyeda")]
//! The command detects and reads an EasyEDA Standard board (an openly licensed one, see
//! `crates/easyeda/tests/boards`).

use std::path::{Path, PathBuf};
use std::process::Command;

fn board() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../easyeda/tests/boards/scsi-terminator/scsi-terminator.json")
}

fn run(args: &[&str]) -> (bool, serde_json::Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        serde_json::from_slice(&out.stdout).unwrap(),
    )
}

#[test]
fn detect_names_the_format_by_the_file_contents() {
    let board = board();
    let (ok, v) = run(&["detect", board.to_str().unwrap(), "--json"]);
    assert!(ok, "{v}");
    assert_eq!(v["format"], "easyeda_std");
    assert_eq!(v["detection"], "yes");
}

#[test]
fn read_writes_a_package_and_says_what_it_did_not_read() {
    let board = board();
    let out = std::env::temp_dir().join(format!("de-easyeda-read-{}", std::process::id()));
    std::fs::remove_dir_all(&out).ok();
    let (ok, v) = run(&[
        "read",
        board.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
        "--json",
    ]);
    assert!(ok, "{v}");
    assert!(
        v["notes"].to_string().contains("not read yet"),
        "{}",
        v["notes"]
    );
    assert!(std::fs::read_dir(&out).unwrap().next().is_some());
    std::fs::remove_dir_all(&out).unwrap();
}
