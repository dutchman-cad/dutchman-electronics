//! Semantic comparison: exact by default, within a tolerance on request, never by wording,
//! and never confusing an exact arc with a faceted one.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

mod common;

use common::*;
use dutchman_board_core::{Budget, Disposition, Note, Severity, Stage};
use dutchman_board_format_neutral::decode;
use dutchman_board_model::{compare, CompareOptions, DifferenceKind, Document};
use serde_json::Value;

fn doc_from(value: &Value) -> Document {
    decode(&serde_json::to_vec(value).unwrap(), &Budget::default())
        .unwrap()
        .document
}

#[test]
fn identical_documents_are_equal() {
    let a = decode_valid("two-layer-board");
    let b = decode_valid("two-layer-board");
    let cmp = compare(&a, &b, &CompareOptions::default(), &Budget::default()).unwrap();
    assert!(cmp.equal);
    assert!(cmp.differences.is_empty());
    assert_eq!(cmp.omitted, 0);
}

#[test]
fn a_changed_number_is_found_exactly_and_within_a_tolerance() {
    let a = decode_valid("two-layer-board");
    let mut value = valid_value("two-layer-board");
    value["boards"]["b1"]["routes"]["r1"]["width"]["width"] = serde_json::json!(0.2500001);
    let b = doc_from(&value);
    let exact = compare(&a, &b, &CompareOptions::default(), &Budget::default()).unwrap();
    assert!(!exact.equal);
    assert_eq!(exact.differences.len(), 1);
    let difference = exact.differences.first().unwrap();
    assert_eq!(difference.path, "/boards/b1/routes/r1/width/width");
    assert_eq!(difference.kind, DifferenceKind::Value);
    let loose = CompareOptions {
        tolerance: 0.000001,
        ..CompareOptions::default()
    };
    assert!(compare(&a, &b, &loose, &Budget::default()).unwrap().equal);
    let tight = CompareOptions {
        tolerance: 0.00000001,
        ..CompareOptions::default()
    };
    assert!(!compare(&a, &b, &tight, &Budget::default()).unwrap().equal);
}

#[test]
fn a_faceted_arc_is_not_equal_to_the_arc() {
    let a = decode_valid("outline-arcs");
    let mut value = valid_value("outline-arcs");
    // Replace the first rounded corner with a straight chord between the same endpoints.
    value["boards"]["b1"]["boundary"][0]["outer"][1] = serde_json::json!({
        "curve": { "type": "line", "start": { "x": 38, "y": 0 }, "end": { "x": 40, "y": 2 } }
    });
    let b = doc_from(&value);
    let cmp = compare(
        &a,
        &b,
        &CompareOptions {
            tolerance: 1.0,
            ..CompareOptions::default()
        },
        &Budget::default(),
    )
    .unwrap();
    assert!(
        !cmp.equal,
        "a different curve type must differ even under a wide tolerance"
    );
    assert!(cmp
        .differences
        .iter()
        .any(|d| d.kind == DifferenceKind::Presence || d.kind == DifferenceKind::Type));
}

#[test]
fn the_same_geometry_in_another_path_order_is_not_equal() {
    let a = decode_valid("outline-arcs");
    let mut value = valid_value("outline-arcs");
    let outer = value["boards"]["b1"]["boundary"][0]["outer"]
        .as_array_mut()
        .unwrap();
    outer.swap(0, 2);
    let b = doc_from(&value);
    assert!(
        !compare(&a, &b, &CompareOptions::default(), &Budget::default())
            .unwrap()
            .equal
    );
}

#[test]
fn an_unknown_value_is_not_equal_to_a_known_one() {
    let a = decode_valid("unknown-values");
    let mut value = valid_value("unknown-values");
    value["boards"]["b1"]["components"]["c1"]["fitted"] = Value::Bool(true);
    let b = doc_from(&value);
    let cmp = compare(&a, &b, &CompareOptions::default(), &Budget::default()).unwrap();
    assert!(!cmp.equal);
    assert_eq!(
        cmp.differences.first().unwrap().kind,
        DifferenceKind::Presence
    );
}

#[test]
fn notes_compare_by_code_and_counts_and_never_by_wording() {
    let mut a = decode_valid("minimal");
    let mut b = decode_valid("minimal");
    let mut note =
        Note::new("layer.unmapped", Stage::Decode, "first wording").with_object("layer-1");
    note.count = 3;
    a.notes.push(note.clone());
    note.message = "completely different words".to_string();
    note.objects = vec!["other-layer".to_string()];
    b.notes.push(note.clone());
    let options = CompareOptions::default();
    let budget = Budget::default();
    assert!(compare(&a, &b, &options, &budget).unwrap().equal);

    note.count = 4;
    b.notes = vec![note.clone()];
    let cmp = compare(&a, &b, &options, &budget).unwrap();
    assert!(!cmp.equal);
    assert_eq!(cmp.differences.first().unwrap().kind, DifferenceKind::Notes);

    let mut other = Note::new("layer.unmapped", Stage::Decode, "x");
    other.count = 3;
    other.severity = Severity::Dropped;
    b.notes = vec![other];
    assert!(!compare(&a, &b, &options, &budget).unwrap().equal);

    let mut third = Note::new("layer.unmapped", Stage::Decode, "x");
    third.count = 3;
    third.disposition = Disposition::Unresolved;
    b.notes = vec![third];
    assert!(compare(&a, &b, &options, &budget).unwrap().equal);
}

#[test]
fn the_list_of_differences_is_bounded_and_the_rest_are_counted() {
    let a = decode_valid("two-layer-board");
    let mut value = valid_value("two-layer-board");
    let routes = value["boards"]["b1"]["routes"].as_object_mut().unwrap();
    for route in routes.values_mut() {
        route["layer"] = Value::String("fab".into());
    }
    value["boards"]["b1"]["vias"]["via1"]["position"]["x"] = serde_json::json!(99);
    value["boards"]["b1"]["vias"]["via1"]["position"]["y"] = serde_json::json!(98);
    let b = doc_from(&value);
    let options = CompareOptions {
        max_differences: 2,
        ..CompareOptions::default()
    };
    let cmp = compare(&a, &b, &options, &Budget::default()).unwrap();
    assert!(!cmp.equal);
    assert_eq!(cmp.differences.len(), 2);
    assert_eq!(cmp.omitted, 2, "four differences in all");
}

#[test]
fn comparison_work_is_budgeted() {
    let a = decode_valid("two-layer-board");
    let b = decode_valid("two-layer-board");
    let budget = Budget {
        max_work_units: 10,
        ..Budget::default()
    };
    let err = compare(&a, &b, &CompareOptions::default(), &budget).unwrap_err();
    assert_eq!(err.limit, "max_work_units");
}
