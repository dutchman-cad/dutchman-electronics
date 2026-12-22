//! Milestone 1 exit criteria, part one: the hand-sized valid and invalid examples cover every
//! object family, exact curves, unknown values, and references; neutral write and read are
//! semantically equal; canonical reserialization is byte-identical.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

mod common;

use std::collections::BTreeSet;

use common::*;
use dutchman_board_core::{finding_info, Budget, Registry, Severity, Stage, FINDING_CODES};
use dutchman_board_format_neutral::{decode, dump, encode};
use dutchman_board_model::{
    check, compare, Board, BodyMode, CompareOptions, Curve, DrillSpan, FillValidity, Plating,
    ViaType,
};
use serde_json::Value;

#[test]
fn the_valid_examples_are_the_expected_set() {
    assert_eq!(
        valid_names(),
        [
            "curves",
            "four-layer-vias",
            "minimal",
            "outline-arcs",
            "schematic-two-resistors",
            "tscircuit-connectivity",
            "tscircuit-envelope",
            "tscircuit-shapes",
            "two-layer-board",
            "unknown-values"
        ]
    );
}

#[test]
fn every_valid_example_decodes_and_has_no_findings() {
    let budget = Budget::default();
    for name in valid_names() {
        let doc = decode_valid(&name);
        let report = check(&doc, &budget).unwrap();
        assert!(
            report.findings.is_empty(),
            "{name}: unexpected findings {:?}",
            report.findings
        );
        for note in &report.notes {
            assert_eq!(note.stage, Stage::Check, "{name}");
            Registry::core()
                .check_note(note)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

#[test]
fn every_valid_example_round_trips_equal_and_canonical_bytes_are_a_fixed_point() {
    let budget = Budget::default();
    for name in valid_names() {
        let doc = decode_valid(&name);
        let first = encode(&doc, &budget).unwrap();
        let again = decode(&first.bytes, &budget).unwrap().document;
        assert_eq!(
            doc, again,
            "{name}: the decoded document differs after a write and read"
        );
        let comparison = compare(&doc, &again, &CompareOptions::default(), &budget).unwrap();
        assert!(comparison.equal, "{name}: {:?}", comparison.differences);
        let second = encode(&again, &budget).unwrap();
        assert_eq!(
            first.bytes, second.bytes,
            "{name}: canonical bytes changed on reserialization"
        );
        assert_eq!(first.sha256, second.sha256, "{name}");
        assert_ne!(
            first.bytes.first(),
            Some(&0xEF),
            "{name}: no byte order mark"
        );
        assert!(
            !first.bytes.contains(&b'\n'),
            "{name}: no insignificant whitespace"
        );
    }
}

#[test]
fn the_digest_is_of_the_canonical_bytes_and_is_not_stored_in_the_document() {
    let budget = Budget::default();
    let doc = decode_valid("two-layer-board");
    let encoded = encode(&doc, &budget).unwrap();
    assert_eq!(
        encoded.sha256,
        dutchman_board_format_neutral::sha256_hex(&encoded.bytes)
    );
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert!(!text.contains(&encoded.sha256));
}

/// Every collection a board can hold, so a new object family forces an example to be added.
const BOARD_FAMILIES: &[&str] = &[
    "appearance",
    "barcodes",
    "bodies",
    "boundary",
    "components",
    "copper_regions",
    "dimensions",
    "drills",
    "footprints",
    "frame",
    "frames",
    "graphics",
    "groups",
    "keepouts",
    "layers",
    "netclasses",
    "nets",
    "routes",
    "rules",
    "stackup",
    "tables",
    "texts",
    "variants",
    "vias",
    "zones",
];

#[test]
fn the_full_example_uses_every_object_family() {
    let value = valid_value("two-layer-board");
    let board = &value["boards"]["b1"];
    for family in BOARD_FAMILIES {
        let entry = &board[*family];
        let present = match entry {
            Value::Object(map) => !map.is_empty(),
            Value::Array(items) => !items.is_empty(),
            Value::Null => false,
            _ => true,
        };
        assert!(present, "the full example has no {family}");
    }
    for family in ["resources", "source_fidelity", "extensions", "notes"] {
        let present = match &value[family] {
            Value::Object(map) => !map.is_empty(),
            Value::Array(items) => !items.is_empty(),
            _ => false,
        };
        assert!(present, "the full example has no {family}");
    }
    // A new field of the board must be listed above, and so must get an example.
    let all = serde_json::to_value(Board::default()).unwrap();
    for key in all.as_object().unwrap().keys() {
        assert!(
            BOARD_FAMILIES.contains(&key.as_str()),
            "board field {key} is not in the family list"
        );
    }
}

#[test]
fn the_full_example_names_every_pad_shape_and_drill_profile() {
    let text = String::from_utf8(read("valid/two-layer-board.json")).unwrap();
    for needle in [
        "\"circle\"",
        "\"oval\"",
        "\"rectangle\"",
        "\"rounded_rectangle\"",
        "\"chamfered_rectangle\"",
        "\"trapezoid\"",
        "\"polygon\"",
        "\"custom\"",
        "\"no_copper\"",
        "\"round\"",
        "\"slot\"",
        "\"square\"",
        "\"backdrill\"",
        "\"fixed\"",
        "\"profile\"",
        "\"sphere\"",
        "\"extrusion\"",
        "\"mesh\"",
        "\"model\"",
        "\"stroke\"",
        "\"true_type\"",
    ] {
        assert!(
            text.contains(needle),
            "the full example never uses {needle}"
        );
    }
}

#[test]
fn the_curve_example_keeps_every_curve_family_exact() {
    let doc = decode_valid("curves");
    let board = doc.boards.get("b1").unwrap();
    let mut seen = BTreeSet::new();
    for graphic in board.graphics.values() {
        if let dutchman_board_model::GraphicGeometry::Path { path } = &graphic.geometry {
            for used in path {
                seen.insert(match &used.curve {
                    Curve::Line { .. } => "line",
                    Curve::Circle { .. } => "circle",
                    Curve::Arc { .. } => "arc",
                    Curve::Ellipse { .. } => "ellipse",
                    Curve::EllipticalArc { .. } => "elliptical_arc",
                    Curve::QuadraticBezier { .. } => "quadratic_bezier",
                    Curve::CubicBezier { .. } => "cubic_bezier",
                    Curve::Spline { .. } => "spline",
                });
            }
        }
    }
    let want: BTreeSet<&str> = [
        "line",
        "circle",
        "arc",
        "ellipse",
        "elliptical_arc",
        "quadratic_bezier",
        "cubic_bezier",
        "spline",
    ]
    .into_iter()
    .collect();
    assert_eq!(seen, want);
    // The spline keeps its degree, weights, knots, and trimmed interval.
    let trimmed = board.graphics.get("g_spline").unwrap();
    let dutchman_board_model::GraphicGeometry::Path { path } = &trimmed.geometry else {
        panic!("g_spline is not a path");
    };
    assert_eq!(path.first().unwrap().interval, Some([0.2, 0.8]));
    match &path.first().unwrap().curve {
        Curve::Spline {
            degree,
            control_points,
            weights,
            knots,
            ..
        } => {
            assert_eq!(*degree, 3);
            assert_eq!(control_points.len(), 5);
            assert_eq!(weights.as_deref(), Some(&[1.0, 1.0, 2.0, 1.0, 1.0][..]));
            assert_eq!(knots, &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0]);
        }
        other => panic!("not a spline: {other:?}"),
    }
}

#[test]
fn the_outline_example_keeps_arcs_and_a_full_circle_and_two_islands() {
    let doc = decode_valid("outline-arcs");
    let board = doc.boards.get("b1").unwrap();
    assert_eq!(board.boundary.len(), 2, "two separate material islands");
    let outer = &board.boundary.first().unwrap().outer;
    let arcs = outer
        .iter()
        .filter(|u| matches!(u.curve, Curve::Arc { .. }))
        .count();
    assert_eq!(arcs, 4, "the four rounded corners stay arcs");
    let hole = board.boundary.first().unwrap().holes.first().unwrap();
    assert!(
        matches!(hole.first().unwrap().curve, Curve::Circle { .. }),
        "the cutout stays a full circle"
    );
    assert!(
        hole.first().unwrap().reversed,
        "the cutout is traversed clockwise"
    );
    // Re-encoding does not turn the arcs into segments.
    let bytes = encode(&doc, &Budget::default()).unwrap().bytes;
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.matches("\"type\":\"arc\"").count(), 4);
    assert_eq!(text.matches("\"type\":\"circle\"").count(), 1);
}

#[test]
fn unknown_values_stay_unknown_through_a_round_trip() {
    let budget = Budget::default();
    let doc = decode_valid("unknown-values");
    let board = doc.boards.get("b1").unwrap();
    assert!(board.stackup.is_none(), "unknown stack stays absent");
    let component = board.components.get("c1").unwrap();
    assert_eq!(component.body_mode, BodyMode::Unknown);
    assert!(component.models.is_empty());
    assert_eq!(component.fitted, None);
    assert_eq!(
        component.locked, None,
        "an absent lock flag means unknown, not unlocked"
    );
    let via = board.vias.get("v1").unwrap();
    assert_eq!(via.via_type, ViaType::Unknown);
    assert_eq!(
        via.span, None,
        "an unknown span is never turned into a through hole"
    );
    let drill = board
        .footprints
        .get("fp")
        .unwrap()
        .pads
        .get("p1")
        .unwrap()
        .drills
        .first()
        .unwrap();
    assert_eq!(drill.span, DrillSpan::Unknown);
    assert_eq!(drill.plating, Plating::Unknown);
    assert_eq!(
        board
            .zones
            .get("z1")
            .unwrap()
            .fill
            .as_ref()
            .unwrap()
            .validity,
        FillValidity::Unknown
    );
    assert_eq!(
        board
            .texts
            .get("t1")
            .unwrap()
            .expression
            .as_ref()
            .unwrap()
            .resolved,
        None
    );

    let value: Value = serde_json::from_slice(&encode(&doc, &budget).unwrap().bytes).unwrap();
    let b = &value["boards"]["b1"];
    assert!(b.get("stackup").is_none());
    assert!(b["components"]["c1"].get("fitted").is_none());
    assert!(b["components"]["c1"].get("locked").is_none());
    assert!(b["vias"]["v1"].get("span").is_none());
    assert!(b["vias"]["v1"]
        .get("net")
        .is_some_and(|n| n["state"] == "unknown"));

    let notes: BTreeSet<String> = check(&doc, &budget)
        .unwrap()
        .notes
        .into_iter()
        .map(|n| n.code)
        .collect();
    for code in [
        "layer.unmapped",
        "resource.unresolved",
        "text.variable_unresolved",
        "zone.fill_stale",
    ] {
        assert!(notes.contains(code), "missing note {code}: {notes:?}");
    }
}

#[test]
fn the_full_example_reports_the_notes_validation_derives() {
    let doc = decode_valid("two-layer-board");
    let report = check(&doc, &Budget::default()).unwrap();
    let codes: BTreeSet<&str> = report.notes.iter().map(|n| n.code.as_str()).collect();
    let want: BTreeSet<&str> = [
        "layer.unmapped",
        "rule.opaque_retained",
        "source.opaque_retained",
        "text.variable_unresolved",
        "zone.fill_stale",
    ]
    .into_iter()
    .collect();
    assert_eq!(codes, want);
    assert!(report.notes.iter().all(|n| n.severity >= Severity::Info));
    // The document's own note is carried untouched.
    assert_eq!(doc.notes.len(), 1);
    assert_eq!(doc.notes.first().unwrap().code, "legacy.unclassified");
}

#[test]
fn a_document_without_a_schematic_is_written_without_the_field() {
    let budget = Budget::default();
    for name in valid_names() {
        let doc = decode_valid(&name);
        let value: Value = serde_json::from_slice(&encode(&doc, &budget).unwrap().bytes).unwrap();
        assert_eq!(
            value.get("schematics").is_some(),
            name == "schematic-two-resistors",
            "{name}"
        );
    }
}

#[test]
fn every_invalid_case_decodes_and_is_flagged_with_its_stable_code() {
    let budget = Budget::default();
    let cases = invalid_cases();
    assert!(cases.len() >= 80, "only {} invalid cases", cases.len());
    let mut names = BTreeSet::new();
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        assert!(
            names.insert(name.to_string()),
            "case name {name} is used twice"
        );
        let expect = case["expect"].as_str().unwrap();
        let bytes = serde_json::to_vec(&invalid_value(case)).unwrap();
        let decoded = decode(&bytes, &budget)
            .unwrap_or_else(|e| panic!("{name}: the shape is not valid: {e}"));
        let report = check(&decoded.document, &budget).unwrap();
        assert!(
            report.findings.iter().any(|f| f.code == expect),
            "{name}: expected {expect}, got {:?}",
            report.findings
        );
        for finding in &report.findings {
            assert!(
                finding_info(&finding.code).is_some(),
                "{name}: unregistered finding code {}",
                finding.code
            );
            assert!(
                finding.path.starts_with('/') || finding.path.is_empty(),
                "{name}: {}",
                finding.path
            );
        }
        // Structure that is not valid never converts: encode refuses, while dump still inspects.
        let refusal = encode(&decoded.document, &budget).unwrap_err();
        assert_eq!(refusal.code, "encode.invalid_document", "{name}");
        dump(&decoded.document, &budget).unwrap_or_else(|e| panic!("{name}: dump refused: {e}"));
    }
}

#[test]
fn the_invalid_cases_cover_every_finding_code_json_can_reach() {
    let covered: BTreeSet<String> = invalid_cases()
        .iter()
        .map(|c| c["expect"].as_str().unwrap().to_string())
        .collect();
    // These need a value or a field that JSON cannot carry or the decoder already refuses; the
    // model tests cover them.
    let elsewhere = [
        "document.format",
        "document.version",
        "document.units",
        "document.tolerance",
        "number.not_finite",
    ];
    for info in FINDING_CODES {
        assert!(
            covered.contains(info.code) || elsewhere.contains(&info.code),
            "no invalid example for finding code {}",
            info.code
        );
    }
    for code in &covered {
        assert!(
            finding_info(code).is_some(),
            "case expects unregistered code {code}"
        );
    }
}

#[test]
fn the_invalid_cases_cover_every_object_family() {
    let families: BTreeSet<String> = invalid_cases()
        .iter()
        .map(|c| c["family"].as_str().unwrap().to_string())
        .collect();
    for family in [
        "project",
        "boundary",
        "layers",
        "stackup",
        "nets",
        "rules",
        "pads",
        "drills",
        "components",
        "variants",
        "groups",
        "routes",
        "vias",
        "zones",
        "copper_regions",
        "keepouts",
        "texts",
        "graphics",
        "frames",
        "tables",
        "barcodes",
        "dimensions",
        "bodies",
        "appearance",
        "resources",
        "fidelity",
        "extensions",
        "notes",
        "schematics",
    ] {
        assert!(families.contains(family), "no invalid example for {family}");
    }
}

#[test]
fn a_reference_by_name_or_position_never_stands_in_for_an_id() {
    // Renaming a net does not break a pad that refers to the net by its ID.
    let mut value = valid_value("two-layer-board");
    value["boards"]["b1"]["nets"]["n_vcc"]["net_name"] = Value::String("RENAMED".into());
    let bytes = serde_json::to_vec(&value).unwrap();
    let doc = decode(&bytes, &Budget::default()).unwrap().document;
    assert!(check(&doc, &Budget::default()).unwrap().findings.is_empty());
    // A duplicate designator is a finding; it does not merge the components.
    let mut value = valid_value("two-layer-board");
    value["boards"]["b1"]["components"]["c_u1"]["designator"] = Value::String("R1".into());
    let doc = decode(&serde_json::to_vec(&value).unwrap(), &Budget::default())
        .unwrap()
        .document;
    assert_eq!(doc.boards.get("b1").unwrap().components.len(), 2);
}
