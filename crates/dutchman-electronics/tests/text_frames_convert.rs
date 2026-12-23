//! `convert` on our CC0 text frame boards and `all-features`: framed texts are written as the
//! lines Altium sets, and texts lie where Altium draws them in KiCad.
//!
//! The places follow from the board's numbers (README.txt), KiCad's text placement
//! (docs/kicad-text-metrics.md), and the side bearings of the first and last letters; KiCad
//! 10.0.9's plot of texts so placed matches the edges of Altium's Gerber
//! (docs/altium-text-frames.md, "In KiCad").
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]

use std::path::{Path, PathBuf};
use std::process::Command;

const TOLERANCE: f64 = 0.001;

/// Converts one of our Altium boards and gives the file written.
fn converted(board: &str, to: &str) -> String {
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards")
        .join(board);
    // Its own folder: a project file and 3D models can go beside the board.
    let folder: PathBuf =
        std::env::temp_dir().join(format!("de-frames-{board}-{to}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let out = folder.join(match to {
        "kicad" => "board.kicad_pcb",
        _ => "board.circuit.json",
    });
    let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .arg("convert")
        .arg(&input)
        .args(["--to", to, "--force", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let written = std::fs::read_to_string(&out).unwrap();
    std::fs::remove_dir_all(&folder).ok();
    written
}

/// Where the KiCad board puts each text of this string, with Y up as in the source.
fn places(board: &str, content: &str) -> Vec<(f64, f64)> {
    let start = format!("(gr_text \"{content}\" (at ");
    board
        .lines()
        .filter_map(|line| line.strip_prefix(&start))
        .map(|rest| {
            let mut words = rest.split([' ', ')']);
            let mut number = || words.next().unwrap().parse::<f64>().unwrap();
            let x = number();
            (x, -number())
        })
        .collect()
}

fn has(places: &[(f64, f64)], x: f64, y: f64) {
    assert!(
        places
            .iter()
            .any(|p| (p.0 - x).abs() < TOLERANCE && (p.1 - y).abs() < TOLERANCE),
        "no text at ({x}, {y}): {places:?}"
    );
}

#[test]
fn framed_texts_are_broken_and_placed_as_altium_sets_them() {
    let board = converted("text-frames.PcbDoc", "kicad");
    // Stroke font, height 1, pen 0.15, then TrueType DejaVu Sans Mono, height 1.4; each row
    // justified left, center, and right. A word wider than its frame stays whole.
    let lines = places(&board, "SAMPLE\\nTEXT");
    assert_eq!(lines.len(), 6);
    has(&lines, 2.806080, 19.869822);
    has(&lines, 15.850003, 19.869822);
    has(&lines, 28.893925, 19.869822);
    has(&lines, 2.972399, 7.841843);
    has(&lines, 16.0, 7.841843);
    has(&lines, 29.027601, 7.841843);
    let word = places(&board, "SAMPLETEXTWORD");
    has(&word, 32.710843, 19.869822);
    has(&word, 32.918372, 7.858873);
    // Only the outline font's line spacing is one KiCad follows.
    let spaced = board
        .lines()
        .filter(|l| l.contains("(line_spacing 0.728"))
        .count();
    assert_eq!(spaced, 3, "{board}");
}

#[test]
fn top_and_center_frames_and_a_widened_frame_keep_their_edges() {
    // Seven stroke texts with a 0.25 mm pen; SAMPLE is wider than the 6 mm frame, which Altium
    // widens to the right by 0.164797.
    let board = converted("text-frames-3.PcbDoc", "kicad");
    let lines = places(&board, "SAMPLE\\nTEXT");
    assert_eq!(lines.len(), 7);
    has(&lines, 15.932401, 22.134619);
}

#[test]
fn a_stroke_text_starts_where_altium_starts_it() {
    let board = converted("all-features.PcbDoc", "kicad");
    // Height 0.8, pen 0.12: C7 on top and R12 mirrored on the bottom.
    has(&places(&board, "C7"), 29.288671, 21.895854);
    has(&places(&board, "R12"), 38.939423, 14.495854);
}

#[test]
fn circuit_json_gets_the_lines() {
    let json = converted("text-frames.PcbDoc", "tscircuit");
    let elements: serde_json::Value = serde_json::from_str(&json).unwrap();
    let texts: Vec<&str> = elements
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "pcb_silkscreen_text")
        .map(|e| e["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts.iter().filter(|t| **t == "SAMPLE\nTEXT").count(), 6);
    assert_eq!(texts.iter().filter(|t| **t == "SAMPLETEXTWORD").count(), 2);
}
