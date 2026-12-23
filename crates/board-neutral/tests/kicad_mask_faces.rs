//! A KiCad board keeps the solder mask closed over a pad on the faces whose mask the pad does not
//! name. The numbers are in the README.txt of `k10-mask-faces`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Board, CopperItem, InputFormat};
use board_neutral::convert_read;
use dutchman_board_core::Budget;
use dutchman_board_model::validate;

const FACES: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-mask-faces.kicad_pcb");

/// Whether the mask covers each pad, top and bottom, by pad number.
fn covered(board: &Board) -> Vec<(String, [bool; 2])> {
    let mut out: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Pad { number, tented, .. } => Some((
                number.clone().unwrap_or_default(),
                tented.map(|t| t == Some(true)),
            )),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_pad_keeps_the_mask_openings_it_names_and_gains_none() {
    let source = kicad_pcb::KiCad.read(FACES).unwrap();
    let wanted = [
        ("", [true, true]),
        ("1", [true, false]),
        ("2", [false, true]),
        ("3", [true, true]),
        ("4", [false, false]),
        // A surface pad has one face with copper.
        ("5", [true, false]),
    ]
    .map(|(number, faces)| (number.to_string(), faces));
    assert_eq!(covered(&source.board), wanted);

    let doc = convert_read(&source).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let back = kicad_pcb::KiCad.read(&written.bytes).unwrap();
    assert_eq!(covered(&back.board), wanted);
}
