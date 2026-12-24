//! The count of objects with copper on an inner layer that the stack does not list. The board is
//! made by hand: its stack has the inner layer `mid`, and `spare` has the same name but no place.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_model::{copper_outside_stack, Document};
use serde_json::{json, Value};

fn board() -> Value {
    let inner = json!({"kind":"copper","side":"internal","name":"Mid Layer 1"});
    json!({
        "format": "name.pcb",
        "format_version": "1.0",
        "project": {"id": "p"},
        "boards": {"b": {
            "layers": {
                "top": {"kind":"copper","side":"top"},
                "mid": inner,
                "spare": inner,
                "all": {"kind":"copper","side":"none"},
                "bottom": {"kind":"copper","side":"bottom"}
            },
            "stackup": {"strata": [
                {"id":"s1","layer":"top"}, {"id":"s2","layer":"mid"}, {"id":"s3","layer":"bottom"}
            ]}
        }}
    })
}

/// Each layer outside the stack with its count.
fn counts(value: Value) -> Vec<(String, u64)> {
    let doc: Document = serde_json::from_value(value).unwrap();
    let found = copper_outside_stack(&doc.boards["b"]);
    found.iter().map(|(id, n)| (id.to_string(), *n)).collect()
}

#[test]
fn a_layer_without_copper_counts_nothing() {
    assert_eq!(counts(board()), [("spare".to_string(), 0)]);
}

#[test]
fn a_stack_without_copper_leaves_no_layer_out() {
    let mut value = board();
    value["boards"]["b"]["stackup"]["strata"] = json!([]);
    assert!(counts(value).is_empty());
    let mut value = board();
    let b = value["boards"]["b"].as_object_mut().unwrap();
    b.remove("stackup");
    assert!(counts(value).is_empty());
}

#[test]
fn every_object_with_copper_there_counts_once() {
    let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.8}});
    let bare = json!({"state":"no_copper"});
    let drill = json!([{"id":"d","profile":{"type":"round","diameter":0.4},"plating":"plated",
        "span":{"type":"through"}}]);
    let track = |layer: &str| {
        json!({"net":{"state":"unconnected"},"layer":layer,"width":{"type":"fixed","width":0.25},
            "path":[{"curve":{"type":"line","start":{"x":0,"y":0},"end":{"x":5,"y":0}}}]})
    };
    let via = |spare: &Value| {
        json!({"net":{"state":"unconnected"},"position":{"x":0,"y":0},"via_type":"through",
            "padstack":{"layers":{"top":ring,"mid":ring,"spare":spare,"bottom":ring}},
            "drills":drill})
    };
    let part = |x: i32| {
        json!({"footprint":"fp","designator":format!("R{x}"),"body_mode":"unknown",
            "placement":{"position":{"x":x,"y":0},"side":"top"}})
    };
    let mut value = board();
    let b = &mut value["boards"]["b"];
    b["routes"] = json!({"on": track("mid"), "off": track("spare")});
    b["vias"] = json!({"ring": via(&ring), "bare": via(&bare)});
    b["footprints"] = json!({"fp":{"pads":{"1":{"position":{"x":0,"y":0},
        "padstack":{"layers":{"top":ring,"spare":ring}},"drills":drill}}}});
    b["components"] = json!({"r1": part(1), "r2": part(2)});
    // One track, one via, and the pad of two parts.
    assert_eq!(counts(value), [("spare".to_string(), 4)]);
}
