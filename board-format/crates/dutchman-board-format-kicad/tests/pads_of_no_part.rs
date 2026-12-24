//! A component that only holds pads of no part gets a footprint, which KiCad needs for a pad,
//! with the marks that keep it out of the bill of materials and the position files. The board is
//! `examples/valid/four-layer-vias.json` with one surface pad.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::encode;
use serde_json::{json, Value};

const VIAS: &str = include_str!("../../../examples/valid/four-layer-vias.json");

#[test]
fn the_footprint_says_that_it_is_no_part_and_shows_no_name() {
    let mut value: Value = serde_json::from_str(VIAS).unwrap();
    let board = &mut value["boards"]["b1"];
    let shape = json!({"type": "rectangle", "width": 1, "height": 2});
    board["footprints"]["holder"] = json!({"pads": {"p": {"number": "1",
        "position": {"x": 0, "y": 0},
        "padstack": {"layers": {"top_cu": {"state": "shape", "shape": shape}}}}}});
    board["components"]["holder"] = json!({"attributes": {"holds": "pads_of_no_part"},
        "footprint": "holder", "designator": "loose-pad-0", "body_mode": "unknown",
        "placement": {"position": {"x": 125, "y": -120}, "side": "top"},
        "pad_nets": {"p": {"state": "net", "id": "sig"}}});
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert!(
        text.contains("(attr smd board_only exclude_from_pos_files exclude_from_bom)"),
        "{text}"
    );
    for name in [
        "(property \"Reference\" \"loose-pad-0\"",
        "(property \"holds\" \"pads_of_no_part\"",
        "(property \"Value\" \"\"",
    ] {
        let line = text.lines().find(|line| line.starts_with(name));
        assert!(line.is_some_and(|l| l.contains("(hide yes)")), "{text}");
    }
    assert!(
        !encoded.notes.iter().any(|n| n.field_paths.iter().any(|p| {
            p.ends_with("/components/holder") || p.ends_with("/components/holder/attributes")
        })),
        "{:?}",
        encoded.notes
    );
}
