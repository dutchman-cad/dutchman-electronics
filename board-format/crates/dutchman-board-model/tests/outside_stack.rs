//! The objects with copper on an inner layer that the stack does not list. The board is
//! made by hand: its stack has the inner layer `mid`, and `spare` has the same name but no place.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{copper_outside_stack, layers_outside_stack, Document};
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

/// A layer with copper: its ID, the count, and the paths.
type OnLayer = (String, u64, Vec<String>);

/// The layers outside the stack, and each of them that has copper.
fn outside(value: Value) -> (Vec<String>, Vec<OnLayer>) {
    let doc: Document = serde_json::from_value(value).unwrap();
    let board = &doc.boards["b"];
    let layers = layers_outside_stack(board);
    let copper = copper_outside_stack(board, "/boards/b");
    let paths = copper.into_iter().map(|(id, listed)| {
        let note = listed.note(Note::new("target.feature_dropped", Stage::Encode, "x"));
        let listed = note.field_paths.len() as u64;
        assert_eq!(note.count, listed + note.omitted_examples);
        (id.to_string(), note.count, note.field_paths)
    });
    let layers = layers.into_iter().map(String::from).collect();
    (layers, paths.collect())
}

#[test]
fn a_layer_without_copper_counts_nothing() {
    assert_eq!(outside(board()), (vec!["spare".to_string()], vec![]));
}

#[test]
fn a_stack_without_copper_leaves_no_layer_out() {
    let mut value = board();
    value["boards"]["b"]["stackup"]["strata"] = json!([]);
    assert_eq!(outside(value), (vec![], vec![]));
    let mut value = board();
    let b = value["boards"]["b"].as_object_mut().unwrap();
    b.remove("stackup");
    assert_eq!(outside(value), (vec![], vec![]));
}

#[test]
fn every_object_with_copper_there_is_counted_and_listed_once() {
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
    // One track, one via, and the pad that two parts have.
    let (_, copper) = outside(value);
    let [(layer, count, paths)] = copper.as_slice() else {
        panic!("{copper:?}")
    };
    assert_eq!((layer.as_str(), *count), ("spare", 4));
    assert_eq!(
        paths,
        &[
            "/boards/b/routes/off",
            "/boards/b/vias/ring/padstack/layers/spare",
            "/boards/b/footprints/fp/pads/1/padstack/layers/spare",
        ]
    );
}
