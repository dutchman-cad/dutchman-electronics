//! Drawings on Eagle's documentation layers reach the KiCad and Circuit JSON outputs. Our CC0
//! Fusion board `f03-smd` with drawings added.
#![allow(clippy::unwrap_used)]
#![cfg(feature = "eagle")]
use board_model::InputFormat;
use dutchman_board_core::Budget;

const BOARD: &str = include_str!("../../eagle-brd/tests/boards/fusion/f03-smd/f03-smd.brd");

#[test]
fn documentation_drawings_are_written_with_their_layer_names() {
    let xml = BOARD
        .replace(
            "</layers>",
            r#"<layer number="100" name="tArt" color="7" fill="1" visible="yes" active="yes"/></layers>"#,
        )
        .replace(
            "<plain>",
            r#"<plain><wire x1="1" y1="1" x2="3" y2="1" width="0.2" layer="48"/><wire x1="1" y1="2" x2="3" y2="2" width="0.2" layer="100"/>"#,
        );
    let read = eagle_brd::Eagle.read(xml.as_bytes()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();

    let kicad = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    let kicad = String::from_utf8(kicad.bytes).unwrap();
    for name in ["Document", "tArt"] {
        assert!(kicad.contains(&format!("user \"{name}\"")), "{name}");
    }

    // Circuit JSON has a note layer only for the top and the bottom.
    let circuit =
        dutchman_board_format_tscircuit::encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<serde_json::Value> = serde_json::from_slice(&circuit.bytes).unwrap();
    assert!(elements.iter().any(|e| e["name"] == "tArt"
        && e["layer"] == "top"
        && e["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("pcb_note_"))));
    assert!(circuit
        .notes
        .iter()
        .any(|n| n.message.contains("\"Document\" is not in the file")));
}
