//! KiCad knows a net and a net class by its name only, so a net without a name and the second of
//! one name get a new one, everywhere they are written. The boards are made here.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_kicad::{encode, encode_with_project};
use dutchman_board_model::Document;
use serde_json::{json, Value};

const SAID: &str = "These nets had no name, or the name of another net, which would lose \
                    connections. They have new names: ";

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

fn square(x: f64) -> Value {
    json!({"outer":[line([x, 4.0], [x + 2.0, 4.0]), line([x + 2.0, 4.0], [x + 2.0, 6.0]),
        line([x + 2.0, 6.0], [x, 6.0]), line([x, 6.0], [x, 4.0])]})
}

fn on(net: &str) -> Value {
    json!({"state":"net","id":net})
}

/// Nets `a` and `b` have no name, `c` has the first name we could make up, `d` and `e` are both
/// `GND`, `f` has the first name `e` could get, and nothing is on `g`.
fn board() -> Value {
    let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.8}});
    let track = |net: &str, y: f64| {
        json!({"net":on(net),"layer":"top","width":{"type":"fixed","width":0.2},
            "path":[line([1.0, y], [8.0, y])]})
    };
    json!({"format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b":{
        "boundary":[{"outer":[line([0.0, 0.0], [20.0, 0.0]), line([20.0, 0.0], [20.0, 10.0]),
            line([20.0, 10.0], [0.0, 10.0]), line([0.0, 10.0], [0.0, 0.0])]}],
        "layers":{"top":{"kind":"copper","side":"top"},"bot":{"kind":"copper","side":"bottom"}},
        "stackup":{"strata":[{"id":"s1","layer":"top"},{"id":"s2","layer":"bot"}]},
        "nets":{"a":{"net_name":""},"b":{"net_name":""},"c":{"net_name":"Net-1"},
            "d":{"net_name":"GND"},"e":{"net_name":"GND"},"f":{"net_name":"GND_2"},
            "g":{"net_name":""}},
        "footprints":{"f":{"name":"Mark","pads":{"p":{"number":"1","position":{"x":0,"y":0},
            "padstack":{"layers":{"top":{"state":"shape",
                "shape":{"type":"rectangle","width":1,"height":1}}}}}}}},
        "components":{"c":{"footprint":"f","designator":"H1","body_mode":"unknown",
            "placement":{"position":{"x":5,"y":8},"side":"top"},"pad_nets":{"p":on("a")}}},
        "routes":{"ra":track("a", 1.0),"rc":track("c", 2.0),"rd":track("d", 3.0),
            "rf":track("f", 7.0)},
        "vias":{"v":{"net":on("b"),"position":{"x":18,"y":1},
            "via_type":"through","span":{"start":"top","end":"bot"},
            "padstack":{"layers":{"top":ring,"bot":ring}},
            "drills":[{"id":"h","profile":{"type":"round","diameter":0.4},"plating":"plated",
                "span":{"type":"through"}}]}},
        "zones":{"za":{"net":on("b"),"layers":["top"],"boundary":[square(10.0)]},
            "ze":{"net":on("e"),"layers":["top"],"boundary":[square(14.0)]}}
    }}})
}

fn document(value: Value) -> Document {
    serde_json::from_value(value).unwrap()
}

fn renaming(notes: &[Note]) -> Vec<&Note> {
    notes
        .iter()
        .filter(|n| n.message.contains("They have new names"))
        .collect()
}

#[test]
fn every_written_net_has_a_name_of_its_own() {
    let encoded = encode(&document(board()), &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    let count = |name: &str| text.matches(&format!("(net \"{name}\")")).count();
    // The pad and a track; the via and a zone; a zone.
    assert_eq!(count("Net-2"), 2, "{text}");
    assert_eq!(count("Net-3"), 2, "{text}");
    assert_eq!(count("GND_3"), 1, "{text}");
    for name in ["Net-1", "GND", "GND_2"] {
        assert_eq!(count(name), 1, "{name}: {text}");
    }
    assert_eq!(count(""), 0, "{text}");

    let notes = renaming(&encoded.notes);
    assert_eq!(notes.len(), 1, "{:?}", encoded.notes);
    assert_eq!(notes[0].code, "target.intent_flattened");
    assert_eq!(notes[0].count, 3);
    assert_eq!(
        notes[0].field_paths,
        [
            "/boards/b/nets/a/net_name",
            "/boards/b/nets/b/net_name",
            "/boards/b/nets/e/net_name"
        ]
    );
    assert_eq!(
        notes[0].message,
        format!(
            "{SAID}a net with no name is now \"Net-2\"; a net with no name is now \"Net-3\"; \
             \"GND\" is now \"GND_3\""
        )
    );
    // The net with nothing on it takes no name, and is noted as gone.
    assert!(encoded.notes.iter().any(|n| n
        .field_paths
        .iter()
        .any(|p| p == "/boards/b/nets/g/net_name")));
}

#[test]
fn distinct_names_are_left_alone() {
    let mut value = board();
    let nets = &mut value["boards"]["b"]["nets"];
    nets["a"]["net_name"] = json!("A");
    nets["b"]["net_name"] = json!("B");
    nets["e"]["net_name"] = json!("E");
    let encoded = encode(&document(value), &Budget::default(), false).unwrap();
    assert!(renaming(&encoded.notes).is_empty(), "{:?}", encoded.notes);
}

#[test]
fn the_project_file_and_the_board_agree_on_the_new_names() {
    let mut value = board();
    let target = &mut value["boards"]["b"];
    target["netclasses"] = json!({
        "x": {"name":"Fast","clearance":0.3},
        "y": {"name":"Fast","clearance":0.4},
        "z": {"name":"Fast_2","clearance":0.5}
    });
    target["nets"]["a"]["classes"] = json!(["x"]);
    target["nets"]["d"]["classes"] = json!(["x"]);
    target["nets"]["e"]["classes"] = json!(["y"]);
    let (board, project) = encode_with_project(
        &document(value),
        "names.kicad_pro",
        &Budget::default(),
        false,
    )
    .unwrap();
    let file: Value = serde_json::from_slice(&project.bytes).unwrap();
    let settings = &file["net_settings"];
    assert_eq!(
        settings["netclass_assignments"],
        json!({"GND":["Fast"],"GND_3":["Fast_3"],"Net-2":["Fast"]})
    );
    let classes: Vec<&Value> = settings["classes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["name"] != "Default")
        .collect();
    assert_eq!(
        classes,
        [
            &json!({"name":"Fast","clearance":0.3}),
            &json!({"name":"Fast_3","clearance":0.4}),
            &json!({"name":"Fast_2","clearance":0.5})
        ]
    );
    assert_eq!(renaming(&board.notes).len(), 1);
    let notes = renaming(&project.notes);
    assert_eq!(notes.len(), 1, "{:?}", project.notes);
    assert_eq!(notes[0].field_paths, ["/boards/b/netclasses/y/name"]);
    assert!(notes[0].message.ends_with("\"Fast\" is now \"Fast_3\""));
}
