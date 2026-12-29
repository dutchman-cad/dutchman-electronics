//! Copper on a layer whose side is not known, or that the stack does not have, is never written
//! on another layer: it is left out, with a note at its path.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

/// Encodes the envelope example after `change`.
fn changed(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-envelope.json"
    ))
    .unwrap();
    change(&mut value["boards"]["b"]);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn noted(notes: &[Note], path: &str) -> bool {
    let path = format!("/boards/b/{path}");
    notes.iter().any(|n| n.field_paths.contains(&path))
}

fn circle(diameter: f64) -> Value {
    json!({"state":"shape","shape":{"type":"circle","diameter":diameter}})
}

/// A copy of the object `from` of a collection as `to`, on this layer.
fn copy_on(board: &mut Value, collection: &str, from: &str, to: &str, layer: &str) {
    let mut object = board[collection][from].clone();
    object["layer"] = layer.into();
    board[collection][to] = object;
}

#[test]
fn copper_without_a_side_is_written_on_no_other_layer() {
    let layer = |board: &mut Value| {
        board["layers"]["u"] = json!({"kind":"copper","side":"none"});
    };
    let (base, _) = changed(layer);
    let (elements, notes) = changed(|board| {
        layer(board);
        copy_on(board, "routes", "r", "ru", "u");
        copy_on(board, "copper_regions", "pour", "pu", "u");
        copy_on(board, "graphics", "line", "gu", "u");
        let pads = &mut board["footprints"]["fp"]["pads"];
        let mut only = pads["p"].clone();
        only["padstack"]["layers"] = json!({"u": circle(1.0)});
        pads["only"] = only;
        pads["p"]["padstack"]["layers"]["u"] = circle(1.0);
        pads["plated"]["padstack"]["layers"]["u"] = circle(0.6);
        let mut via = board["vias"]["v"].clone();
        via["padstack"]["layers"] = json!({"u": circle(0.6)});
        via["drills"][0]["id"] = "via-drill-u".into();
        via.as_object_mut().unwrap().remove("span");
        board["vias"]["vu"] = via;
    });
    // Nothing of the copper on `u` reached another layer.
    assert_eq!(elements, base);
    for path in [
        "routes/ru",
        "copper_regions/pu",
        "graphics/gu",
        "footprints/fp/pads/only",
        "footprints/fp/pads/p/padstack/layers/u",
        "footprints/fp/pads/plated/padstack/layers/u",
        "vias/vu",
    ] {
        assert!(noted(&notes, path), "{path}: {notes:?}");
    }
}

#[test]
fn copper_outside_the_stack_is_left_out_with_a_note() {
    let (elements, notes) = changed(|board| {
        board["stackup"]["strata"] =
            json!([{"id":"s1","layer":"top"},{"id":"s2","layer":"bottom"}]);
        board["layers"]["spare"] = json!({"kind":"copper","side":"internal"});
        copy_on(board, "routes", "r", "rs", "spare");
    });
    let traces = elements.iter().filter(|e| e["type"] == "pcb_trace").count();
    assert_eq!(traces, 1);
    assert!(noted(&notes, "routes/rs"));
    // The note on the layer names what was on it.
    let own = notes
        .iter()
        .find(|n| n.message.contains("copper layer \"spare\""));
    assert_eq!(own.unwrap().field_paths, ["/boards/b/routes/rs"]);
}

#[test]
fn a_stack_that_lists_a_layer_twice_names_no_inner_layer() {
    let (elements, notes) = changed(|board| {
        board["stackup"]["strata"] = json!([
            {"id":"s1","layer":"top"},
            {"id":"s2","layer":"in1"},
            {"id":"s3","layer":"in1"},
            {"id":"s4","layer":"bottom"}
        ]);
        board["layers"]["in1"] = json!({"kind":"copper","side":"internal"});
        copy_on(board, "routes", "r", "ri", "in1");
        board["vias"]["v"]["padstack"]["layers"]["in1"] = circle(0.6);
    });
    let traces = elements.iter().filter(|e| e["type"] == "pcb_trace").count();
    assert_eq!(traces, 1);
    let via = elements.iter().find(|e| e["type"] == "pcb_via").unwrap();
    assert_eq!(via["layers"], json!(["top", "bottom"]));
    assert!(noted(&notes, "routes/ri"));
    assert!(noted(&notes, "vias/v/padstack/layers/in1"));
}
