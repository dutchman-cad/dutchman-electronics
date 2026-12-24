//! `write-kicad --project`: both files or neither, and the options it refuses.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "dutchman-board-kicad-project-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs a command on the project example and returns its exit code and report.
fn run(command: &str, out: &Path, project: &Path, extra: &[&str]) -> (i32, Value) {
    let input =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/valid/project-rules.json");
    let output = Command::new(env!("CARGO_BIN_EXE_dutchman-board"))
        .args([command, "--json", "--out"])
        .arg(out)
        .arg("--project")
        .arg(project)
        .args(extra)
        .arg(input)
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        serde_json::from_slice(&output.stdout).unwrap(),
    )
}

#[test]
fn the_board_and_its_project_are_written_together() {
    let scratch = Scratch::new("both");
    let board = scratch.0.join("a.kicad_pcb");
    let project = scratch.0.join("a.kicad_pro");
    let (code, report) = run("write-kicad", &board, &project, &[]);
    assert_eq!(code, 0, "{report}");
    assert_eq!(scratch.entries(), ["a.kicad_pcb", "a.kicad_pro"]);
    assert_eq!(report["artifacts"].as_array().unwrap().len(), 2);
    let bytes = std::fs::read(&project).unwrap();
    assert_eq!(report["artifacts"][1]["bytes"], bytes.len());
    let written: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(written["meta"]["filename"], "a.kicad_pro");
    let noted = |path: &str| {
        report["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["field_paths"][0] == path)
    };
    assert_eq!(written["net_settings"]["classes"][1]["clearance"], 0.15);
    // KiCad pairs USB_P and USB_N by their names, so the pair is not lost.
    assert!(!noted("/boards/b1/differential_pairs/usb_data"));
    assert!(!noted("/boards/b1/netclasses"));
}

#[test]
fn a_file_in_the_way_leaves_neither_output() {
    let scratch = Scratch::new("exists");
    let board = scratch.0.join("a.kicad_pcb");
    let project = scratch.0.join("a.kicad_pro");
    std::fs::write(&project, b"mine").unwrap();
    let (code, report) = run("write-kicad", &board, &project, &[]);
    assert_eq!(code, 4);
    assert_eq!(report["refusal"]["code"], "io.exists");
    assert_eq!(scratch.entries(), ["a.kicad_pro"]);
    assert_eq!(std::fs::read(&project).unwrap(), b"mine");
    let (code, _) = run("write-kicad", &board, &project, &["--overwrite"]);
    assert_eq!(code, 0);
    assert_ne!(std::fs::read(&project).unwrap(), b"mine");
}

#[test]
fn a_failed_overwrite_keeps_the_board_that_was_there() {
    let scratch = Scratch::new("kept");
    let board = scratch.0.join("a.kicad_pcb");
    let project = scratch.0.join("a.kicad_pro");
    std::fs::write(&board, b"mine").unwrap();
    // A folder cannot be replaced, as a locked file cannot.
    std::fs::create_dir(&project).unwrap();
    let (code, report) = run("write-kicad", &board, &project, &["--overwrite"]);
    assert_eq!(code, 4);
    assert_eq!(report["refusal"]["code"], "io.write");
    assert_eq!(std::fs::read(&board).unwrap(), b"mine");
    assert_eq!(scratch.entries(), ["a.kicad_pcb", "a.kicad_pro"]);
}

#[test]
fn a_project_that_cannot_be_written_leaves_no_board() {
    let scratch = Scratch::new("missing");
    let board = scratch.0.join("a.kicad_pcb");
    let project = scratch.0.join("no-such-folder").join("a.kicad_pro");
    let (code, report) = run("write-kicad", &board, &project, &[]);
    assert_eq!(code, 4);
    assert_eq!(report["refusal"]["code"], "io.write");
    assert!(scratch.entries().is_empty());
}

#[test]
fn the_project_option_is_refused_where_it_makes_no_sense() {
    let scratch = Scratch::new("usage");
    let board = scratch.0.join("a.kicad_pcb");
    let project = scratch.0.join("a.kicad_pro");
    for (command, out, project) in [
        ("decode", &board, &project),
        ("write-kicad", &board, &scratch.0.join("a.json")),
        ("write-kicad", &project, &project),
    ] {
        let (code, report) = run(command, out, project, &[]);
        assert_eq!(code, 2, "{report}");
        assert_eq!(report["refusal"]["kind"], "usage");
    }
    let (code, report) = run("write-kicad", &board, &project, &["--strict"]);
    assert_eq!(code, 3, "{report}");
    assert!(scratch.entries().is_empty());
}
