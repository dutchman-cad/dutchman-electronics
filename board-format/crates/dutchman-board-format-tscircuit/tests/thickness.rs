//! A board without a stated thickness: the faces of its outer copper give one, with a note, and a
//! board without those is written without a thickness, with a note. The part is the one of the
//! `tscircuit-envelope` example.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Disposition, Refusal};
use dutchman_board_format_tscircuit::{encode, Encoded};
use serde_json::{json, Value};

const PATH: &str = "/boards/b/stackup/nominal_thickness";

/// The example with this stackup.
fn written(stackup: Value) -> Result<Encoded, Refusal> {
    let mut doc: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-envelope.json"
    ))
    .unwrap();
    doc["boards"]["b"]["stackup"] = stackup;
    let doc = serde_json::from_value(doc).unwrap();
    encode(&doc, &Budget::default(), false)
}

fn strata(bottom: Value) -> Value {
    json!([
        {"id": "front", "layer": "top", "z_top": 0.0, "z_bottom": -0.035, "thickness": 0.035},
        {"id": "between"},
        bottom,
    ])
}

fn thickness(encoded: &Encoded) -> f64 {
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let board = elements.iter().find(|e| e["type"] == "pcb_board").unwrap();
    board["thickness"].as_f64().unwrap()
}

/// How many notes say that the thickness was filled in.
fn filled_in(encoded: &Encoded) -> usize {
    let notes = encoded.notes.iter().filter(|n| {
        n.code == "source.recovery_applied"
            && n.disposition == Disposition::Substituted
            && n.field_paths.iter().any(|p| p == PATH)
    });
    notes.count()
}

#[test]
fn outer_copper_gives_an_unstated_thickness() {
    let bottom = json!({"id": "back", "layer": "bottom", "z_top": -1.165, "z_bottom": -1.2, "thickness": 0.035});
    let encoded = written(json!({"strata": strata(bottom)})).unwrap();
    assert!((thickness(&encoded) - 1.2).abs() < 0.001);
    assert_eq!(filled_in(&encoded), 1);
}

#[test]
fn a_stated_thickness_needs_no_note() {
    let encoded = written(json!({"nominal_thickness": 0.8})).unwrap();
    assert!((thickness(&encoded) - 0.8).abs() < 0.001);
    assert_eq!(filled_in(&encoded), 0);
}

#[test]
fn a_thickness_nobody_can_tell_is_left_out() {
    for stackup in [
        json!({"strata": []}),
        json!({"strata": strata(json!({"id": "back", "layer": "bottom"}))}),
    ] {
        let encoded = written(stackup).unwrap();
        let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
        let board = elements.iter().find(|e| e["type"] == "pcb_board").unwrap();
        assert!(board.get("thickness").is_none(), "{board}");
        assert_eq!(filled_in(&encoded), 1);
    }
}
