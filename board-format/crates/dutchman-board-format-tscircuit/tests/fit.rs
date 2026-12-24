//! The fitted state in `do_not_place`, and a note for each property and variant. The part is
//! the one of the `tscircuit-envelope` example.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_tscircuit::{encode, Encoded};
use serde_json::{json, Value};

/// The example with these component fields and variants; its one `pcb_component` comes back too.
fn written(fields: Value, variants: Value) -> (Value, Encoded) {
    let mut doc: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-envelope.json"
    ))
    .unwrap();
    let board = &mut doc["boards"]["b"];
    for (key, value) in fields.as_object().unwrap() {
        board["components"]["c"][key] = value.clone();
    }
    board["variants"] = variants;
    let doc = serde_json::from_value(doc).unwrap();
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let mut parts = elements
        .into_iter()
        .filter(|e| e["type"] == "pcb_component");
    let part = parts.next().unwrap();
    assert!(parts.next().is_none());
    (part, encoded)
}

fn noted(encoded: &Encoded, path: &str) -> bool {
    let mut paths = encoded.notes.iter().flat_map(|n| &n.field_paths);
    paths.any(|p| p == path)
}

#[test]
fn a_known_fitted_state_sets_do_not_place() {
    for (fields, want) in [
        (json!({"fitted": false}), json!(true)),
        (json!({"fitted": true}), json!(false)),
        (json!({}), Value::Null),
    ] {
        let (part, encoded) = written(fields, json!({}));
        assert_eq!(part["do_not_place"], want);
        assert!(!noted(&encoded, "/boards/b/components/c/fitted"));
    }
}

#[test]
fn properties_and_variants_get_a_note_each() {
    let (_, encoded) = written(
        json!({"properties": {"PN": "RC0603-10K", "a/b": "c", "Datasheet": ""}}),
        json!({"v": {"name": "LITE", "overrides": {"c": {"fitted": false}}}}),
    );
    for path in [
        "/boards/b/components/c/properties/PN",
        "/boards/b/components/c/properties/a~1b",
        "/boards/b/variants/v",
    ] {
        assert!(noted(&encoded, path), "{path}");
    }
    // An empty field states nothing, so nothing is lost.
    assert!(!noted(
        &encoded,
        "/boards/b/components/c/properties/Datasheet"
    ));
}
