//! Written neutral outlines parse as KiCad S-expressions and read back without geometry drift.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use dutchman_board_core::Budget;
use dutchman_board_model::Document;

#[test]
fn neutral_examples_are_deterministic_and_parse() {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../board-format/examples/valid");
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let doc: Document = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        if doc.boards.len() != 1 {
            continue;
        }
        let one = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let two = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        assert_eq!(one.bytes, two.bytes, "{}", path.display());
        let text = std::str::from_utf8(&one.bytes).unwrap();
        let tree = kicad_pcb::sexpr::parse(text).unwrap();
        assert_eq!(tree.head(), Some("kicad_pcb"));
    }
}

#[test]
fn outline_coordinates_survive_sexpressions() {
    // outline-arcs.json records its authored dimensions in the example itself.
    let doc: Document = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/outline-arcs.json"
    ))
    .unwrap();
    let result = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    assert!(text.contains("gr_arc"));
    let read = kicad_pcb::read_with(&result.bytes, &Default::default()).unwrap();
    let lines: Vec<_> = read
        .board
        .outline
        .outer
        .segments
        .iter()
        .filter_map(|s| match s {
            board_model::Segment::Line { from, to } => Some((from, to)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 4);
    assert!(lines
        .iter()
        .any(|(a, b)| (a.x - b.x).abs() > 35.999 && (a.y - b.y).abs() < 0.001));
    let arcs: Vec<_> = read
        .board
        .outline
        .outer
        .segments
        .iter()
        .filter_map(|s| match s {
            board_model::Segment::Arc { radius, .. } => Some(*radius),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 4);
    assert!(arcs.iter().all(|r| (r - 2.0).abs() < 0.001));
    assert!(dutchman_board_format_kicad::encode(&doc, &Budget::default(), true).is_err());
    assert!(result
        .notes
        .iter()
        .all(|n| n.stage == dutchman_board_core::Stage::Encode));
}
