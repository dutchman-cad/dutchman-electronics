//! Boards of 10, 11, and 18 copper layers, where Circuit JSON names eight inner ones. Each is
//! `examples/valid/tscircuit-connectivity.json` with inner layers `in1` to `inN` from the top
//! down, and these objects on the net `signal`: a track on `in1` and one on `inN`, both 0.2 wide;
//! a copper area 5 by 5 and a surface pad on `inN`; a blind via `down` from the top to `inN`, and
//! a blind via `up` from `in8` to the bottom, both 0.5 across with a 0.2 hole. The through via `v`
//! and the plated pad `plated`, 0.6 across with a 0.3 hole, get a ring on `inN` too.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

fn circle(diameter: f64) -> Value {
    json!({"state":"shape","shape":{"type":"circle","diameter":diameter}})
}

fn line(a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}})
}

fn blind(from: &str, to: &str, x: f64) -> Value {
    let span = json!({"start": from, "end": to});
    let mut layers = serde_json::Map::new();
    layers.insert(from.into(), circle(0.5));
    layers.insert(to.into(), circle(0.5));
    json!({"position":{"x":x,"y":-8},"via_type":"blind","padstack":{"layers":layers},
        "span":span,"net":{"state":"net","id":"signal"},
        "drills":[{"id":format!("d-{from}-{to}"),"profile":{"type":"round","diameter":0.2},
            "plating":"plated","span":{"type":"layers","start":from,"end":to}}]})
}

/// The elements and notes of the board with `count` inner layers, after `change`.
fn written(count: usize, change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b"];
    let mut strata = vec![json!({"id":"s-top","layer":"top"})];
    for i in 1..=count {
        let id = format!("in{i}");
        board["layers"][&id] = json!({"kind":"copper","side":"internal","name":format!("In{i}")});
        strata.push(json!({"id":format!("s-{id}"),"layer":id}));
    }
    strata.push(json!({"id":"s-bottom","layer":"bottom"}));
    board["stackup"]["strata"] = Value::Array(strata);
    let last = format!("in{count}");
    for (id, layer, y) in [("first", "in1", 2.0), ("last", last.as_str(), 4.0)] {
        board["routes"][id] = json!({"net":{"state":"net","id":"signal"},"layer":layer,
            "width":{"type":"fixed","width":0.2},"path":[line((-5.0, y), (5.0, y))]});
    }
    board["copper_regions"]["area"] = json!({"net":{"state":"net","id":"signal"},"layer":last,
        "regions":[{"outer":[line((0.0, -5.0), (5.0, -5.0)), line((5.0, -5.0), (5.0, 0.0)),
            line((5.0, 0.0), (0.0, 0.0)), line((0.0, 0.0), (0.0, -5.0))]}]});
    let mut deep = serde_json::Map::new();
    deep.insert(
        last.clone(),
        json!({"state":"shape","shape":{"type":"rectangle","width":1,"height":0.5}}),
    );
    board["footprints"]["fp"]["pads"]["deep"] =
        json!({"number":"3","position":{"x":5,"y":0},"padstack":{"layers":deep}});
    board["components"]["c"]["pad_nets"]["deep"] = json!({"state":"net","id":"signal"});
    board["nets"]["signal"]["pins"]
        .as_array_mut()
        .unwrap()
        .push(json!({"component":"c","pad":"deep"}));
    board["vias"]["down"] = blind("top", &last, -3.0);
    board["vias"]["up"] = blind("in8", "bottom", 3.0);
    board["vias"]["v"]["padstack"]["layers"][&last] = circle(0.6);
    board["footprints"]["fp"]["pads"]["plated"]["padstack"]["layers"][&last] = circle(0.6);
    change(board);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn element<'a>(elements: &'a [Value], key: &str, id: &str) -> Option<&'a Value> {
    elements.iter().find(|e| e[key] == id)
}

fn via<'a>(elements: &'a [Value], id: &str) -> Option<&'a Value> {
    element(elements, "pcb_via_id", &format!("/boards/b/vias/{id}"))
}

fn trace<'a>(elements: &'a [Value], id: &str) -> Option<&'a Value> {
    element(elements, "pcb_trace_id", &format!("/boards/b/routes/{id}"))
}

fn about<'a>(notes: &'a [Note], start: &str) -> &'a Note {
    notes
        .iter()
        .find(|n| n.message.starts_with(start))
        .unwrap_or_else(|| panic!("no note {start:?}"))
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

#[test]
fn ten_layers_are_all_written() {
    let (elements, notes) = written(8, |_| {});
    let board = elements.iter().find(|e| e["type"] == "pcb_board").unwrap();
    assert_eq!(board["num_layers"], 10);
    assert_eq!(
        trace(&elements, "first").unwrap()["route"][0]["layer"],
        "inner1"
    );
    let last = trace(&elements, "last").unwrap();
    assert_eq!(last["route"][0]["layer"], "inner8");
    near(&last["route"][0]["width"], 0.2);
    let down = via(&elements, "down").unwrap();
    assert_eq!(down["from_layer"], "top");
    assert_eq!(down["to_layer"], "inner8");
    assert_eq!(
        via(&elements, "v").unwrap()["layers"],
        json!(["top", "bottom", "inner8"])
    );
    assert!(!notes
        .iter()
        .any(|n| n.message.contains("Circuit JSON holds")));
    assert!(!notes
        .iter()
        .any(|n| n.message.contains("that are left out")));
}

#[test]
fn an_eleventh_layer_is_named_and_left_out() {
    let (elements, notes) = written(9, |_| {});
    // The first note about the file, before any about one object.
    let first = notes.iter().find(|n| n.stage == Stage::Encode).unwrap();
    assert!(
        first.message.starts_with(
            "This board has 11 copper layers; Circuit JSON holds 10. The copper of the layer \
             \"In9\" is left out"
        ),
        "{}",
        first.message
    );
    assert_eq!(first.field_paths, ["/boards/b/layers/in9"]);
    // No other note repeats the layer.
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.field_paths.iter().any(|p| p == "/boards/b/layers/in9"))
            .count(),
        1
    );
    assert!(trace(&elements, "first").is_some());
    assert!(trace(&elements, "last").is_none());
    assert!(!elements.iter().any(|e| e["type"] == "pcb_copper_pour"
        && e["pcb_copper_pour_id"] == "/boards/b/copper_regions/area/0"));
    assert!(element(&elements, "pcb_smtpad_id", "b/c/pads/deep").is_none());
    // The file cannot name where this via ends.
    assert!(via(&elements, "down").is_none());
    // Both ends of this one have a name, so its span is true.
    let up = via(&elements, "up").unwrap();
    assert_eq!(up["from_layer"], "inner8");
    assert_eq!(up["to_layer"], "bottom");
    assert_eq!(up["layers"], json!(["inner8", "bottom"]));
    near(&up["outer_diameter"], 0.5);
    near(&up["hole_diameter"], 0.2);
    let through = via(&elements, "v").unwrap();
    assert_eq!(through["layers"], json!(["top", "bottom"]));
    near(&through["outer_diameter"], 0.6);
    let plated = element(&elements, "pcb_plated_hole_id", "b/c/pads/plated").unwrap();
    assert_eq!(plated["layers"], json!(["top", "bottom"]));
    for (start, count, path) in [
        ("1 track(s)", 1, "/boards/b/routes/last"),
        ("1 copper area(s)", 1, "/boards/b/copper_regions/area"),
        ("1 via(s) that start", 1, "/boards/b/vias/down"),
        ("1 surface pad(s)", 1, "/boards/b/footprints/fp/pads/deep"),
    ] {
        let note = about(&notes, start);
        assert_eq!(note.count, count, "{start}");
        assert_eq!(note.field_paths, [path], "{start}");
    }
    assert_eq!(about(&notes, "2 via(s) or plated pad(s)").count, 2);
    let nets = about(&notes, "Copper of these nets");
    assert!(nets.message.ends_with("\"SIGNAL\""), "{}", nets.message);
    assert_eq!(nets.field_paths, ["/boards/b/nets/signal"]);
    // The pad that is gone has no second note about its net.
    assert!(!notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/pad_nets/deep"))));
    // The routed trace of the net has the same ID; the ports are on the source trace.
    let net = elements
        .iter()
        .find(|e| e["type"] == "source_trace" && e["source_trace_id"] == "b/nets/signal/trace")
        .unwrap();
    assert_eq!(
        net["connected_source_port_ids"].as_array().unwrap().len(),
        2
    );
}

/// A path is a JSON pointer, where `/` and `~` in a key have other names.
#[test]
fn a_net_with_a_slash_in_its_id_has_a_path_that_finds_it() {
    let id = "/SD~A";
    let (_, notes) = written(11, |board| {
        let mut net = board["nets"]["signal"].clone();
        net["net_name"] = json!(id);
        net["pins"] = json!([]);
        board["nets"][id] = net;
        board["copper_regions"]["area"]["net"] = json!({"state":"net","id":id});
    });
    let paths = &about(&notes, "Copper of these nets").field_paths;
    assert_eq!(paths, &["/boards/b/nets/~1SD~0A", "/boards/b/nets/signal"]);
}

#[test]
fn eighteen_layers_leave_out_eight_with_one_note_for_each_kind() {
    let (elements, notes) = written(16, |board| {
        let route = board["routes"]["last"].clone();
        for i in 0..30 {
            board["routes"][format!("more{i:02}")] = route.clone();
        }
    });
    let first = notes.iter().find(|n| n.stage == Stage::Encode).unwrap();
    assert!(
        first.message.starts_with(
            "This board has 18 copper layers; Circuit JSON holds 10. The copper of the layers \
             \"In9\", \"In10\", "
        ),
        "{}",
        first.message
    );
    assert!(first.message.contains("\"In15\", and \"In16\" is left out"));
    assert_eq!(first.count, 8);
    let tracks = about(&notes, "31 track(s)");
    assert_eq!(tracks.count, 31);
    assert_eq!(tracks.field_paths.len(), 31);
    assert_eq!(tracks.omitted_examples, 0);
    for element in &elements {
        let text = element.to_string();
        for i in 9..=16 {
            assert!(!text.contains(&format!("inner{i}\"")), "{text}");
        }
    }
    let up = via(&elements, "up").unwrap();
    assert_eq!(up["from_layer"], "inner8");
    assert_eq!(up["to_layer"], "bottom");
    assert!(via(&elements, "down").is_none());
}

/// A part on the bottom side mirrors its inner layers. With copper on `in1` to `in8` and none on
/// `in9`, the part has none on `in1`, and its ring on `in1` lies on `in9`, which is left out.
#[test]
fn a_bottom_pad_mirrors_every_inner_layer() {
    let (elements, _) = written(9, |board| {
        board["components"]["c"]["placement"]["side"] = "bottom".into();
        let layers = &mut board["footprints"]["fp"]["pads"]["plated"]["padstack"]["layers"];
        for i in 1..=8 {
            layers[format!("in{i}")] = circle(0.6);
        }
        layers["in9"] = json!({"state":"no_copper"});
    });
    let plated = element(&elements, "pcb_plated_hole_id", "b/c/pads/plated").unwrap();
    let listed = json!([
        "top", "bottom", "inner2", "inner3", "inner4", "inner5", "inner6", "inner7", "inner8"
    ]);
    assert_eq!(plated["layers"], listed);
}

/// 40 parts on the bottom of a board with 3,002 copper layers, each with one plated pad that has a
/// ring on every layer. A search through the list of layers for each ring would take more than
/// 1,000,000,000 comparisons of names; looked up, it is about as much work as the rings.
#[test]
fn each_ring_of_a_pad_is_looked_up_on_a_board_of_many_layers() {
    let (elements, notes) = written(3000, |board| {
        board["components"]["c"]["placement"]["side"] = "bottom".into();
        let layers = &mut board["footprints"]["fp"]["pads"]["plated"]["padstack"]["layers"];
        for i in 1..=3000 {
            layers[format!("in{i}")] = circle(0.6);
        }
        let mut part = board["components"]["c"].clone();
        part.as_object_mut().unwrap().remove("pad_nets");
        for i in 1..40 {
            part["designator"] = json!(format!("X{i}"));
            part["placement"]["position"] = json!({"x":-12,"y":f64::from(i) * 0.25});
            board["components"][format!("x{i}")] = part.clone();
        }
    });
    let listed = json!([
        "top", "bottom", "inner1", "inner2", "inner3", "inner4", "inner5", "inner6", "inner7",
        "inner8"
    ]);
    let plated: Vec<&Value> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_plated_hole")
        .collect();
    assert_eq!(plated.len(), 40);
    assert!(plated.iter().all(|e| e["layers"] == listed));
    // The via and the 40 pads.
    assert_eq!(about(&notes, "41 via(s) or plated pad(s) keep").count, 41);
}

#[test]
fn a_ring_on_a_layer_the_file_lacks_does_not_shrink_the_via() {
    let (elements, notes) = written(9, |board| {
        board["vias"]["v"]["padstack"]["layers"]["in9"] = circle(0.4);
    });
    near(&via(&elements, "v").unwrap()["outer_diameter"], 0.6);
    assert!(!notes
        .iter()
        .any(|n| n.message.contains("rings of different sizes")));
}
