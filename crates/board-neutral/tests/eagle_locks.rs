//! A locked Eagle part arrives in a KiCad board as a locked footprint. The board is our CC0
//! `f04-tht`, whose parts are R1 and J1, with a lock put on J1. Its one hole of no part stands in
//! a footprint of its own.
#![allow(clippy::unwrap_used)]
use board_model::InputFormat;
use dutchman_board_core::Budget;
use kicad_pcb::sexpr::{parse, Node};

/// Each footprint's reference, with whether the file says that it is locked.
fn footprints(text: &str) -> Vec<(String, bool)> {
    let root = parse(text).unwrap();
    let mut found: Vec<_> = root
        .children("footprint")
        .map(|footprint| {
            let reference = footprint
                .children("property")
                .find(|p| p.str_at(0) == Some("Reference"))
                .and_then(|p| p.str_at(1))
                .unwrap();
            let locked = footprint.child("locked").and_then(|l: &Node| l.str_at(0));
            (reference.to_string(), locked == Some("yes"))
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_locked_eagle_part_is_a_locked_kicad_footprint() {
    let saved = include_str!("../../eagle-brd/tests/boards/fusion/f04-tht/f04-tht.brd");
    let lock = saved.replacen(
        r#"<element name="J1""#,
        r#"<element name="J1" locked="yes""#,
        1,
    );
    for (xml, j1) in [(saved, false), (lock.as_str(), true)] {
        let read = eagle_brd::Eagle.read(xml.as_bytes()).unwrap();
        let doc = board_neutral::convert_read(&read).unwrap();
        let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let text = String::from_utf8(written.bytes).unwrap();
        assert_eq!(
            footprints(&text),
            [("J1", j1), ("R1", false), ("loose-pad-4", false)]
                .map(|(name, locked)| (name.to_string(), locked))
        );
        // Nothing is lost, so no note says so.
        assert!(!doc.notes.iter().any(|n| n.message.contains("locked")));
    }
}
