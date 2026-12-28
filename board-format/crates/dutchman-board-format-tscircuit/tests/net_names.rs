//! A reader of Circuit JSON knows a net by its name, so a net without one and the second of one
//! name get a new one. The board is made here.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

fn square(x: f64) -> Value {
    json!({"outer":[line([x, 4.0], [x + 2.0, 4.0]), line([x + 2.0, 4.0], [x + 2.0, 6.0]),
        line([x + 2.0, 6.0], [x, 6.0]), line([x, 6.0], [x, 4.0])]})
}

#[test]
fn every_connected_net_has_a_name_of_its_own() {
    let on = |net: &str| json!({"state":"net","id":net});
    let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.8}});
    let value = json!({"format":"name.pcb","format_version":"1.0","project":{"id":"p"},
    "boards":{"b":{
        "boundary":[{"outer":[line([0.0, 0.0], [20.0, 0.0]), line([20.0, 0.0], [20.0, 10.0]),
            line([20.0, 10.0], [0.0, 10.0]), line([0.0, 10.0], [0.0, 0.0])]}],
        "layers":{"top":{"kind":"copper","side":"top"},"bot":{"kind":"copper","side":"bottom"}},
        "stackup":{"nominal_thickness":1.6,"strata":[
            {"id":"s1","layer":"top"},{"id":"s2","layer":"bot"}]},
        "nets":{"a":{"net_name":""},"b":{"net_name":"GND"},"c":{"net_name":"GND"}},
        "footprints":{"f":{"name":"Mark","pads":{"p":{"number":"1","position":{"x":0,"y":0},
            "padstack":{"layers":{"top":{"state":"shape",
                "shape":{"type":"rectangle","width":1,"height":1}}}}}}}},
        "components":{"u":{"footprint":"f","designator":"H1","body_mode":"unknown",
            "placement":{"position":{"x":5,"y":8},"side":"top"},"pad_nets":{"p":on("a")}}},
        "routes":{"r":{"net":on("b"),"layer":"top","width":{"type":"fixed","width":0.2},
            "path":[line([1.0, 1.0], [8.0, 1.0])]}},
        "vias":{"v":{"net":on("c"),"position":{"x":18,"y":1},
            "via_type":"through","span":{"start":"top","end":"bot"},
            "padstack":{"layers":{"top":ring,"bot":ring}},
            "drills":[{"id":"h","profile":{"type":"round","diameter":0.4},"plating":"plated",
                "span":{"type":"through"}}]}},
        "copper_regions":{"k":{"net":on("c"),"layer":"top","regions":[square(10.0)]}}
    }}});
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let of = |kind: &'static str| elements.iter().filter(move |e| e["type"] == kind);
    let names: Vec<(&str, &str)> = of("source_net")
        .map(|e| {
            (
                e["source_net_id"].as_str().unwrap(),
                e["name"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("b/nets/a", "Net-1"),
            ("b/nets/b", "GND"),
            ("b/nets/c", "GND_2")
        ]
    );
    // The pad, track, via, and copper still go to their own nets.
    let pad_trace = of("source_trace")
        .find(|e| e["connected_source_net_ids"] == json!(["b/nets/a"]))
        .unwrap();
    assert_eq!(
        pad_trace["connected_source_port_ids"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(of("pcb_via").next().unwrap()["source_net_id"], "b/nets/c");
    assert_eq!(
        of("pcb_copper_pour").next().unwrap()["source_net_id"],
        "b/nets/c"
    );
    let renamed: Vec<_> = encoded
        .notes
        .iter()
        .filter(|n| n.message.contains("They have new names"))
        .collect();
    assert_eq!(renamed.len(), 1, "{:?}", encoded.notes);
    assert_eq!(renamed[0].count, 2);
    assert!(renamed[0]
        .message
        .ends_with("a net with no name is now \"Net-1\"; \"GND\" is now \"GND_2\""));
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
            "attributes":{"note":"x"},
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
    ] {
        assert!(paths.contains(&path), "{path}: {paths:?}");
    }
    // Two parts use the pad, and each note names it once.
    for note in &encoded.notes {
        let own: std::collections::BTreeSet<_> = note.field_paths.iter().collect();
        assert_eq!(own.len(), note.field_paths.len(), "{note:?}");
    }
}
