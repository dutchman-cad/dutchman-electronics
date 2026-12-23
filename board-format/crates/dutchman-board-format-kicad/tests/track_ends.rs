//! Two arcs of a length-tuned track whose ends are less than a micrometer apart. KiCad 10.0.9
//! run on such a file reports the net as open, and reads it as joined when the ends are one point.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::encode;
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn line(from: (f64, f64), to: (f64, f64)) -> Value {
    json!({"layer": "top", "net": {"state": "net", "id": "gnd"},
        "width": {"type": "fixed", "width": 0.1},
        "path": [{"curve": {"type": "line",
            "start": {"x": from.0, "y": from.1}, "end": {"x": to.0, "y": to.1}}}]})
}

#[test]
fn an_end_within_a_micrometer_takes_the_place_of_the_other() {
    let document = json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "ends"},
        "boards": {"b": {
            "layers": {"top": {"kind": "copper", "side": "top"},
                "bottom": {"kind": "copper", "side": "bottom"}},
            "nets": {"gnd": {"net_name": "GND"}},
            "routes": {
                "a": line((1.0, 2.0), (3.0, 2.0)),
                "b": line((3.0006, 2.0004), (5.0, 2.0)),
                "c": line((5.002, 2.0), (7.0, 2.0))
            }
        }}
    });
    let doc: Document = serde_json::from_value(document).unwrap();
    let out = encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(out.bytes).unwrap();
    // 0.00072 mm apart: one point. 0.002 mm apart: two.
    assert!(text.contains("(segment (start 1 -2) (end 3 -2)"), "{text}");
    assert!(text.contains("(segment (start 3 -2) (end 5 -2)"), "{text}");
    assert!(
        text.contains("(segment (start 5.002 -2) (end 7 -2)"),
        "{text}"
    );
    let noted: Vec<&str> = out
        .notes
        .iter()
        .filter(|n| n.message.contains("joins two tracks"))
        .flat_map(|n| n.field_paths.iter().map(String::as_str))
        .collect();
    assert_eq!(noted, ["/boards/b/routes/b/path"]);
}
