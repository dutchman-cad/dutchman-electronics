//! Copper with holes that cross: the pieces of the copper are written, with exact areas worked
//! out by hand. The board is `copper-areas.json` from the examples, with one region of 10 by 8.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_tscircuit::encode;
use dutchman_board_model::Document;
use serde_json::{json, Value};

/// A closed contour of straight lines.
fn contour(corners: &[[f64; 2]]) -> Value {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| {
            json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
        })
        .collect()
}

/// A clockwise rectangle from its lower left corner, for a hole.
fn hole(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    contour(&[[x0, y1], [x1, y1], [x1, y0], [x0, y0]])
}

#[track_caller]
fn same(found: f64, want: f64) {
    assert!((found - want).abs() < 1e-9, "{found} is not {want}");
}

/// The pours written for the plate with these holes, and the codes of the notes on them.
fn pours(holes: Value) -> (Vec<Value>, Vec<String>) {
    let mut value: Value =
        serde_json::from_str(include_str!("../../../examples/valid/copper-areas.json")).unwrap();
    let board = &mut value["boards"]["b1"];
    board["zones"] = json!({});
    board["keepouts"] = json!({});
    let plate = contour(&[[30.0, 20.0], [40.0, 20.0], [40.0, 28.0], [30.0, 28.0]]);
    board["copper_regions"]["ell"]["regions"] = json!([{"outer":plate,"holes":holes}]);
    let doc: Document = serde_json::from_value(value).unwrap();
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let pours = elements
        .into_iter()
        .filter(|e| e["type"] == "pcb_copper_pour")
        .collect();
    let notes = encoded
        .notes
        .iter()
        .filter(|n| {
            n.field_paths
                .iter()
                .any(|p| p.contains("copper_regions/ell"))
        })
        .map(|n| n.code.clone())
        .collect();
    (pours, notes)
}

fn area(points: &Value) -> f64 {
    let points: Vec<(f64, f64)> = points
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()))
        .collect();
    let next = points.iter().cycle().skip(1);
    let twice: f64 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    twice.abs() / 2.0
}

#[test]
fn holes_that_cross_are_one_ring() {
    // Two squares of 2 by 2 that share 1 by 1.
    let holes = json!([hole(32.0, 22.0, 34.0, 24.0), hole(33.0, 23.0, 35.0, 25.0)]);
    let (pours, notes) = pours(holes);
    assert_eq!(pours.len(), 1);
    let shape = &pours[0]["brep_shape"];
    same(area(&shape["outer_ring"]["vertices"]), 80.0);
    let inner = shape["inner_rings"].as_array().unwrap();
    assert_eq!(inner.len(), 1);
    same(area(&inner[0]["vertices"]), 7.0);
    assert!(notes.iter().any(|c| c == "target.intent_flattened"));
    assert!(!notes.iter().any(|c| c == "target.feature_dropped"));
}

#[test]
fn a_hole_that_cuts_the_copper_leaves_two_pours() {
    // A bar from below the plate to above it, in two parts. Each starts inside the plate.
    let holes = json!([
        contour(&[[34.0, 22.0], [34.0, 29.0], [36.0, 29.0], [36.0, 22.0]]),
        hole(34.0, 19.0, 36.0, 23.0)
    ]);
    let (pours, _) = pours(holes);
    assert_eq!(pours.len(), 2);
    for pour in &pours {
        assert_eq!(pour["shape"], "polygon");
        same(area(&pour["points"]), 32.0);
    }
    assert_ne!(
        pours[0]["pcb_copper_pour_id"],
        pours[1]["pcb_copper_pour_id"]
    );
}

#[test]
fn a_hole_that_starts_outside_the_copper_is_cut_from_it() {
    // 2 by 2 of the 4 by 2 hole lie on the plate.
    let (pours, _) = pours(json!([hole(38.0, 22.0, 42.0, 24.0)]));
    assert_eq!(pours.len(), 1);
    assert_eq!(pours[0]["shape"], "polygon");
    same(area(&pours[0]["points"]), 76.0);
}

#[test]
fn a_hole_that_touches_the_copper_from_outside_takes_nothing() {
    let diamond = contour(&[[40.0, 24.0], [41.0, 25.0], [42.0, 24.0], [41.0, 23.0]]);
    let (pours, _) = pours(json!([diamond]));
    assert_eq!(pours.len(), 1);
    let points = match pours[0]["shape"].as_str() {
        Some("polygon") => &pours[0]["points"],
        _ => &pours[0]["brep_shape"]["outer_ring"]["vertices"],
    };
    same(area(points), 80.0);
    assert!(pours[0]["brep_shape"]["inner_rings"]
        .as_array()
        .is_none_or(Vec::is_empty));
}

#[test]
fn a_hole_that_is_the_outline_leaves_no_copper() {
    let (pours, notes) = pours(json!([hole(30.0, 20.0, 40.0, 28.0)]));
    assert!(pours.is_empty());
    assert!(notes.iter().any(|c| c == "target.feature_dropped"));
}

#[test]
fn a_curved_hole_over_the_edge_is_cut_from_the_copper() {
    // A circle of radius 1 whose center is on the edge: half of it lies on the plate.
    let circle = json!([{"curve":{"type":"arc","center":{"x":40.0,"y":24.0},"radius":1.0,"start_angle":0.0,"sweep":-360.0}}]);
    let (pours, notes) = pours(json!([circle]));
    assert_eq!(pours.len(), 1);
    let found = area(&pours[0]["points"]);
    let want = 80.0 - std::f64::consts::FRAC_PI_2;
    assert!((found - want).abs() < 0.001, "{found}");
    assert!(notes.iter().any(|c| c == "geometry.approximated"));
}

#[test]
fn a_cut_out_over_the_board_edge_is_written_whole() {
    // A cut-out removes what it covers, so the part past the edge takes nothing away.
    let mut value: Value =
        serde_json::from_str(include_str!("../../../examples/valid/copper-areas.json")).unwrap();
    value["boards"]["b1"]["boundary"][0]["holes"] = json!([hole(48.0, 10.0, 52.0, 14.0)]);
    let doc: Document = serde_json::from_value(value).unwrap();
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let cutout = elements.iter().find(|e| e["type"] == "pcb_cutout").unwrap();
    same(area(&cutout["points"]), 16.0);
}

#[test]
fn large_round_holes_that_cross_by_little_are_one_ring() {
    // Two holes of radius 20 that share a sliver 0.03 wide. It lies at 2.8125 degrees, halfway
    // between two of 64 points around each hole, where 64 chords leave a gap of 0.018.
    let round = |x: f64, y: f64| {
        json!([{"curve":{"type":"arc","center":{"x":x,"y":y},"radius":20.0,
            "start_angle":0.0,"sweep":-360.0}}])
    };
    let (sin, cos) = 2.8125f64.to_radians().sin_cos();
    let mut value: Value =
        serde_json::from_str(include_str!("../../../examples/valid/copper-areas.json")).unwrap();
    let board = &mut value["boards"]["b1"];
    board["zones"] = json!({});
    board["keepouts"] = json!({});
    board["copper_regions"]["ell"]["regions"] = json!([{
        "outer":contour(&[[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]]),
        "holes":[round(30.0, 30.0), round(30.0 + 39.97 * cos, 30.0 + 39.97 * sin)]}]);
    let doc: Document = serde_json::from_value(value).unwrap();
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let pour = elements
        .iter()
        .find(|e| e["type"] == "pcb_copper_pour")
        .unwrap();
    let inner = pour["brep_shape"]["inner_rings"].as_array().unwrap();
    assert_eq!(inner.len(), 1);
    let found = area(&inner[0]["vertices"]);
    let sliver = 4.0 / 3.0 * (20.0f64 * 0.03).sqrt() * 0.03;
    let want = 800.0 * std::f64::consts::PI - sliver;
    assert!((found - want).abs() < 0.01, "{found} is not {want}");
}
