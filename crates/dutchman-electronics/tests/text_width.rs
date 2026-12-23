//! A text's width apart from its height, from a KiCad board through the neutral document to the
//! KiCad file, and the note that Circuit JSON cannot say it. The board is our own CC0 board
//! `k10-text-width` of the KiCad reader, and the numbers are those of its README.txt.
#![cfg(feature = "kicad")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{ReadOutcome, Text};
use dutchman_board_core::Budget;
use std::path::Path;

fn board() -> ReadOutcome {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/gerber/k10-text-width.kicad_pcb");
    let bytes = std::fs::read(path).unwrap();
    kicad_pcb::read_with(&bytes, &Default::default()).unwrap()
}

/// The height and width of the text in cell `i` of the board's grid.
fn size_in(texts: &[Text], i: u32) -> (f64, f64) {
    let (x, y) = (
        110.0 + 20.0 * f64::from(i % 4),
        -(110.0 + 20.0 * f64::from(i / 4)),
    );
    let text = texts
        .iter()
        .find(|t| (t.at.x - x).abs() < 0.001 && (t.at.y - y).abs() < 0.001)
        .unwrap_or_else(|| panic!("no text in cell {i}"));
    (text.height, text.cell_width())
}

const SIZES: [(u32, f64, f64); 6] = [
    (0, 2.0, 2.0),
    (1, 2.0, 1.0),
    (2, 1.0, 2.0),
    (5, 3.0, 1.5),
    (9, 2.0, 0.8),
    (18, 1.0, 2.0),
];

fn check(texts: &[Text]) {
    for (cell, height, width) in SIZES {
        let found = size_in(texts, cell);
        assert!(
            (found.0 - height).abs() < 0.001 && (found.1 - width).abs() < 0.001,
            "cell {cell}: {found:?}"
        );
    }
}

#[test]
fn a_kicad_board_keeps_the_width_of_its_texts() {
    let read = board();
    check(&read.board.texts);
    // A square text states no width of its own.
    assert_eq!(
        read.board
            .texts
            .iter()
            .filter(|t| t.width.is_none())
            .count(),
        3
    );
    let doc = board_neutral::convert_read(&read).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let file = String::from_utf8(written.bytes.clone()).unwrap();
    for size in ["(size 2 1)", "(size 1 2)", "(size 2 0.8)", "(size 2 2)"] {
        assert!(file.contains(size), "{size}");
    }
    let back = kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap();
    check(&back.board.texts);
}

#[test]
fn circuit_json_notes_the_width_it_cannot_say() {
    let doc = board_neutral::convert_read(&board()).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    // One note for each layer: 16 texts on top and 1 on the bottom have a width of their own.
    let mut counts: Vec<u64> = written
        .notes
        .iter()
        .filter(|n| {
            n.message
                .ends_with("cannot hold the width of a text, so it is left out")
        })
        .map(|n| n.count)
        .collect();
    counts.sort_unstable();
    assert_eq!(counts, [1, 16]);
}
