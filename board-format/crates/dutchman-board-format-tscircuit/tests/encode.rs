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
