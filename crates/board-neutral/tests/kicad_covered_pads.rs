//! A KiCad pad is open in the solder mask of a side only where it names that side's mask layer.
//! It stays covered through the neutral document, to KiCad and to Circuit JSON.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{Board, CopperItem, InputFormat, Side};
use dutchman_board_core::Budget;

/// Our own snippet (CC0-1.0): pads 1 and 2 are covered in front, pad 3 is open, pad 4 is a
/// drilled pad open in front only, and pad 5 opens the mask behind its copper too.
const SOURCE: &[u8] = br#"(kicad_pcb (version 20241229)
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
        (25 "Edge.Cuts" user))
    (setup (pad_to_mask_clearance 0.1))
    (gr_rect (start 0 0) (end 30 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (footprint "probe:p" (layer "F.Cu") (at 5 5)
        (property "Reference" "P1" (at 0 -3) (layer "F.SilkS") (hide yes))
        (pad "1" smd rect (at 0 0) (size 2 1) (layers "F.Cu"))
        (pad "2" smd rect (at 4 0) (size 2 1) (layers "F.Cu" "B.Mask"))
        (pad "3" smd rect (at 8 0) (size 2 1) (layers "F.Cu" "F.Mask"))
        (pad "4" thru_hole circle (at 12 0) (size 2 2) (drill 1) (layers "*.Cu" "F.Mask"))
        (pad "5" smd rect (at 16 0) (size 2 1) (layers "F.Cu" "*.Mask") (solder_mask_margin 0.2))))"#;

fn tented(board: &Board) -> Vec<(String, [Option<bool>; 2])> {
    let mut found: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Pad { number, tented, .. } => Some((number.clone()?, *tented)),
            _ => None,
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_pad_is_covered_where_it_names_no_mask_layer() {
    let source = kicad_pcb::KiCad.read(SOURCE).unwrap();
    let expected = [
        ("1", [Some(true), None]),
        ("2", [Some(true), None]),
        ("3", [None, None]),
        ("4", [None, Some(true)]),
        ("5", [None, None]),
    ]
    .map(|(n, t)| (n.to_string(), t));
    assert_eq!(tented(&source.board), expected);
    // The openings behind pad 2 and pad 5, grown by 0.1 and 0.2 mm.
    let sides: Vec<_> = source.board.mask_openings.iter().map(|o| o.side).collect();
    assert_eq!(sides, [Side::Bottom, Side::Bottom]);

    let doc = board_neutral::convert_read(&source).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let again = kicad_pcb::KiCad.read(&written.bytes).unwrap().board;
    let front = |board: &Board| {
        tented(board)
            .into_iter()
            .map(|(n, t)| (n, t[0]))
            .collect::<Vec<_>>()
    };
    assert_eq!(front(&again), front(&source.board));

    let circuit = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<serde_json::Value> = serde_json::from_slice(&circuit.bytes).unwrap();
    // An open pad with a margin of its own is stated as covered too: see docs/tscircuit.md.
    let covered = elements
        .iter()
        .filter(|e| e["type"] == "pcb_smtpad" && e["is_covered_with_solder_mask"] == true)
        .filter(|e| e.get("soldermask_margin").is_none())
        .count();
    assert_eq!(covered, 2);
}

#[test]
fn our_board_with_pads_on_the_front_copper_alone_keeps_them_covered() {
    let source = include_bytes!("../../kicad-pcb/tests/boards/k10-copper-nets.kicad_pcb");
    let board = kicad_pcb::KiCad.read(source).unwrap().board;
    for number in ["1", "2"] {
        let covered = tented(&board)
            .iter()
            .any(|(n, t)| n == number && t[0] == Some(true));
        assert!(covered, "pad {number}: {:?}", tented(&board));
    }
}
