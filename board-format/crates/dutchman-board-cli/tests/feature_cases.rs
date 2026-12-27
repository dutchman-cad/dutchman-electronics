#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
//! `feature-cases.json`: small documents with one feature each. The fuzz target
//! `neutral_document` starts from them, so each one must be valid and get through both writers.

#[path = "../../dutchman-board-format-neutral/tests/common/mod.rs"]
mod common;

use std::collections::BTreeMap;

use dutchman_board_core::Budget;
use dutchman_board_format_kicad::{encode_with_project_and_models, encode_zone_rules};
use dutchman_board_format_neutral::decode;
use dutchman_board_model::validate;
use serde_json::Value;

/// What the KiCad writer makes of one case: the board, the project, and the custom rules.
struct Written {
    board: String,
    project: String,
    rules: String,
    models: usize,
}

/// Every case by its name, written with limits no larger than those of the fuzz target.
#[allow(unreachable_code)]
fn written() -> BTreeMap<String, Written> {
    let budget = Budget {
        max_input_bytes: 32 * 1024,
        max_string_bytes: 4096,
        max_output_bytes: 16 * 1024 * 1024,
        max_work_units: 100_000,
        ..Budget::default()
    };
    let cases: Value = serde_json::from_slice(&common::read("feature-cases.json")).unwrap();
    let mut all = BTreeMap::new();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let bytes = serde_json::to_vec(&common::invalid_value(case)).unwrap();
        let document = decode(&bytes, &budget).unwrap().document;
        let findings = validate(&document, &budget).unwrap();
        assert!(findings.is_empty(), "{name}: {findings:?}");

        dutchman_board_format_tscircuit::encode_with_models(&document, &budget, false)
            .unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"));
        // Probe only: the work each case needs.
        for work in (0..200).map(|i| 1000.0 * 1.1_f64.powi(i)) {
            let tried = Budget {
                max_work_units: work as u64,
                ..budget.clone()
            };
            if encode_with_project_and_models(&document, "a.kicad_pro", &tried, false).is_ok() {
                eprintln!("panicked at NEEDS {name}: {work:.0}");
                break;
            }
        }
        let budget = Budget {
            max_work_units: 100_000_000,
            ..budget.clone()
        };
        let budget = &budget;
        let (board, project, models) =
            encode_with_project_and_models(&document, "a.kicad_pro", budget, false)
                .unwrap_or_else(|refusal| panic!("{name}: {refusal:?}"));
        let rules = encode_zone_rules(&document, &board, &project, budget).unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        let written = Written {
            board: text(board.bytes),
            project: text(project.bytes),
            rules: rules.map_or_else(String::new, |rules| text(rules.bytes)),
            models: models.len(),
        };
        assert!(all.insert(name.to_string(), written).is_none(), "{name}");
    }
    panic!("PROBE END");
}

#[test]
fn every_case_is_valid_and_shows_its_feature_to_the_writers() {
    let all = written();
    let has = |name: &str, words: &[&str]| {
        let board = &all[name].board;
        for word in words {
            assert!(board.contains(word), "{name}: {word} is not in\n{board}");
        }
    };
    has(
        "part-fields",
        &["\"10k\"", "EXAMPLE-1", "(net_tie_pad_groups"],
    );
    has(
        "component-classes",
        &["(component_classes (class \"FAST, 1\") (class \"POWER\"))"],
    );
    has(
        "dimensions",
        &["(dimension (type aligned)", "(dimension (type center)"],
    );
    has("layer-stack", &["(stackup", "addsublayer", "ENIG"]);
    has("mask-and-paste-margins", &["(tenting "]);
    has("models-of-no-part", &["bodies_of_no_part"]);
    assert_eq!(all["models-of-no-part"].models, 1);
    has("zones-without-a-fill", &["(zone "]);
    assert!(!all["zones-without-a-fill"]
        .board
        .contains("(filled_polygon"));

    let rules = &all["pairs-and-class-rules"];
    for word in ["\"USB\"", "\"SLOW\"", "min_hole_to_hole", "silk_overlap"] {
        assert!(rules.project.contains(word), "{word}: {}", rules.project);
    }
    for word in ["A.hasNetclass('USB')", "A.NetName == 'GND'"] {
        assert!(rules.rules.contains(word), "{word}: {}", rules.rules);
    }
}
