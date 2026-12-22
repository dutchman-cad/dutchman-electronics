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
fn a_schematic_is_reported_as_left_out() {
    let doc: dutchman_board_model::Document = serde_json::from_str(include_str!(
        "../../../examples/valid/schematic-two-resistors.json"
    ))
    .unwrap();
    let output = encode(&doc, &Budget::default(), false).unwrap();
    assert!(output
        .notes
        .iter()
        .any(|n| n.code == "target.feature_dropped"
            && n.field_paths.iter().any(|p| p == "/schematics")));
    assert!(encode(&doc, &Budget::default(), true).is_err());
}
