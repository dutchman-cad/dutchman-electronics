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
