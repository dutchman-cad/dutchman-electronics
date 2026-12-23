//! Keepouts and plugged vias. A `pcb_keepout` keeps out vias and poured copper always, and
//! tracks and parts unless it allows them.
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

#[path = "support/keepout_board.rs"]
mod keepout_board;

fn written(value: Value) -> (Vec<Value>, Vec<Note>) {
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements = serde_json::from_slice(&encoded.bytes).unwrap();
    (elements, encoded.notes)
}

fn of<'a>(elements: &'a [Value], kind: &str) -> Vec<&'a Value> {
    elements.iter().filter(|e| e["type"] == kind).collect()
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

/// The message of the note at this path.
fn said<'a>(notes: &'a [Note], path: &str) -> Option<&'a str> {
    let at = |n: &&Note| n.field_paths.iter().any(|p| p == path);
    notes.iter().find(at).map(|n| n.message.as_str())
}

#[test]
fn a_keepout_is_written_only_when_its_fields_hold_it() {
    let (elements, notes) = written(keepout_board::value());
    let keepouts = of(&elements, "pcb_keepout");
    assert_eq!(keepouts.len(), 2);
    let all = keepouts[0];
    assert_eq!(all["pcb_keepout_id"], "/boards/b/keepouts/all");
    assert_eq!(all["shape"], "rect");
    near(&all["center"]["x"], -6.0);
    near(&all["center"]["y"], 0.0);
    near(&all["width"], 4.0);
    near(&all["height"], 2.0);
    assert_eq!(all["layers"], json!(["top", "bottom"]));
    assert_eq!(all["allow_traces"], false);
    assert_eq!(all["allow_placements"], false);
    let round = keepouts[1];
    assert_eq!(round["shape"], "circle");
    near(&round["radius"], 1.5);
    assert_eq!(round["layers"], json!(["bottom"]));
    assert_eq!(round["allow_traces"], true);
    assert_eq!(round["allow_placements"], true);
    assert_eq!(said(&notes, "/boards/b/keepouts/all"), None);
    assert_eq!(said(&notes, "/boards/b/keepouts/round"), None);
    let pours = said(&notes, "/boards/b/keepouts/pours").unwrap();
    assert!(pours.contains("it keeps out poured copper,"), "{pours}");
    let pads = said(&notes, "/boards/b/keepouts/pads").unwrap();
    assert!(pads.contains("vias, pads, and poured copper"), "{pads}");
    let shape = said(&notes, "/boards/b/keepouts/triangle").unwrap();
    assert!(shape.contains("circle or upright rectangle"), "{shape}");
}

#[test]
fn the_board_says_that_all_vias_are_plugged() {
    let via = |x: f64, drill: &str, fill: &str| {
        let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.8}});
        json!({"via_type":"through","position":{"x":x,"y":3},"net":{"state":"unconnected"},
            "fill":fill,"padstack":{"layers":{"top":ring,"bottom":ring}},
            "drills":[{"id":drill,"profile":{"type":"round","diameter":0.4},"plating":"plated",
                "span":{"type":"through"}}]})
    };
    for (second, plugged) in [("plugged", true), ("filled", false)] {
        let mut value = keepout_board::value();
        value["boards"]["b"]["vias"] =
            json!({"a":via(1.0, "da", "plugged"),"c":via(3.0, "dc", second)});
        let (elements, notes) = written(value);
        let board = of(&elements, "pcb_board")[0];
        assert_eq!(
            board.get("default_via_plugged").is_some(),
            plugged,
            "{second}"
        );
        for id in ["a", "c"] {
            let path = format!("/boards/b/vias/{id}/fill");
            assert_eq!(said(&notes, &path).is_none(), plugged, "{second} {id}");
        }
    }
}
