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

/// Where the KiCad board puts the designator of this part, with Y up as in the source. A field
/// lies in the frame of its footprint, whose turn is counter-clockwise on the screen.
fn designator(board: &str, name: &str) -> Vec<(f64, f64)> {
    let numbers = |line: &str| -> Vec<f64> {
        let at = line.split("(at ").nth(1).unwrap();
        at.split([' ', ')'])
            .map_while(|word| word.parse().ok())
            .collect()
    };
    let start = format!("(property \"Reference\" \"{name}\" (at ");
    let mut part = Vec::new();
    let mut found = Vec::new();
    for line in board.lines() {
        if line.starts_with("(footprint ") {
            part = numbers(line);
        } else if line.starts_with(&start) {
            let (own, turn) = (numbers(line), part.get(2).copied().unwrap_or(0.0));
            let (sin, cos) = turn.to_radians().sin_cos();
            let x = part[0] + own[0] * cos + own[1] * sin;
            let y = part[1] - own[0] * sin + own[1] * cos;
            found.push((x, -y));
        }
    }
    found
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
    // KiCad centers each line on its advance, Altium on its ink. DejaVu Sans Mono has 2048
    // units to the em and a cell of 2384, so one unit is 1.4/2384 = 0.000587248 mm. "SAMPLE"
    // has 139 units before its ink and 131 after it, "TEXT" 47 and 47: their ink centers lie
    // 4 units and 0 from their advance centers, and the block moves back the middle of the two,
    // 2 units = 0.001174 from x 16.
    has(&lines, 15.998825, 7.841843);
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

/// text-frames-2: DejaVu Sans Mono 1.4 mm high (one unit of the font is 1.4/2384 = 0.000587248
/// mm), "SAMPLE" over "TEXT", justified left at x 3, to the top at y 10.48798 and to the center
/// at y 14.23798 (README.txt). KiCad's em is that of the font, 1.4 x 2048/2384 mm, and its size
/// for it 0.85966.
///
/// The "S" reaches 29 units below the baseline and 1520 above it, the letters of "TEXT" from 0
/// to 1493. Altium puts the ink bottoms 1.2 x 1493 units = 1.052114 mm apart, so its baselines
/// lie 29 units farther apart than that; KiCad's are evenly spaced.
///
/// Top: the first baseline lies 1520 units = 0.892617 below the frame's top, and KiCad puts it
/// one size = 0.85966 below the position, so y = 10.48798 - 0.892617 + 0.85966 = 10.455022.
///
/// Center: the ink reaches from the second line's bottom, 1.052114 below the first line's, to
/// 1549 units = 0.909647 above the first line's, so the first line's ink bottom lies 0.071234
/// above the anchor. The first baseline is 29 units higher, 0.088264, and the second
/// 0.071234 - 1.052114 = -0.980880. KiCad puts their middle, -0.446308, 0.415 sizes = 0.356759
/// below the position, so y = 14.23798 - 0.446308 + 0.356759 = 14.148430.
///
/// Left: the ink starts 47 units = 0.027601 after the pen ("T").
#[test]
fn top_and_center_outline_frames_keep_the_baseline_of_the_anchored_line() {
    let board = converted("text-frames-2.PcbDoc", "kicad");
    let lines = places(&board, "SAMPLE\\nTEXT");
    has(&lines, 2.972399, 10.455022);
    has(&lines, 2.972399, 14.148430);
}

/// text-kinds: "CM" and "CT" in DejaVu Sans Mono 1 mm high (one unit is 1/2384 mm), in 10 x 4
/// frames, centered across at x 23, "CM" in the middle at y 12.48798 and "CT" at the top at
/// y 20.98798 (README.txt). KiCad's size for the font's em is 0.614043.
///
/// Across, "C" starts 139 units after its pen, "M" ends 88 before the end of its advance, and
/// "T" 47: the ink centers lie 25.5 and 46 units = 0.010696 and 0.019295 right of the advance
/// centers, on which KiCad centers, so the texts move that far left.
///
/// Up, "C" reaches from -29 to 1520 units. "CM" is centered on that ink: its baseline lies 745.5
/// units = 0.312710 below the anchor, and KiCad's 0.415 sizes = 0.254828 below the position.
/// "CT" hangs from the top: 1520 units = 0.637584 below the anchor, and KiCad's one size.
#[test]
fn centered_outline_texts_are_centered_by_their_ink() {
    let board = converted("text-kinds.PcbDoc", "kicad");
    has(&places(&board, "CM"), 22.989303, 12.430098);
    has(&places(&board, "CT"), 22.980705, 20.964438);
}

#[test]
fn a_stroke_text_starts_where_altium_starts_it() {
    let board = converted("all-features.PcbDoc", "kicad");
    // Height 0.8, pen 0.12: C7 on top and R12 mirrored on the bottom.
    has(&designator(&board, "C7"), 29.288671, 21.895854);
    has(&designator(&board, "R12"), 38.939423, 14.495854);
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
