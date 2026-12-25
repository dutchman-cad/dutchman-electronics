//! LibrePCB projects through the command: `detect`, `layers`, `read`, and `convert` on the
//! hand-written CC0 projects of `crates/librepcb/tests/boards`.
#![cfg(feature = "librepcb")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn command(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()
        .unwrap()
}

fn board(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../librepcb/tests/boards")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

/// A new, empty folder for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("librepcb-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// All that the command said.
fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_project_is_detected_by_its_folder_and_its_files() {
    for path in [
        "version-2",
        "version-2/version-2.lpp",
        "version-1/boards/second/board.lp",
        "version-0.1",
    ] {
        let out = command(&["detect", &board(path)]);
        assert!(out.status.success(), "{path}: {}", said(&out));
        assert!(
            said(&out).starts_with("yes (librepcb)"),
            "{path}: {}",
            said(&out)
        );
    }
    let out = command(&["detect", &board("version-2/circuit/circuit.lp")]);
    assert!(!said(&out).contains("librepcb)"), "{}", said(&out));
}

#[test]
fn the_layers_of_a_project_are_listed() {
    let out = command(&["layers", &board("version-2"), "--json"]);
    assert!(out.status.success(), "{}", said(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["format"], "librepcb");
    let layers = v["layers"].as_array().unwrap();
    assert_eq!(layers[0]["name"], "top_cu");
    assert_eq!(layers[0]["drawn_as"], "copper-1");
    assert_eq!(layers[3]["name"], "bot_cu");
}

#[test]
fn a_package_is_built_from_a_project() {
    let dir = scratch("package");
    let out = command(&[
        "read",
        &board("version-2"),
        "--out",
        &dir.to_string_lossy(),
        "--json",
    ]);
    assert!(out.status.success(), "{}", said(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["source"]["format"], "librepcb");
}

#[test]
fn a_project_with_two_boards_needs_a_name() {
    let dir = scratch("boards");
    let file = dir.join("out.json").to_string_lossy().into_owned();
    let project = board("version-1");
    let args = ["convert", &project, "--to", "neutral", "--out", &file];
    let out = command(&args);
    assert!(!out.status.success());
    assert!(said(&out).contains("--board NAME"), "{}", said(&out));
    let mut named = args.to_vec();
    named.extend(["--board", "second"]);
    let out = command(&named);
    assert!(out.status.success(), "{}", said(&out));
}

#[test]
fn a_project_is_converted() {
    let dir = scratch("convert");
    for (target, name) in [("neutral", "out.json"), ("kicad", "out.kicad_pcb")] {
        let file = dir.join(name);
        let out = command(&[
            "convert",
            &board("version-2"),
            "--to",
            target,
            "--out",
            &file.to_string_lossy(),
        ]);
        assert!(out.status.success(), "{target}: {}", said(&out));
        let written = std::fs::read_to_string(&file).unwrap();
        for name in ["U1", "U2", "GND", "OUT", "Lamp v3"] {
            assert!(written.contains(name), "{target} has no {name}");
        }
    }
}
