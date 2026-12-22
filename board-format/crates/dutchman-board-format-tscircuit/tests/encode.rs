//! Geometry projection, deterministic bytes, budgets, and strict loss refusal.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_tscircuit::encode;
#[test]
fn valid_examples_and_envelope_numbers() {
    let budget = Budget::default();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/valid");
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let decoded =
            dutchman_board_format_neutral::decode(&std::fs::read(&path).unwrap(), &budget).unwrap();
        match encode(&decoded.document, &budget, false) {
            Ok(a) => {
                assert_eq!(
                    a.bytes,
                    encode(&decoded.document, &budget, false).unwrap().bytes
                );
                let elements: serde_json::Value = serde_json::from_slice(&a.bytes).unwrap();
                assert!(elements.is_array());
                if path.file_stem().unwrap() == "tscircuit-envelope" {
                    for kind in [
                        "pcb_board",
                        "pcb_component",
                        "pcb_cutout",
                        "pcb_hole",
                        "pcb_plated_hole",
                        "pcb_smtpad",
                        "pcb_via",
                        "pcb_trace",
                        "pcb_copper_pour",
                        "pcb_silkscreen_line",
                    ] {
                        assert!(
                            elements
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|e| e["type"] == kind),
                            "missing {kind}"
                        );
                    }
                    let board = elements
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|e| e["type"] == "pcb_board")
                        .unwrap();
                    assert!((board["width"].as_f64().unwrap() - 50.0).abs() < 0.001);
                    assert!((board["thickness"].as_f64().unwrap() - 1.6).abs() < 0.001);
                    let via = elements
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|e| e["type"] == "pcb_via")
                        .unwrap();
                    assert!((via["y"].as_f64().unwrap() - 8.0).abs() < 0.001);
                    assert!(encode(&decoded.document, &budget, true).is_err());
                    let tiny = Budget {
                        max_output_bytes: 2,
                        ..budget.clone()
                    };
                    assert!(encode(&decoded.document, &tiny, false).is_err());
                }
            }
            Err(e) => assert!(
                matches!(
                    e.code.as_str(),
                    "encode.multiple_boards" | "encode.thickness"
                ),
                "{}: {e}",
                path.display()
            ),
        }
    }
}

#[test]
fn existing_example_bytes_are_unchanged() {
    let budget = Budget::default();
    let decoded = dutchman_board_format_neutral::decode(
        include_bytes!("../../../examples/valid/tscircuit-envelope.json"),
        &budget,
    )
    .unwrap();
    assert_eq!(
        encode(&decoded.document, &budget, false).unwrap().bytes,
        include_bytes!("boards/envelope.circuit.json")
    );
}

#[test]
fn extended_shapes_and_arc_loss() {
    let budget = Budget::default();
    let decoded = dutchman_board_format_neutral::decode(
        include_bytes!("../../../examples/valid/tscircuit-shapes.json"),
        &budget,
    )
    .unwrap();
    let encoded = encode(&decoded.document, &budget, false).unwrap();
    let elements: serde_json::Value = serde_json::from_slice(&encoded.bytes).unwrap();
    for shape in ["polygon", "pill", "circular_hole_with_rect_pad"] {
        assert!(elements
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["shape"] == shape));
    }
    assert!(elements
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["corner_radius"] == 0.2));
    assert!(encoded
        .notes
        .iter()
        .any(|n| n.code == "geometry.approximated"));
    assert!(encode(&decoded.document, &budget, true).is_err());
}

#[test]
fn unwritten_net_and_text_fields_have_loss_notes() {
    let budget = Budget::default();
    let decoded = dutchman_board_format_neutral::decode(
        include_bytes!("../../../examples/valid/two-layer-board.json"),
        &budget,
    )
    .unwrap();
    let encoded = encode(&decoded.document, &budget, false).unwrap();
    // The net and the text are written; the alias and the font have no place in the target.
    for suffix in ["/nets/n_vcc/aliases", "/texts/t_ttf/font"] {
        assert!(encoded
            .notes
            .iter()
            .any(|n| n.field_paths.iter().any(|p| p.ends_with(suffix))
                && n.code == "target.feature_dropped"));
    }
}
#[test]
fn absent_pad_number_makes_no_port() {
    let budget = Budget::default();
    let mut document = dutchman_board_format_neutral::decode(
        include_bytes!("../../../examples/valid/tscircuit-connectivity.json"),
        &budget,
    )
    .unwrap()
    .document;
    let ports = |document: &dutchman_board_model::Document| {
        let encoded = encode(document, &budget, false).unwrap();
        let elements: Vec<serde_json::Value> = serde_json::from_slice(&encoded.bytes).unwrap();
        let noted = encoded
            .notes
            .iter()
            .any(|n| n.field_paths.iter().any(|p| p.ends_with("/pads/p/number")));
        let count = elements
            .iter()
            .filter(|e| e["type"] == "source_port")
            .count();
        (count, noted)
    };
    assert_eq!(ports(&document), (2, false));
    document
        .boards
        .get_mut("b")
        .unwrap()
        .footprints
        .get_mut("fp")
        .unwrap()
        .pads
        .get_mut("p")
        .unwrap()
        .number = None;
    // The pad stays, but no port name is made up for it.
    assert_eq!(ports(&document), (1, true));
}

#[test]
fn a_pad_without_a_net_keeps_its_number_as_a_port_hint() {
    // The envelope example's pads have no net.
    let (elements, notes) = changed(|board| {
        board["footprints"]["fp"]["pads"]["p"]["number"] = "A7".into();
    });
    let pad = only(&elements, "pcb_smtpad");
    assert_eq!(pad["port_hints"], serde_json::json!(["A7"]));
    assert!(pad.get("pcb_port_id").is_none());
    assert!(only(&elements, "pcb_plated_hole")
        .get("port_hints")
        .is_none());
    assert!(!notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/pads/p/number"))));
}

/// Encodes the envelope example after `change`, and returns its elements and loss notes.
fn changed(
    change: impl Fn(&mut serde_json::Value),
) -> (Vec<serde_json::Value>, Vec<dutchman_board_core::Note>) {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-envelope.json"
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
fn only<'a>(elements: &'a [serde_json::Value], kind: &str) -> &'a serde_json::Value {
    let mut found = elements.iter().filter(|e| e["type"] == kind);
    let first = found.next().unwrap();
    assert!(found.next().is_none(), "more than one {kind}");
    first
}
fn near(value: &serde_json::Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

#[test]
fn bottom_side_parts_flip_across_their_x_axis() {
    let (elements, _) = changed(|board| {
        board["components"]["c"]["placement"]["side"] = "bottom".into();
        board["components"]["c"]["placement"]["rotation"] = 90.into();
        board["footprints"]["fp"]["pads"]["p"]["position"]["y"] = 0.5.into();
    });
    // Local (1, 0.5) flips to (1, -0.5), turns to (0.5, 1), and moves by (-12, 0).
    let pad = only(&elements, "pcb_smtpad");
    near(&pad["x"], -11.5);
    near(&pad["y"], 1.0);
    assert_eq!(pad["layer"], "bottom");
}

#[test]
fn rounded_outlines_and_split_circles_are_written() {
    let example: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/outline-arcs.json")).unwrap();
    let region = &example["boards"]["b1"]["boundary"][0];
    let (elements, notes) = changed(|board| {
        board["boundary"] = serde_json::json!([region]);
        // The same round cutout, drawn as two clockwise half circles.
        board["boundary"][0]["holes"] = serde_json::json!([[
            {"curve":{"type":"arc","center":{"x":20,"y":15},"radius":3,"start_angle":0,"sweep":-180}},
            {"curve":{"type":"arc","center":{"x":20,"y":15},"radius":3,"start_angle":180,"sweep":-180}}
        ]]);
    });
    let board = only(&elements, "pcb_board");
    near(&board["width"], 40.0);
    near(&board["height"], 30.0);
    // Every corner lies on the 40 by 30 rectangle or on its rounded corners of radius 2.
    let outline = board["outline"].as_array().unwrap();
    assert!(outline.len() > 8);
    for p in outline {
        let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
        let (dx, dy) = (
            ((x - 20.0).abs() - 18.0).max(0.0),
            ((y - 15.0).abs() - 13.0).max(0.0),
        );
        assert!((dx.hypot(dy) - 2.0).abs() < 0.001, "({x}, {y})");
    }
    let cutout = only(&elements, "pcb_cutout");
    assert_eq!(cutout["shape"], "circle");
    near(&cutout["center"]["x"], 20.0);
    near(&cutout["radius"], 3.0);
    let approximated: Vec<_> = notes
        .iter()
        .filter(|n| n.code == "geometry.approximated")
        .collect();
    // The four corners; the round cutout stays exact.
    assert_eq!(approximated.len(), 4);
    for note in approximated {
        assert_eq!(note.field_paths, ["/boards/b/boundary"]);
        assert_eq!(note.error_bound, Some(0.0001));
    }
}

#[test]
fn a_layer_that_stands_for_all_copper_is_not_counted() {
    let (elements, _) = changed(|board| {
        board["layers"]["all"] = serde_json::json!({"kind":"copper","side":"none"});
    });
    assert_eq!(only(&elements, "pcb_board")["num_layers"], 2);
}

#[test]
fn joined_route_pieces_share_one_wire_point() {
    let (elements, _) = changed(|board| {
        board["routes"]["r"]["path"] = serde_json::json!([
            {"curve":{"type":"line","start":{"x":-11,"y":0},"end":{"x":0,"y":0}}},
            {"curve":{"type":"line","start":{"x":0,"y":0},"end":{"x":0,"y":5}}}
        ]);
    });
    let route = only(&elements, "pcb_trace")["route"].as_array().unwrap();
    assert_eq!(route.len(), 3);
    near(&route[1]["x"], 0.0);
    near(&route[2]["y"], 5.0);
}

#[test]
fn component_and_pad_notes_name_the_object() {
    let (_, notes) = changed(|board| {
        board["components"]["c"]["value"] = "10k".into();
        // An unplated pad is outside the envelope.
        board["footprints"]["fp"]["pads"]["plated"]["drills"][0]["plating"] = "unplated".into();
    });
    for path in [
        "/boards/b/components/c/value",
        "/boards/b/components/c/pads/plated",
    ] {
        assert!(
            notes
                .iter()
                .any(|n| n.code == "target.feature_dropped"
                    && n.field_paths.iter().any(|p| p == path)),
            "{path}"
        );
    }
}
