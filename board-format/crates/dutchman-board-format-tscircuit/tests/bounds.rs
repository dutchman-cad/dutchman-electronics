//! Small documents that ask for far too much, or for a number that does not exist. Two limits are
//! set so that the refusal tells which one was reached first: the output is counted while it is
//! written, so it stops the writer before the next arc is worked out. No test measures time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, RefusalKind};
use dutchman_board_format_neutral::{canonical_bytes, parse_value};
use dutchman_board_format_tscircuit::encode;
use dutchman_board_model::Document;
use serde_json::{json, Value};

/// The most work any test here allows; one full arc of a radius of 50 m takes 49,674 units.
const ONE_ARC: u64 = 60_000;

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

fn arc(radius: f64, start: f64, sweep: f64) -> Value {
    json!({"curve":{"type":"arc","center":{"x":0,"y":0},"radius":radius,
        "start_angle":start,"sweep":sweep}})
}

/// A board of 40 mm by 40 mm with two copper layers and a silkscreen layer.
fn board() -> Value {
    json!({
        "boundary":[{"outer":[line([0.0, 0.0], [40.0, 0.0]), line([40.0, 0.0], [40.0, 40.0]),
            line([40.0, 40.0], [0.0, 40.0]), line([0.0, 40.0], [0.0, 0.0])]}],
        "layers":{"top":{"kind":"copper","side":"top"},"bot":{"kind":"copper","side":"bottom"},
            "silk":{"kind":"silkscreen","side":"top"}},
        "stackup":{"nominal_thickness":1.6,"strata":[{"id":"s1","layer":"top"},{"id":"s2","layer":"bot"}]}
    })
}

fn named(id: &str, board: Value) -> Document {
    serde_json::from_value(json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{id:board}
    }))
    .unwrap()
}

fn document(board: Value) -> Document {
    named("b", board)
}

fn track(path: Vec<Value>) -> Value {
    json!({"net":{"state":"unconnected"},"layer":"top","width":{"type":"fixed","width":0.2},
        "path":path})
}

/// One part with one pad `p`, placed and turned.
fn part(pad: Value, rotation: f64, side: &str) -> Document {
    let mut value = board();
    value["footprints"] = json!({"f":{"pads":{"p":pad}}});
    value["components"] = json!({"c":{"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":10,"y":20},"rotation":rotation,"side":side}}});
    document(value)
}

fn limits(max_work_units: u64, max_output_bytes: u64) -> Budget {
    Budget {
        max_work_units,
        max_output_bytes,
        ..Budget::default()
    }
}

fn elements(doc: &Document) -> Vec<Value> {
    let encoded = encode(doc, &Budget::default(), false).unwrap();
    serde_json::from_slice(&encoded.bytes).unwrap()
}

fn find<'a>(elements: &'a [Value], kind: &str) -> &'a Value {
    elements.iter().find(|e| e["type"] == kind).unwrap()
}

fn assert_output_refused(doc: &Document, budget: &Budget) {
    let refusal = encode(doc, budget, false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
    assert_eq!(refusal.kind, RefusalKind::Budget);
}

#[test]
fn arcs_stop_at_the_output_limit_before_the_next_arc() {
    let turns = || vec![arc(50_000.0, 0.0, 360.0); 80];
    let mut route = board();
    route["routes"] = json!({"r": track(turns())});
    // A few kilobytes that ask for four million points.
    assert!(serde_json::to_vec(&route).unwrap().len() < 12_000);
    let mut silk = board();
    silk["graphics"] = json!({"g":{"layer":"silk","stroke":{"width":0.1},
        "geometry":{"type":"path","path":turns()}}});
    let mut outline = board();
    outline["boundary"] = json!([{"outer":[
        arc(50_000.0, 0.0, 180.0), arc(50_000.0, 180.0, 180.0)]}]);
    for (value, work) in [(route, ONE_ARC), (silk, ONE_ARC), (outline, ONE_ARC / 2)] {
        let doc = document(value);
        assert_output_refused(&doc, &limits(work, 100_000));
        // With room for the output, the second arc is what does not fit.
        let refusal = encode(&doc, &limits(work, 100_000_000), false).unwrap_err();
        assert_eq!(refusal.code, "budget.max_work_units");
    }
}

#[test]
fn point_lists_come_back_to_their_own_elements_in_canonical_form() {
    let mut value = board();
    // The ID reads like the empty list that marks the place of the points.
    let id = "x\"route\":[]";
    value["routes"] = json!({
        id: track(vec![line([5.0, 0.0], [1.0, 0.0]), arc(1.0, 0.0, 90.0), line([0.0, 1.0], [0.0, 7.0])]),
        "z": track(vec![line([1.0, 2.0], [3.0, 4.0])])
    });
    value["graphics"] = json!({"g":{"layer":"silk","stroke":{"width":0.1},
        "geometry":{"type":"path","path":[arc(2.0, 0.0, 90.0)]}}});
    // A slot-shaped cut-out: two half circles of radius 1 joined by lines, clockwise.
    let end = |x: f64, start: f64| {
        json!({"curve":{"type":"arc","center":{"x":x,"y":20},"radius":1,
            "start_angle":start,"sweep":-180}})
    };
    value["boundary"][0]["holes"] = json!([[
        end(10.0, 270.0),
        line([10.0, 21.0], [20.0, 21.0]),
        end(20.0, 90.0),
        line([20.0, 19.0], [10.0, 19.0])
    ]]);
    let doc = document(value);
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let tree = parse_value(&encoded.bytes, &Budget::default()).unwrap();
    assert_eq!(canonical_bytes(&tree, u64::MAX).unwrap(), encoded.bytes);

    let elements = tree.as_array().unwrap();
    let corners =
        json!([{"x":0.0,"y":0.0},{"x":40.0,"y":0.0},{"x":40.0,"y":40.0},{"x":0.0,"y":40.0}]);
    let near =
        |a: &Value, b: f64| assert!((a.as_f64().unwrap() - b).abs() < 0.001, "{a} is not {b}");
    for (got, want) in find(elements, "pcb_board")["outline"]
        .as_array()
        .unwrap()
        .iter()
        .zip(corners.as_array().unwrap())
    {
        near(&got["x"], want["x"].as_f64().unwrap());
        near(&got["y"], want["y"].as_f64().unwrap());
    }
    let trace = |id: &str| {
        let path = format!("/boards/b/routes/{id}");
        let found = elements.iter().find(|e| e["pcb_trace_id"] == path.as_str());
        found.unwrap()["route"].as_array().unwrap().clone()
    };
    let bent = trace(id);
    // Chords of a radius of 1 mm within 0.0001 mm turn at most 1.6206 degrees: 56 for 90 degrees.
    assert_eq!(bent.len(), 2 + 56 + 1);
    for (point, (x, y)) in [
        (&bent[0], (5.0, 0.0)),
        (&bent[1], (1.0, 0.0)),
        (&bent[57], (0.0, 1.0)),
        (&bent[58], (0.0, 7.0)),
    ] {
        near(&point["x"], x);
        near(&point["y"], y);
        assert_eq!(point["route_type"], "wire");
        assert_eq!(point["layer"], "top");
        near(&point["width"], 0.2);
    }
    assert_eq!(trace("z").len(), 2);
    let silk = find(elements, "pcb_silkscreen_path")["route"]
        .as_array()
        .unwrap();
    near(&silk[0]["x"], 2.0);
    near(&silk.last().unwrap()["y"], 2.0);
    let slot = find(elements, "pcb_cutout")["points"].as_array().unwrap();
    for point in slot {
        let x = point["x"].as_f64().unwrap().clamp(10.0, 20.0) - point["x"].as_f64().unwrap();
        let y = point["y"].as_f64().unwrap() - 20.0;
        assert!((x.hypot(y) - 1.0).abs() < 0.001, "{point}");
    }
}

#[test]
fn the_same_document_needs_its_exact_size() {
    let mut value = board();
    value["routes"] = json!({"r": track(vec![arc(10.0, 0.0, 360.0)])});
    let doc = document(value);
    let plenty = encode(&doc, &Budget::default(), false).unwrap();
    let size = plenty.bytes.len() as u64;
    let exact = encode(&doc, &limits(1_000_000, size), false).unwrap();
    assert_eq!(exact.bytes, plenty.bytes);
    assert_output_refused(&doc, &limits(1_000_000, size - 1));
}

#[test]
fn a_shared_pad_costs_its_size_for_every_part() {
    // A pad of 400 corners whose plating is unknown is left out, so it adds no output.
    let points: Vec<Value> = (0..400)
        .map(|i| {
            let angle = f64::from(i) * std::f64::consts::TAU / 400.0;
            json!({"x":angle.cos(),"y":angle.sin()})
        })
        .collect();
    let shape = json!({"state":"shape","shape":{"type":"polygon","points":points}});
    let mut value = board();
    value["footprints"] = json!({"f":{
        "graphics":{"g":{"layer":"silk","stroke":{"width":0.1},
            "geometry":{"type":"path","path":[line([0.0, 0.0], [1.0, 0.0])]}}},
        "pads":{"p":{"number":"1","position":{"x":0,"y":0},
            "padstack":{"layers":{"top":shape,"bot":shape}},
            "drills":[{"id":"d","profile":{"type":"round","diameter":0.3},"plating":"unknown",
                "span":{"type":"through"}}]}}
    }});
    for i in 0..1000 {
        value["components"][format!("c{i:04}")] = json!({
            "footprint":"f","designator":format!("U{i}"),"body_mode":"unknown",
            "placement":{"position":{"x":10,"y":10},"side":"top"}
        });
    }
    let doc = document(value);
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    // Every part still names both losses at its own paths.
    for field in ["pads/p", "footprint/graphics"] {
        // Notes that say the same are one note with every path.
        let lost = encoded
            .notes
            .iter()
            .flat_map(|n| &n.field_paths)
            .filter(|p| p.starts_with("/boards/b/components/") && p.ends_with(field));
        assert_eq!(lost.count(), 1000, "{field}");
    }
    let refusal = encode(&doc, &limits(200_000, u64::MAX), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

#[test]
fn angles_are_summed_within_one_turn() {
    let rectangle = json!({"state":"shape","shape":{"type":"rectangle","width":2,"height":1}});
    let pad = |rotation: f64| {
        json!({"number":"1","position":{"x":1,"y":0},"rotation":rotation,
            "padstack":{"layers":{"top":rectangle}}})
    };
    let huge = 2.0 * (1e308 % 360.0) % 360.0;
    for (part_turn, pad_turn, side, layer, expected) in [
        (270.0, 180.0, "top", "top", 90.0),
        (-45.0, -45.0, "top", "top", -90.0),
        (30.0, 40.0, "bottom", "bottom", -10.0),
        (1e308, 1e308, "top", "top", huge),
        (1e308, -1e308, "bottom", "bottom", huge),
    ] {
        let elements = elements(&part(pad(pad_turn), part_turn, side));
        let pad = find(&elements, "pcb_smtpad");
        assert_eq!(pad["ccw_rotation"].as_f64(), Some(expected));
        assert_eq!(pad["layer"], layer);
        // The place agrees with the angle: 1 mm from the part, in the direction it was turned.
        let (sin, cos) = (part_turn % 360.0).to_radians().sin_cos();
        assert!((pad["x"].as_f64().unwrap() - 10.0 - cos).abs() < 0.001);
        assert!((pad["y"].as_f64().unwrap() - 20.0 - sin).abs() < 0.001);
    }
}

#[test]
fn no_hole_has_an_angle_or_a_size_that_is_not_a_number() {
    let slot = json!({"type":"slot","width":0.5,"length":1,"rotation":1e308});
    let copper = |shape: Value| json!({"layers":{"top":shape,"bot":shape}});
    let rectangle = json!({"state":"shape","shape":{"type":"rectangle","width":3,"height":2}});
    for (copper, plating, kind, field) in [
        (
            copper(rectangle),
            "plated",
            "pcb_plated_hole",
            "hole_ccw_rotation",
        ),
        (
            copper(json!({"state":"no_copper"})),
            "unplated",
            "pcb_hole",
            "ccw_rotation",
        ),
    ] {
        let pad = json!({"number":"1","position":{"x":0,"y":0},"rotation":1e308,"padstack":copper,
            "drills":[{"id":"d","profile":slot,"plating":plating,"span":{"type":"through"}}]});
        let elements = elements(&part(pad, 1e308, "top"));
        let angle = find(&elements, kind)[field].as_f64().unwrap();
        assert_eq!(angle, 3.0 * (1e308 % 360.0) % 360.0, "{kind}");
    }
}

#[test]
fn the_paths_of_lost_objects_count_while_they_are_collected() {
    // 300 tracks of varying width are left out; each path repeats the long ID of the board.
    let mut value = board();
    for i in 0..300 {
        let mut lost = track(vec![line([1.0, 1.0], [2.0, 2.0])]);
        lost["width"] = json!({"type":"profile","stations":[{"position":0,"width":0.2}]});
        value["routes"][format!("a{i:03}")] = lost;
    }
    // The last track alone takes more work than the budget has.
    value["routes"]["z"] = track(vec![arc(50_000.0, 0.0, 360.0)]);
    let doc = named(&"b".repeat(2000), value);
    assert_output_refused(&doc, &limits(5000, 100_000));
}

/// A square with one round corner. Its arc is a quarter turn of about 5,000 chords.
fn one_round_corner() -> Value {
    json!({"state":"shape","shape":{"type":"rounded_rectangle","width":20_000,"height":20_000,
        "corner_radius":8_105,"corners":["top_left"]}})
}

/// A board with paste on the top and one part with the pads `p` and `q`, which are alike.
fn two_pads(pad: &Value) -> Document {
    let mut value = board();
    value["layers"]["paste"] = json!({"kind":"paste","side":"top"});
    value["footprints"] = json!({"f":{"pads":{"p":pad,"q":pad}}});
    value["components"] = json!({"c":{"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":10,"y":20},"side":"top"}}});
    document(value)
}

#[test]
fn the_corners_of_a_pad_count_in_full_before_the_next_pad() {
    let square = json!({"state":"shape","shape":{"type":"rectangle","width":1,"height":1}});
    let at = json!({"x":0,"y":0});
    let drill = json!([{"id":"d","profile":{"type":"round","diameter":0.3},"plating":"plated",
        "span":{"type":"through"}}]);
    let copper = json!({"number":"1","position":at,
        "padstack":{"layers":{"top":one_round_corner()}}});
    let paste = json!({"number":"1","position":at,
        "padstack":{"layers":{"top":square,"paste":one_round_corner()}}});
    let mut plated = copper.clone();
    plated["padstack"]["layers"]["bot"] = one_round_corner();
    // The two pads of a footprint need their own drill IDs, so only one of them has a hole here.
    plated["drills"] = drill;
    for (kind, pad) in [("copper", copper), ("paste", paste)] {
        let doc = two_pads(&pad);
        // The 5,000 corners of one pad take more than 100,000 bytes, and the chords of the second
        // pad would take more work than is left.
        let refusal = encode(&doc, &limits(8_000, 100_000), false).unwrap_err();
        assert_eq!(refusal.code, "budget.max_output_bytes", "{kind}");
        let refusal = encode(&doc, &limits(8_000, 100_000_000), false).unwrap_err();
        assert_eq!(refusal.code, "budget.max_work_units", "{kind}");
    }
    let mut value = serde_json::to_value(two_pads(&plated)).unwrap();
    let pads = &mut value["boards"]["b"]["footprints"]["f"]["pads"];
    pads["q"]["drills"] = json!([]);
    let doc: Document = serde_json::from_value(value).unwrap();
    assert_output_refused(&doc, &limits(8_000, 100_000));
}

#[test]
fn every_polygon_comes_back_in_canonical_form() {
    let corners = |points: &[[f64; 2]]| -> Value {
        let next = points.iter().cycle().skip(1);
        points.iter().zip(next).map(|(a, b)| line(*a, *b)).collect()
    };
    let outer = corners(&[[1.0, 1.0], [9.0, 1.0], [9.0, 9.0], [1.0, 9.0]]);
    let inner = |x: f64| corners(&[[x, 5.0], [x + 1.0, 5.0], [x + 1.0, 4.0], [x, 4.0]]);
    let region = json!({"outer":outer,"holes":[inner(2.0), inner(4.0)]});
    let corner = json!({"state":"shape","shape":{"type":"rounded_rectangle","width":2,"height":2,
        "corner_radius":0.5,"corners":["top_left"]}});
    let mut value = board();
    value["layers"]["paste"] = json!({"kind":"paste","side":"top"});
    value["copper_regions"] = json!({"r":{"net":{"state":"unconnected"},"layer":"bot",
        "regions":[region]}});
    value["graphics"] = json!({"g":{"layer":"paste","filled":true,
        "geometry":{"type":"area","region":region}}});
    value["footprints"] = json!({"f":{"pads":{
        "hole":{"number":"1","position":{"x":0,"y":0},
            "padstack":{"layers":{"top":corner,"bot":corner,"paste":corner}},
            "drills":[{"id":"d","profile":{"type":"round","diameter":0.3},"plating":"plated",
                "span":{"type":"through"}}]},
        "smd":{"number":"2","position":{"x":5,"y":0},
            "padstack":{"layers":{"top":corner,"paste":corner}}}
    }}});
    value["components"] = json!({"c":{"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":20,"y":20},"side":"top"}}});
    let encoded = encode(&document(value), &Budget::default(), false).unwrap();
    let tree = parse_value(&encoded.bytes, &Budget::default()).unwrap();
    assert_eq!(canonical_bytes(&tree, u64::MAX).unwrap(), encoded.bytes);
    let elements = tree.as_array().unwrap();
    let count = |list: &Value| list.as_array().unwrap().len();
    let pour = find(elements, "pcb_copper_pour");
    assert_eq!(count(&pour["brep_shape"]["outer_ring"]["vertices"]), 4);
    let rings = pour["brep_shape"]["inner_rings"].as_array().unwrap();
    assert_eq!(rings.len(), 2);
    assert!(rings.iter().all(|r| count(&r["vertices"]) == 4));
    let paste: Vec<&Value> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_solder_paste")
        .collect();
    assert_eq!(paste.len(), 3);
    let drawn = paste.iter().find(|e| e["holes"].is_array()).unwrap();
    assert_eq!(count(&drawn["points"]), 4);
    assert_eq!(count(&drawn["holes"]), 2);
    assert!(drawn["holes"]
        .as_array()
        .unwrap()
        .iter()
        .all(|h| count(h) == 4));
    // Three sharp corners and the chords of the round one.
    let pad = count(&find(elements, "pcb_smtpad")["points"]);
    assert!(pad > 10, "{pad}");
    assert_eq!(
        count(&find(elements, "pcb_plated_hole")["pad_outline"]),
        pad
    );
    for own in paste.iter().filter(|e| !e["holes"].is_array()) {
        assert_eq!(count(&own["points"]), pad);
    }
}

/// A board whose drawings belong to a part with this ID: twenty lines of each kind that do not
/// touch, each a drawing of its own, and one arc and one area.
fn drawings(owner: &str, layer: &str) -> Value {
    let mut value = board();
    for (id, kind) in [("mech", "mechanical"), ("yard", "courtyard")] {
        value["layers"][id] = json!({"kind":kind,"side":"top","name":layer});
    }
    value["footprints"] = json!({"f":{"pads":{"p":{"number":"1","position":{"x":0,"y":0},
        "padstack":{"layers":{"top":{"state":"shape","shape":{"type":"circle","diameter":1}}}}}}}});
    value["components"] = json!({});
    value["components"][owner] = json!({"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":10,"y":20},"side":"top"}});
    let path = |layer: &str, path: Value| {
        json!({"layer":layer,"stroke":{"width":0.1},"owner":{"kind":"component","id":owner},
            "geometry":{"type":"path","path":path}})
    };
    let triangle = [
        line([1.0, 1.0], [9.0, 1.0]),
        line([9.0, 1.0], [5.0, 4.0]),
        line([5.0, 4.0], [1.0, 1.0]),
    ];
    value["graphics"] = json!({
        "yard": path("yard", json!([arc(5.0, 0.0, 90.0)])),
        "fill": {"layer":"silk","filled":true,"stroke":{"width":0.1},
            "owner":{"kind":"component","id":owner},
            "geometry":{"type":"area","region":{"outer":triangle}}},
    });
    for i in 0..20 {
        let x = f64::from(i);
        for (kind, layer) in [("copper", "top"), ("mechanical", "mech"), ("silk", "silk")] {
            let lines = json!([line([x, 0.0], [x + 0.5, 0.0])]);
            value["graphics"][format!("{kind}-{i:02}")] = path(layer, lines);
        }
    }
    value
}

#[test]
fn drawings_need_their_exact_size() {
    // What is added to a counted element counts once, and so does what is counted early.
    let doc = document(drawings("c", "a layer"));
    let plenty = encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&plenty.bytes).unwrap();
    let count = |kind: &str| elements.iter().filter(|e| e["type"] == kind).count();
    assert_eq!(count("pcb_trace"), 20);
    assert_eq!(count("pcb_note_line"), 20);
    assert!(count("pcb_courtyard_outline") > 20);
    assert!(count("pcb_silkscreen_rect") > 20);
    let size = plenty.bytes.len() as u64;
    let work = Budget::default().max_work_units;
    let exact = encode(&doc, &limits(work, size), false).unwrap();
    assert_eq!(exact.bytes, plenty.bytes);
    assert_output_refused(&doc, &limits(work, size - 1));
}

#[test]
fn long_names_count_on_every_element_of_a_drawing() {
    for (kept, owner, layer) in [
        ("copper", "c".repeat(9000), "l".into()),
        ("mechanical", "c".repeat(9000), "l".into()),
        ("mechanical", "c".into(), "l".repeat(9000)),
        ("yard", "c".repeat(9000), "l".into()),
        ("silk", "c".repeat(9000), "l".into()),
        ("fill", "c".repeat(9000), "l".into()),
    ] {
        let mut value = drawings(&owner, &layer);
        let all = value["graphics"].as_object_mut().unwrap();
        all.retain(|id, _| id.starts_with(kept));
        assert!(!all.is_empty(), "{kept}");
        let doc = document(value);
        encode(&doc, &Budget::default(), false).unwrap();
        let work = Budget::default().max_work_units;
        assert_output_refused(&doc, &limits(work, 150_000));
    }
}
