//! A KiCad via whose `padstack` gives some layers a ring of their own size keeps those sizes
//! through the neutral document and into a new KiCad board, also a layer without a ring.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{Board, CopperItem, InputFormat};
use dutchman_board_core::Budget;

/// Our own snippet (CC0-1.0): the forms KiCad 10.0.9 saves. The first via has 2 mm on both inner
/// layers and 3 mm on the back. The second has no ring on `In1.Cu`, its size there being its drill.
const SOURCE: &[u8] = br#"(kicad_pcb (version 20260206)
    (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal)
        (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (via (at 10 10) (size 0.8) (drill 0.3) (layers "F.Cu" "B.Cu")
        (padstack (mode front_inner_back) (layer "Inner" (size 2)) (layer "B.Cu" (size 3))))
    (via (at 20 10) (size 0.8) (drill 0.3) (layers "F.Cu" "B.Cu")
        (padstack (mode custom) (layer "In1.Cu" (size 0.3)) (layer "In2.Cu" (size 1.2))
            (layer "B.Cu" (size 0.8)))))"#;

/// A via's X, its size, and its ring on each other layer, by name, in micrometers.
type Via = (i64, i64, Vec<(String, i64)>);

fn vias(board: &Board) -> Vec<Via> {
    let um = |mm: f64| (mm * 1000.0).round() as i64;
    let mut found: Vec<_> = board
        .copper
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            CopperItem::Via { at, diameter, .. } => {
                let rings = board.via_rings.get(&i).into_iter().flatten();
                let rings = rings
                    .map(|(layer, size)| (board.layers[*layer].name.clone(), um(*size)))
                    .collect();
                Some((um(at.x), um(*diameter), rings))
            }
            _ => None,
        })
        .collect();
    found.sort();
    found
}

#[test]
fn ring_sizes_by_layer_stay() {
    let named = |rings: &[(&str, i64)]| {
        rings
            .iter()
            .map(|(name, size)| (name.to_string(), *size))
            .collect::<Vec<_>>()
    };
    let expected = [
        (
            10_000,
            800,
            named(&[("In1.Cu", 2000), ("In2.Cu", 2000), ("B.Cu", 3000)]),
        ),
        (20_000, 800, named(&[("In1.Cu", 300), ("In2.Cu", 1200)])),
    ];
    let source = kicad_pcb::KiCad.read(SOURCE).unwrap();
    assert_eq!(vias(&source.board), expected);

    let doc = board_neutral::convert_read(&source).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let again = kicad_pcb::KiCad.read(&written.bytes).unwrap().board;
    assert_eq!(vias(&again), expected);

    // Circuit JSON has one size for a via: both stay, with a note.
    let circuit = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<serde_json::Value> = serde_json::from_slice(&circuit.bytes).unwrap();
    let count = elements.iter().filter(|e| e["type"] == "pcb_via").count();
    assert_eq!(count, 2);
}
