//! Solder paste of surface pads. Each test changes pad `p` of
//! `examples/valid/tscircuit-connectivity.json`, whose numbers are in `examples/README.md`: part
//! `c` is at (-12, 0), with surface pad `p` 1 to its right.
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
const DROPPED: &str = "target.feature_dropped";
const CHORDS: &str = "geometry.approximated";

/// What to write: the copper of pad `p`, the margin of its paste layer, the pad's rotation, the
/// side of its part, and a drawn paste opening.
struct Case {
    shape: Value,
    margin: Value,
    rotation: f64,
    side: &'static str,
    opening: Value,
}

impl Case {
    fn new(shape: Value, margin: f64) -> Case {
        Case {
            shape,
            margin: json!({"absolute": margin}),
            rotation: 0.0,
            side: "top",
            opening: Value::Null,
        }
    }

    /// The paste elements of pad `p`, and all notes.
    fn written(&self) -> (Vec<Value>, Vec<Note>) {
        let mut value: Value = serde_json::from_str(include_str!(
            "../../../examples/valid/tscircuit-connectivity.json"
        ))
        .unwrap();
        let board = &mut value["boards"]["b"];
        board["layers"]["top_paste"] = json!({"kind":"paste","side":"top"});
        board["components"]["c"]["placement"]["side"] = json!(self.side);
        let pad = &mut board["footprints"]["fp"]["pads"]["p"];
        pad["rotation"] = json!(self.rotation);
        pad["padstack"]["layers"]["top"]["shape"] = self.shape.clone();
        if !self.margin.is_null() {
            pad["padstack"]["margins"] = json!({"top_paste": self.margin});
        }
        if !self.opening.is_null() {
            pad["padstack"]["layers"]["top_paste"] = self.opening.clone();
        }
        let document = serde_json::from_value(value).unwrap();
        let encoded = encode(&document, &Budget::default(), false).unwrap();
        let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
        let paste = elements
            .into_iter()
            .filter(|e| e["type"] == "pcb_solder_paste" && e["pcb_smtpad_id"] == "b/c/pads/p")
            .collect();
        (paste, encoded.notes)
    }

    fn one(&self) -> (Value, Vec<Note>) {
        let (mut paste, notes) = self.written();
        assert_eq!(paste.len(), 1, "{paste:?} {notes:?}");
        (paste.remove(0), notes)
    }
}

fn noted(notes: &[Note], code: &str, path: &str) -> bool {
    notes
        .iter()
        .any(|n| n.code == code && n.field_paths.iter().any(|p| p == path))
}

fn lost(notes: &[Note]) -> bool {
    noted(notes, DROPPED, &format!("{PAD}/padstack"))
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

/// The polygon has these corners, in any order, and no others.
fn has_corners(element: &Value, expected: &[(f64, f64)]) {
    assert_eq!(element["shape"], "polygon", "{element}");
    let points = element["points"].as_array().unwrap();
    assert_eq!(points.len(), expected.len(), "{element}");
    for (x, y) in expected {
        let close = |p: &Value| {
            (p["x"].as_f64().unwrap() - x).abs() < 0.001
                && (p["y"].as_f64().unwrap() - y).abs() < 0.001
        };
        assert!(points.iter().any(close), "({x}, {y}) in {element}");
    }
}

fn rounded(radius: f64) -> Value {
    json!({"type":"rounded_rectangle","width":2,"height":1,"corner_radius":radius})
}

fn polygon(points: &[(f64, f64)]) -> Value {
    let points: Vec<Value> = points.iter().map(|(x, y)| json!({"x":x,"y":y})).collect();
    json!({"type":"polygon","points":points})
}

#[test]
fn a_margin_changes_the_size_and_the_radius_of_a_rounded_rectangle() {
    for (margin, width, height, radius) in [
        (0.0, 2.0, 1.0, Some(0.2)),
        (0.1, 2.2, 1.2, Some(0.3)),
        (-0.1, 1.8, 0.8, Some(0.1)),
        (-0.2, 1.6, 0.6, None),
        (-0.3, 1.4, 0.4, None),
    ] {
        let (paste, notes) = Case::new(rounded(0.2), margin).one();
        assert_eq!(paste["shape"], "rotated_rect", "{margin}");
        assert_eq!(paste["pcb_solder_paste_id"], "b/c/pads/p/paste");
        assert_eq!(paste["layer"], "top");
        near(&paste["x"], -11.0);
        near(&paste["y"], 0.0);
        near(&paste["width"], width);
        near(&paste["height"], height);
        match radius {
            Some(radius) => near(&paste["corner_radius"], radius),
            None => assert!(paste.get("corner_radius").is_none(), "{paste}"),
        }
        assert!(!lost(&notes));
    }
    // Nothing is left of it.
    let (paste, notes) = Case::new(rounded(0.2), -0.5).written();
    assert!(paste.is_empty());
    assert!(!lost(&notes));
    // Half the shorter side is a pill.
    let (paste, _) = Case::new(rounded(0.5), 0.1).one();
    assert_eq!(paste["shape"], "rotated_pill");
    near(&paste["radius"], 0.6);
}

#[test]
fn paste_turns_with_its_pad_on_both_sides() {
    for (side, layer, rotation, angle) in [
        ("top", "top", 90.0, 90.0),
        ("top", "top", 30.0, 30.0),
        ("bottom", "bottom", 30.0, -30.0),
    ] {
        let mut case = Case::new(rounded(0.2), 0.1);
        case.side = side;
        case.rotation = rotation;
        let (paste, _) = case.one();
        assert_eq!(paste["layer"], layer);
        near(&paste["ccw_rotation"], angle);
        near(&paste["width"], 2.2);
    }
}

#[test]
fn a_ratio_margin_has_no_stated_length() {
    let mut case = Case::new(rounded(0.2), 0.0);
    case.margin = json!({"ratio": -0.1});
    let (paste, notes) = case.written();
    assert!(paste.is_empty());
    assert!(lost(&notes));
    case.margin = json!({"absolute": 0.1, "ratio": 0});
    near(&case.one().0["width"], 2.2);
}

#[test]
fn only_the_rounded_corners_follow_the_margin() {
    let shape = json!({"type":"rounded_rectangle","width":4,"height":2,"corner_radius":0.5,
        "corners":["top_left","bottom_right"]});
    let (paste, notes) = Case::new(shape, 0.1).one();
    let points = paste["points"].as_array().unwrap();
    // Two corners stay sharp, 2.1 by 1.1 from the middle of the pad.
    for (x, y) in [(-8.9, 1.1), (-13.1, -1.1)] {
        assert!(points.iter().any(|p| {
            (p["x"].as_f64().unwrap() - x).abs() < 0.001
                && (p["y"].as_f64().unwrap() - y).abs() < 0.001
        }));
    }
    // The round ones have the radius 0.6 around (-12.5, 0.5).
    let mut arc = 0;
    for p in points {
        let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
        if x < -12.5 && y > 0.5 {
            assert!(((x + 12.5).hypot(y - 0.5) - 0.6).abs() < 0.001);
            arc += 1;
        }
    }
    assert!(arc > 3);
    assert!(noted(&notes, CHORDS, &format!("{PAD}/padstack")));
    assert!(!lost(&notes));
}

#[test]
fn a_margin_moves_the_edges_of_a_polygon() {
    let square = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    for (margin, half) in [(0.1, 1.1), (-0.1, 0.9)] {
        let (paste, notes) = Case::new(polygon(&square), margin).one();
        has_corners(
            &paste,
            &[
                (-11.0 - half, -half),
                (-11.0 + half, -half),
                (-11.0 + half, half),
                (-11.0 - half, half),
            ],
        );
        assert!(!lost(&notes));
    }
    let (paste, notes) = Case::new(polygon(&square), -1.0).written();
    assert!(paste.is_empty());
    assert!(!lost(&notes));
    // A short cut at one corner is gone when the pad shrinks by 0.2.
    let cut = [
        (-1.0, -1.0),
        (1.0, -1.0),
        (1.0, 0.95),
        (0.95, 1.0),
        (-1.0, 1.0),
    ];
    let (paste, _) = Case::new(polygon(&cut), -0.2).one();
    has_corners(
        &paste,
        &[(-11.8, -0.8), (-10.2, -0.8), (-10.2, 0.8), (-11.8, 0.8)],
    );
}

#[test]
fn a_polygon_with_an_inner_corner_is_exact_or_noted() {
    let angle = [
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ];
    let (paste, _) = Case::new(polygon(&angle), 0.1).one();
    has_corners(
        &paste,
        &[
            (-11.1, -0.1),
            (-8.9, -0.1),
            (-8.9, 1.1),
            (-9.9, 1.1),
            (-9.9, 2.1),
            (-11.1, 2.1),
        ],
    );
    // Each arm is 1 wide, so 0.6 off each side does not keep the edges.
    let (paste, notes) = Case::new(polygon(&angle), -0.6).written();
    assert!(paste.is_empty());
    assert!(lost(&notes));
}

#[test]
fn an_opening_of_its_own_shape_is_the_paste() {
    for (side, y) in [("top", 0.1), ("bottom", -0.1)] {
        let mut case = Case::new(rounded(0.2), 0.0);
        case.margin = Value::Null;
        case.side = side;
        case.opening = json!({"state":"shape","shape":{"type":"circle","diameter":0.5},
            "offset":{"x":0.2,"y":0.1}});
        let (paste, notes) = case.one();
        assert_eq!(paste["shape"], "circle");
        near(&paste["radius"], 0.25);
        near(&paste["x"], -10.8);
        near(&paste["y"], y);
        assert!(!lost(&notes));
    }
}

/// The paste elements and notes of pad `plated`, a plated pad with a 0.3 mm hole and 0.6 mm round
/// copper on both sides, with these paste margins, on a part on this side.
fn pin_in_paste(margins: Value, side: &str) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b"];
    board["layers"]["top_paste"] = json!({"kind":"paste","side":"top"});
    board["layers"]["bottom_paste"] = json!({"kind":"paste","side":"bottom"});
    board["layers"]["inner_paste"] = json!({"kind":"paste","side":"internal"});
    board["components"]["c"]["placement"]["side"] = json!(side);
    board["footprints"]["fp"]["pads"]["plated"]["padstack"]["margins"] = margins;
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let paste = elements
        .into_iter()
        .filter(|e| e["type"] == "pcb_solder_paste")
        .filter(|e| e["pcb_smtpad_id"].is_null())
        .collect();
    (paste, encoded.notes)
}

#[test]
fn a_pad_with_a_hole_gets_paste_on_each_side_that_states_it() {
    let (paste, notes) = pin_in_paste(json!({"top_paste": {"absolute": -0.05}}), "top");
    assert_eq!(paste.len(), 1, "{paste:?} {notes:?}");
    assert_eq!(paste[0]["pcb_solder_paste_id"], "b/c/pads/plated/paste/top");
    assert_eq!(paste[0]["pcb_component_id"], "b/c");
    assert_eq!(paste[0]["layer"], "top");
    assert_eq!(paste[0]["shape"], "circle");
    near(&paste[0]["radius"], 0.25);
    near(&paste[0]["x"], -9.0);
    near(&paste[0]["y"], 0.0);
    let margin = "/boards/b/footprints/fp/pads/plated/padstack/margins/top_paste";
    assert!(!noted(&notes, DROPPED, margin), "{notes:?}");

    let both = json!({"top_paste": {"absolute": 0.0}, "bottom_paste": {"absolute": 0.1}});
    let (paste, _) = pin_in_paste(both, "bottom");
    let sides: Vec<_> = paste
        .iter()
        .map(|e| (e["layer"].as_str(), e["radius"].as_f64()))
        .collect();
    assert_eq!(sides.len(), 2, "{paste:?}");
    // The part is on the bottom, so its own top is the bottom of the board.
    assert_eq!(sides[0].0, Some("bottom"));
    assert_eq!(sides[1].0, Some("top"));
    near(&paste[0]["radius"], 0.3);
    near(&paste[1]["radius"], 0.4);

    let (paste, _) = pin_in_paste(json!({}), "top");
    assert!(paste.is_empty(), "{paste:?}");
}

#[test]
fn a_margin_on_paste_of_neither_side_of_a_pad_with_a_hole_is_noted() {
    let margins = json!({"inner_paste": {"absolute": -0.05}});
    let (paste, notes) = pin_in_paste(margins, "top");
    assert!(paste.is_empty(), "{paste:?}");
    let margin = "/boards/b/footprints/fp/pads/plated/padstack/margins/inner_paste";
    assert!(noted(&notes, DROPPED, margin), "{notes:?}");
}

#[test]
fn a_drawing_on_a_paste_layer_is_written_as_solder_paste() {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b"];
    board["layers"]["top_paste"] = json!({"kind":"paste","side":"top"});
    let line = |from: (f64, f64), to: (f64, f64)| json!({"curve":{"type":"line","start":{"x":from.0,"y":from.1},"end":{"x":to.0,"y":to.1}}});
    let area = [
        line((1.0, 1.0), (3.0, 1.0)),
        line((3.0, 1.0), (3.0, 2.0)),
        line((3.0, 2.0), (1.0, 2.0)),
        line((1.0, 2.0), (1.0, 1.0)),
    ];
    board["graphics"]["a"] = json!({"layer":"top_paste","filled":true,
        "geometry":{"type":"area","region":{"outer":area}}});
    board["graphics"]["l"] = json!({"layer":"top_paste","stroke":{"width":0.2},
        "geometry":{"type":"path","path":[line((0.0, 0.0), (0.0, 2.0))]}});
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let paste = |id: &str| {
        elements
            .iter()
            .find(|e| e["pcb_solder_paste_id"] == format!("/boards/b/graphics/{id}"))
            .unwrap()
    };
    let rect = paste("a");
    assert_eq!(rect["shape"], "rect");
    assert_eq!(rect["layer"], "top");
    for (key, want) in [("x", 2.0), ("y", 1.5), ("width", 2.0), ("height", 1.0)] {
        assert_eq!(rect[key].as_f64(), Some(want), "{key}");
    }
    let pill = paste("l");
    assert_eq!(pill["shape"], "rotated_pill");
    for (key, want) in [
        ("x", 0.0),
        ("y", 1.0),
        ("width", 2.2),
        ("height", 0.2),
        ("radius", 0.1),
        ("ccw_rotation", 90.0),
    ] {
        let got = pill[key].as_f64().unwrap();
        assert!((got - want).abs() < 1e-9, "{key}: {got}");
    }
}

#[test]
fn every_paste_layer_of_a_side_gives_its_paste() {
    // Pad `p` with these two paste layers over its top, and these margins.
    let written = |a: Value, b: Value, margins: Value| {
        let mut value: Value = serde_json::from_str(include_str!(
            "../../../examples/valid/tscircuit-connectivity.json"
        ))
        .unwrap();
        let board = &mut value["boards"]["b"];
        let stack = &mut board["footprints"]["fp"]["pads"]["p"]["padstack"];
        for (id, drawn) in [("paste_a", a), ("paste_b", b)] {
            if !drawn.is_null() {
                stack["layers"][id] = drawn;
            }
        }
        stack["margins"] = margins;
        for id in ["paste_a", "paste_b"] {
            board["layers"][id] = json!({"kind":"paste","side":"top"});
        }
        let document = serde_json::from_value(value).unwrap();
        let encoded = encode(&document, &Budget::default(), false).unwrap();
        let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
        let paste: Vec<Value> = elements
            .into_iter()
            .filter(|e| e["type"] == "pcb_solder_paste" && e["pcb_smtpad_id"] == "b/c/pads/p")
            .collect();
        assert!(!lost(&encoded.notes), "{:?}", encoded.notes);
        paste
    };
    let dot = |x: f64| {
        json!({"state":"shape","shape":{"type":"circle","diameter":0.3},
            "offset":{"x":x,"y":0}})
    };
    // Two openings, 0.3 to each side of the pad's center.
    let paste = written(dot(-0.3), dot(0.3), json!({}));
    assert_eq!(paste.len(), 2, "{paste:?}");
    near(&paste[0]["x"], -11.3);
    near(&paste[1]["x"], -10.7);
    assert_eq!(paste[0]["pcb_solder_paste_id"], "b/c/pads/p/paste");
    assert_eq!(paste[1]["pcb_solder_paste_id"], "b/c/pads/p/paste/1");
    // The same opening twice is one paste.
    assert_eq!(written(dot(0.3), dot(0.3), json!({})).len(), 1);
    // A layer without paste says nothing about the other one.
    let paste = written(json!({"state":"no_copper"}), dot(0.3), json!({}));
    assert_eq!(paste.len(), 1, "{paste:?}");
    near(&paste[0]["x"], -10.7);
    // An opening on one layer, and a margin around the copper, 1 by 0.8, on the other.
    let paste = written(
        dot(0.3),
        Value::Null,
        json!({"paste_b": {"absolute": -0.1}}),
    );
    assert_eq!(paste.len(), 2, "{paste:?}");
    near(&paste[1]["width"], 0.8);
    near(&paste[1]["height"], 0.6);
}
