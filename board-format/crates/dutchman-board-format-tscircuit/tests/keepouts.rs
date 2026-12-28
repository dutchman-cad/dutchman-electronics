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

/// The keepout board with a part on `side`, turned `turn` degrees about (5, 0), whose footprint
/// has these keepouts.
fn with_part(side: &str, turn: f64, rule_areas: Value) -> Value {
    let mut value = keepout_board::value();
    let board = value["boards"]["b"].as_object_mut().unwrap();
    board.insert(
        "footprints".into(),
        json!({"f":{"pads":{},"rule_areas":rule_areas}}),
    );
    board.insert(
        "components".into(),
        json!({"u":{"designator":"U1","footprint":"f","body_mode":"unknown",
            "placement":{"position":{"x":5,"y":0},"rotation":turn,"side":side}}}),
    );
    value
}

/// A rectangle, 2 by 1 mm, about (2, 1) of the footprint, on the top as the footprint sees it.
fn area(affects: Value) -> Value {
    let corners = [(1.0, 0.5), (3.0, 0.5), (3.0, 1.5), (1.0, 1.5)];
    let ends = corners.iter().cycle().skip(1);
    let lines: Vec<Value> = corners
        .iter()
        .zip(ends)
        .map(|(a, b)| {
            json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}})
        })
        .collect();
    json!({"name":"antenna","layers":["top"],"regions":[{"outer":lines}],"affects":affects,
        "restriction":"prohibit"})
}

const HELD: &str = "/boards/b/components/u/footprint/rule_areas/k";
/// Where the same keepout is in the document: the path that a note names.
const IN_FOOTPRINT: &str = "/boards/b/footprints/f/rule_areas/k";

#[test]
fn a_keepout_of_a_footprint_goes_with_its_part() {
    let every = json!(["track", "via", "pad", "pour", "component"]);
    // Side and turn, then the center, width, height, and layer on the board.
    for (side, turn, center, size, layer) in [
        ("top", 0.0, (7.0, 1.0), (2.0, 1.0), "top"),
        ("top", 90.0, (4.0, 2.0), (1.0, 2.0), "top"),
        ("bottom", 0.0, (7.0, -1.0), (2.0, 1.0), "bottom"),
        ("bottom", 90.0, (6.0, 2.0), (1.0, 2.0), "bottom"),
    ] {
        let board = with_part(side, turn, json!({"k":area(every.clone())}));
        let (elements, notes) = written(board);
        let keepouts = of(&elements, "pcb_keepout");
        let found = keepouts.iter().find(|e| e["pcb_keepout_id"] == HELD);
        let keepout = found.unwrap();
        assert_eq!(keepout["pcb_component_id"], "b/u", "{side} {turn}");
        assert_eq!(keepout["shape"], "rect");
        assert_eq!(keepout["description"], "antenna");
        assert_eq!(keepout["layers"], json!([layer]));
        near(&keepout["center"]["x"], center.0);
        near(&keepout["center"]["y"], center.1);
        near(&keepout["width"], size.0);
        near(&keepout["height"], size.1);
        assert_eq!(said(&notes, IN_FOOTPRINT), None);
    }
}

#[test]
fn a_keepout_of_a_footprint_that_no_element_holds_is_named() {
    let every = json!(["track", "via", "pad", "pour", "component"]);
    for (turn, affects, why) in [
        (30.0, every, "not exactly one circle or upright rectangle"),
        (0.0, json!(["pour"]), "it keeps out poured copper"),
    ] {
        let (elements, notes) = written(with_part("top", turn, json!({"k":area(affects)})));
        let keepouts = of(&elements, "pcb_keepout");
        assert!(keepouts.iter().all(|e| e["pcb_keepout_id"] != HELD));
        let message = said(&notes, IN_FOOTPRINT).unwrap();
        assert!(
            message.starts_with("This keepout (\"antenna\") of the part U1 is omitted: "),
            "{message}"
        );
        assert!(message.contains(why), "{message}");
    }
}

#[test]
fn a_keepout_of_the_board_names_the_part_it_belongs_to() {
    let mut value = with_part("top", 0.0, json!({}));
    value["boards"]["b"]["keepouts"]["all"]["owner"] = json!({"kind":"component","id":"u"});
    let (elements, notes) = written(value);
    let keepouts = of(&elements, "pcb_keepout");
    assert_eq!(keepouts[0]["pcb_component_id"], "b/u");
    near(&keepouts[0]["center"]["x"], -6.0);
    assert!(keepouts[1].get("pcb_component_id").is_none());
    assert_eq!(said(&notes, "/boards/b/keepouts/all/owner"), None);
}

#[test]
fn a_keepout_of_a_part_that_is_not_in_the_file_loses_it_with_a_note() {
    let mut value = with_part("internal", 0.0, json!({}));
    value["boards"]["b"]["keepouts"]["all"]["owner"] = json!({"kind":"component","id":"u"});
    let (elements, notes) = written(value);
    let keepouts = of(&elements, "pcb_keepout");
    assert_eq!(keepouts[0]["pcb_keepout_id"], "/boards/b/keepouts/all");
    assert!(keepouts[0].get("pcb_component_id").is_none());
    assert!(said(&notes, "/boards/b/keepouts/all/owner").is_some());
}

#[test]
fn each_part_of_one_footprint_has_its_own_keepout() {
    let every = json!(["track", "via", "pad", "pour", "component"]);
    let mut value = with_part("top", 0.0, json!({"k":area(every)}));
    value["boards"]["b"]["components"]["w"] = json!({"designator":"U2","footprint":"f","body_mode":"unknown",
        "placement":{"position":{"x":-5,"y":2},"rotation":180,"side":"top"}});
    let (elements, _) = written(value);
    let keepouts = of(&elements, "pcb_keepout");
    // (2, 1) of the footprint is (7, 1) for U1, and half a turn about (-5, 2) puts it at (-7, 1).
    for (part, x) in [("b/u", 7.0), ("b/w", -7.0)] {
        let found = keepouts.iter().find(|e| e["pcb_component_id"] == part);
        let keepout = found.unwrap();
        near(&keepout["center"]["x"], x);
        near(&keepout["center"]["y"], 1.0);
        near(&keepout["width"], 2.0);
    }
}

/// The same from the property of each via, where every via has to be plugged from both sides.
#[test]
fn vias_plugged_from_both_sides_say_so_on_the_board() {
    let via = |x: f64, drill: &str, protection: serde_json::Value| {
        let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.8}});
        json!({"via_type":"through","position":{"x":x,"y":3},"net":{"state":"unconnected"},
            "protection":protection,"padstack":{"layers":{"top":ring,"bottom":ring}},
            "drills":[{"id":drill,"profile":{"type":"round","diameter":0.4},"plating":"plated",
                "span":{"type":"through"}}]})
    };
    let both = json!({"plugged":{"top":true,"bottom":true}});
    for (second, plugged) in [
        (both.clone(), true),
        (json!({"plugged":{"top":true,"bottom":false}}), false),
        (json!({"plugged":{"top":true}}), false),
    ] {
        let mut value = keepout_board::value();
        value["boards"]["b"]["vias"] =
            json!({"a":via(1.0, "da", both.clone()),"c":via(3.0, "dc", second)});
        let (elements, notes) = written(value);
        let board = of(&elements, "pcb_board")[0];
        assert_eq!(board.get("default_via_plugged").is_some(), plugged);
        for id in ["a", "c"] {
            let path = format!("/boards/b/vias/{id}/protection/plugged");
            assert_eq!(said(&notes, &path).is_none(), plugged, "{id}");
        }
    }
    // One via without a word: the board says nothing for it.
    let mut value = keepout_board::value();
    value["boards"]["b"]["vias"] = json!({"a":via(1.0, "da", both),"c":via(3.0, "dc", json!({}))});
    let (elements, notes) = written(value);
    let board = of(&elements, "pcb_board")[0];
    assert!(board.get("default_via_plugged").is_none());
    assert!(said(&notes, "/boards/b/vias/a/protection/plugged").is_some());
    assert_eq!(said(&notes, "/boards/b/vias/c/protection"), None);
}
