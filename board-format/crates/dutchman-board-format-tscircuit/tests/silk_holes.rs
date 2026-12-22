//! Filled silkscreen areas with holes. They are drawn on the silkscreen of
//! `examples/valid/tscircuit-connectivity.json`, with the numbers written in each test.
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

/// The rectangles written for a drawing `g`, and the messages of its notes.
fn drawn(graphic: &Value) -> (Vec<Value>, Vec<String>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    value["boards"]["b"]["graphics"] = json!({"g": graphic});
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let silk: Vec<Value> = elements
        .into_iter()
        .filter(|e| {
            let kind = e["type"].as_str().unwrap();
            kind.starts_with("pcb_silkscreen_") && kind != "pcb_silkscreen_text"
        })
        .collect();
    let notes = encoded
        .notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == "/boards/b/graphics/g"))
        .map(|n| n.message.clone())
        .collect();
    (silk, notes)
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
    let (elements, notes) = drawn(&ring);
    assert_eq!(notes, [""; 0]);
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
    let (elements, notes) = drawn(&plate);
    assert_eq!(notes, [""; 0]);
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
    let (elements, notes) = drawn(&plate);
    assert_eq!(notes, [""; 0]);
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
    let (elements, notes) = drawn(&ring);
    assert_eq!(notes, [""; 0]);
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
fn diagonal(holes: u32) -> Value {
    let holes: Vec<Value> = (0..holes)
        .map(|i| {
            let at = 0.5 + f64::from(i) * 0.015;
            hole(at, at, at + 0.01, at + 0.01)
        })
        .collect();
    filled(&outer(0.0, 0.0, 10.0, 10.0), &holes)
}

#[test]
fn an_area_past_a_bound_is_left_out_with_a_note() {
    // 300 holes make 901 rectangles.
    let (elements, notes) = drawn(&diagonal(300));
    assert_eq!((elements.len(), notes.len()), (901, 0));
    // 400 holes make 1,201 rectangles, and 500 holes have 2,004 corners.
    for holes in [400, 500] {
        let (elements, notes) = drawn(&diagonal(holes));
        assert_eq!(elements.len(), 0);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("1,024 rectangles"), "{notes:?}");
    }
}

#[test]
fn an_area_that_rectangles_cannot_cover_is_left_out_with_a_note() {
    let plate = outer(0.0, 0.0, 10.0, 10.0);
    let slanted = filled(&plate, &[contour(&[(2.0, 2.0), (2.0, 4.0), (4.0, 2.0)])]);
    let (elements, notes) = drawn(&slanted);
    assert_eq!(elements.len(), 0);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("Rectangles cover"), "{notes:?}");
    // Not even the edge of a stroked one is drawn.
    let mut stroked = filled(&plate, &[hole(2.0, 2.0, 4.0, 4.0)]);
    stroked["stroke"] = json!({"width":0.2});
    let (elements, notes) = drawn(&stroked);
    assert_eq!(elements.len(), 0);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("a stroke"), "{notes:?}");
}
