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
fn a_font_loss_note_names_the_font() {
    let budget = Budget::default();
    let decoded = dutchman_board_format_neutral::decode(
        include_bytes!("../../../examples/valid/unknown-values.json"),
        &budget,
    )
    .unwrap();
    let encoded = encode(&decoded.document, &budget, false).unwrap();
    assert!(encoded
        .notes
        .iter()
        .any(|n| n.code == "target.feature_dropped"
            && n.field_paths.iter().any(|p| p.ends_with("/texts/t2/font"))
            && n.message.contains("\"Example Sans\"")));
    // The document's size is the em, 1 mm; the text is written at KiCad's measure of it.
    let elements: serde_json::Value = serde_json::from_slice(&encoded.bytes).unwrap();
    let size = elements
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["text"] == "Sample")
        .and_then(|e| e["font_size"].as_f64())
        .unwrap();
    assert!((size - 0.715).abs() <= 0.001, "{size}");
}

#[test]
fn absent_pad_number_still_makes_a_port() {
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
    // The port keeps the pad's net; a note says that its name is generated.
    assert_eq!(ports(&document), (2, true));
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
    // The plated pad keeps its own number, 2.
    let plated = only(&elements, "pcb_plated_hole");
    assert_eq!(plated["port_hints"], serde_json::json!(["2"]));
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
    assert_eq!(approximated.iter().map(|n| n.count).sum::<u64>(), 4);
    for note in approximated {
        assert!(note.field_paths.iter().all(|p| p == "/boards/b/boundary"));
        assert_eq!(note.error_bound, Some(0.0001));
    }
}

#[test]
fn a_copper_layer_without_a_side_is_not_counted() {
    let (elements, _) = changed(|board| {
        board["layers"]["unsided"] = serde_json::json!({"kind":"copper","side":"none"});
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
        board["components"]["c"]["properties"] = serde_json::json!({ "bin": "A" });
        // A hole that may or may not have a wall is outside the envelope.
        board["footprints"]["fp"]["pads"]["plated"]["drills"][0]["plating"] = "unknown".into();
    });
    for path in [
        "/boards/b/components/c/properties/bin",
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

/// The envelope example with two inner layers and a plane on the first of them: a 20 by 10 mm
/// rectangle with a round hole of radius 2 and a half-round one of radius 1.
fn with_inner_plane(board: &mut serde_json::Value) {
    let line = |a: [f64; 2], b: [f64; 2]| serde_json::json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}});
    let arc = |x: f64, radius: f64, start: f64, sweep: f64| serde_json::json!({"curve":{"type":"arc","center":{"x":x,"y":0},"radius":radius,"start_angle":start,"sweep":sweep}});
    board["layers"]["mid1"] = serde_json::json!({"kind":"copper","side":"internal"});
    board["layers"]["mid2"] = serde_json::json!({"kind":"copper","side":"internal"});
    // The second inner layer sorts first by ID; the strata give the order.
    board["stackup"]["strata"] = ["top", "mid2", "mid1", "bottom"]
        .iter()
        .map(|l| serde_json::json!({"id":format!("s-{l}"),"layer":l}))
        .collect();
    board["nets"] = serde_json::json!({"gnd":{"net_name":"GND"}});
    board["copper_regions"] = serde_json::json!({"plane":{
    "layer":"mid2","net":{"state":"net","id":"gnd"},
    "regions":[{
        "outer":[
            line([-10.0, -5.0], [10.0, -5.0]), line([10.0, -5.0], [10.0, 5.0]),
            line([10.0, 5.0], [-10.0, 5.0]), line([-10.0, 5.0], [-10.0, -5.0])],
        "holes":[
            [arc(-5.0, 2.0, 0.0, -180.0), arc(-5.0, 2.0, 180.0, -180.0)],
            [arc(5.0, 1.0, 180.0, -180.0), line([6.0, 0.0], [4.0, 0.0])]]
    }]}});
}

/// Twice the signed area of a ring, counterclockwise positive, with its bulged edges.
fn twice_area(ring: &serde_json::Value) -> f64 {
    let vertices = ring["vertices"].as_array().unwrap();
    let at = |v: &serde_json::Value| (v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap());
    let next = vertices.iter().cycle().skip(1);
    vertices
        .iter()
        .zip(next)
        .map(|(v, w)| {
            let ((x, y), (u, t)) = (at(v), at(w));
            let turn = 4.0 * v["bulge"].as_f64().unwrap_or(0.0).atan();
            let cut = if turn == 0.0 {
                0.0
            } else {
                let radius = (u - x).hypot(t - y) / (2.0 * (turn / 2.0).sin());
                radius * radius * (turn - turn.sin())
            };
            x * t - u * y + cut
        })
        .sum()
}

#[test]
fn a_plane_keeps_its_inner_layer_net_and_curved_holes() {
    let (elements, notes) = changed(with_inner_plane);
    assert_eq!(only(&elements, "pcb_board")["num_layers"], 4);
    let pour = only(&elements, "pcb_copper_pour");
    assert_eq!(pour["layer"], "inner1");
    assert_eq!(pour["shape"], "brep");
    let net = only(&elements, "source_net");
    assert_eq!(net["name"], "GND");
    assert_eq!(pour["source_net_id"], net["source_net_id"]);

    // An outer ring runs clockwise and an inner one counterclockwise.
    let shape = &pour["brep_shape"];
    let half = std::f64::consts::PI / 2.0;
    assert!((twice_area(&shape["outer_ring"]) / 2.0 + 200.0).abs() < 0.001);
    let inner = shape["inner_rings"].as_array().unwrap();
    assert_eq!(inner.len(), 2);
    assert!((twice_area(&inner[0]) / 2.0 - 8.0 * half).abs() < 0.001);
    assert!((twice_area(&inner[1]) / 2.0 - half).abs() < 0.001);
    for ring in inner {
        assert!(ring["vertices"].as_array().unwrap().len() >= 3);
    }
    assert!(!has(&notes, "/boards/b/copper_regions/plane"));
    assert!(!has(&notes, "/boards/b/copper_regions/plane/net"));
}

fn has(notes: &[dutchman_board_core::Note], path: &str) -> bool {
    notes
        .iter()
        .any(|n| n.code == "target.feature_dropped" && n.field_paths.iter().any(|p| p == path))
}

#[test]
fn a_plane_without_a_place_is_left_out_and_crossing_holes_are_joined() {
    let plane = "/boards/b/copper_regions/plane";
    // Without strata nothing tells which inner layer it is.
    let (elements, notes) = changed(|board| {
        with_inner_plane(board);
        board["stackup"]["strata"] = serde_json::json!([]);
    });
    assert!(elements.iter().all(|e| e["type"] != "pcb_copper_pour"));
    assert!(has(&notes, plane));
    // Holes that cross are joined into one: the circle of radius 2 about (3, 0) and the upper
    // half of the circle of radius 1 about (5, 0) together cover 13.4356.
    let (elements, notes) = changed(|board| {
        with_inner_plane(board);
        let holes = &mut board["copper_regions"]["plane"]["regions"][0]["holes"];
        for curve in 0..2 {
            holes[0][curve]["curve"]["center"]["x"] = 3.0.into();
        }
    });
    let pours: Vec<_> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_copper_pour")
        .collect();
    assert_eq!(pours.len(), 1);
    let inner = pours[0]["brep_shape"]["inner_rings"].as_array().unwrap();
    assert_eq!(inner.len(), 1);
    assert!((twice_area(&inner[0]) / 2.0 - 13.4356).abs() < 0.005);
    assert!(!has(&notes, plane));
    for code in ["target.intent_flattened", "geometry.approximated"] {
        let noted = notes
            .iter()
            .any(|n| n.code == code && n.field_paths.iter().any(|p| p.starts_with(plane)));
        assert!(noted, "{code}");
    }
    // An unknown net is named as lost, and the copper stays.
    let (elements, notes) = changed(|board| {
        with_inner_plane(board);
        board["copper_regions"]["plane"]["net"] = serde_json::json!({"state":"unknown"});
    });
    assert!(only(&elements, "pcb_copper_pour")["source_net_id"].is_null());
    assert!(has(&notes, "/boards/b/copper_regions/plane/net"));
}
