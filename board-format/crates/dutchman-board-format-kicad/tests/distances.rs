//! The distances from copper to holes and to the edge of the board, in the project file. Every
//! board is made here with a known distance, and the numbers hold within 0.001 mm. What KiCad
//! 10.0.9 compares is in `docs/neutral-format/kicad-writer.md`; its keys are in `k10-net-rules`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note, Severity};
use dutchman_board_format_kicad::{encode_project, encode_with_project};
use dutchman_board_model::Document;
use serde_json::{json, Value};

const HOLE: &str = "min_hole_clearance";
const EDGE: &str = "min_copper_edge_clearance";

fn at(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}

fn line(a: (f64, f64), b: (f64, f64)) -> Value {
    json!({ "curve": { "type": "line", "start": at(a.0, a.1), "end": at(b.0, b.1) } })
}

fn arc(center: (f64, f64), radius: f64, start: f64, sweep: f64) -> Value {
    json!({ "curve": {
        "type": "arc", "center": at(center.0, center.1), "radius": radius,
        "start_angle": start, "sweep": sweep
    } })
}

/// A closed contour through these corners.
fn contour(corners: &[(f64, f64)]) -> Value {
    let next = corners.iter().cycle().skip(1);
    let edges = corners.iter().zip(next).map(|(a, b)| line(*a, *b));
    Value::Array(edges.collect())
}

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Value {
    contour(&[
        (x, y),
        (x + width, y),
        (x + width, y + height),
        (x, y + height),
    ])
}

fn net(id: &str) -> Value {
    match id {
        "" => json!({ "state": "unconnected" }),
        id => json!({ "state": "net", "id": id }),
    }
}

/// A board of 60 mm by 40 mm with two copper layers and the nets A and B.
fn board() -> Value {
    json!({
        "boundary": [{ "outer": rectangle(0.0, 0.0, 60.0, 40.0) }],
        "layers": {
            "top": { "kind": "copper", "side": "top" },
            "bot": { "kind": "copper", "side": "bottom" }
        },
        "stackup": { "strata": [{ "id": "s1", "layer": "top" }, { "id": "s2", "layer": "bot" }] },
        "nets": { "A": { "net_name": "A" }, "B": { "net_name": "B" } }
    })
}

fn document(board: &Value) -> Document {
    serde_json::from_value(json!({
        "format": "name.pcb", "format_version": "1.0", "project": { "id": "p" },
        "boards": { "b": board }
    }))
    .unwrap()
}

/// A track 0.2 mm wide, whose copper reaches 0.1 mm past its middle line.
fn track(name: &str, layer: &str, path: &[Value]) -> Value {
    json!({
        "net": net(name), "layer": layer, "path": path,
        "width": { "type": "fixed", "width": 0.2 }
    })
}

/// A via with a hole of 0.4 mm and copper of 0.6 mm.
fn via(name: &str, x: f64, y: f64) -> Value {
    let ring = json!({ "state": "shape", "shape": { "type": "circle", "diameter": 0.6 } });
    json!({
        "position": at(x, y), "via_type": "through", "net": net(name),
        "span": { "start": "top", "end": "bot" },
        "padstack": { "layers": { "top": ring, "bot": ring } },
        "drills": [{
            "id": format!("bore-{x}-{y}"), "plating": "plated", "span": { "type": "through" },
            "profile": { "type": "round", "diameter": 0.4 }
        }]
    })
}

/// Copper with this outline and these holes in it.
fn region(name: &str, outer: Value, holes: &[Value]) -> Value {
    json!({
        "net": net(name), "layer": "top", "regions": [{ "outer": outer, "holes": holes }]
    })
}

/// The slot of 2 mm by 0.5 mm of a part, turned by 30 degrees, and its copper, if any.
fn slot(copper: Option<Value>) -> Value {
    let plating = if copper.is_some() {
        "plated"
    } else {
        "unplated"
    };
    let layer = copper.unwrap_or(json!({ "state": "no_copper" }));
    json!({ "pads": { "p": {
        "number": "1", "position": at(0.0, 0.0),
        "padstack": { "layers": { "top": layer, "bot": layer } },
        "drills": [{
            "id": "bore", "plating": plating, "span": { "type": "through" },
            "profile": { "type": "slot", "width": 0.5, "length": 2, "rotation": 30 }
        }]
    } } })
}

fn part(side: &str, x: f64, y: f64, pads: Value) -> Value {
    json!({
        "footprint": "f", "designator": "J1", "body_mode": "unknown", "pad_nets": pads,
        "placement": { "position": at(x, y), "rotation": 0, "side": side }
    })
}

fn rules_and_notes(board: &Value) -> (Value, Vec<Note>) {
    let budget = Budget::default();
    let project = encode_project(&document(board), "a.kicad_pro", &budget, false).unwrap();
    let file: Value = serde_json::from_slice(&project.bytes).unwrap();
    (
        file["board"]["design_settings"]["rules"].clone(),
        project.notes,
    )
}

/// The two distances in the project file, from a hole to copper and from copper to the edge.
fn distances(board: &Value) -> (Option<f64>, Option<f64>) {
    let (rules, _) = rules_and_notes(board);
    (rules[HOLE].as_f64(), rules[EDGE].as_f64())
}

fn assert_near(found: Option<f64>, expected: f64) {
    let found = found.unwrap_or_else(|| panic!("no distance, expected {expected}"));
    assert!(
        (found - expected).abs() < 0.001,
        "{found} is not {expected}"
    );
}

/// A via of net A at (10, 10), and a track beside it whose copper is `gap` from the hole.
fn beside_a_hole(gap: f64, name: &str, layer: &str) -> Value {
    let mut value = board();
    let y = 10.0 + 0.2 + gap + 0.1;
    value["vias"]["v"] = via("A", 10.0, 10.0);
    value["routes"]["t"] = track(name, layer, &[line((9.0, y), (11.0, y))]);
    value
}

#[test]
fn copper_near_a_round_hole_gives_the_distance() {
    for layer in ["top", "bot"] {
        for name in ["B", ""] {
            let (hole, edge) = distances(&beside_a_hole(0.22, name, layer));
            assert_near(hole, 0.22);
            assert_eq!(edge, None);
        }
    }
    // Copper of the hole's own net, and two objects without a net.
    assert_eq!(distances(&beside_a_hole(0.22, "A", "top")), (None, None));
    let mut value = beside_a_hole(0.22, "", "top");
    value["vias"]["v"]["net"] = net("");
    assert_eq!(distances(&value), (None, None));
}

#[test]
fn a_round_track_and_a_round_clearing_are_measured_on_their_curves() {
    // The middle of the track is an arc of radius 3, and its lowest point is above the hole.
    let mut value = board();
    value["vias"]["v"] = via("A", 10.0, 10.0);
    let bend = arc((10.0, 10.0 + 0.2 + 0.21 + 0.1 + 3.0), 3.0, 225.0, 90.0);
    value["routes"]["t"] = track("B", "top", &[bend]);
    assert_near(distances(&value).0, 0.21);

    // A pour that leaves a circle of radius 0.38 free around the hole of radius 0.2.
    let mut value = board();
    value["vias"]["v"] = via("A", 10.0, 10.0);
    let free = json!([{
        "curve": { "type": "circle", "center": at(10.0, 10.0), "radius": 0.38 }, "reversed": true
    }]);
    let outer = rectangle(5.0, 5.0, 10.0, 10.0);
    value["copper_regions"]["r"] = region("B", outer, &[free]);
    assert_near(distances(&value).0, 0.18);
}

/// The place `along` the slot from its middle, and `across` it to the left.
fn by_the_slot(along: f64, across: f64) -> (f64, f64) {
    let (s, c) = 30_f64.to_radians().sin_cos();
    (20.0 + along * c - across * s, 20.0 + along * s + across * c)
}

#[test]
fn copper_near_a_slot_is_measured_from_its_side_and_its_end() {
    let copper = json!({ "state": "shape", "rotation": 30, "shape":
        { "type": "oval", "width": 2.2, "height": 0.7 } });
    for side in ["top", "bottom"] {
        for (a, b) in [
            // Along its side, 0.25 + 0.21 + 0.1 from the middle line.
            (by_the_slot(-0.5, 0.56), by_the_slot(0.5, 0.56)),
            // Across its end, 1 + 0.21 + 0.1 from the middle.
            (by_the_slot(1.31, -0.5), by_the_slot(1.31, 0.5)),
        ] {
            let mut value = board();
            value["footprints"]["f"] = slot(Some(copper.clone()));
            value["components"]["c"] = part(side, 20.0, 20.0, json!({ "p": net("A") }));
            // On the bottom side the slot turns the other way, so the whole picture is reflected.
            let place = |(x, y): (f64, f64)| (x, if side == "top" { y } else { 40.0 - y });
            value["routes"]["t"] = track("B", "bot", &[line(place(a), place(b))]);
            let (hole, edge) = distances(&value);
            assert_near(hole, 0.21);
            assert_eq!(edge, None);
        }
    }
}

#[test]
fn an_unplated_slot_is_a_board_edge_too() {
    // KiCad asks for 0.25 mm from the hole and for 0.5 mm from the edge, which is the same slot.
    for (gap, hole) in [(0.2, Some(0.2)), (0.3, None)] {
        let mut value = board();
        value["footprints"]["f"] = slot(None);
        value["components"]["c"] = part("top", 20.0, 20.0, json!({ "p": net("") }));
        let across = 0.25 + gap + 0.1;
        let path = line(by_the_slot(-0.5, across), by_the_slot(0.5, across));
        value["routes"]["t"] = track("B", "top", &[path]);
        let (to_hole, to_edge) = distances(&value);
        assert_eq!(to_hole.is_some(), hole.is_some());
        if let Some(hole) = hole {
            assert_near(to_hole, hole);
        }
        assert_near(to_edge, gap);
    }
}

#[test]
fn copper_near_a_straight_and_a_curved_edge_gives_the_distance() {
    let mut value = board();
    value["routes"]["t"] = track("A", "bot", &[line((10.0, 0.4), (20.0, 0.4))]);
    let (hole, edge) = distances(&value);
    assert_eq!(hole, None);
    assert_near(edge, 0.3);

    // A half disc of radius 20, and a track that ends 0.35 mm inside its round side.
    let mut value = board();
    let round = arc((30.0, 10.0), 20.0, 0.0, 180.0);
    value["boundary"] = json!([{ "outer": [round, line((10.0, 10.0), (50.0, 10.0))] }]);
    let (s, c) = 40_f64.to_radians().sin_cos();
    let end = 20.0 - 0.35 - 0.1;
    let path = line((30.0, 15.0), (30.0 + end * c, 10.0 + end * s));
    value["routes"]["t"] = track("A", "top", &[path]);
    assert_near(distances(&value).1, 0.35);

    // A round cut-out of radius 2, and copper around it with a free circle of radius 2.25.
    let circle = |radius: f64| {
        json!([{
            "curve": { "type": "circle", "center": at(30.0, 20.0), "radius": radius },
            "reversed": true
        }])
    };
    let mut value = board();
    value["boundary"][0]["holes"] = json!([circle(2.0)]);
    let outer = rectangle(20.0, 10.0, 20.0, 20.0);
    value["copper_regions"]["r"] = region("A", outer, &[circle(2.25)]);
    assert_near(distances(&value).1, 0.25);
}

#[test]
fn a_round_board_has_half_circles_and_a_round_cut_out_stays_a_circle() {
    // The track lies 0.35 mm inside a board of radius 15, and far from a cut-out of radius 2.
    let circle = |radius: f64, reversed: bool| {
        json!([{
            "curve": { "type": "circle", "center": at(20.0, 20.0), "radius": radius },
            "reversed": reversed
        }])
    };
    let mut value = board();
    value["boundary"] = json!([{ "outer": circle(15.0, false), "holes": [circle(2.0, true)] }]);
    let end = 15.0 - 0.35 - 0.1;
    value["routes"]["t"] = track("A", "top", &[line((25.0, 20.0), (20.0 + end, 20.0))]);
    let budget = Budget::default();
    let (written, _) =
        encode_with_project(&document(&value), "a.kicad_pro", &budget, false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert_eq!(text.matches("(gr_arc ").count(), 2, "{text}");
    assert_eq!(text.matches("(gr_circle ").count(), 1, "{text}");
    assert_near(distances(&value).1, 0.35);
}

#[test]
fn copper_that_touches_sets_nothing() {
    // The track touches the hole, overlaps it, and lies across its middle.
    for gap in [0.0, -0.1, -0.3] {
        assert_eq!(distances(&beside_a_hole(gap, "B", "top")), (None, None));
    }
    // The hole is in the middle of another net's copper, and near its contour.
    for (x, y, size) in [(5.0, 5.0, 10.0), (9.6, 9.6, 5.0)] {
        let mut value = board();
        value["vias"]["v"] = via("A", 10.0, 10.0);
        value["copper_regions"]["r"] = region("B", rectangle(x, y, size, size), &[]);
        assert_eq!(distances(&value), (None, None), "{x}");
    }
    // The track touches the edge, and crosses it.
    for (from, to) in [((10.0, 0.1), (20.0, 0.1)), ((10.0, -5.0), (10.0, 5.0))] {
        let mut value = board();
        value["routes"]["t"] = track("A", "top", &[line(from, to)]);
        assert_eq!(distances(&value), (None, None), "{from:?}");
    }
    // Another object that is close, but does not touch, still counts.
    let mut value = beside_a_hole(-0.1, "B", "top");
    value["routes"]["u"] = track("B", "bot", &[line((9.0, 10.5), (11.0, 10.5))]);
    assert_near(distances(&value).0, 0.2);
}

#[test]
fn copper_outside_the_board_is_never_excused() {
    let outside = |gap: f64| track("A", "top", &[line((10.0, -gap - 0.1), (20.0, -gap - 0.1))]);
    let inside = track("A", "top", &[line((30.0, 0.4), (40.0, 0.4))]);
    let mut value = board();
    value["routes"]["out"] = outside(0.3);
    assert_eq!(distances(&value).1, None);
    // KiCad would stop reporting the copper outside, 0.35 mm away, with a minimum of 0.3 mm.
    value["routes"]["in"] = inside;
    value["routes"]["out"] = outside(0.35);
    assert_eq!(distances(&value).1, None);
    // It goes on reporting copper outside that is closer than the minimum.
    value["routes"]["out"] = outside(0.2);
    assert_near(distances(&value).1, 0.3);
    // A pour that covers a cut-out is outside too, though its own contour is 0.3 mm away.
    let mut value = board();
    value["boundary"][0]["holes"] = json!([contour(&[
        (20.0, 20.0),
        (20.0, 22.0),
        (22.0, 22.0),
        (22.0, 20.0)
    ])]);
    value["copper_regions"]["r"] = region("A", rectangle(19.7, 19.7, 2.6, 2.6), &[]);
    assert_eq!(distances(&value).1, None);
}

#[test]
fn a_board_above_kicads_limits_gives_the_same_bytes_as_without_the_check() {
    let mut value = beside_a_hole(0.25, "B", "top");
    value["routes"]["u"] = track("B", "top", &[line((10.0, 0.6), (20.0, 0.6))]);
    let budget = Budget::default();
    let project = encode_project(&document(&value), "a.kicad_pro", &budget, false).unwrap();
    assert_eq!(
        String::from_utf8(project.bytes).unwrap(),
        "{\n  \"meta\": {\n    \"filename\": \"a.kicad_pro\",\n    \"version\": 3\n  }\n}\n"
    );
    assert!(!project
        .notes
        .iter()
        .any(|n| n.code == "target.setting_derived"));
}

#[test]
fn each_distance_has_a_note_and_a_key_that_kicad_saved() {
    let mut value = beside_a_hole(0.22, "B", "top");
    value["routes"]["u"] = track("B", "top", &[line((10.0, 0.4), (20.0, 0.4))]);
    let (rules, notes) = rules_and_notes(&value);
    let rules = rules.as_object().unwrap();
    assert_eq!(rules.len(), 2);
    let saved: Value = serde_json::from_str(include_str!("data/k10-net-rules.kicad_pro")).unwrap();
    // Its README.txt: hole clearance 0.26, and copper to board edge 0.52.
    for (key, number) in [(HOLE, 0.26), (EDGE, 0.52)] {
        assert!(rules.contains_key(key));
        assert_near(
            saved["board"]["design_settings"]["rules"][key].as_f64(),
            number,
        );
    }
    let derived: Vec<&Note> = notes
        .iter()
        .filter(|n| n.code == "target.setting_derived")
        .collect();
    assert_eq!(derived.len(), 2);
    for (note, (size, own)) in derived
        .into_iter()
        .zip([("0.22 mm", "0.25 mm"), ("0.3 mm", "0.5 mm")])
    {
        assert_eq!(note.severity, Severity::Info);
        assert_eq!(note.field_paths, ["/boards/b/rules"]);
        for words in [size, own, "measured on the board", "not a rule"] {
            assert!(note.message.contains(words), "{}", note.message);
        }
    }
}

#[test]
fn hundreds_of_vias_in_a_pour_of_20000_corners_stay_within_a_small_budget() {
    // Each of the 800 vias has a clearing of 25 corners, 0.42 mm from its middle or farther.
    let corner = |i: usize| {
        let angle = -(i as f64) * std::f64::consts::TAU / 25.0;
        let radius = 0.42 / (std::f64::consts::PI / 25.0).cos();
        (radius * angle.cos(), radius * angle.sin())
    };
    let mut value = board();
    let mut clearings = Vec::new();
    for i in 0..800 {
        let (x, y) = ((i % 40) as f64 * 1.4 + 2.5, (i / 40) as f64 * 1.8 + 2.5);
        value["vias"][format!("v{i:03}")] = via("A", x, y);
        let corners: Vec<_> = (0..25)
            .map(|i| (x + corner(i).0, y + corner(i).1))
            .collect();
        clearings.push(contour(&corners));
    }
    value["copper_regions"]["r"] = region("B", rectangle(0.4, 0.4, 59.2, 39.2), &clearings);
    // Every via against every corner of the pour would be 16,000,000 units.
    let budget = Budget {
        max_work_units: 3_000_000,
        ..Budget::default()
    };
    let (board, project) =
        encode_with_project(&document(&value), "a.kicad_pro", &budget, false).unwrap();
    assert!(
        String::from_utf8(board.bytes)
            .unwrap()
            .matches("(xy ")
            .count()
            > 20_000
    );
    let file: Value = serde_json::from_slice(&project.bytes).unwrap();
    let rules = &file["board"]["design_settings"]["rules"];
    assert_near(rules[HOLE].as_f64(), 0.22);
    assert_near(rules[EDGE].as_f64(), 0.4);
}
