//! Large boards built in code: the work and the output grow with the number of objects, not with
//! its square, and a spent budget refuses with a stable code. No test measures time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note, RefusalKind, Stage};
use dutchman_board_format_tscircuit::encode;
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

/// A rectangle, counterclockwise for an outer contour and clockwise for a hole.
fn rectangle(x: f64, y: f64, width: f64, height: f64, hole: bool) -> Value {
    let mut corners = [
        [x, y],
        [x + width, y],
        [x + width, y + height],
        [x, y + height],
    ];
    if hole {
        corners.reverse();
    }
    let edges = (0..4).map(|i| line(corners[i], corners[(i + 1) % 4]));
    Value::Array(edges.collect())
}

/// An empty board of 200 mm by 200 mm with two copper layers and two nets.
fn board() -> Value {
    json!({
        "boundary":[{"outer":rectangle(0.0, 0.0, 200.0, 200.0, false)}],
        "layers":{"top":{"kind":"copper","side":"top"},"bot":{"kind":"copper","side":"bottom"}},
        "stackup":{"nominal_thickness":1.6,"strata":[{"id":"s1","layer":"top"},{"id":"s2","layer":"bot"}]}
    })
}

fn document(board: Value) -> Document {
    serde_json::from_value(json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b":board}
    }))
    .unwrap()
}

/// A place on a grid of 100 columns, 1.5 mm apart.
fn place(i: usize) -> Value {
    json!({"x":(i % 100) as f64 * 1.5 + 2.0,"y":(i / 100) as f64 * 1.5 + 2.0})
}

/// `count` tracks, vias, and parts of two pads each, on `count` nets.
fn crowded(count: usize) -> Document {
    let mut value = board();
    let circle = json!({"state":"shape","shape":{"type":"circle","diameter":0.6}});
    let square = json!({"state":"shape","shape":{"type":"rectangle","width":0.4,"height":0.4}});
    value["footprints"] = json!({"f":{"pads":{
        "p1":{"number":"1","position":{"x":-0.4,"y":0},"padstack":{"layers":{"top":square}}},
        "p2":{"number":"2","position":{"x":0.4,"y":0},"padstack":{"layers":{"top":square}}}
    }}});
    for i in 0..count {
        let net = json!({"state":"net","id":format!("n{i:05}")});
        let at = place(i);
        value["nets"][format!("n{i:05}")] = json!({"net_name":format!("N{i}")});
        value["routes"][format!("r{i:05}")] = json!({
            "net":net,"layer":"bot","width":{"type":"fixed","width":0.2},
            "path":[{"curve":{"type":"line","start":at,"end":{"x":199,"y":199}}}]
        });
        value["vias"][format!("v{i:05}")] = json!({
            "net":net,"position":at,"via_type":"through","span":{"start":"top","end":"bot"},
            "padstack":{"layers":{"top":circle,"bot":circle}},
            "drills":[{"id":format!("d{i:05}"),"profile":{"type":"round","diameter":0.3},
                "plating":"plated","span":{"type":"through"}}]
        });
        value["components"][format!("c{i:05}")] = json!({
            "footprint":"f","designator":format!("R{i}"),"body_mode":"unknown",
            "placement":{"position":at,"side":"top"},"pad_nets":{"p1":net,"p2":net}
        });
    }
    document(value)
}

/// One plane with `count` square holes in rows and columns.
fn plane(count: usize) -> Document {
    let holes: Vec<Value> = (0..count)
        .map(|i| {
            let (x, y) = ((i % 100) as f64 * 1.5 + 2.0, (i / 100) as f64 * 1.5 + 2.0);
            rectangle(x, y, 0.5, 0.5, true)
        })
        .collect();
    let mut value = board();
    value["nets"] = json!({"n":{"net_name":"GND"}});
    value["copper_regions"] = json!({"plane":{
        "net":{"state":"net","id":"n"},"layer":"top",
        "regions":[{"outer":rectangle(1.0, 1.0, 198.0, 198.0, false),"holes":holes}]
    }});
    document(value)
}

fn work(max_work_units: u64) -> Budget {
    Budget {
        max_work_units,
        ..Budget::default()
    }
}

fn output(max_output_bytes: u64) -> Budget {
    Budget {
        max_output_bytes,
        ..Budget::default()
    }
}

fn elements(bytes: &[u8]) -> Vec<Value> {
    serde_json::from_slice(bytes).unwrap()
}

fn count(elements: &[Value], kind: &str) -> usize {
    elements.iter().filter(|e| e["type"] == kind).count()
}

#[test]
fn many_nets_connect_their_own_objects_within_a_small_budget() {
    let n = 2000;
    let encoded = encode(&crowded(n), &work(600_000), false).unwrap();
    let elements = elements(&encoded.bytes);
    for (kind, expected) in [
        ("pcb_trace", n),
        ("pcb_via", n),
        ("pcb_component", n),
        ("pcb_smtpad", 2 * n),
        ("pcb_port", 2 * n),
        ("source_net", n),
        ("source_trace", n),
    ] {
        assert_eq!(count(&elements, kind), expected, "{kind}");
    }
    // Every object leads to the net it was built with, through its own number.
    for element in &elements {
        let own = |field: &str| element[field].as_str().unwrap().to_string();
        match element["type"].as_str().unwrap() {
            "pcb_trace" => {
                let number = own("pcb_trace_id").rsplit_once("/r").unwrap().1.to_string();
                assert_eq!(own("source_trace_id"), format!("b/nets/n{number}/trace"));
            }
            "pcb_via" => {
                let number = own("pcb_via_id").rsplit_once("/v").unwrap().1.to_string();
                assert_eq!(own("source_net_id"), format!("b/nets/n{number}"));
            }
            "source_trace" => {
                let number = own("source_trace_id")[8..13].to_string();
                let ports = json!([
                    format!("b/c{number}/pads/p1/port"),
                    format!("b/c{number}/pads/p2/port")
                ]);
                assert_eq!(element["connected_source_port_ids"], ports);
            }
            _ => {}
        }
    }
}

#[test]
fn output_and_notes_grow_with_the_board() {
    let small = encode(&crowded(500), &Budget::default(), false).unwrap();
    let large = encode(&crowded(1000), &Budget::default(), false).unwrap();
    assert!(large.bytes.len() < small.bytes.len() * 21 / 10);
    assert!(large.notes.len() <= small.notes.len() * 2 + 10);
}

#[test]
fn a_plane_with_thousands_of_holes_is_one_pour() {
    // Every edge against every other one would be 200,000,000 pairs.
    let encoded = encode(&plane(5000), &work(5_000_000), false).unwrap();
    let elements = elements(&encoded.bytes);
    let pour = elements
        .iter()
        .find(|e| e["type"] == "pcb_copper_pour")
        .unwrap();
    let rings = pour["brep_shape"]["inner_rings"].as_array().unwrap();
    assert_eq!(rings.len(), 5000);
}

#[test]
fn a_spent_work_budget_refuses_and_writes_nothing() {
    for doc in [plane(2000), crowded(1000)] {
        let refusal = encode(&doc, &work(500), false).unwrap_err();
        assert_eq!(refusal.code, "budget.max_work_units");
        assert_eq!(refusal.kind, RefusalKind::Budget);
    }
}

#[test]
fn too_much_output_refuses_and_writes_nothing() {
    for doc in [plane(2000), crowded(1000)] {
        let refusal = encode(&doc, &output(50_000), false).unwrap_err();
        assert_eq!(refusal.code, "budget.max_output_bytes");
        assert_eq!(refusal.kind, RefusalKind::Budget);
    }
}

#[test]
fn a_loss_report_that_is_too_long_refuses() {
    let mut doc = crowded(1);
    doc.notes = (0..5000)
        .map(|i| {
            Note::new("target.feature_dropped", Stage::Encode, "Not written")
                .with_path(format!("/earlier/{i}"))
        })
        .collect();
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    assert!(encoded.bytes.len() < 10_000, "{}", encoded.bytes.len());
    let refusal = encode(&doc, &output(100_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn what_is_not_written_is_named_without_copying_what_is() {
    let mut value = board();
    value["layers"]["art"] = json!({"kind":"silkscreen","side":"top"});
    value["netclasses"] = json!({"c":{}});
    value["groups"] = json!({"g":{"members":[]}});
    let path: Vec<Value> = (0..2_000)
        .map(|i| line([i as f64 * 0.05, 5.0], [(i + 1) as f64 * 0.05, 5.0]))
        .collect();
    value["graphics"] = json!({"g":{
        "layer":"art","attributes":{"a":"1"},"stroke":{"width":0.1},
        "geometry":{"type":"path","path":path}
    }});
    value["copper_regions"] = json!({"r":{
        "layer":"top","attributes":{"a":"1"},
        "regions":[{"outer":rectangle(10.0, 10.0, 5.0, 5.0, false)}]
    }});
    let notes = encode(&document(value), &Budget::default(), false)
        .unwrap()
        .notes;
    let paths: Vec<&str> = notes
        .iter()
        .flat_map(|n: &Note| n.field_paths.iter().map(String::as_str))
        .collect();
    for expected in [
        "/boards/b/netclasses",
        "/boards/b/groups",
        "/boards/b/graphics/g/attributes",
        "/boards/b/copper_regions/r/attributes",
    ] {
        assert!(paths.contains(&expected), "{expected} is not in {paths:?}");
    }
}
