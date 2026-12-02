//! Our CC0 board keeps grouped shapes as ordinary board items.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{InputFormat, Severity};
use kicad_pcb::KiCad;

const BOARD: &[u8] = include_bytes!("boards/k10-dims-tables.kicad_pcb");

#[test]
fn groups_do_not_drop_or_duplicate_their_members() {
    let text = std::str::from_utf8(BOARD).unwrap();
    let root = kicad_pcb::sexpr::parse(text).unwrap();
    assert_eq!(root.children("group").count(), 6);
    assert_eq!(root.children("dimension").count(), 30);
    assert_eq!(root.children("table").count(), 6);
    assert_eq!(root.children("barcode").count(), 6);
    assert_eq!(root.children("image").count(), 1);
    let read = KiCad.read(BOARD).unwrap();
    assert!(!read.notes.iter().any(|n| n.message.contains("\"group\"")));
    let ungrouped = format!("{})", text.split("\t(group ").next().unwrap());
    let plain = KiCad.read(ungrouped.as_bytes()).unwrap();
    assert_eq!(read.board, plain.board);
    // Missing, repeated, or cyclic references never drive traversal of the board.
    let grouped = format!(
        "{} (group \"cycle\" (uuid \"cycle\") (members \"cycle\" \"missing\")))",
        text.trim_end().strip_suffix(')').unwrap()
    );
    let again = KiCad.read(grouped.as_bytes()).unwrap();
    assert_eq!(read.board.graphics, again.board.graphics);
    assert_eq!(read.board.copper, again.board.copper);
    assert_eq!(read.board.mask_openings, again.board.mask_openings);
    assert!(!again
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("group")));
    // Four rectangle sides and twelve table border segments on each face.
    assert_eq!(read.board.graphics.len(), 32);
    assert_eq!(read.board.copper.len(), 32);
    assert_eq!(read.board.mask_openings.len(), 32);
}

#[test]
fn tables_keep_cell_text_and_dimensions_and_images_are_info() {
    let o = KiCad.read(BOARD).unwrap();
    assert_eq!(o.board.texts.len(), 24);
    for layer in ["F.SilkS", "B.SilkS", "F.Cu", "B.Cu", "F.Mask", "B.Mask"] {
        let cells: Vec<_> = o
            .board
            .texts
            .iter()
            .filter(|t| o.board.layers[t.layer].name == layer)
            .collect();
        assert_eq!(cells.len(), 4);
        assert!(cells.iter().all(|t| (t.height - 1.0).abs() < 0.001));
        let first = cells.iter().find(|t| t.content == "R1C1").unwrap();
        assert!((first.at.y + 165.5).abs() < 0.001);
    }
    for (kind, count) in [("dimension", 30), ("image", 1)] {
        let note = o
            .notes
            .iter()
            .find(|n| n.message.contains(&format!("\"{kind}\"")))
            .unwrap();
        assert_eq!(note.severity, Severity::Info);
        assert!(note.message.starts_with(&count.to_string()));
        assert!(note
            .message
            .contains("KiCad 10 STEP export leaves them out too"));
    }
}

#[test]
fn unreadable_table_bounds_are_reported() {
    for coords in ["NaN", "1e400", "-inf", "200000"] {
        let text = format!(
            r#"(kicad_pcb (version 20260206) (generator_version "10.0")
          (layers (0 "F.Cu" signal))
          (table (layer "F.Cu") (cells (table_cell "T"
            (start {coords} 0) (end 10 5)))) )"#
        );
        let o = KiCad.read(text.as_bytes()).unwrap();
        assert!(o.board.texts.is_empty());
        assert!(o.board.copper.is_empty());
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("cell bounds")));
    }
}
