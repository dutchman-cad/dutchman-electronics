//! `pcb_keepout` of Circuit JSON to KiCad and back, with the part it belongs to.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{InputFormat, Segment};
use dutchman_board_core::Budget;
use kicad_pcb::sexpr::Node;
use serde_json::{json, Value};
use support::{bounds, corners, near, numbers, through, word};

#[path = "support/circuit_json.rs"]
mod support;

/// The part `U1`, one pad of it, and these elements.
fn with_part(more: Value) -> Value {
    let mut all = vec![
        json!({"type":"source_component","source_component_id":"s","ftype":"simple_chip",
            "name":"U1"}),
        json!({"type":"pcb_component","pcb_component_id":"c","source_component_id":"s",
            "center":{"x":3,"y":1},"rotation":90,"layer":"top"}),
        json!({"type":"pcb_smtpad","pcb_smtpad_id":"p","pcb_component_id":"c","layer":"top",
            "shape":"rect","x":3,"y":1,"width":1,"height":1}),
    ];
    all.extend(more.as_array().unwrap().iter().cloned());
    Value::Array(all)
}

fn rules(zone: &Node) -> Vec<&str> {
    let keepout = zone.child("keepout").unwrap();
    ["tracks", "vias", "pads", "copperpour", "footprints"]
        .iter()
        .map(|key| word(keepout, key).unwrap())
        .collect()
}

#[test]
fn a_keepout_keeps_its_area_layers_and_rules() {
    let out = through(
        2,
        json!([
            {"type":"pcb_keepout","pcb_keepout_id":"k","shape":"rect","center":{"x":1,"y":2},"width":4,"height":"2mm","layers":["top"],"allow_placements":true,"description":"antenna"},
            {"type":"pcb_keepout","pcb_keepout_id":"r","shape":"circle","center":{"x":-5,"y":-5},"radius":1.5,"layers":["top","bottom"],"allow_traces":true}
        ]),
    );
    let read = &out.board.keepouts;
    assert_eq!(read.len(), 2);
    let settings = |i: usize| {
        let k = &read[i];
        [k.tracks, k.vias, k.pads, k.pours, k.parts].map(Option::unwrap)
    };
    assert_eq!(settings(0), [true, true, false, true, false]);
    assert_eq!(settings(1), [false, true, true, true, true]);
    assert_eq!(read[0].owner, None);
    // A description is the name of the area, also in KiCad.
    for board in [&out.board, &out.back] {
        assert!(board
            .keepouts
            .iter()
            .any(|k| k.name.as_deref() == Some("antenna")));
        assert!(board.keepouts.iter().any(|k| k.name.is_none()));
    }
    let zones: Vec<_> = out.tree.children("zone").collect();
    assert_eq!(zones.len(), 2);
    assert_eq!(word(zones[0], "layer"), Some("F.Cu"));
    assert_eq!(word(zones[0], "name"), Some("antenna"));
    assert!(zones[1].child("name").is_none());
    let area = bounds(&corners(zones[0].child("polygon").unwrap()));
    assert!(support::all_near(&area, &[-1.0, 1.0, 3.0, 3.0]), "{area:?}");
    let [yes, no] = ["not_allowed", "allowed"];
    assert_eq!(rules(zones[0]), [yes, yes, no, yes, no]);
    assert_eq!(rules(zones[1]), [no, yes, yes, yes, yes]);
    let area = bounds(&corners(zones[1].child("polygon").unwrap()));
    assert!(
        support::all_near(&area, &[-6.5, -6.5, -3.5, -3.5]),
        "{area:?}"
    );
}

#[test]
fn a_keepout_of_a_part_goes_with_it_both_ways() {
    let out = through(
        2,
        with_part(json!([
            {"type":"pcb_keepout","pcb_keepout_id":"k","pcb_component_id":"c","shape":"rect","center":{"x":3,"y":4},"width":2,"height":1,"layers":["top"],"description":"under U1"}
        ])),
    );
    assert_eq!(out.board.keepouts[0].owner.as_deref(), Some("U1"));
    // KiCad keeps the area of a part inside its footprint, in board coordinates.
    assert_eq!(out.tree.children("zone").count(), 0);
    let zone = out.footprint("U1").child("zone").unwrap();
    let area = bounds(&corners(zone.child("polygon").unwrap()));
    assert!(support::all_near(&area, &[2.0, 3.5, 4.0, 4.5]), "{area:?}");
    assert!(near(numbers(out.footprint("U1"), "at")[2], 90.0));
    let [back] = out.back.keepouts.as_slice() else {
        panic!("{:?}", out.back.keepouts);
    };
    assert_eq!(back.owner.as_deref(), Some("U1"));

    // And from KiCad to Circuit JSON again.
    let doc = board_neutral::convert(&out.back, &[]).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&written.bytes).unwrap();
    let of = |kind: &str| elements.iter().find(|e| e["type"] == kind).unwrap();
    let keepout = of("pcb_keepout");
    assert_eq!(
        keepout["pcb_component_id"],
        of("pcb_component")["pcb_component_id"]
    );
    let again = tscircuit_json::CircuitJson.read(&written.bytes).unwrap();
    let keepout = &again.board.keepouts[0];
    assert_eq!(keepout.owner.as_deref(), Some("U1"));
    assert_eq!(keepout.name.as_deref(), Some("under U1"));
    let ends = keepout.contour.segments.iter().map(|s| match *s {
        Segment::Line { from, .. } => (from.x, from.y),
        Segment::Arc { .. } => panic!("a line"),
    });
    let area = bounds(&ends.collect::<Vec<_>>());
    assert!(support::all_near(&area, &[2.0, 3.5, 4.0, 4.5]), "{area:?}");
}

#[test]
fn what_a_keepout_loses_is_named() {
    for (fields, kept, note) in [
        (
            json!({"shape":"outline","outline":[{"x":0,"y":0},{"x":1,"y":0},{"x":1,"y":1}],"stroke_width":0.1,"layers":["top"]}),
            0,
            "of a shape or layers we cannot read, omitted",
        ),
        (
            json!({"shape":"circle","center":{"x":0,"y":0},"radius":1,"layers":["top"],"excluded_pcb_component_ids":["c"]}),
            1,
            "exception(s) for named parts, omitted",
        ),
        (
            json!({"shape":"circle","center":{"x":0,"y":0},"radius":1,"layers":["top","inner5"]}),
            1,
            "layer(s) the board does not have, omitted",
        ),
        (
            json!({"shape":"circle","center":{"x":0,"y":0},"radius":1,"layers":["top"],"pcb_component_id":"gone"}),
            1,
            "names no part with a name: read without a part",
        ),
        (
            json!({"shape":"circle","center":{"x":0,"y":0},"radius":1,"layers":["top"],"description":5}),
            1,
            "description(s) that are not text, omitted",
        ),
        // A keepout that only warns keeps nothing out, so KiCad gets none.
        (
            json!({"shape":"circle","center":{"x":0,"y":0},"radius":1,"layers":["top"],"warning_only":true}),
            1,
            "it keeps nothing out",
        ),
    ] {
        let mut element = fields.clone();
        element["type"] = json!("pcb_keepout");
        element["pcb_keepout_id"] = json!("k");
        let out = through(2, json!([element]));
        assert_eq!(out.board.keepouts.len(), kept, "{fields}");
        assert!(out.noted(note), "{fields}: {:?}", out.notes);
    }
}
