//! Filled silkscreen areas that no one element draws, with holes or without. They are drawn on the silkscreen of
//! `examples/valid/tscircuit-connectivity.json`, with the numbers written in each test.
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

/// A closed contour of straight edges.
fn contour(corners: &[(f64, f64)]) -> Value {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| {
            json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}})
        })
        .collect()
}

/// An outer contour, counterclockwise.
fn outer(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    contour(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// A hole contour, clockwise.
fn hole(x0: f64, y0: f64, x1: f64, y1: f64) -> Value {
    contour(&[(x0, y0), (x0, y1), (x1, y1), (x1, y0)])
}

fn filled(outer: &Value, holes: &[Value]) -> Value {
    json!({"layer":"silk","filled":true,
        "geometry":{"type":"area","region":{"outer":outer,"holes":holes}}})
}

/// The silkscreen elements and the notes of these drawings.
fn written(graphics: &Value) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    value["boards"]["b"]["graphics"] = graphics.clone();
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let silk = elements
        .into_iter()
        .filter(|e| {
            let kind = e["type"].as_str().unwrap();
            kind.starts_with("pcb_silkscreen_") && kind != "pcb_silkscreen_text"
        })
        .collect();
    (silk, encoded.notes)
}

/// The elements written for a drawing `g`, and the messages of its notes that something is left
/// out.
fn drawn(graphic: &Value) -> (Vec<Value>, Vec<String>) {
    let (silk, notes) = written(&json!({"g": graphic}));
    let lost = notes
        .iter()
        .filter(|n| n.code == "target.feature_dropped")
        .filter(|n| n.field_paths.iter().any(|p| p.contains("/graphics/g")))
        .map(|n| n.message.clone())
        .collect();
    (silk, lost)
}

/// The rectangles of an area that is cut into strips, and how close its note says they are.
fn strips(graphic: &Value) -> (Vec<Value>, f64) {
    let (silk, notes) = written(&json!({"g": graphic}));
    let ours: Vec<&Note> = notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == "/boards/b/graphics/g"))
        .collect();
    assert_eq!(ours.len(), 1, "{ours:?}");
    assert_eq!(ours[0].code, "geometry.approximated");
    let bound = ours[0].error_bound.unwrap();
    assert!(bound > 0.0 && bound <= 0.025, "{bound}");
    for e in &silk {
        assert_eq!(e["type"], "pcb_silkscreen_rect");
        assert_eq!(e["is_filled"], true);
        assert_eq!(e["has_stroke"], false);
    }
    (silk, bound)
}

fn number(e: &Value, key: &str) -> f64 {
    e.get(key).map_or(0.0, |v| v.as_f64().unwrap())
}

fn total_area(rects: &[Value]) -> f64 {
    rects
        .iter()
        .map(|e| number(e, "width") * number(e, "height"))
        .sum()
}

/// The corners of a written rectangle, on the board.
fn corners(e: &Value) -> [(f64, f64); 4] {
    let (sin, cos) = number(e, "ccw_rotation").to_radians().sin_cos();
    let (x, y) = (
        e["center"]["x"].as_f64().unwrap(),
        e["center"]["y"].as_f64().unwrap(),
    );
    let (w, h) = (number(e, "width") / 2.0, number(e, "height") / 2.0);
    [(-w, -h), (w, -h), (w, h), (-w, h)]
        .map(|(a, b)| (x + a * cos - b * sin, y + a * sin + b * cos))
}

/// Each element is a filled rectangle without a stroke, and together they are these, given as
/// center, width, and height.
fn rectangles(elements: &[Value], expected: &[[f64; 4]]) {
    assert_eq!(elements.len(), expected.len(), "{elements:?}");
    for (e, [x, y, width, height]) in elements.iter().zip(expected) {
        assert_eq!(e["type"], "pcb_silkscreen_rect");
        assert_eq!(e["is_filled"], true);
        assert_eq!(e["has_stroke"], false);
        for (found, wanted) in [
            (&e["center"]["x"], x),
            (&e["center"]["y"], y),
            (&e["width"], width),
            (&e["height"], height),
        ] {
            assert!((found.as_f64().unwrap() - wanted).abs() < 0.001, "{e}");
        }
    }
}

#[test]
fn a_ring_is_four_rectangles() {
    let ring = filled(&outer(0.0, 0.0, 10.0, 10.0), &[hole(2.0, 2.0, 8.0, 8.0)]);
    let (elements, lost) = drawn(&ring);
    assert_eq!(lost, [""; 0]);
    rectangles(
        &elements,
        &[
            [5.0, 1.0, 10.0, 2.0],
            [1.0, 5.0, 2.0, 6.0],
            [9.0, 5.0, 2.0, 6.0],
            [5.0, 9.0, 10.0, 2.0],
        ],
    );
    assert!(elements.iter().all(|e| e.get("ccw_rotation").is_none()));
}

#[test]
fn two_holes_leave_the_bar_between_them() {
    let plate = filled(
        &outer(0.0, 0.0, 10.0, 6.0),
        &[hole(2.0, 2.0, 4.0, 4.0), hole(6.0, 2.0, 8.0, 4.0)],
    );
    let (elements, lost) = drawn(&plate);
    assert_eq!(lost, [""; 0]);
    rectangles(
        &elements,
        &[
            [5.0, 1.0, 10.0, 2.0],
            [1.0, 3.0, 2.0, 2.0],
            [5.0, 3.0, 2.0, 2.0],
            [9.0, 3.0, 2.0, 2.0],
            [5.0, 5.0, 10.0, 2.0],
        ],
    );
}

#[test]
fn holes_that_touch_in_a_corner_stay_open() {
    let plate = filled(
        &outer(0.0, 0.0, 10.0, 10.0),
        &[hole(2.0, 2.0, 4.0, 4.0), hole(4.0, 4.0, 6.0, 6.0)],
    );
    let (elements, lost) = drawn(&plate);
    assert_eq!(lost, [""; 0]);
    rectangles(
        &elements,
        &[
            [5.0, 1.0, 10.0, 2.0],
            [1.0, 3.0, 2.0, 2.0],
            [7.0, 3.0, 6.0, 2.0],
            [2.0, 5.0, 4.0, 2.0],
            [8.0, 5.0, 4.0, 2.0],
            [5.0, 8.0, 10.0, 4.0],
        ],
    );
}

#[test]
fn a_turned_ring_is_turned_rectangles() {
    // 6 x 4 mm with a hole of 2 x 2 mm, both at (35, 21) and turned by 30 degrees.
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let place = |x: f64, y: f64| (35.0 + x * cos - y * sin, 21.0 + x * sin + y * cos);
    let at = |corners: [(f64, f64); 4]| contour(&corners.map(|(x, y)| place(x, y)));
    let ring = filled(
        &at([(-3.0, -2.0), (3.0, -2.0), (3.0, 2.0), (-3.0, 2.0)]),
        &[at([(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)])],
    );
    let (elements, lost) = drawn(&ring);
    assert_eq!(lost, [""; 0]);
    // Below, left, right, and above the hole.
    let parts = [
        (0.0, -1.5, 6.0, 1.0),
        (-2.0, 0.0, 2.0, 2.0),
        (2.0, 0.0, 2.0, 2.0),
        (0.0, 1.5, 6.0, 1.0),
    ];
    let expected = parts.map(|(x, y, width, height)| {
        let (x, y) = place(x, y);
        [x, y, width, height]
    });
    rectangles(&elements, &expected);
    for e in &elements {
        assert!((e["ccw_rotation"].as_f64().unwrap() - 30.0).abs() < 0.001);
    }
}

/// A plate of 10 x 10 mm with small holes along its diagonal, each at a height of its own.
fn diagonal(holes: u32, step: f64) -> Value {
    let holes: Vec<Value> = (0..holes)
        .map(|i| {
            let at = 0.5 + f64::from(i) * step;
            hole(at, at, at + step / 2.0, at + step / 2.0)
        })
        .collect();
    filled(&outer(0.0, 0.0, 10.0, 10.0), &holes)
}

#[test]
fn a_triangle_is_strips_along_its_long_edge() {
    let triangle = filled(&contour(&[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)]), &[]);
    let (rects, bound) = strips(&triangle);
    // Along the hypotenuse the triangle is 1.414 mm high, so 29 strips do; level ones would be 41.
    assert_eq!(rects.len(), 29);
    assert!((total_area(&rects) - 2.0).abs() < 0.001);
    for e in &rects {
        assert!((number(e, "ccw_rotation") + 45.0).abs() < 0.001, "{e}");
        for (x, y) in corners(e) {
            let out = (-x).max(-y).max((x + y - 2.0) / 2f64.sqrt());
            assert!(out <= bound + 1e-6, "{e}");
        }
    }
}

#[test]
fn a_ring_of_two_circles_is_strips() {
    let circle = |radius: f64, reversed: bool| json!([{"curve":{"type":"circle","center":{"x":0.0,"y":0.0},"radius":radius},"reversed":reversed}]);
    let ring = filled(&circle(3.0, false), &[circle(2.0, true)]);
    let (rects, bound) = strips(&ring);
    let area = std::f64::consts::PI * 5.0;
    assert!((total_area(&rects) - area).abs() < 0.1);
    for e in &rects {
        for (x, y) in corners(e) {
            let from = x.hypot(y);
            assert!(from >= 2.0 - bound && from <= 3.0 + bound, "{e}");
        }
    }
}

#[test]
fn a_letter_with_a_hole_keeps_its_area() {
    // An A of 4 x 4 mm with a triangle for its hole.
    let letter = contour(&[
        (0.0, 0.0),
        (1.0, 0.0),
        (1.5, 1.0),
        (2.5, 1.0),
        (3.0, 0.0),
        (4.0, 0.0),
        (2.5, 4.0),
        (1.5, 4.0),
    ]);
    let window = contour(&[(1.7, 1.8), (2.0, 3.0), (2.3, 1.8)]);
    let (rects, _) = strips(&filled(&letter, &[window]));
    // The outline has 8.5 mm2 and the hole 0.36 mm2.
    assert!((total_area(&rects) - 8.14).abs() < 0.02);
}

#[test]
fn a_sliver_thinner_than_a_strip_does_not_vanish() {
    let sliver = filled(&contour(&[(0.0, 0.0), (5.0, 0.0), (5.0, 0.01)]), &[]);
    let (rects, bound) = strips(&sliver);
    rectangles(&rects, &[[3.75, 0.005, 2.5, 0.01]]);
    assert!(bound < 0.0051, "{bound}");
}

/// A corner at the height of a strip's middle counts as one edge there, not none, so the strip is
/// not lost. The corner at (1.25, 0.015625) is in the middle of the lower of two strips, in numbers
/// that binary fractions hold exactly.
#[test]
fn a_corner_at_the_middle_of_a_strip_keeps_the_strip() {
    let corners = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.25, 0.015625),
        (1.0, 0.0625),
        (0.0, 0.0625),
    ];
    let (rects, _) = strips(&filled(&contour(&corners), &[]));
    let upper = 1.0 + 0.25 / 3.0;
    rectangles(
        &rects,
        &[
            [0.625, 0.015625, 1.25, 0.03125],
            [upper / 2.0, 0.046875, upper, 0.03125],
        ],
    );
}

#[test]
fn a_stroke_around_strips_is_drawn_along_each_contour() {
    let mut triangle = filled(
        &outer(0.0, 0.0, 10.0, 10.0),
        &[contour(&[(2.0, 2.0), (2.0, 4.0), (4.0, 2.0)])],
    );
    triangle["stroke"] = json!({"width":0.2});
    let (elements, lost) = drawn(&triangle);
    assert_eq!(lost, [""; 0]);
    let strokes = elements
        .iter()
        .filter(|e| e["type"] != "pcb_silkscreen_rect")
        .count();
    assert_eq!(strokes, 7);
    assert!(elements.len() > strokes);
}

#[test]
fn an_area_past_a_bound_is_left_out_with_a_note() {
    // 1,300 holes make 3,901 rectangles.
    let (elements, lost) = drawn(&diagonal(1300, 0.006));
    assert_eq!((elements.len(), lost.len()), (3901, 0));
    // 1,400 holes make 4,201 rectangles, and 2,600 holes have 10,404 corners.
    // The model takes coordinates up to 100,000 mm.
    let tall = filled(&contour(&[(0.0, 0.0), (1e5, 0.0), (0.0, 1e5)]), &[]);
    // A whole disk would be a circle element; a half one needs strips.
    let half = json!([
        {"curve":{"type":"arc","center":{"x":0.0,"y":0.0},"radius":1e5,"start_angle":0.0,"sweep":180.0}},
        {"curve":{"type":"line","start":{"x":-1e5,"y":0.0},"end":{"x":1e5,"y":0.0}}}
    ]);
    for area in [
        diagonal(1400, 0.006),
        diagonal(2600, 0.0035),
        tall,
        filled(&half, &[]),
    ] {
        let (elements, lost) = drawn(&area);
        assert_eq!(elements.len(), 0);
        assert_eq!(lost.len(), 1);
        assert!(lost[0].contains("4,096 rectangles"), "{lost:?}");
    }
}

#[test]
fn the_areas_of_a_board_share_a_bound() {
    // Seven areas of 2,701 rectangles leave room for 1,093.
    let plate = diagonal(900, 0.01);
    let graphics: serde_json::Map<String, Value> =
        (0..8).map(|i| (format!("g{i}"), plate.clone())).collect();
    let (elements, notes) = written(&Value::Object(graphics));
    assert_eq!(elements.len(), 7 * 2701);
    let lost: Vec<&Note> = notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == "/boards/b/graphics/g7"))
        .collect();
    assert_eq!(lost.len(), 1);
    assert!(lost[0].message.contains("20,000"), "{lost:?}");
}

#[test]
fn an_edge_that_is_not_cut_up_is_noted() {
    let line = |a: (f64, f64), b: (f64, f64)| json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}});
    let spline = json!({"curve":{"type":"spline","degree":2,
        "control_points":[{"x":2.0,"y":0.0},{"x":2.0,"y":2.0},{"x":0.0,"y":0.0}],
        "knots":[0.0,0.0,0.0,1.0,1.0,1.0]}});
    let outer = json!([line((0.0, 0.0), (2.0, 0.0)), spline]);
    let (elements, lost) = drawn(&filled(&outer, &[]));
    assert_eq!(elements.len(), 0);
    assert_eq!(lost.len(), 1);
    assert!(lost[0].contains("spline"), "{lost:?}");
}

#[test]
fn an_area_that_takes_too_much_work_does_not_stop_the_board() {
    // A comb with 100 teeth of 100 mm and one slanted edge: each of its 2,000 strips crosses all
    // of the teeth, which takes about ten million units.
    let mut corners = vec![(0.0, 0.5), (0.5, 0.0), (10.0, 0.0)];
    for i in (0..100).rev() {
        let left = 0.1 * f64::from(i) + 0.05;
        if i < 99 {
            corners.push((left + 0.05, 1.0));
        }
        corners.extend([(left + 0.05, 101.0), (left, 101.0), (left, 1.0)]);
    }
    corners.push((0.0, 1.0));
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    value["boards"]["b"]["graphics"] = json!({
        "comb": filled(&contour(&corners), &[]),
        "plate": filled(&outer(0.0, 0.0, 2.0, 1.0), &[]),
    });
    let document = serde_json::from_value(value).unwrap();
    let budget = Budget {
        max_work_units: 4_000_000,
        ..Budget::default()
    };
    let encoded = encode(&document, &budget, false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let rects = elements
        .iter()
        .filter(|e| e["type"] == "pcb_silkscreen_rect")
        .count();
    assert_eq!(rects, 1);
    let lost: Vec<&Note> = encoded
        .notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == "/boards/b/graphics/comb"))
        .collect();
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(lost[0].message.contains("too much of the work"), "{lost:?}");
}
