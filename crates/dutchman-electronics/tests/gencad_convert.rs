//! GenCAD files in, KiCad and Circuit JSON out: every export of our own boards goes through the
//! neutral document and the writers, and is read back with every part, pad, and net.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "gencad", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, CopperItem, InputFormat};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[allow(dead_code)]
#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::{close, files, same_angle, Target, Trip};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gencad/tests/boards")
}

fn trip(path: &Path, target: Target) -> Trip {
    let label = path.display().to_string();
    let read = gencad::Gencad
        .read(&std::fs::read(path).unwrap())
        .unwrap_or_else(|e| panic!("{label}: read: {e}"));
    neutral_round_trip::trip(&label, read, target)
}

/// The nets that some copper of the board is on.
fn nets(board: &Board) -> BTreeSet<&str> {
    board.copper.iter().filter_map(CopperItem::net).collect()
}

/// Each pad's part, number, and net, sorted.
fn pads(board: &Board) -> Vec<[Option<&str>; 3]> {
    let mut all: Vec<_> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => {
                Some([owner.as_deref(), c.pad_number(), c.net()])
            }
            _ => None,
        })
        .collect();
    all.sort_unstable();
    all
}

#[test]
fn every_part_pad_and_net_reaches_kicad() {
    for path in files(&folder(), ".cad") {
        let Trip {
            source,
            back,
            label,
            ..
        } = &trip(&path, Target::Kicad);
        assert_eq!(nets(source), nets(back), "{label}");
        assert_eq!(pads(source), pads(back), "{label}");
        assert_eq!(source.components.len(), back.components.len(), "{label}");
        for part in &source.components {
            let there = back.components.iter().any(|other| {
                part.designator == other.designator
                    && part.comment == other.comment
                    && part.side == other.side
                    && close(part.at, other.at)
                    && same_angle(part.rotation_deg, other.rotation_deg, 360.0)
            });
            assert!(there, "{label}: {part:?} is not in {:?}", back.components);
        }
    }
}

#[test]
fn every_object_survives_or_a_note_names_its_loss() {
    for path in files(&folder(), ".cad") {
        trip(&path, Target::Kicad).check();
        trip(&path, Target::Circuit).check();
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_command_finds_reads_and_converts_a_file_by_its_first_lines() {
    let out = std::env::temp_dir().join(format!("de-gencad-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let board = folder().join("k10-all-features.cad");
    let board = board.to_str().unwrap();

    let found = run(&["detect", board, "--json"]);
    assert!(found.status.success(), "{found:?}");
    let found: serde_json::Value = serde_json::from_slice(&found.stdout).unwrap();
    assert!(found.to_string().contains("\"gencad\""), "{found}");

    let layers = run(&["layers", board, "--json"]);
    assert!(layers.status.success(), "{layers:?}");
    let layers: serde_json::Value = serde_json::from_slice(&layers.stdout).unwrap();
    let names: Vec<_> = layers["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["TOP", "INNER-1", "INNER-3", "BOTTOM", "BOARD"]);

    let written = out.join("board.kicad_pcb");
    let done = run(&[
        "convert",
        board,
        "--to",
        "kicad",
        "--out",
        written.to_str().unwrap(),
    ]);
    let back = std::fs::read(&written);
    // A drawing of another program has the same ending.
    let other = out.join("drawing.cad");
    std::fs::write(&other, "VERSION 3\nLINE 0 0 1 1\n").unwrap();
    let refused = run(&[
        "read",
        other.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    std::fs::remove_dir_all(&out).ok();

    assert!(done.status.success(), "{done:?}");
    let back = kicad_pcb::KiCad.read(&back.unwrap()).unwrap().board;
    assert_eq!(nets(&back), BTreeSet::from(["GND", "SIG"]));
    assert_eq!(back.components.len(), 7);
    assert!(!refused.status.success(), "{refused:?}");
}
