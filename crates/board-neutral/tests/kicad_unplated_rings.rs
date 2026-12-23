//! Unplated holes with copper rings, from the board `k10-unplated-rings`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use board_model::BoardReader;
use board_neutral::convert_read;
use dutchman_board_core::Budget;
use dutchman_board_model::{validate, LayerShape};

const BOARD: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-unplated-rings.kicad_pcb");

#[test]
fn a_ring_on_one_face_stays_in_the_written_board() {
    let doc = convert_read(&kicad_pcb::KiCad.read(BOARD).unwrap()).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    let pads: Vec<_> = doc.boards["board"]
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .collect();
    assert_eq!(pads.len(), 2);
    // Every copper layer of the four is stated.
    for pad in &pads {
        assert_eq!(pad.padstack.layers.len(), 4, "{:?}", pad.padstack.layers);
    }
    let bare = |n: usize| {
        pads.iter().any(|pad| {
            let none = pad.padstack.layers.values();
            none.filter(|s| matches!(s, LayerShape::NoCopper)).count() == n
        })
    };
    assert!(bare(2) && bare(3));
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("(pad ")).collect();
    // Both rings: one pad for each face. The ring on the back alone: one pad.
    assert_eq!(lines.len(), 3, "{text}");
    let holes = lines.iter().filter(|l| l.contains("np_thru_hole"));
    assert_eq!(holes.count(), 2, "{text}");
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.contains("(layers \"B.Cu\""))
            .count(),
        2,
        "{text}"
    );
}
