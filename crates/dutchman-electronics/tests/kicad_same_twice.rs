//! A KiCad board that is converted to KiCad comes back the same when it is converted again.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#![cfg(feature = "kicad")]

use dutchman_board_core::Budget;
use kicad_pcb::sexpr::{parse, Node};

/// The board after a conversion to KiCad.
fn converted(text: &str) -> String {
    let read = kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let out = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    String::from_utf8(out.bytes).unwrap()
}

#[test]
fn a_pad_keeps_the_name_of_the_outer_layers() {
    let board = include_str!("../../kicad-pcb/tests/boards/k10-pad-layers.kicad_pcb");
    let once = converted(board);
    let root = parse(&once).unwrap();
    let part = root.child("footprint").unwrap();
    let pads: Vec<(String, String, Vec<String>)> = (part.children("pad"))
        .map(|p| {
            let layers = p.child("layers").unwrap().args();
            let copper = layers.iter().filter_map(Node::text);
            (
                p.str_at(0).unwrap().to_string(),
                p.str_at(1).unwrap().to_string(),
                (copper.filter(|l| l.ends_with(".Cu")))
                    .map(str::to_string)
                    .collect(),
            )
        })
        .collect();
    let wanted = [
        ("1", "thru_hole", "F&B.Cu"),
        ("2", "thru_hole", "*.Cu"),
        ("3", "thru_hole", "*.Cu"),
        ("", "np_thru_hole", "F&B.Cu"),
        // A pad without a hole becomes one on each face, which a note says.
        ("5", "smd", "F.Cu"),
        ("5", "smd", "B.Cu"),
    ];
    let wanted: Vec<_> = (wanted.iter())
        .map(|(n, k, l)| (n.to_string(), k.to_string(), vec![l.to_string()]))
        .collect();
    assert_eq!(pads, wanted);
    assert_eq!(converted(&once), once);
    let read = kicad_pcb::read_for_design(board.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let said = "without a hole lie on both outer copper layers";
    assert!(document.notes.iter().any(|n| n.message.contains(said)));
    // Nothing is said about the pads that keep it.
    let out = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    assert!(
        out.notes.iter().all(|n| !n.message.contains("pad_layers")),
        "{:?}",
        out.notes
    );
}
