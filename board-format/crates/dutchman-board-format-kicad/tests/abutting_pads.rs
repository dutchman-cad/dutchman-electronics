//! Pads of one net that a document holds one nanometer apart. KiCad 10.0.9 does not join them, so
//! the smaller one is written a few nanometers larger. The sizes are made up for this test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Registry};
use dutchman_board_format_kicad::encode;
use dutchman_board_model::Document;
use serde_json::{json, Value};

/// A 2 x 2 mm pad at the origin and a 1 x 0.5 mm pad to its right, `gap` millimeters away.
fn board(gap: f64, second_net: &str, turn: f64) -> Value {
    let pad = |x: f64, width: f64, height: f64, rotation: f64| {
        json!({"number": "1", "position": {"x": x, "y": 0}, "rotation": rotation,
            "padstack": {"layers": {"top": {"state": "shape",
                "shape": {"type": "rectangle", "width": width, "height": height}}}}})
    };
    // A pad turned by a quarter has its sides exchanged.
    let (width, height) = if turn > 0.0 { (0.5, 1.0) } else { (1.0, 0.5) };
    json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "abutting"},
        "boards": {"b": {
            "layers": {"top": {"kind": "copper", "side": "top"},
                "bottom": {"kind": "copper", "side": "bottom"}},
            "nets": {"a": {"net_name": "A"}, "c": {"net_name": "C"}},
            "footprints": {"f": {"pads": {
                "big": pad(0.0, 2.0, 2.0, 0.0),
                "small": pad(1.5 + gap, width, height, turn),
            }}},
            "components": {"u": {
                "footprint": "f", "designator": "U1", "body_mode": "unknown",
                "placement": {"position": {"x": 10, "y": 10}, "side": "top"},
                "pad_nets": {"big": {"state": "net", "id": "a"},
                    "small": {"state": "net", "id": second_net}}
            }}
        }}
    })
}

/// The written sizes, and how many notes name the padstack of the small pad.
fn write(value: Value) -> (String, usize) {
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    for note in &result.notes {
        Registry::core().check_note(note).unwrap();
    }
    let noted = result
        .notes
        .iter()
        .filter(|note| {
            note.message
                .contains("a few millionths of a millimeter larger")
        })
        .map(|note| note.count as usize)
        .sum();
    (String::from_utf8(result.bytes).unwrap(), noted)
}

#[test]
fn the_smaller_of_two_pads_one_nanometer_apart_grows() {
    // Each side moves by the gap and 4 nm, so the size grows by 10 nm.
    for (turn, size) in [
        (0.0, "(size 1.00001 0.50001)"),
        (90.0, "(size 0.50001 1.00001)"),
    ] {
        let (text, noted) = write(board(0.000001, "a", turn));
        assert!(text.contains(size), "{text}");
        assert!(text.contains("(size 2 2)"), "{text}");
        assert_eq!(noted, 1);
    }
}

#[test]
fn pads_that_meet_overlap_or_lie_apart_keep_their_size() {
    for (gap, net) in [(0.0, "a"), (-0.1, "a"), (0.002, "a"), (0.000001, "c")] {
        let (text, noted) = write(board(gap, net, 0.0));
        assert!(text.contains("(size 1 0.5)"), "{gap} {net}: {text}");
        assert!(text.contains("(size 2 2)"), "{gap} {net}: {text}");
        assert_eq!(noted, 0);
    }
}
