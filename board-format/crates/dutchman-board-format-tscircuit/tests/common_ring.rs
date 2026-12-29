#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Common rings and conservative fallback notes, from our hand-written neutral example.
use dutchman_board_core::Budget;
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

fn document() -> Value {
    serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap()
}

#[test]
fn ordinary_pad_bytes_remain_unchanged() {
    let value = document();
    let encoded = encode(
        &serde_json::from_value(value).unwrap(),
        &Budget::default(),
        false,
    )
    .unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let hole = elements
        .iter()
        .find(|e| e["type"] == "pcb_plated_hole")
        .unwrap();
    let expected = json!({"type":"pcb_plated_hole", "shape":"circle", "outer_diameter":0.6,
        "hole_diameter":0.3, "pcb_plated_hole_id":"b/c/pads/plated", "layers":["top","bottom"],
        "pcb_component_id":"b/c", "port_hints":["2"], "x":-9, "y":0,
        "pcb_port_id":"b/c/pads/plated/port"});
    assert_eq!(
        serde_json::to_vec(hole).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
    // The complete saved envelope, including an ordinary plated pad, is frozen separately by
    // encode::existing_example_bytes_are_unchanged.
}

#[test]
fn fallback_names_the_pad_and_each_differing_side_once() {
    let mut value = document();
    let layers =
        &mut value["boards"]["b"]["footprints"]["fp"]["pads"]["plated"]["padstack"]["layers"];
    // Polygon copper with a gap cannot be a single gap-free plated-hole outline. The pad gets
    // one shape for all layers, with one note for this pad kind rather than one per side.
    let ring = |diameter: f64| {
        json!({"state":"shape", "shape":{"type":"custom", "operations":[{
            "op":"union", "region":{"outer":[{"curve":{"type":"circle", "center":{"x":0,"y":0}, "radius":diameter/2.0}}],
            "holes":[[{"curve":{"type":"arc", "center":{"x":0,"y":0}, "radius":0.2,
                "start_angle":0, "sweep":-360}}]]}
        }]}})
    };
    layers["top"] = ring(1.0);
    layers["bottom"] = ring(1.2);
    let mut repeated = value["boards"]["b"]["components"]["c"].clone();
    repeated["designator"] = json!("R2");
    repeated["placement"]["position"] = json!({"x":0,"y":-8});
    value["boards"]["b"]["components"]["other"] = repeated;
    let encoded = encode(
        &serde_json::from_value(value).unwrap(),
        &Budget::default(),
        false,
    )
    .unwrap();
    let notes: Vec<_> = encoded
        .notes
        .iter()
        .filter(|n| {
            n.message
                .starts_with("The copper of this plated pad differs")
        })
        .collect();
    assert_eq!(notes.len(), 1, "{:?}", encoded.notes);
    assert!(!notes[0].message.contains("/pads/"));
    let at_pad = |path: &String| path.contains("/pads/plated/");
    assert!(notes[0].field_paths.iter().all(at_pad));
    assert!(notes[0].message.contains("top:"));
    assert!(notes[0].message.contains("bottom:"));
    assert_eq!(notes[0].field_paths.len(), 2);
    assert_eq!(notes[0].count, 4);
}
