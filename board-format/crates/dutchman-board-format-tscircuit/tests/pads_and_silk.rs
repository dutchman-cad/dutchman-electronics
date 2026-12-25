//! Pad shapes and curved silkscreen as written. Each test changes one object of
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

fn element<'a>(elements: &'a [Value], key: &str, id: &str) -> Option<&'a Value> {
    elements.iter().find(|e| e[key] == id)
}

fn noted(notes: &[Note], code: &str, path: &str) -> bool {
    notes
        .iter()
        .any(|n| n.code == code && n.field_paths.iter().any(|p| p == path))
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

fn corners(value: &Value, expected: &[(f64, f64)]) {
    let points = value.as_array().unwrap();
    assert_eq!(points.len(), expected.len());
    for (point, (x, y)) in points.iter().zip(expected) {
        near(&point["x"], *x);
        near(&point["y"], *y);
    }
}

/// Gives the plated pad this shape on both faces and this drill profile.
fn plated(board: &mut Value, shape: &Value, profile: &Value) {
    let pad = &mut board["footprints"]["fp"]["pads"]["plated"];
    for layer in ["top", "bottom"] {
        pad["padstack"]["layers"][layer]["shape"] = shape.clone();
    }
    pad["drills"][0]["profile"] = profile.clone();
}

/// A triangle with corners (-1, 0), (1, 0), and (0, 2), as one custom contour.
fn triangle() -> Value {
    let ends = [(-1.0, 0.0), (1.0, 0.0), (0.0, 2.0), (-1.0, 0.0)];
    let lines: Vec<Value> = ends
        .windows(2)
        .map(|w| {
            json!({"curve":{"type":"line","start":{"x":w[0].0,"y":w[0].1},"end":{"x":w[1].0,"y":w[1].1}}})
        })
        .collect();
    json!({"type":"custom","operations":[{"op":"union","region":{"outer":lines}}]})
}

const SURFACE: &str = "b/c/pads/p";
const PLATED: &str = "b/c/pads/plated";

#[test]
fn an_oval_surface_pad_is_a_turned_pill() {
    let (elements, _) = written(|board| {
        let pad = &mut board["footprints"]["fp"]["pads"]["p"];
        pad["padstack"]["layers"]["top"]["shape"] = json!({"type":"oval","width":4,"height":2});
        pad["rotation"] = json!(45);
    });
    let pad = element(&elements, "pcb_smtpad_id", SURFACE).unwrap();
    assert_eq!(pad["shape"], "rotated_pill");
    for (key, expected) in [
        ("width", 4.0),
        ("height", 2.0),
        ("radius", 1.0),
        ("ccw_rotation", 45.0),
        ("x", -11.0),
        ("y", 0.0),
    ] {
        near(&pad[key], expected);
    }
}

#[test]
fn a_slot_across_an_oval_pad_exchanges_its_width_and_height() {
    let slot = |turn: f64| json!({"type":"slot","width":1,"length":3,"rotation":turn});
    for (shape, turn, width, height) in [
        (json!({"type":"oval","width":4,"height":2}), 0.0, 3.0, 1.0),
        (json!({"type":"oval","width":2,"height":4}), 90.0, 1.0, 3.0),
        (json!({"type":"oval","width":2,"height":4}), 270.0, 1.0, 3.0),
    ] {
        let (elements, _) = written(|board| plated(board, &shape, &slot(turn)));
        let pad = element(&elements, "pcb_plated_hole_id", PLATED).unwrap();
        assert_eq!(pad["shape"], "pill", "{turn}");
        near(&pad["hole_width"], width);
        near(&pad["hole_height"], height);
    }
    // The shape `pill` has one turn, for the pad and its slot together. At another angle the pad
    // is a rectangle with corners of half its shorter side.
    let oval = json!({"type":"oval","width":4,"height":3.5});
    let (elements, notes) = written(|board| plated(board, &oval, &slot(30.0)));
    let pad = element(&elements, "pcb_plated_hole_id", PLATED).unwrap();
    assert_eq!(pad["shape"], "rotated_pill_hole_with_rect_pad");
    for (key, expected) in [
        ("rect_pad_width", 4.0),
        ("rect_pad_height", 3.5),
        ("rect_border_radius", 1.75),
        ("rect_ccw_rotation", 0.0),
        ("hole_width", 3.0),
        ("hole_height", 1.0),
        ("hole_ccw_rotation", 30.0),
    ] {
        near(&pad[key], expected);
    }
    let path = "/boards/b/footprints/fp/pads/plated";
    assert!(!noted(&notes, "target.feature_dropped", path));
}

#[test]
fn a_rectangular_pad_keeps_the_own_turn_of_its_slot() {
    let shape = json!({"type":"rectangle","width":5,"height":4});
    let slot = json!({"type":"slot","width":1,"length":3,"rotation":20});
    // On the bottom, both turns run the other way.
    for (side, rect, hole) in [("top", 30.0, 50.0), ("bottom", -30.0, -50.0)] {
        let (elements, _) = written(|board| {
            plated(board, &shape, &slot);
            board["footprints"]["fp"]["pads"]["plated"]["rotation"] = json!(30);
            board["components"]["c"]["placement"]["side"] = json!(side);
        });
        let pad = element(&elements, "pcb_plated_hole_id", PLATED).unwrap();
        assert_eq!(pad["shape"], "rotated_pill_hole_with_rect_pad");
        for (key, expected) in [
            ("rect_pad_width", 5.0),
            ("rect_pad_height", 4.0),
            ("rect_ccw_rotation", rect),
            ("hole_width", 3.0),
            ("hole_height", 1.0),
            ("hole_ccw_rotation", hole),
        ] {
            near(&pad[key], expected);
        }
    }
}

#[test]
fn one_straight_contour_is_a_polygon_pad() {
    let (elements, _) = written(|board| {
        let pad = &mut board["footprints"]["fp"]["pads"]["p"];
        pad["padstack"]["layers"]["top"]["shape"] = triangle();
        pad["rotation"] = json!(90);
        plated(board, &triangle(), &json!({"type":"round","diameter":0.3}));
    });
    // A surface pad has board coordinates, here after a quarter turn.
    let pad = element(&elements, "pcb_smtpad_id", SURFACE).unwrap();
    assert_eq!(pad["shape"], "polygon");
    corners(&pad["points"], &[(-11.0, -1.0), (-11.0, 1.0), (-13.0, 0.0)]);
    // A plated pad has an outline around its own position.
    let pad = element(&elements, "pcb_plated_hole_id", PLATED).unwrap();
    assert_eq!(pad["shape"], "hole_with_polygon_pad");
    near(&pad["x"], -9.0);
    near(&pad["hole_diameter"], 0.3);
    corners(&pad["pad_outline"], &[(-1.0, 0.0), (1.0, 0.0), (0.0, 2.0)]);

    // The same contour twice is the same copper.
    let (elements, notes) = written(|board| {
        let mut shape = triangle();
        let one = shape["operations"][0].clone();
        shape["operations"].as_array_mut().unwrap().push(one);
        board["footprints"]["fp"]["pads"]["p"]["padstack"]["layers"]["top"]["shape"] = shape;
    });
    let pad = element(&elements, "pcb_smtpad_id", SURFACE).unwrap();
    corners(&pad["points"], &[(-12.0, 0.0), (-10.0, 0.0), (-11.0, 2.0)]);
    let path = "/boards/b/footprints/fp/pads/p";
    assert!(!noted(&notes, "target.feature_dropped", path));
}

/// Two arcs of 180 degrees around (3, 6) with radius 2, or only the first.
fn arcs(count: usize) -> Value {
    let half = |start: f64| json!({"curve":{"type":"arc","center":{"x":3,"y":6},"radius":2,"start_angle":start,"sweep":180}});
    json!([half(0.0), half(180.0)]
        .into_iter()
        .take(count)
        .collect::<Vec<_>>())
}

#[test]
fn two_half_arcs_are_one_silkscreen_circle() {
    let (elements, notes) = written(|board| {
        board["graphics"]["circle"]["geometry"]["path"] = arcs(2);
    });
    let path = "/boards/b/graphics/circle";
    let circle = element(&elements, "pcb_silkscreen_circle_id", path).unwrap();
    near(&circle["center"]["x"], 3.0);
    near(&circle["center"]["y"], 6.0);
    near(&circle["radius"], 2.0);
    near(&circle["stroke_width"], 0.1);
    assert!(!noted(&notes, "geometry.approximated", path));
}

#[test]
fn a_silkscreen_arc_is_a_path_of_short_chords() {
    let (elements, notes) = written(|board| {
        board["graphics"]["circle"]["geometry"]["path"] = arcs(1);
    });
    let path = "/boards/b/graphics/circle";
    let arc = element(&elements, "pcb_silkscreen_path_id", &format!("{path}/0")).unwrap();
    near(&arc["stroke_width"], 0.1);
    let route = arc["route"].as_array().unwrap();
    let place = |p: &Value| {
        (
            p["x"].as_f64().unwrap() - 3.0,
            p["y"].as_f64().unwrap() - 6.0,
        )
    };
    for pair in route.windows(2) {
        let (a, b) = (place(&pair[0]), place(&pair[1]));
        assert!((a.0.hypot(a.1) - 2.0).abs() < 1e-9);
        // The middle of each chord is where it is farthest from the arc.
        let middle = ((a.0 + b.0) / 2.0).hypot((a.1 + b.1) / 2.0);
        assert!(2.0 - middle <= 0.000_101, "{middle}");
    }
    near(&route[0]["x"], 5.0);
    near(&route.last().unwrap()["x"], 1.0);
    assert!(noted(&notes, "geometry.approximated", path));
}

#[test]
fn two_arcs_over_the_same_half_are_not_a_circle() {
    let (elements, _) = written(|board| {
        // The second arc goes back over the first one, so the path stays connected.
        let there = arcs(1)[0].clone();
        let mut back = there.clone();
        back["curve"]["start_angle"] = 180.into();
        back["curve"]["sweep"] = (-180).into();
        board["graphics"]["circle"]["geometry"]["path"] = json!([there, back]);
    });
    let path = "/boards/b/graphics/circle";
    assert!(element(&elements, "pcb_silkscreen_circle_id", path).is_none());
    for i in 0..2 {
        let id = format!("{path}/{i}");
        assert!(element(&elements, "pcb_silkscreen_path_id", &id).is_some());
    }
}

const SURFACE_PATH: &str = "/boards/b/footprints/fp/pads/p";

/// Gives the board paste layers, and the surface pad this copper and these paste margins.
fn pasted(board: &mut Value, side: &str, copper: Value, margins: Value) {
    for face in ["top", "bottom"] {
        board["layers"][format!("{face}_paste")] = json!({"kind": "paste", "side": face});
    }
    board["components"]["c"]["placement"]["side"] = json!(side);
    let stack = &mut board["footprints"]["fp"]["pads"]["p"]["padstack"];
    stack["layers"] = copper;
    stack["margins"] = margins;
}

fn shape(shape: Value) -> Value {
    json!({"state": "shape", "shape": shape})
}

fn paste<'a>(elements: &'a [Value], pad: &str) -> Option<&'a Value> {
    let mut found = elements
        .iter()
        .filter(|e| e["type"] == "pcb_solder_paste" && e["pcb_smtpad_id"] == pad);
    let first = found.next();
    assert!(found.next().is_none());
    first
}

fn surface_pad<'a>(elements: &'a [Value], id: &str) -> Option<&'a Value> {
    elements
        .iter()
        .find(|e| e["type"] == "pcb_smtpad" && e["pcb_smtpad_id"] == id)
}

#[test]
fn a_surface_pad_may_lie_on_the_far_face() {
    let rectangle = shape(json!({"type": "rectangle", "width": 1, "height": 0.8}));
    for (side, layer) in [("top", "bottom"), ("bottom", "top")] {
        let (elements, notes) = written(|board| {
            let margins = json!({"bottom_paste": {"absolute": -0.05}});
            pasted(board, side, json!({"bottom": rectangle}), margins);
        });
        let pad = surface_pad(&elements, "b/c/pads/p").unwrap();
        assert_eq!(pad["layer"], layer);
        near(&pad["x"], -11.0);
        near(&pad["y"], 0.0);
        // 0.05 less on each side of 1 by 0.8.
        let paste = paste(&elements, "b/c/pads/p").unwrap();
        assert_eq!(paste["layer"], layer);
        assert_eq!(paste["shape"], "rotated_rect");
        near(&paste["width"], 0.9);
        near(&paste["height"], 0.7);
        near(&paste["x"], -11.0);
        near(&paste["y"], 0.0);
        assert!(!noted(&notes, "target.feature_dropped", SURFACE_PATH));
        assert!(!noted(
            &notes,
            "target.feature_dropped",
            &format!("{SURFACE_PATH}/padstack")
        ));
    }
}

#[test]
fn copper_on_both_faces_without_a_hole_is_two_pads_on_one_port() {
    let circle = |d: f64| shape(json!({"type": "circle", "diameter": d}));
    let (elements, notes) = written(|board| {
        let copper = json!({"top": circle(1.0), "bottom": circle(0.8),
            "bottom_paste": {"state": "no_copper"}});
        pasted(
            board,
            "top",
            copper,
            json!({"top_paste": {"absolute": 0.1}}),
        );
    });
    let port = json!("b/c/pads/p/port");
    for (id, layer, radius) in [
        ("b/c/pads/p", "top", 0.5),
        ("b/c/pads/p/bottom", "bottom", 0.4),
    ] {
        let pad = surface_pad(&elements, id).unwrap();
        assert_eq!(pad["layer"], layer);
        assert_eq!(pad["pcb_port_id"], port);
        near(&pad["radius"], radius);
    }
    let port = elements
        .iter()
        .find(|e| e["type"] == "pcb_port" && e["pcb_port_id"] == port)
        .unwrap();
    assert_eq!(port["layers"], json!(["top", "bottom"]));
    let top = paste(&elements, "b/c/pads/p").unwrap();
    near(&top["radius"], 0.6);
    assert!(paste(&elements, "b/c/pads/p/bottom").is_none());
    let layers = format!("{SURFACE_PATH}/padstack/layers");
    assert!(noted(&notes, "target.intent_flattened", &layers));
    assert!(!noted(&notes, "target.feature_dropped", SURFACE_PATH));
}

#[test]
fn paste_is_written_in_the_shapes_we_have_seen() {
    let write = |copper: Value, margin: f64| {
        written(|board| {
            let margins = json!({"top_paste": {"absolute": margin}});
            pasted(board, "top", json!({"top": shape(copper.clone())}), margins);
        })
    };
    let lost = format!("{SURFACE_PATH}/padstack");
    let oval = json!({"type": "oval", "width": 2, "height": 1});
    let (elements, _) = write(oval.clone(), 0.1);
    let found = paste(&elements, "b/c/pads/p").unwrap();
    assert_eq!(found["shape"], "rotated_pill");
    near(&found["width"], 2.2);
    near(&found["height"], 1.2);
    near(&found["radius"], 0.6);
    // Half the height off each side leaves nothing, so there is no paste and nothing is lost.
    let (elements, notes) = write(oval, -0.5);
    assert!(paste(&elements, "b/c/pads/p").is_none());
    assert!(!noted(&notes, "target.feature_dropped", &lost));
    let triangle = json!({"type": "polygon",
        "points": [{"x": -1, "y": -1}, {"x": 1, "y": -1}, {"x": 0, "y": 1}]});
    let (elements, _) = write(triangle.clone(), 0.0);
    let found = paste(&elements, "b/c/pads/p").unwrap();
    corners(
        &found["points"],
        &[(-12.0, -1.0), (-10.0, -1.0), (-11.0, 1.0)],
    );
    let rounded =
        json!({"type": "rounded_rectangle", "width": 2, "height": 1, "corner_radius": 0.2});
    // Nothing is left of the rounded pad either, so nothing is lost.
    let (elements, notes) = write(rounded.clone(), -0.5);
    assert!(paste(&elements, "b/c/pads/p").is_none());
    assert!(!noted(&notes, "target.feature_dropped", &lost));
    let (elements, notes) = write(rounded, 0.0);
    let found = paste(&elements, "b/c/pads/p").unwrap();
    assert_eq!(found["shape"], "rotated_rect");
    near(&found["corner_radius"], 0.2);
    assert!(!noted(&notes, "target.feature_dropped", &lost));
    let (elements, notes) = write(triangle, 0.1);
    assert_eq!(paste(&elements, "b/c/pads/p").unwrap()["shape"], "polygon");
    assert!(!noted(&notes, "target.feature_dropped", &lost));
}

#[test]
fn silkscreen_links_only_a_written_component() {
    for mirror in [false, true] {
        let (elements, notes) = written(|board| {
            board["graphics"]["circle"]["owner"] = json!({"kind":"component","id":"c"});
            board["components"]["c"]["placement"]["mirror"] = json!(mirror);
        });
        let circle = element(
            &elements,
            "pcb_silkscreen_circle_id",
            "/boards/b/graphics/circle",
        )
        .unwrap();
        assert_eq!(circle["pcb_component_id"], if mirror { "" } else { "b/c" });
        assert_eq!(
            noted(
                &notes,
                "target.feature_dropped",
                "/boards/b/graphics/circle/owner"
            ),
            mirror
        );
    }
}

#[test]
fn text_with_the_target_font_and_no_other_loss_has_no_note() {
    let (_, notes) = written(|board| {
        board["texts"] = json!({"label": {
            "layer":"silk", "text":"R1", "position":{"x":24,"y":15.8},
            "size":1, "rotation":0, "anchor":"center",
            "font":{"type":"stroke","name":"tscircuit2024"},
            "owner":{"kind":"component","id":"c"}
        }});
    });
    assert!(!notes.iter().any(|n| n
        .field_paths
        .iter()
        .any(|p| p.starts_with("/boards/b/texts/label"))));
}

#[test]
fn copper_off_the_pad_middle_keeps_its_pad_and_hole() {
    let off = json!({"state":"shape","shape":{"type":"circle","diameter":2},
        "offset":{"x":0.25,"y":0}});
    let (elements, notes) = written(|board| {
        for (pad, layers) in [("p", &["top"][..]), ("plated", &["top", "bottom"][..])] {
            for layer in layers {
                board["footprints"]["fp"]["pads"][pad]["padstack"]["layers"][layer] = off.clone();
            }
        }
    });
    let surface = element(&elements, "pcb_smtpad_id", SURFACE).unwrap();
    assert_eq!(surface["shape"], "polygon");
    let plated = element(&elements, "pcb_plated_hole_id", PLATED).unwrap();
    near(&plated["hole_diameter"], 0.3);
    let lost = notes.iter().filter(|n| n.code == "target.feature_dropped");
    for path in lost.flat_map(|n| &n.field_paths) {
        assert!(
            !path.ends_with("/pads/p") && !path.ends_with("/pads/plated"),
            "{path}"
        );
    }
}
