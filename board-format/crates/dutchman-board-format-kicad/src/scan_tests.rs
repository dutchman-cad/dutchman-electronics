#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Compare the small views with the serialized objects used for loss notes before.
use super::*;
use serde_json::json;

fn without(mut value: Value, fields: &[&str]) -> Value {
    for field in fields {
        value.as_object_mut().unwrap().remove(*field);
    }
    value
}

#[test]
fn small_views_keep_every_unwritten_field() {
    let route: Route = serde_json::from_value(json!({
        "name":"track", "attributes":{"extra":"value"},"source_ref":"record", "locked":true,
        "layer":"top","net":{"state":"unconnected"},"width":{"type":"fixed","width":0.2},
        "path":[{"curve":{"type":"line","start":{"x":0,"y":0},"end":{"x":1,"y":0}}}],
        "cap":"square","join":"bevel","owner":{"kind":"component","id":"c"}
    }))
    .unwrap();
    let footprint: Footprint = serde_json::from_value(json!({
        "name":"part","attributes":{"extra":"value"},"source_ref":"record","locked":true,
        "pads":{},"graphics":{},"texts":{},
        "anchors":[{"name":"center","position":{"x":1,"y":2}}],
        "rule_areas":{"k":{"regions":[],"affects":["via"],"restriction":"prohibit"}},
        "net_tie_pad_groups":[["1","2"]]
    }))
    .unwrap();
    for (full, small, written) in [
        (
            serde_json::to_value(&route).unwrap(),
            super::route(&route).unwrap(),
            vec!["path"],
        ),
        (
            serde_json::to_value(&footprint).unwrap(),
            footprint_value(&footprint).unwrap(),
            vec!["pads", "graphics", "texts"],
        ),
    ] {
        assert_eq!(without(full, &written), without(small, &written));
    }
}

#[test]
fn board_fields_match_the_serialized_board_in_name_order() {
    let board: Board = serde_json::from_value(json!({
        "netclasses":{"empty":{},"named":{"name":"fine","locked":false}},
        "differential_pairs":{"p":{"positive":"a","negative":"b"}},
        "frames":{"f":{"layer":"silk","min":{"x":0,"y":0},"max":{"x":1,"y":1}}}
    }))
    .unwrap();
    for board in [Board::default(), board] {
        let full = serde_json::to_value(&board).unwrap();
        let mut previous = "";
        for (field, small) in unwritten(&board) {
            assert!(previous < field);
            previous = field;
            let small = small.unwrap();
            if let Some(full) = full.get(field) {
                assert_eq!(full, &small);
            } else {
                // Empty differential pairs are absent from a serialized board.
                assert_eq!(small, json!({}));
            }
        }
    }
}
