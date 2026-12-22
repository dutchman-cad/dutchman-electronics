//! The drill layers of a via give its span. The field names are from the published definition
//! `third_party/circuit-json/src/pcb/pcb_via.ts`; the elements are written by hand.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{CopperItem, InputFormat, Severity};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

/// The span of one via with these extra fields on a four-layer board, as layer names, and
/// whether a note says that its drill layers could not be used.
fn span(fields: Value) -> (Option<(String, String)>, bool) {
    let mut via = json!({"type":"pcb_via","pcb_via_id":"v","x":1,"y":2,"outer_diameter":0.6,"hole_diameter":0.3,"layers":["top","inner1","inner2","bottom"]});
    for (key, value) in fields.as_object().unwrap() {
        via[key] = value.clone();
    }
    let elements = json!([
        {"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":10,"height":10,"thickness":1.6,"num_layers":4},
        via
    ]);
    let read = CircuitJson
        .read(&serde_json::to_vec(&elements).unwrap())
        .unwrap();
    let [CopperItem::Via { layers, .. }] = read.board.copper.as_slice() else {
        panic!("{:?}", read.board.copper)
    };
    let name = |i: usize| read.board.layers[i].name.clone();
    let noted = read
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("drill layer pairs"));
    (layers.map(|(a, z)| (name(a), name(z))), noted)
}

#[test]
fn drill_layers_that_stop_short_give_a_span() {
    for (from, to) in [
        ("top", "inner1"),
        ("inner1", "inner2"),
        ("inner1", "bottom"),
    ] {
        let read = span(json!({"topmost_drill_layer":from,"bottommost_drill_layer":to}));
        assert_eq!(read, (Some((from.to_string(), to.to_string())), false));
    }
}

#[test]
fn a_via_without_a_partial_drill_is_a_through_via() {
    for fields in [
        json!({}),
        // Our exports carry the older pair on through vias; it is not read.
        json!({"from_layer":"top","to_layer":"bottom"}),
        json!({"topmost_drill_layer":null,"bottommost_drill_layer":null}),
        json!({"topmost_drill_layer":"top","bottommost_drill_layer":"bottom"}),
    ] {
        assert_eq!(span(fields.clone()), (None, false), "{fields}");
    }
}

#[test]
fn unusable_drill_layers_are_noted() {
    for fields in [
        json!({"topmost_drill_layer":"top"}),
        json!({"bottommost_drill_layer":"inner1"}),
        json!({"topmost_drill_layer":"top","bottommost_drill_layer":"inner7"}),
        json!({"topmost_drill_layer":"inner2","bottommost_drill_layer":"inner1"}),
        json!({"topmost_drill_layer":"top","bottommost_drill_layer":"top"}),
        json!({"topmost_drill_layer":3,"bottommost_drill_layer":"inner1"}),
        json!({"topmost_drill_layer":"top","bottommost_drill_layer":"inner1","through_hole":true}),
    ] {
        assert_eq!(span(fields.clone()), (None, true), "{fields}");
    }
}

#[test]
fn the_layer_list_counts_a_via_only_on_its_span() {
    let elements = json!([
        {"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":10,"height":10,"thickness":1.6,"num_layers":4},
        {"type":"pcb_via","pcb_via_id":"v","x":1,"y":2,"outer_diameter":0.6,"hole_diameter":0.3,"layers":["top","inner1"],"topmost_drill_layer":"top","bottommost_drill_layer":"inner1"}
    ]);
    let listed = CircuitJson
        .layers_of_board(&serde_json::to_vec(&elements).unwrap(), None)
        .unwrap();
    let vias = |name: &str| {
        listed
            .iter()
            .find(|l| l.name == name)
            .map(|l| l.counts.vias)
    };
    assert_eq!(vias("top"), Some(1));
    assert_eq!(vias("inner1"), Some(1));
    assert_eq!(vias("inner2"), None);
    assert_eq!(vias("bottom"), None);
}
