//! The texts of a KiCad footprint stay with their part through the neutral document.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::InputFormat;
use dutchman_board_core::Budget;

/// Our own snippet (CC0-1.0).
const SOURCE: &[u8] = br#"(kicad_pcb (version 20241229)
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
    (gr_rect (start 0 0) (end 30 20) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (gr_text "free" (at 5 15) (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))))
    (footprint "probe:p" (layer "F.Cu") (at 10 10)
        (property "Reference" "U1" (at 0 -2) (layer "F.SilkS")
            (effects (font (size 1 1) (thickness 0.15))))
        (fp_text user "PIN1" (at 0 2) (layer "F.SilkS")
            (effects (font (size 1 1) (thickness 0.15))))))"#;

#[test]
fn a_footprint_text_belongs_to_its_part() {
    let owners = |bytes: &[u8]| {
        let board = kicad_pcb::KiCad.read(bytes).unwrap().board;
        let mut owners: Vec<_> = board
            .texts
            .iter()
            .map(|t| {
                let part = t.component.map(|i| board.components[i].designator.clone());
                (t.content.clone(), part)
            })
            .collect();
        owners.sort();
        owners
    };
    let part = Some("U1".to_string());
    let expected = [
        ("PIN1".to_string(), part.clone()),
        ("U1".to_string(), part),
        ("free".to_string(), None),
    ];
    assert_eq!(owners(SOURCE), expected);

    let source = kicad_pcb::KiCad.read(SOURCE).unwrap();
    let doc = board_neutral::convert_read(&source).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    assert_eq!(owners(&written.bytes), expected);
}
