//! A note names something that was lost, and nothing else. Each test changes one object of
//! `examples/valid/tscircuit-connectivity.json`, whose numbers are in `examples/README.md`: part
//! `c` is at (-12, 0), with surface pad `p` 1 to its right and plated pad `plated` 3 to its right,
//! 0.6 across with a 0.3 hole. Via `v` is at (0, 8), also 0.6 across with a 0.3 hole.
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

const VIA: &str = "/boards/b/vias/v";
const SURFACE: &str = "/boards/b/footprints/fp/pads/p";
const PLATED: &str = "/boards/b/footprints/fp/pads/plated";
/// The ID of its hole, which belongs to one part.
const HOLE: &str = "/boards/b/components/c/pads/plated/drills/0";

/// The elements and notes of the example with a mask layer on each side, after `change`.
fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b"];
    board["layers"]["mask_top"] = json!({"kind":"solder_mask","side":"top"});
    board["layers"]["mask_bottom"] = json!({"kind":"solder_mask","side":"bottom"});
    change(board);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

/// The paths at or below `path` that have a note, relative to it and in order.
fn noted(notes: &[Note], path: &str) -> Vec<String> {
    let mut found: Vec<String> = notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .filter_map(|p| p.strip_prefix(path))
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
        .map(str::to_string)
        .collect();
    found.sort();
    found
}

fn only<'a>(elements: &'a [Value], kind: &str) -> &'a Value {
    let mut found = elements.iter().filter(|e| e["type"] == kind);
    let first = found.next().unwrap_or_else(|| panic!("no {kind}"));
    assert!(found.next().is_none(), "more than one {kind}");
    first
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

fn pad<'a>(board: &'a mut Value, id: &str) -> &'a mut Value {
    &mut board["footprints"]["fp"]["pads"][id]
}

#[test]
fn a_via_that_is_written_whole_has_no_note() {
    for (top, bottom) in [(true, true), (false, true), (true, false), (false, false)] {
        let (elements, notes) = written(|board| {
            let stack = &mut board["vias"]["v"]["padstack"];
            stack["tenting"] = json!({"mask_top": top, "mask_bottom": bottom});
            // A margin of zero is what the target draws.
            stack["margins"] = json!({"mask_top": {"absolute": 0}, "mask_bottom": {"absolute": 0}});
        });
        let via = only(&elements, "pcb_via");
        for (key, expected) in [
            ("x", 0.0),
            ("y", 8.0),
            ("outer_diameter", 0.6),
            ("hole_diameter", 0.3),
        ] {
            near(&via[key], expected);
        }
        assert_eq!(via["layers"], json!(["top", "bottom"]));
        assert_eq!(via["source_net_id"], "b/nets/signal");
        assert_eq!(via["tented_on_top"], top);
        assert_eq!(via["tented_on_bottom"], bottom);
        assert_eq!(noted(&notes, VIA), [""; 0]);
    }
    // A side the source says nothing about gets no field.
    let (elements, notes) = written(|board| {
        board["vias"]["v"]["padstack"]["tenting"] = json!({"mask_top": true});
    });
    let via = only(&elements, "pcb_via");
    assert_eq!(via["tented_on_top"], true);
    assert!(via.get("tented_on_bottom").is_none());
    assert_eq!(noted(&notes, VIA), [""; 0]);
}

#[test]
fn each_real_loss_of_a_via_keeps_its_note() {
    type Change = fn(&mut Value);
    let cases: [(Change, &str); 16] = [
        (|v| v["net"] = json!({"state":"unknown"}), "/net"),
        (|v| v["fill"] = json!("filled"), "/fill"),
        (
            |v| v["protection"] = json!({"filled": true}),
            "/protection/filled",
        ),
        (
            |v| v["protection"] = json!({"filled": false}),
            "/protection/filled",
        ),
        (
            |v| v["protection"] = json!({"capped": true}),
            "/protection/capped",
        ),
        (
            |v| v["protection"] = json!({"plugged": {"top": true}}),
            "/protection/plugged",
        ),
        (
            |v| v["protection"] = json!({"plugged": {"top": false, "bottom": false}}),
            "/protection/plugged",
        ),
        (
            |v| v["protection"] = json!({"covered": {"bottom": false}}),
            "/protection/covered",
        ),
        // The board says that its one via is plugged, and not that it is capped.
        (
            |v| {
                v["protection"] = json!({"plugged": {"top": true, "bottom": true}, "capped": true});
            },
            "/protection/capped",
        ),
        (
            |v| v["drills"][0]["plating_thickness"] = json!(0.02),
            "/drills/0/plating_thickness",
        ),
        (
            |v| v["drills"][0]["size_meaning"] = json!("tool"),
            "/drills/0/size_meaning",
        ),
        (
            |v| v["padstack"]["margins"] = json!({"mask_top": {"absolute": 0.1}}),
            "/padstack/margins",
        ),
        (
            |v| {
                v["padstack"]["tenting"] = json!({"mask_top": true});
                v["padstack"]["margins"] = json!({"mask_top": {"absolute": 0.1}});
            },
            "/padstack/margins",
        ),
        (
            |v| v["padstack"]["margins"] = json!({"mask_top": {"ratio": 0.1}}),
            "/padstack/margins/mask_top",
        ),
        (
            |v| v["padstack"]["clearance"] = json!(0.3),
            "/padstack/clearance",
        ),
        (
            |v| {
                v["padstack"]["layers"]["mask_top"] =
                    json!({"state":"shape","shape":{"type":"circle","diameter":0.9}});
            },
            "/padstack/layers/mask_top",
        ),
    ];
    for (change, path) in cases {
        let (elements, notes) = written(|board| change(&mut board["vias"]["v"]));
        near(&only(&elements, "pcb_via")["outer_diameter"], 0.6);
        assert_eq!(noted(&notes, VIA), [path]);
    }
}

#[test]
fn a_via_ring_on_a_layer_without_a_name_is_noted() {
    // Without strata, nothing tells which inner layer this is.
    let (elements, notes) = written(|board| {
        board["layers"]["mid"] = json!({"kind":"copper","side":"internal"});
        let layers = &mut board["vias"]["v"]["padstack"]["layers"];
        layers["mid"] = layers["top"].clone();
    });
    assert_eq!(
        only(&elements, "pcb_via")["layers"],
        json!(["top", "bottom"])
    );
    assert_eq!(noted(&notes, VIA), ["/padstack/layers/mid"]);
}

#[test]
fn an_outer_layer_that_is_only_assumed_is_noted() {
    let (elements, notes) = written(|board| {
        let layers = &mut board["vias"]["v"]["padstack"]["layers"];
        *layers = json!({"top": layers["top"]});
    });
    assert_eq!(
        only(&elements, "pcb_via")["layers"],
        json!(["top", "bottom"])
    );
    assert_eq!(noted(&notes, VIA), ["/padstack/layers"]);
    let note = notes
        .iter()
        .find(|n| n.field_paths == ["/boards/b/vias/v/padstack/layers"])
        .unwrap();
    assert_eq!(note.code, "source.recovery_applied");
}

#[test]
fn a_pad_that_is_written_whole_has_no_note() {
    let (elements, notes) = written(|_| {});
    near(&only(&elements, "pcb_smtpad")["width"], 1.0);
    near(&only(&elements, "pcb_plated_hole")["outer_diameter"], 0.6);
    // The surface pad has no drill, so there is none to lose.
    assert_eq!(noted(&notes, SURFACE), [""; 0]);
    assert_eq!(noted(&notes, PLATED), [""; 0]);
    // The document says nothing about the part's size or kind, and it sits on the board.
    let part = noted(&notes, "/boards/b/components/c");
    assert_eq!(part, [""; 0]);
}

#[test]
fn a_part_that_is_raised_or_shows_no_body_keeps_its_notes() {
    let (_, notes) = written(|board| {
        let part = &mut board["components"]["c"];
        part["placement"]["z"] = json!(1.5);
        part["body_mode"] = json!("hidden");
    });
    let part = noted(&notes, "/boards/b/components/c");
    assert_eq!(part, ["/body_mode", "/placement/z"]);
}

#[test]
fn each_real_loss_of_a_pad_keeps_its_note() {
    let (_, notes) = written(|board| {
        let plated = pad(board, "plated");
        plated["function"] = json!("RESET");
        plated["drills"][0]["plating_thickness"] = json!(0.02);
        plated["padstack"]["clearance"] = json!(0.3);
        let surface = pad(board, "p");
        surface["padstack"]["layers"]["mask_top"] =
            json!({"state":"shape","shape":{"type":"circle","diameter":2}});
    });
    assert_eq!(
        noted(&notes, PLATED),
        [
            "/drills/0/plating_thickness",
            "/function",
            "/padstack/clearance"
        ]
    );
    assert_eq!(noted(&notes, SURFACE), ["/padstack/layers/mask_top"]);
}

#[test]
fn a_surface_pad_keeps_its_own_mask_setting() {
    // Tented, margin, then the two fields of the element and the notes.
    for (tented, margin, covered, opening, lost) in [
        (Some(false), Some(0.0), Some(false), None, vec![]),
        (Some(false), None, Some(false), None, vec![]),
        (Some(false), Some(0.1), Some(true), Some(0.1), vec![]),
        (None, Some(-0.05), Some(true), Some(-0.05), vec![]),
        (Some(true), None, Some(true), None, vec![]),
        (
            Some(true),
            Some(0.1),
            Some(true),
            None,
            vec!["/padstack/margins"],
        ),
        (None, None, None, None, vec![]),
    ] {
        let (elements, notes) = written(|board| {
            let stack = &mut pad(board, "p")["padstack"];
            if let Some(tented) = tented {
                stack["tenting"] = json!({"mask_top": tented});
            }
            if let Some(margin) = margin {
                stack["margins"] =
                    json!({"mask_top": {"absolute": margin, "inherited_from": "board_rule"}});
            }
        });
        let label = format!("{tented:?} {margin:?}");
        let element = only(&elements, "pcb_smtpad");
        let field = element.get("is_covered_with_solder_mask");
        assert_eq!(field.and_then(Value::as_bool), covered, "{label}");
        match opening {
            Some(m) => near(&element["soldermask_margin"], m),
            None => assert!(element.get("soldermask_margin").is_none(), "{label}"),
        }
        assert_eq!(noted(&notes, SURFACE), lost, "{label}");
    }
}

#[test]
fn a_bottom_side_pad_takes_the_mask_of_its_own_copper() {
    // The footprint is drawn as if placed on top, so its top mask lies on the board's bottom.
    let (elements, notes) = written(|board| {
        board["components"]["c"]["placement"]["side"] = json!("bottom");
        pad(board, "p")["padstack"]["margins"] = json!({"mask_top": {"absolute": 0.1}});
    });
    let element = only(&elements, "pcb_smtpad");
    assert_eq!(element["layer"], "bottom");
    near(&element["soldermask_margin"], 0.1);
    assert_eq!(noted(&notes, SURFACE), [""; 0]);
    // A setting of the face without copper is not one the pad can hold.
    let (elements, notes) = written(|board| {
        pad(board, "p")["padstack"]["margins"] = json!({"mask_bottom": {"absolute": 0.1}});
    });
    let element = only(&elements, "pcb_smtpad");
    assert!(element.get("soldermask_margin").is_none());
    assert_eq!(noted(&notes, SURFACE), ["/padstack/margins"]);
    // The rule of the board says nothing about this pad where it has no copper.
    let (elements, notes) = written(|board| {
        pad(board, "p")["padstack"]["margins"] = json!({"mask_top": {"absolute": 0.2},
            "mask_bottom": {"absolute": 0.1, "inherited_from": "board_rule"}});
    });
    near(&only(&elements, "pcb_smtpad")["soldermask_margin"], 0.2);
    assert_eq!(noted(&notes, SURFACE), [""; 0]);
}

#[test]
fn a_pad_on_both_faces_keeps_the_mask_and_paste_of_each() {
    let (elements, notes) = written(|board| {
        for side in ["top", "bottom"] {
            board["layers"][format!("paste_{side}")] = json!({"kind":"paste","side":side});
        }
        let stack = &mut pad(board, "p")["padstack"];
        stack["layers"]["bottom"] = stack["layers"]["top"].clone();
        stack["margins"] = json!({"mask_top": {"absolute": 0.1}, "mask_bottom": {"absolute": 0.05},
            "paste_top": {"absolute": 0}, "paste_bottom": {"absolute": 0}});
    });
    for (layer, margin) in [("top", 0.1), ("bottom", 0.05)] {
        let on = |kind: &str| {
            let mut found = elements
                .iter()
                .filter(|e| e["type"] == kind && e["layer"] == layer);
            let first = found
                .next()
                .unwrap_or_else(|| panic!("no {kind} on {layer}"));
            assert!(found.next().is_none(), "{layer}");
            first
        };
        near(&on("pcb_smtpad")["soldermask_margin"], margin);
        near(&on("pcb_solder_paste")["width"], 1.0);
    }
    // Only that one pad became two.
    assert_eq!(noted(&notes, SURFACE), ["/padstack/layers"]);
}

#[test]
fn paste_on_a_face_without_copper_is_noted_unless_it_is_the_boards_rule() {
    for (from, lost) in [
        (None, vec!["/padstack/margins/paste_bottom"]),
        (Some("board_rule"), vec![]),
    ] {
        let (_, notes) = written(|board| {
            board["layers"]["paste_bottom"] = json!({"kind":"paste","side":"bottom"});
            let mut margin = json!({"absolute": 0.1});
            if let Some(from) = from {
                margin["inherited_from"] = json!(from);
            }
            pad(board, "p")["padstack"]["margins"] = json!({"paste_bottom": margin});
        });
        assert_eq!(noted(&notes, SURFACE), lost);
    }
}

#[test]
fn a_plated_pad_keeps_a_mask_setting_that_both_faces_share() {
    let both = |top: Value, bottom: Value| json!({"mask_top": top, "mask_bottom": bottom});
    let margin = |m: f64| json!({ "absolute": m });
    for (tenting, margins, covered, opening, lost) in [
        (
            both(json!(false), json!(false)),
            both(margin(-0.05), margin(-0.05)),
            Some(true),
            Some(-0.05),
            vec![],
        ),
        (
            both(json!(false), json!(false)),
            both(margin(0.0), margin(0.0)),
            Some(false),
            None,
            vec![],
        ),
        (
            both(json!(false), json!(false)),
            both(margin(0.2), margin(0.05)),
            None,
            None,
            vec!["/padstack/margins"],
        ),
        // The target always opens the mask over a plated pad.
        (
            both(json!(true), json!(true)),
            json!({}),
            None,
            None,
            vec!["/padstack/tenting"],
        ),
        (
            both(json!(false), json!(true)),
            both(margin(0.1), margin(0.1)),
            None,
            None,
            vec!["/padstack/margins", "/padstack/tenting"],
        ),
    ] {
        let (elements, notes) = written(|board| {
            let stack = &mut pad(board, "plated")["padstack"];
            stack["tenting"] = tenting.clone();
            stack["margins"] = margins.clone();
        });
        let label = format!("{tenting} {margins}");
        let element = only(&elements, "pcb_plated_hole");
        let field = element.get("is_covered_with_solder_mask");
        assert_eq!(field.and_then(Value::as_bool), covered, "{label}");
        match opening {
            Some(m) => near(&element["soldermask_margin"], m),
            None => assert!(element.get("soldermask_margin").is_none(), "{label}"),
        }
        assert_eq!(noted(&notes, PLATED), lost, "{label}");
    }
}

/// Gives the plated pad this shape on both faces and this drill profile.
fn plated(board: &mut Value, shape: &Value, profile: &Value) {
    let pad = pad(board, "plated");
    for layer in ["top", "bottom"] {
        pad["padstack"]["layers"][layer]["shape"] = shape.clone();
    }
    pad["drills"][0]["profile"] = profile.clone();
}

#[test]
fn a_hole_without_copper_keeps_a_mask_opening_past_it() {
    // The hole is 1 across. A margin is around the copper, and the hole's margin is around the hole.
    let number = || vec!["/number"];
    for (copper, tented, top, bottom, opening, lost) in [
        (1.0, false, 0.2, 0.2, Some(0.2), number()),
        (0.5, false, 0.4, 0.4, Some(0.15), number()),
        // This one ends inside the hole.
        (0.5, false, 0.2, 0.2, None, number()),
        (1.0, false, 0.0, 0.0, None, number()),
        (
            1.0,
            false,
            0.2,
            0.05,
            None,
            vec!["/number", "/padstack/margins"],
        ),
        (
            1.0,
            true,
            0.1,
            0.1,
            None,
            vec!["/number", "/padstack/margins", "/padstack/tenting"],
        ),
    ] {
        let (elements, notes) = written(|board| {
            let circle = json!({"type":"circle","diameter":copper});
            plated(board, &circle, &json!({"type":"round","diameter":1}));
            let pad = pad(board, "plated");
            pad["drills"][0]["plating"] = json!("unplated");
            pad["padstack"]["tenting"] = json!({"mask_top": tented, "mask_bottom": tented});
            pad["padstack"]["margins"] =
                json!({"mask_top": {"absolute": top}, "mask_bottom": {"absolute": bottom}});
            board["components"]["c"]["pad_nets"] = json!({});
        });
        let hole = elements.iter().find(|e| e["pcb_hole_id"] == HOLE);
        let hole = hole.unwrap();
        near(&hole["hole_diameter"], 1.0);
        let covered = hole.get("is_covered_with_solder_mask");
        match opening {
            Some(margin) => {
                assert_eq!(covered.and_then(Value::as_bool), Some(true));
                near(&hole["soldermask_margin"], margin);
            }
            None => {
                assert!(covered.is_none(), "{hole}");
                assert!(hole.get("soldermask_margin").is_none(), "{hole}");
            }
        }
        assert_eq!(noted(&notes, PLATED), lost, "{copper} {top} {bottom}");
    }
}

#[test]
fn a_plated_pad_keeps_its_rounded_corners() {
    let round = json!({"type":"round","diameter":0.8});
    let slot = json!({"type":"slot","width":0.5,"length":1.2,"rotation":20});
    for (radius, wanted) in [
        (json!({"corner_radius": 0.24}), 0.24),
        // A quarter of the shorter side.
        (json!({"corner_radius_ratio": 0.25}), 0.4),
    ] {
        let mut shape = json!({"type":"rounded_rectangle","width":2,"height":1.6});
        for (key, value) in radius.as_object().unwrap() {
            shape[key] = value.clone();
        }
        let (elements, notes) = written(|board| plated(board, &shape, &round));
        let element = only(&elements, "pcb_plated_hole");
        assert_eq!(element["shape"], "circular_hole_with_rect_pad");
        for (key, expected) in [
            ("rect_pad_width", 2.0),
            ("rect_pad_height", 1.6),
            ("rect_border_radius", wanted),
            ("hole_diameter", 0.8),
            ("x", -9.0),
            ("y", 0.0),
        ] {
            near(&element[key], expected);
        }
        assert_eq!(noted(&notes, PLATED), [""; 0]);

        let (elements, notes) = written(|board| plated(board, &shape, &slot));
        let element = only(&elements, "pcb_plated_hole");
        assert_eq!(element["shape"], "rotated_pill_hole_with_rect_pad");
        for (key, expected) in [
            ("rect_border_radius", wanted),
            ("hole_width", 1.2),
            ("hole_height", 0.5),
            ("hole_ccw_rotation", 20.0),
        ] {
            near(&element[key], expected);
        }
        assert_eq!(noted(&notes, PLATED), [""; 0]);
    }
    // Two rounded corners have no field, so the pad gets an outline of its own.
    let shape = json!({"type":"rounded_rectangle","width":2,"height":1.6,"corner_radius":0.24,
        "corners":["top_left","top_right"]});
    let (elements, notes) = written(|board| plated(board, &shape, &round));
    let element = only(&elements, "pcb_plated_hole");
    assert_eq!(element["shape"], "hole_with_polygon_pad");
    near(&element["hole_diameter"], 0.8);
    // One note says that the arcs became chords.
    assert_eq!(noted(&notes, PLATED), [""]);
    let chords = notes.iter().filter(|n| n.code == "geometry.approximated");
    assert!(chords.flat_map(|n| &n.field_paths).any(|p| p == PLATED));
}

#[test]
fn a_round_pad_takes_the_turn_of_its_slot() {
    let circle = json!({"type":"circle","diameter":3});
    let slot = json!({"type":"slot","width":0.8,"length":2.2,"rotation":45});
    // On the bottom, both turns run the other way.
    for (side, turn) in [("top", 75.0), ("bottom", -75.0)] {
        let (elements, notes) = written(|board| {
            plated(board, &circle, &slot);
            pad(board, "plated")["rotation"] = json!(30);
            board["components"]["c"]["placement"]["side"] = json!(side);
        });
        let element = only(&elements, "pcb_plated_hole");
        assert_eq!(element["shape"], "pill");
        for (key, expected) in [
            ("outer_width", 3.0),
            ("outer_height", 3.0),
            ("hole_width", 2.2),
            ("hole_height", 0.8),
            ("ccw_rotation", turn),
        ] {
            near(&element[key], expected);
        }
        assert_eq!(noted(&notes, PLATED), [""; 0]);
    }
}

#[test]
fn a_ring_that_its_unplated_hole_takes_away_is_a_hole() {
    for (diameter, bare) in [(1.0, true), (0.9, true), (1.2, false)] {
        let (elements, notes) = written(|board| {
            let circle = json!({"type":"circle","diameter":diameter});
            plated(board, &circle, &json!({"type":"round","diameter":1}));
            pad(board, "plated")["drills"][0]["plating"] = json!("unplated");
            board["components"]["c"]["pad_nets"] = json!({});
        });
        assert!(elements.iter().all(|e| e["type"] != "pcb_plated_hole"));
        // The board has a mounting hole of its own, with another ID.
        let hole = elements.iter().find(|e| e["pcb_hole_id"] == HOLE);
        let hole = hole.unwrap_or_else(|| panic!("no hole for {diameter}"));
        if bare {
            for (key, expected) in [("x", -9.0), ("y", 0.0), ("hole_diameter", 1.0)] {
                near(&hole[key], expected);
            }
            // A hole has no number.
            assert_eq!(noted(&notes, PLATED), ["/number"]);
        } else {
            // This one leaves 0.1 of copper around the hole, on both faces.
            near(&hole["hole_diameter"], 1.0);
            let ring = |e: &&Value| e["pcb_smtpad_id"].as_str().unwrap().contains("plated");
            let pads = elements.iter().filter(|e| e["type"] == "pcb_smtpad");
            let rings: Vec<_> = pads.filter(ring).collect();
            assert_eq!(rings.len(), 2, "{rings:?}");
            for pad in rings {
                near(&pad["radius"], 0.6);
                near(&pad["x"], -9.0);
            }
            // The one pad became two.
            assert_eq!(noted(&notes, PLATED), ["/padstack/layers"]);
        }
    }
}

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

#[test]
fn a_drawing_that_is_written_whole_has_no_note() {
    // The example's line, circle, unfilled rectangle, and path of two lines.
    let (elements, notes) = written(|_| {});
    let drawn = only(&elements, "pcb_silkscreen_line");
    for (key, expected) in [
        ("x1", -5.0),
        ("y1", -10.0),
        ("x2", 5.0),
        ("y2", -10.0),
        ("stroke_width", 0.1),
    ] {
        near(&drawn[key], expected);
    }
    assert_eq!(noted(&notes, "/boards/b/graphics"), [""; 0]);

    // Filled, without a stroke and with one.
    for stroke in [false, true] {
        let (elements, notes) = written(|board| {
            let rect = &mut board["graphics"]["rect"];
            rect["filled"] = json!(true);
            if !stroke {
                rect.as_object_mut().unwrap().remove("stroke");
            }
        });
        let rect = only(&elements, "pcb_silkscreen_rect");
        assert_eq!(rect["is_filled"], true);
        assert_eq!(rect["has_stroke"], stroke);
        near(&rect["stroke_width"], if stroke { 0.1 } else { 0.0 });
        assert!(rect.get("ccw_rotation").is_none());
        assert_eq!(noted(&notes, "/boards/b/graphics"), [""; 0]);
    }
}

/// A closed outline of straight edges.
fn outline(corners: &[[f64; 2]]) -> Value {
    let next = corners.iter().cycle().skip(1);
    json!({"type":"area","region":{"outer":
        corners.iter().zip(next).map(|(a, b)| line(*a, *b)).collect::<Vec<_>>()}})
}

#[test]
fn a_turned_rectangle_is_written_whole() {
    // 6 x 4 mm at (35, 21), turned by 30 degrees, as on our board `overlay-region-fill`.
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let corners = [[-3.0, -2.0], [3.0, -2.0], [3.0, 2.0], [-3.0, 2.0]]
        .map(|[x, y]: [f64; 2]| [35.0 + x * cos - y * sin, 21.0 + x * sin + y * cos]);
    let (elements, notes) = written(|board| {
        board["graphics"] =
            json!({"g":{"layer":"silk","geometry":outline(&corners),"filled":true}});
    });
    let rect = only(&elements, "pcb_silkscreen_rect");
    near(&rect["center"]["x"], 35.0);
    near(&rect["center"]["y"], 21.0);
    near(&rect["width"], 6.0);
    near(&rect["height"], 4.0);
    near(&rect["ccw_rotation"], 30.0);
    assert_eq!(rect["is_filled"], true);
    assert_eq!(rect["has_stroke"], false);
    assert_eq!(noted(&notes, "/boards/b/graphics"), [""; 0]);
}

#[test]
fn a_drawing_keeps_the_note_of_what_it_lost() {
    type Change = fn(&mut Value);
    let cases: [(&str, Change, &str); 7] = [
        // Nothing says dashed.
        (
            "line",
            |g| g["stroke"]["style"] = json!("dashed"),
            "/line/stroke/style",
        ),
        ("line", |g| g["name"] = json!("frame"), "/line/name"),
        // Not a silkscreen layer.
        ("line", |g| g["layer"] = json!("mask_top"), "/line"),
        // The edge is written, but nothing says whether the inside has ink.
        (
            "rect",
            |g| {
                g.as_object_mut().unwrap().remove("filled");
            },
            "/rect/filled",
        ),
        // Nothing says that the edge of a filled circle has a stroke as well.
        ("circle", |g| g["filled"] = json!(true), "/circle/stroke"),
        // Without a fill and a stroke, nothing says that it has ink.
        (
            "rect",
            |g| {
                g.as_object_mut().unwrap().remove("stroke");
            },
            "/rect",
        ),
        (
            "line",
            |g| {
                g.as_object_mut().unwrap().remove("stroke");
            },
            "/line",
        ),
    ];
    for (id, change, path) in cases {
        let (_, notes) = written(|board| change(&mut board["graphics"][id]));
        assert_eq!(noted(&notes, "/boards/b/graphics"), [path]);
    }
}

/// Counts the elements of a drawing `g` on the silkscreen, and lists its notes.
fn drawn(graphic: &Value) -> (usize, Vec<String>) {
    let (elements, notes) = written(|board| board["graphics"] = json!({"g": graphic}));
    let count = elements
        .iter()
        .filter(|e| {
            let kind = e["type"].as_str().unwrap();
            kind.starts_with("pcb_silkscreen_") && kind != "pcb_silkscreen_text"
        })
        .count();
    let paths = noted(&notes, "/boards/b/graphics/g");
    (count, paths)
}

#[test]
fn a_filled_shape_without_an_element_of_its_own_is_cut_into_strips() {
    // Strips no higher than 0.05 mm. The triangle's go along its hypotenuse, 1.414 mm high, and
    // the trapezoid's are level, 7 mm high.
    let triangle = outline(&[[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]]);
    let trapezoid = outline(&[[5.0, 18.0], [15.0, 18.0], [13.0, 25.0], [7.0, 25.0]]);
    for (shape, strips) in [(&triangle, 29), (&trapezoid, 141)] {
        // Only the note that says how close the strips are.
        let filled = json!({"layer":"silk","geometry":shape,"filled":true});
        assert_eq!(drawn(&filled), (strips, vec![String::new()]));
        // A stroked edge that is not filled is its strokes.
        let edge = json!({"layer":"silk","geometry":shape,"stroke":{"width":0.2},"filled":false});
        let count = shape["region"]["outer"].as_array().unwrap().len();
        assert_eq!(drawn(&edge), (count, vec![]));
        // Filled and stroked, it is both.
        let mut both = edge;
        both["filled"] = json!(true);
        assert_eq!(drawn(&both), (strips + count, vec![String::new()]));
    }
}

#[test]
fn a_drawing_with_one_arc_too_many_names_that_arc() {
    // At a radius of 100 m, 330 degrees need 64,395 chords, and one arc may have 50,000.
    let arc = json!({"curve":{"type":"arc","center":{"x":0.0,"y":0.0},"radius":1e5,
        "start_angle":0.0,"sweep":330.0}});
    let mut path = json!({"layer":"silk","stroke":{"width":0.2},"filled":false,
        "geometry":{"type":"path","path":[line([0.0, 0.0], [1e5, 0.0]), arc]}});
    assert_eq!(drawn(&path), (1, vec!["/geometry/path/1".to_string()]));
    // Without the line, nothing is written.
    path["geometry"]["path"].as_array_mut().unwrap().remove(0);
    assert_eq!(drawn(&path), (0, vec![String::new()]));
}
