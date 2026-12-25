//! A plated pad keeps its hole when no element holds its copper as it is. The board is the one of
//! `support/areas_board.rs`: pad `all` is on GND at (-24, 16), 2 across on all six layers, with a
//! plated hole of 1. Pad `embedded` is on SIG at (-22, 16), 1 by 0.5, on the inner layer `z`.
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

#[path = "support/areas_board.rs"]
mod areas_board;
use areas_board::{arc, circle, document, line, rectangle, value};

const PAD: &str = "/boards/b/footprints/fp/pads/all";
/// The ID of its hole, which belongs to one part.
const HOLE: &str = "/boards/b/components/c/pads/all/drills/0";
const LAYERS: [&str; 6] = ["bottom", "top", "w", "x", "y", "z"];

fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut v = value();
    change(&mut v["boards"]["b"]);
    let encoded = encode(&document(v), &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn plated(elements: &[Value]) -> Option<&Value> {
    elements
        .iter()
        .find(|e| e["type"] == "pcb_plated_hole" && e["pcb_plated_hole_id"] == "b/c/pads/all")
}

/// The notes with this code at or below the pad: the rest of the path, and the message.
fn noted<'a>(notes: &'a [Note], code: &str) -> Vec<(&'a str, &'a str)> {
    let mut found: Vec<_> = notes
        .iter()
        .filter(|n| n.code == code)
        .flat_map(|n| {
            n.field_paths
                .iter()
                .map(|p| (p.as_str(), n.message.as_str()))
        })
        .filter_map(|(p, message)| Some((p.strip_prefix(PAD)?, message)))
        .collect();
    found.sort_unstable();
    found
}

/// The layers with a note of their own. No other part of the pad may have one.
fn differing(notes: &[Note]) -> Vec<&str> {
    noted(notes, "target.feature_dropped")
        .into_iter()
        .map(|(path, _)| path.strip_prefix("/padstack/layers/").unwrap_or(path))
        .collect()
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

fn pad(board: &mut Value) -> &mut Value {
    &mut board["footprints"]["fp"]["pads"]["all"]
}

/// Gives the pad this shape on these layers.
fn draw(board: &mut Value, layers: &[&str], shape: &Value) {
    for layer in layers {
        pad(board)["padstack"]["layers"][*layer]["shape"] = shape.clone();
    }
}

fn rectangular(width: f64, height: f64) -> Value {
    json!({"type":"rectangle","width":width,"height":height})
}

/// Contours drawn over each other.
fn custom(contours: &[Value]) -> Value {
    let operations: Vec<Value> = contours
        .iter()
        .map(|outer| json!({"op":"union","region":{"outer":outer}}))
        .collect();
    json!({"type":"custom","operations":operations})
}

/// The corners of a polygon pad on the board, around the middle of its hole.
fn outline(element: &Value) -> Vec<(f64, f64)> {
    let turn = element["ccw_rotation"].as_f64().unwrap().to_radians();
    let (sin, cos) = turn.sin_cos();
    let corners = element["pad_outline"].as_array().unwrap();
    corners
        .iter()
        .map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()))
        .map(|(x, y)| (x * cos - y * sin, x * sin + y * cos))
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

/// The slot of a polygon pad: its length, its width, and its turn on the board.
fn slot_of(element: &Value) -> (f64, f64, f64) {
    let (w, h) = (
        element["hole_width"].as_f64().unwrap(),
        element["hole_height"].as_f64().unwrap(),
    );
    let turn = element["ccw_rotation"].as_f64().unwrap();
    if w >= h {
        (w, h, turn.rem_euclid(180.0))
    } else {
        (h, w, (turn + 90.0).rem_euclid(180.0))
    }
}

/// The surface pads over the plated hole of pad `all`, each with its layer.
fn over(elements: &[Value]) -> Vec<(&str, &Value)> {
    let mut found: Vec<_> = elements
        .iter()
        .filter(|e| {
            e["type"] == "pcb_smtpad"
                && e["pcb_smtpad_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("b/c/pads/all/"))
        })
        .map(|e| (e["layer"].as_str().unwrap(), e))
        .collect();
    found.sort_by_key(|(layer, _)| *layer);
    found
}

/// The disk of 2 lies inside the rectangle of 2.6 by 2, so it is the plated hole and each layer
/// with the rectangle gets that as a surface pad: the copper of the file is that of the source.
#[test]
fn a_layer_with_more_copper_gets_a_surface_pad_over_the_hole() {
    let shape = rectangular(2.6, 2.0);
    // The stack is top, z, y, x, w, bottom: `w` is inner4 and `x` is inner3.
    for (drawn, layers) in [
        (["top", "bottom"].as_slice(), ["bottom", "top"].as_slice()),
        (
            ["top", "bottom", "w", "x"].as_slice(),
            ["bottom", "inner3", "inner4", "top"].as_slice(),
        ),
    ] {
        let (elements, notes) = written(|board| draw(board, drawn, &shape));
        let element = plated(&elements).unwrap();
        assert_eq!(element["shape"], "circle");
        near(&element["outer_diameter"], 2.0);
        near(&element["hole_diameter"], 1.0);
        assert!(differing(&notes).is_empty(), "{notes:?}");
        let pads = over(&elements);
        let on: Vec<&str> = pads.iter().map(|(layer, _)| *layer).collect();
        assert_eq!(on, layers);
        for (_, pad) in &pads {
            assert_eq!(pad["shape"], "rotated_rect");
            near(&pad["width"], 2.6);
            near(&pad["height"], 2.0);
            near(&pad["x"], -24.0);
            near(&pad["y"], 16.0);
            assert_eq!(pad["port_hints"], element["port_hints"]);
            assert_eq!(pad["pcb_port_id"], element["pcb_port_id"]);
            assert_eq!(pad["pcb_component_id"], element["pcb_component_id"]);
        }
        let flattened = noted(&notes, "target.intent_flattened");
        assert!(flattened
            .iter()
            .any(|(path, _)| *path == "/padstack/layers"));
        let ports = elements
            .iter()
            .filter(|e| e["type"] == "pcb_port" && e["pcb_port_id"] == element["pcb_port_id"]);
        assert_eq!(ports.count(), 1);
    }
}

#[test]
fn of_two_equal_groups_the_one_inside_the_other_is_the_hole() {
    // The square of 1.5 has corners past the disk of 2, and neither holds the other.
    let (elements, notes) =
        written(|board| draw(board, &["top", "w", "x"], &rectangular(1.5, 1.5)));
    let element = plated(&elements).unwrap();
    assert_eq!(element["shape"], "circular_hole_with_rect_pad");
    near(&element["rect_pad_width"], 1.5);
    assert_eq!(differing(&notes), ["bottom", "y", "z"]);
    assert!(over(&elements).is_empty());

    // The square of 1.4 lies inside the disk, so the disk goes over it.
    let (elements, notes) =
        written(|board| draw(board, &["top", "w", "x"], &rectangular(1.4, 1.4)));
    let element = plated(&elements).unwrap();
    near(&element["rect_pad_width"], 1.4);
    assert!(differing(&notes).is_empty(), "{notes:?}");
    let pads = over(&elements);
    assert_eq!(pads.len(), 3);
    for (_, pad) in pads {
        assert_eq!(pad["shape"], "circle");
        near(&pad["radius"], 1.0);
    }
}

/// Copper of another net near the pad, 1.8 from its middle, on the layer `z`.
fn obstacles() -> Vec<(&'static str, Value)> {
    let sig = json!({"state":"net","id":"s"});
    let disk = json!({"state":"shape","shape":{"type":"circle","diameter":0.4}});
    let around = json!([{"outer": rectangle(-28.0, 12.0, -20.0, 20.0, false),
        "holes": [rectangle(-25.2, 14.8, -22.2, 17.2, true)]}]);
    let covering = json!([{"outer": rectangle(-28.0, 12.0, -20.0, 20.0, false)}]);
    vec![
        (
            "vias",
            json!({"net":sig,"position":{"x":-22.0,"y":16},"via_type":"through",
                "padstack":{"layers":{"top":{"state":"no_copper"},"z":disk}},
                "drills":[{"id":"n","profile":{"type":"round","diameter":0.2},"plating":"plated",
                    "span":{"type":"through"}}]}),
        ),
        (
            "routes",
            json!({"net":sig,"layer":"z","width":{"type":"fixed","width":0.4},
                "path":[line((-22.0, 10.0), (-22.0, 20.0))]}),
        ),
        (
            "copper_regions",
            json!({"net":sig,"layer":"z","regions":around}),
        ),
        (
            "copper_regions",
            json!({"net":sig,"layer":"z","regions":covering}),
        ),
        (
            "zones",
            json!({"net":sig,"layers":["z"],
                "boundary":[{"outer":rectangle(-28.0, 12.0, -20.0, 20.0, false)}],
                "fill":{"validity":"current","regions":{"z":around}}}),
        ),
    ]
}

#[test]
fn larger_copper_is_not_written_where_it_reaches_another_net() {
    // 4 by 1.5 on five layers ends at x -22. On `z` that is on the pad of SIG.
    let wide = |board: &mut Value| draw(board, &LAYERS[..5], &rectangular(4.0, 1.5));
    let same_net = |board: &mut Value| {
        board["components"]["c"]["pad_nets"]["embedded"] = json!({"state":"net","id":"g"});
    };
    let (elements, notes) = written(wide);
    let element = plated(&elements).unwrap();
    assert_eq!(element["shape"], "circle");
    near(&element["outer_diameter"], 2.0);
    assert_eq!(differing(&notes), LAYERS[..5]);
    // Each note says what differs.
    for (_, message) in noted(&notes, "target.feature_dropped") {
        let what = "The source has a rectangle of 4 by 1.5 mm on this layer, and the file has a \
                    circle 2 mm across";
        assert!(message.ends_with(what), "{message}");
    }

    // Copper of the same net may touch it.
    let (elements, notes) = written(|board| {
        wide(board);
        same_net(board);
    });
    let element = plated(&elements).unwrap();
    assert_eq!(element["shape"], "circular_hole_with_rect_pad");
    near(&element["rect_pad_width"], 4.0);
    assert_eq!(differing(&notes), ["z"]);

    // Any other copper of another net counts too.
    for (i, (kind, copper)) in obstacles().into_iter().enumerate() {
        let (elements, notes) = written(|board| {
            wide(board);
            same_net(board);
            board[kind]["near"] = copper.clone();
        });
        let element = plated(&elements).unwrap();
        assert_eq!(element["shape"], "circle", "{i} {kind}");
        assert_eq!(differing(&notes), LAYERS[..5], "{i} {kind}");
    }
}

#[test]
fn a_hole_whose_copper_fits_nowhere_keeps_its_wall() {
    // `z` has 1.5 by 7, which would reach a track on `bottom`. The other layers have 4 by 1.5,
    // which would reach the pad on `z`.
    let (elements, notes) = written(|board| {
        draw(board, &LAYERS[..5], &rectangular(4.0, 1.5));
        draw(board, &["z"], &rectangular(1.5, 7.0));
        board["routes"]["near"] = json!({"net":{"state":"net","id":"s"},"layer":"bottom",
            "width":{"type":"fixed","width":0.2},"path":[line((-28.0, 19.0), (-20.0, 19.0))]});
    });
    let element = plated(&elements).unwrap();
    assert_eq!(element["shape"], "circle");
    near(&element["outer_diameter"], 1.0);
    near(&element["hole_diameter"], 1.0);
    assert_eq!(differing(&notes), LAYERS);
    for (_, message) in noted(&notes, "target.feature_dropped") {
        assert!(message.contains("its wall only"), "{message}");
    }
}

#[test]
fn a_round_hole_keeps_an_oval_pad() {
    // On the bottom, the turn of 30 degrees runs the other way.
    for (side, turn) in [("top", 30.0), ("bottom", -30.0)] {
        let (elements, notes) = written(|board| {
            draw(
                board,
                &LAYERS,
                &json!({"type":"oval","width":2.4,"height":1.6}),
            );
            pad(board)["rotation"] = json!(30);
            board["components"]["c"]["placement"]["side"] = json!(side);
        });
        let element = plated(&elements).unwrap();
        assert_eq!(element["shape"], "circular_hole_with_rect_pad");
        for (key, expected) in [
            ("rect_pad_width", 2.4),
            ("rect_pad_height", 1.6),
            ("rect_border_radius", 0.8),
            ("rect_ccw_rotation", turn),
            ("hole_diameter", 1.0),
            ("x", -24.0),
        ] {
            near(&element[key], expected);
        }
        if side == "top" {
            assert!(differing(&notes).is_empty(), "{notes:?}");
        }
    }
}

#[test]
fn a_drawn_pad_keeps_the_turn_of_its_slot() {
    // From (-1, -0.8) to (2, 0.8) around a slot of 1.4 by 0.5.
    let shape = custom(&[rectangle(-1.0, -0.8, 2.0, 0.8, false)]);
    for (side, own, turn, kind) in [
        ("top", 0.0, 0.0, "pill"),
        ("top", 90.0, 90.0, "pill"),
        ("top", 30.0, 30.0, "rotated_pill"),
        ("bottom", 30.0, 150.0, "rotated_pill"),
    ] {
        let (elements, _) = written(|board| {
            draw(board, &LAYERS, &shape);
            pad(board)["drills"][0]["profile"] =
                json!({"type":"slot","width":0.5,"length":1.4,"rotation":own});
            board["components"]["c"]["placement"]["side"] = json!(side);
        });
        let element = plated(&elements).unwrap();
        assert_eq!(element["shape"], "hole_with_polygon_pad", "{side} {own}");
        assert_eq!(element["hole_shape"], kind, "{side} {own}");
        let (length, width, angle) = slot_of(element);
        assert!((length - 1.4).abs() < 0.001 && (width - 0.5).abs() < 0.001);
        assert!((angle - turn).abs() < 0.001, "{side} {own}: {angle}");
        // The copper stays where it is, whatever the turn of the slot. A part on the bottom is
        // turned over its X axis, and this outline looks the same then.
        let points = outline(element);
        assert_eq!(points.len(), 4);
        for (x, y) in &points {
            let right = (x - 2.0).abs() < 0.001 || (x + 1.0).abs() < 0.001;
            assert!(
                right && (y.abs() - 0.8).abs() < 0.001,
                "{side} {own}: {x} {y}"
            );
        }
        assert!((area(&points) - 4.8).abs() < 0.001);
    }
}

#[test]
fn contours_that_overlap_become_one_outline() {
    // A disk of radius 0.8 and a square from its middle to (2, 2): pi 0.64 + 4 - pi 0.16.
    let shape = custom(&[
        circle((0.0, 0.0), 0.8, false),
        rectangle(0.0, 0.0, 2.0, 2.0, false),
    ]);
    let (elements, notes) = written(|board| draw(board, &LAYERS, &shape));
    let element = plated(&elements).unwrap();
    assert_eq!(element["shape"], "hole_with_polygon_pad");
    near(&element["hole_diameter"], 1.0);
    let exact = 4.0 + 0.48 * std::f64::consts::PI;
    let found = area(&outline(element));
    assert!((found - exact).abs() < 0.001, "{found} != {exact}");
    // Only the chords are worth a note.
    assert!(differing(&notes).is_empty(), "{notes:?}");
    assert_eq!(noted(&notes, "geometry.approximated").len(), 1);
}

#[test]
fn a_gap_in_the_copper_is_filled_and_noted() {
    // A ring from radius 0.6 to 1, drawn as two halves around the hole.
    let half = |start: f64| {
        let side = if start == 0.0 { 1.0 } else { -1.0 };
        json!([
            arc((0.0, 0.0), 1.0, start, 180.0),
            line((-side, 0.0), (-0.6 * side, 0.0)),
            arc((0.0, 0.0), 0.6, start + 180.0, -180.0),
            line((0.6 * side, 0.0), (side, 0.0)),
        ])
    };
    let shape = custom(&[half(0.0), half(180.0)]);
    let (elements, notes) = written(|board| draw(board, &LAYERS, &shape));
    let found = area(&outline(plated(&elements).unwrap()));
    assert!((found - std::f64::consts::PI).abs() < 0.001, "{found}");
    assert_eq!(differing(&notes), LAYERS);
    for (_, message) in noted(&notes, "target.feature_dropped") {
        assert!(message.contains("gaps filled"), "{message}");
    }
}

#[test]
fn only_the_copper_around_the_hole_is_written() {
    // A disk of radius 0.7 around the hole, and a separate square on its right.
    let shape = custom(&[
        circle((0.0, 0.0), 0.7, false),
        rectangle(0.9, -0.2, 1.3, 0.2, false),
    ]);
    let (elements, notes) = written(|board| draw(board, &LAYERS, &shape));
    let found = area(&outline(plated(&elements).unwrap()));
    assert!(
        (found - 0.49 * std::f64::consts::PI).abs() < 0.001,
        "{found}"
    );
    assert_eq!(differing(&notes), LAYERS);
}

#[test]
fn a_square_hole_keeps_its_note_and_never_becomes_a_round_one() {
    let (elements, notes) = written(|board| {
        pad(board)["drills"][0]["profile"] = json!({"type":"square","size":0.7,"rotation":0});
    });
    assert!(plated(&elements).is_none());
    let at_pad = |e: &&Value| e["pcb_component_id"] == "b/c" && e["type"] == "pcb_hole";
    // The part has one other hole, a bare slot.
    assert_eq!(elements.iter().filter(at_pad).count(), 1);
    assert_eq!(differing(&notes), [""]);
}

#[test]
fn a_hole_stated_to_have_no_number_loses_none() {
    let (_, notes) = written(|board| {
        draw(
            board,
            &LAYERS,
            &json!({"type":"oval","width":2.2,"height":0.8}),
        );
        pad(board)["drills"][0]["profile"] =
            json!({"type":"slot","width":0.8,"length":2.2,"rotation":0});
        pad(board)["drills"][0]["plating"] = json!("unplated");
        pad(board)["number"] = json!("");
    });
    let lost = noted(&notes, "target.feature_dropped");
    assert!(lost.iter().all(|(path, _)| *path != "/number"), "{lost:?}");
}

#[test]
fn an_unplated_slot_is_a_hole_with_or_without_copper_around_it() {
    for (width, height, rings) in [(2.2, 0.8, 0), (3.0, 1.6, 6)] {
        let (elements, notes) = written(|board| {
            draw(
                board,
                &LAYERS,
                &json!({"type":"oval","width":width,"height":height}),
            );
            pad(board)["drills"][0]["profile"] =
                json!({"type":"slot","width":0.8,"length":2.2,"rotation":0});
            pad(board)["drills"][0]["plating"] = json!("unplated");
        });
        assert!(plated(&elements).is_none());
        let hole = elements.iter().find(|e| e["pcb_hole_id"] == HOLE);
        let hole = hole.unwrap();
        for (key, expected) in [
            ("x", -24.0),
            ("y", 16.0),
            ("hole_width", 2.2),
            ("hole_height", 0.8),
        ] {
            near(&hole[key], expected);
        }
        let around: Vec<_> = elements
            .iter()
            .filter(|e| e["type"] == "pcb_smtpad" && e["port_hints"] == json!(["1"]))
            .collect();
        assert_eq!(around.len(), rings);
        for ring in &around {
            near(&ring["x"], -24.0);
            near(&ring["width"], 3.0);
            near(&ring["height"], 1.6);
        }
        // A hole without a pad has no number. A pad with copper keeps it.
        let lost = if rings == 0 { vec!["/number"] } else { vec![] };
        assert_eq!(
            noted(&notes, "target.feature_dropped")
                .into_iter()
                .map(|(path, _)| path)
                .filter(|path| *path == "/number" || path.is_empty())
                .collect::<Vec<_>>(),
            lost
        );
    }
}
