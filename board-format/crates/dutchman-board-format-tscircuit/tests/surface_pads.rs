//! Surface pads that no plain shape holds: arcs, single corners, several pieces, gaps, and copper
//! that is taken away. And plated holes without copper. Each test changes one pad of
//! `examples/valid/tscircuit-connectivity.json`, whose numbers are in `examples/README.md`: part
//! `c` is at (-12, 0), with surface pad `p` 1 to its right and plated pad `plated` 3 to its right.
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

const PAD: &str = "/boards/b/footprints/fp/pads/p";
const PLATED: &str = "/boards/b/footprints/fp/pads/plated";
const DROPPED: &str = "target.feature_dropped";
const FLATTENED: &str = "target.intent_flattened";
const CHORDS: &str = "geometry.approximated";

fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    change(&mut value["boards"]["b"]);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

/// Pad `p` with this shape on the top.
fn drawn(shape: &Value) -> (Vec<Value>, Vec<Note>) {
    written(|board| {
        let pad = &mut board["footprints"]["fp"]["pads"]["p"];
        pad["padstack"]["layers"]["top"]["shape"] = shape.clone();
    })
}

/// How often a note with this code names this path.
fn count(notes: &[Note], code: &str, path: &str) -> usize {
    let paths = notes.iter().filter(|n| n.code == code);
    paths
        .flat_map(|n| &n.field_paths)
        .filter(|p| *p == path)
        .count()
}

/// The elements of pad `p`, in the order of the file.
fn pads(elements: &[Value]) -> Vec<&Value> {
    let own = |e: &&Value| {
        e["type"] == "pcb_smtpad" && e["pcb_smtpad_id"].as_str().unwrap().contains("/pads/p")
    };
    elements.iter().filter(own).collect()
}

fn ids(pads: &[&Value]) -> Vec<String> {
    let id = |e: &&Value| e["pcb_smtpad_id"].as_str().unwrap().to_string();
    pads.iter().map(id).collect()
}

fn points(element: &Value) -> Vec<(f64, f64)> {
    assert_eq!(element["shape"], "polygon");
    // A polygon has board coordinates and no center.
    assert!(element.get("x").is_none() && element.get("y").is_none());
    let points = element["points"].as_array().unwrap();
    points
        .iter()
        .map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()))
        .collect()
}

fn area(points: &[(f64, f64)]) -> f64 {
    let ends = points.iter().cycle().skip(1);
    let twice: f64 = points
        .iter()
        .zip(ends)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    (twice / 2.0).abs()
}

fn holds(points: &[(f64, f64)], (x, y): (f64, f64)) -> bool {
    let ends = points.iter().cycle().skip(1);
    let crossed = points
        .iter()
        .zip(ends)
        .filter(|(a, b)| (a.1 > y) != (b.1 > y) && x < a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1));
    crossed.count() % 2 == 1
}

fn near(found: f64, expected: f64) {
    assert!((found - expected).abs() < 0.001, "{found} != {expected}");
}

fn has(points: &[(f64, f64)], (x, y): (f64, f64)) -> bool {
    let same = |p: &(f64, f64)| (p.0 - x).abs() < 0.001 && (p.1 - y).abs() < 0.001;
    points.iter().any(same)
}

fn line(a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}})
}

/// A rectangle, counterclockwise, or clockwise for a hole.
fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64, hole: bool) -> Value {
    let mut p = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    if hole {
        p.reverse();
    }
    json!([
        line(p[0], p[1]),
        line(p[1], p[2]),
        line(p[2], p[3]),
        line(p[3], p[0])
    ])
}

fn circle(center: (f64, f64), radius: f64, reversed: bool) -> Value {
    json!([{"curve":{"type":"circle","center":{"x":center.0,"y":center.1},"radius":radius},
        "reversed":reversed}])
}

fn custom(operations: &[Value]) -> Value {
    json!({"type":"custom","operations":operations})
}

fn add(outer: &Value) -> Value {
    json!({"op":"union","region":{"outer":outer}})
}

fn take(outer: &Value) -> Value {
    json!({"op":"difference","region":{"outer":outer}})
}

/// A square of 1 around the middle of the pad, and one of 2 by 1 that begins 1 to its right.
fn two_pieces() -> Value {
    custom(&[
        add(&rectangle(-0.5, -0.5, 0.5, 0.5, false)),
        add(&rectangle(1.5, -0.5, 3.5, 0.5, false)),
    ])
}

#[test]
fn a_pad_with_two_round_corners_is_a_polygon_of_chords() {
    // 4 by 2, with a radius of 0.5 at the top left and the bottom right.
    let shape = json!({"type":"rounded_rectangle","width":4,"height":2,"corner_radius":0.5,
        "corners":["top_left","bottom_right"]});
    // The other two corners are sharp. The bottom side turns them over.
    for (side, sharp) in [
        ("top", [(-9.0, 1.0), (-13.0, -1.0)]),
        ("bottom", [(-9.0, -1.0), (-13.0, 1.0)]),
    ] {
        let (elements, notes) = written(|board| {
            let pad = &mut board["footprints"]["fp"]["pads"]["p"];
            pad["padstack"]["layers"]["top"]["shape"] = shape.clone();
            board["components"]["c"]["placement"]["side"] = json!(side);
        });
        let found = pads(&elements);
        assert_eq!(ids(&found), ["b/c/pads/p"]);
        assert_eq!(found[0]["layer"], side);
        assert_eq!(found[0]["pcb_port_id"], "b/c/pads/p/port");
        let points = points(found[0]);
        // 8 less twice the corner of a square of 0.5 outside its quarter circle.
        near(
            area(&points),
            8.0 - 2.0 * 0.25 * (1.0 - std::f64::consts::FRAC_PI_4),
        );
        for corner in sharp {
            assert!(has(&points, corner), "{side}: {corner:?}");
        }
        // One note for both arcs, and nothing is lost.
        assert_eq!(count(&notes, CHORDS, PAD), 1);
        assert_eq!(count(&notes, DROPPED, PAD), 0);
        assert_eq!(
            count(&notes, FLATTENED, &format!("{PAD}/padstack/layers")),
            0
        );
    }
}

#[test]
fn straight_edges_stay_exact() {
    let chamfered = |chamfer: f64| {
        json!({"type":"chamfered_rectangle","width":4,"height":2,"chamfer":chamfer,
            "corners":["top_right"]})
    };
    let trapezoid = json!({"type":"trapezoid","width":4,"top_width":2,"height":2});
    for (shape, wanted, whole) in [
        (
            chamfered(0.5),
            vec![
                (-13.0, -1.0),
                (-9.0, -1.0),
                (-9.0, 0.5),
                (-9.5, 1.0),
                (-13.0, 1.0),
            ],
            7.875,
        ),
        (
            trapezoid,
            vec![(-13.0, -1.0), (-9.0, -1.0), (-10.0, 1.0), (-12.0, 1.0)],
            6.0,
        ),
    ] {
        let (elements, notes) = drawn(&shape);
        let found = pads(&elements);
        assert_eq!(found.len(), 1);
        let points = points(found[0]);
        assert_eq!(points.len(), wanted.len(), "{points:?}");
        for corner in wanted {
            assert!(has(&points, corner), "{corner:?} in {points:?}");
        }
        near(area(&points), whole);
        assert_eq!(count(&notes, CHORDS, PAD), 0);
        assert_eq!(count(&notes, DROPPED, PAD), 0);
    }
    // Cuts of more than half the shorter side may meet: that is outside the envelope.
    let (elements, notes) = drawn(&chamfered(1.5));
    assert!(pads(&elements).is_empty());
    assert_eq!(count(&notes, DROPPED, PAD), 1);
}

#[test]
fn separate_pieces_share_their_number_port_mask_and_paste() {
    let (elements, notes) = written(|board| {
        board["layers"]["top_mask"] = json!({"kind":"solder_mask","side":"top"});
        board["layers"]["top_paste"] = json!({"kind":"paste","side":"top"});
        let pad = &mut board["footprints"]["fp"]["pads"]["p"];
        pad["rotation"] = json!(90);
        pad["padstack"]["layers"]["top"]["shape"] = two_pieces();
        pad["padstack"]["margins"] =
            json!({"top_mask":{"absolute":0.05},"top_paste":{"absolute":0}});
    });
    let found = pads(&elements);
    assert_eq!(ids(&found), ["b/c/pads/p", "b/c/pads/p/top/1"]);
    // After a quarter turn the second piece lies above the first one.
    for (pad, (x0, y0, x1, y1)) in found
        .iter()
        .zip([(-11.5, -0.5, -10.5, 0.5), (-11.5, 1.5, -10.5, 3.5)])
    {
        let outline = points(pad);
        assert_eq!(outline.len(), 4);
        for corner in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
            assert!(has(&outline, corner), "{corner:?} in {outline:?}");
        }
        assert_eq!(pad["layer"], "top");
        assert_eq!(pad["port_hints"], json!(["1"]));
        assert_eq!(pad["pcb_component_id"], "b/c");
        assert_eq!(pad["pcb_port_id"], "b/c/pads/p/port");
        assert_eq!(pad["is_covered_with_solder_mask"], true);
        near(pad["soldermask_margin"].as_f64().unwrap(), 0.05);
        let paste: Vec<_> = elements
            .iter()
            .filter(|e| {
                e["type"] == "pcb_solder_paste" && e["pcb_smtpad_id"] == pad["pcb_smtpad_id"]
            })
            .collect();
        let [paste] = paste.as_slice() else {
            panic!("{paste:?}")
        };
        assert_eq!(paste["points"], pad["points"]);
        assert_eq!(paste["layer"], "top");
    }
    let ports: Vec<_> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_port" && e["pcb_port_id"] == "b/c/pads/p/port")
        .collect();
    assert_eq!(ports.len(), 1);
    assert_eq!(ports[0]["layers"], json!(["top"]));
    assert_eq!(
        count(&notes, FLATTENED, &format!("{PAD}/padstack/layers")),
        1
    );
    assert_eq!(count(&notes, CHORDS, PAD), 0);
    assert_eq!(count(&notes, DROPPED, PAD), 0);
}

#[test]
fn what_is_lost_of_two_pieces_is_said_once() {
    let (elements, notes) = written(|board| {
        board["layers"]["top_mask"] = json!({"kind":"solder_mask","side":"top"});
        board["layers"]["top_paste"] = json!({"kind":"paste","side":"top"});
        let stack = &mut board["footprints"]["fp"]["pads"]["p"]["padstack"];
        stack["layers"]["top"]["shape"] = two_pieces();
        stack["tenting"] = json!({"top_mask":true});
        // A margin around a shape of two contours is outside what we work out.
        stack["margins"] = json!({"top_mask":{"absolute":0.05},"top_paste":{"absolute":0.1}});
    });
    let found = pads(&elements);
    assert_eq!(found.len(), 2);
    for pad in found {
        assert_eq!(pad["is_covered_with_solder_mask"], true);
        assert!(pad.get("soldermask_margin").is_none());
    }
    assert!(!elements.iter().any(|e| e["type"] == "pcb_solder_paste"));
    assert_eq!(count(&notes, DROPPED, &format!("{PAD}/padstack")), 1);
    assert_eq!(
        count(&notes, DROPPED, &format!("{PAD}/padstack/margins")),
        1
    );
}

#[test]
fn pieces_on_both_faces_share_one_port() {
    let (elements, notes) = written(|board| {
        let layers = &mut board["footprints"]["fp"]["pads"]["p"]["padstack"]["layers"];
        layers["top"]["shape"] = two_pieces();
        layers["bottom"] = json!({"state":"shape","shape":two_pieces()});
    });
    let found = pads(&elements);
    let wanted = [
        ("b/c/pads/p", "top"),
        ("b/c/pads/p/top/1", "top"),
        ("b/c/pads/p/bottom", "bottom"),
        ("b/c/pads/p/bottom/1", "bottom"),
    ];
    assert_eq!(found.len(), wanted.len());
    for (pad, (id, layer)) in found.iter().zip(wanted) {
        assert_eq!(pad["pcb_smtpad_id"], id);
        assert_eq!(pad["layer"], layer);
        assert_eq!(pad["pcb_port_id"], "b/c/pads/p/port");
    }
    let port = elements
        .iter()
        .find(|e| e["type"] == "pcb_port" && e["pcb_port_id"] == "b/c/pads/p/port")
        .unwrap();
    assert_eq!(port["layers"], json!(["top", "bottom"]));
    assert_eq!(
        count(&notes, FLATTENED, &format!("{PAD}/padstack/layers")),
        1
    );
}

#[test]
fn a_gap_is_never_filled() {
    // 4 by 4 with a gap of 2 by 2, and a square of 1 in the middle of the gap.
    let frame = json!({"op":"union","region":{"outer":rectangle(-2.0, -2.0, 2.0, 2.0, false),
        "holes":[rectangle(-1.0, -1.0, 1.0, 1.0, true)]}});
    let island = add(&rectangle(-0.5, -0.5, 0.5, 0.5, false));
    let gap = format!("{PAD}/padstack/layers/top");
    let split = format!("{PAD}/padstack/layers");
    let (elements, notes) = drawn(&custom(std::slice::from_ref(&frame)));
    let found = pads(&elements);
    assert_eq!(found.len(), 1);
    let outline = points(found[0]);
    near(area(&outline), 12.0);
    assert!(!holds(&outline, (-11.1, 0.1)) && holds(&outline, (-9.5, 0.1)));
    assert_eq!(count(&notes, FLATTENED, &gap), 1);
    assert_eq!(count(&notes, FLATTENED, &split), 0);
    assert_eq!(count(&notes, DROPPED, PAD), 0);

    let (elements, notes) = drawn(&custom(&[frame, island]));
    let found = pads(&elements);
    let mut areas: Vec<f64> = found.iter().map(|e| area(&points(e))).collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas.len(), 2);
    near(areas[0], 1.0);
    near(areas[1], 12.0);
    assert_eq!(count(&notes, FLATTENED, &gap), 1);
    assert_eq!(count(&notes, FLATTENED, &split), 1);
}

#[test]
fn two_gaps_side_by_side_stay_two_gaps() {
    // 6 by 4 with two round gaps of radius 0.8 at the same height, and one of 0.4 above them.
    let frame = json!({"op":"union","region":{"outer":rectangle(-3.0, -2.0, 3.0, 2.0, false),
        "holes":[circle((-1.5, -0.5), 0.8, true), circle((1.5, -0.5), 0.8, true),
            circle((0.0, 1.0), 0.4, true)]}});
    let (elements, notes) = drawn(&custom(&[frame]));
    let found = pads(&elements);
    assert_eq!(found.len(), 1);
    let outline = points(found[0]);
    near(area(&outline), 24.0 - 1.44 * std::f64::consts::PI);
    for (x, y) in [(-1.5, -0.5), (1.5, -0.5), (0.0, 1.0)] {
        assert!(!holds(&outline, (x - 11.0, y + 0.01)), "{x} {y}");
    }
    assert!(holds(&outline, (-11.0, -0.49)));
    assert_eq!(count(&notes, CHORDS, PAD), 1);
}

#[test]
fn copper_that_is_taken_away_is_gone() {
    let whole = add(&rectangle(-2.0, -2.0, 2.0, 2.0, false));
    // A bite of 1 by 2 out of the right side.
    let bite = take(&rectangle(1.0, -1.0, 3.0, 1.0, false));
    let (elements, notes) = drawn(&custom(&[whole.clone(), bite.clone()]));
    let found = pads(&elements);
    assert_eq!(found.len(), 1);
    let outline = points(found[0]);
    near(area(&outline), 14.0);
    assert!(!holds(&outline, (-9.5, 0.1)) && holds(&outline, (-10.5, 0.1)));
    for code in [DROPPED, CHORDS] {
        assert_eq!(count(&notes, code, PAD), 0, "{code}");
    }
    // A later step brings half of it back.
    let half = add(&rectangle(1.0, 0.0, 2.0, 1.0, false));
    let (elements, _) = drawn(&custom(&[whole.clone(), bite, half]));
    near(area(&points(pads(&elements)[0])), 15.0);
    // A cut through the middle leaves two pieces.
    let cut = take(&rectangle(-0.5, -3.0, 0.5, 3.0, false));
    let (elements, _) = drawn(&custom(&[whole.clone(), cut]));
    let areas: Vec<f64> = pads(&elements).iter().map(|e| area(&points(e))).collect();
    assert_eq!(areas.len(), 2);
    for found in areas {
        near(found, 6.0);
    }
    // Nothing is left.
    let all = take(&rectangle(-3.0, -3.0, 3.0, 3.0, false));
    let (elements, notes) = drawn(&custom(&[whole, all]));
    assert!(pads(&elements).is_empty());
    assert_eq!(count(&notes, DROPPED, PAD), 1);
}

#[test]
fn a_shape_we_cannot_work_out_keeps_its_note() {
    let square = rectangle(-2.0, -2.0, 2.0, 2.0, false);
    let ruled = json!({"op":"union","region":{"outer":square,"fill_rule":"even_odd"}});
    let curved = add(&json!([
        {"curve":{"type":"quadratic_bezier","p0":{"x":-1,"y":0},"p1":{"x":0,"y":-2},"p2":{"x":1,"y":0}}},
        line((1.0, 0.0), (0.0, 2.0)),
        line((0.0, 2.0), (-1.0, 0.0)),
    ]));
    for operation in [ruled, curved] {
        let (elements, notes) = drawn(&custom(&[operation]));
        assert!(pads(&elements).is_empty());
        assert_eq!(count(&notes, DROPPED, PAD), 1);
        assert_eq!(count(&notes, CHORDS, PAD), 0);
    }
}

#[test]
fn a_plated_hole_without_copper_is_written_with_its_wall() {
    let without = |profile: &Value, layers: &Value| {
        written(|board| {
            let pad = &mut board["footprints"]["fp"]["pads"]["plated"];
            pad["padstack"]["layers"] = layers.clone();
            pad["drills"][0]["profile"] = profile.clone();
        })
    };
    let hole = |elements: &[Value]| {
        let own = |e: &&Value| e["pcb_plated_hole_id"] == "b/c/pads/plated";
        elements.iter().find(own).cloned()
    };
    let none = json!({"state":"no_copper"});
    let both = json!({"top":none,"bottom":none});
    let round = json!({"type":"round","diameter":0.3});
    let layers = format!("{PLATED}/padstack/layers");
    let (elements, notes) = without(&round, &both);
    let found = hole(&elements).unwrap();
    assert_eq!(found["shape"], "circle");
    for (key, expected) in [
        ("x", -9.0),
        ("y", 0.0),
        ("outer_diameter", 0.3),
        ("hole_diameter", 0.3),
    ] {
        near(found[key].as_f64().unwrap(), expected);
    }
    assert_eq!(found["layers"], json!(["top", "bottom"]));
    assert_eq!(found["pcb_port_id"], "b/c/pads/plated/port");
    assert_eq!(found["port_hints"], json!(["2"]));
    assert_eq!(count(&notes, FLATTENED, &layers), 1);
    assert_eq!(count(&notes, DROPPED, PLATED), 0);

    let slot = json!({"type":"slot","width":0.3,"length":1,"rotation":0});
    let (elements, _) = without(&slot, &both);
    let found = hole(&elements).unwrap();
    assert_eq!(found["shape"], "pill");
    for (key, expected) in [
        ("outer_width", 1.0),
        ("outer_height", 0.3),
        ("hole_width", 1.0),
        ("hole_height", 0.3),
    ] {
        near(found[key].as_f64().unwrap(), expected);
    }

    // No element has a square hole. And a pad that says nothing about its copper may have some.
    let square = json!({"type":"square","size":0.5,"rotation":0});
    for (profile, layers) in [(&square, &both), (&round, &json!({"silk":none}))] {
        let (elements, notes) = without(profile, layers);
        assert!(hole(&elements).is_none());
        assert!(count(&notes, DROPPED, PLATED) > 0);
    }
}
