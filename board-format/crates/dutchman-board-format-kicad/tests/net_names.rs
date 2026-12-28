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

/// A board whose IDs all hold a slash and a tilde: one layer that nothing knows, a net with another
/// name, a footprint that two parts use, and a pad whose net is not known.
fn odd_ids() -> Value {
    let on = json!({"state":"net","id":"n/~"});
    let copper = json!({"state":"shape","shape":{"type":"rectangle","width":1,"height":1}});
    let part = |x: f64, name: &str, net: &Value| {
        json!({"footprint":"f/~","designator":name,"body_mode":"unknown",
            "placement":{"position":{"x":x,"y":8},"side":"top"},"pad_nets":{"p/~":net}})
    };
    json!({"format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b/~":{
        "boundary":[{"outer":[line([0.0, 0.0], [20.0, 0.0]), line([20.0, 0.0], [20.0, 10.0]),
            line([20.0, 10.0], [0.0, 10.0]), line([0.0, 10.0], [0.0, 0.0])]}],
        "layers":{"top/~":{"kind":"copper","side":"top"},"bot/~":{"kind":"copper","side":"bottom"},
            "none/~":{"kind":"copper","side":"none"}},
        "stackup":{"nominal_thickness":1.6,"strata":[
            {"id":"s1","layer":"top/~"},{"id":"s2","layer":"bot/~"}]},
        "nets":{"n/~":{"net_name":"GND","aliases":["GROUND"]}},
        "footprints":{"f/~":{"name":"Mark","pads":{"p/~":{"number":"1","position":{"x":0,"y":0},
            "attributes":{"note":"x"},"padstack":{"layers":{"top/~":copper}}},
            "q/~":{"number":"2","position":{"x":2,"y":0},
            "padstack":{"layers":{"top/~":copper,"none/~":copper}}}}}},
        "components":{"c/~":part(5.0, "H1", &on),
            "d/~":part(9.0, "H2", &json!({"state":"unknown"}))},
        "routes":{"r/~":{"net":on,"layer":"none/~","width":{"type":"fixed","width":0.2},
            "path":[line([1.0, 1.0], [8.0, 1.0])]}}
    }}})
}

#[test]
fn every_note_names_an_object_of_the_document_whatever_its_id_holds() {
    let value = odd_ids();
    let document = serde_json::from_value(value.clone()).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let paths: Vec<&str> = encoded
        .notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .map(String::as_str)
        .collect();
    for path in &paths {
        // The object: `/boards/ID/COLLECTION/ID`. A field that states nothing is not in the text.
        let object: Vec<&str> = path.split('/').take(5).collect();
        assert!(value.pointer(&object.join("/")).is_some(), "{path}");
    }
    for path in [
        "/boards/b~1~0/nets/n~1~0/aliases",
        "/boards/b~1~0/routes/r~1~0",
        "/boards/b~1~0/components/d~1~0/pad_nets/p~1~0",
        "/boards/b~1~0/footprints/f~1~0/pads/p~1~0/attributes",
        "/boards/b~1~0/footprints/f~1~0/pads/q~1~0",
    ] {
        assert!(paths.contains(&path), "{path}: {paths:?}");
    }
    // Two parts use the pad, and each note names it once.
    for note in &encoded.notes {
        let own: std::collections::BTreeSet<_> = note.field_paths.iter().collect();
        assert_eq!(own.len(), note.field_paths.len(), "{note:?}");
    }
}
