//! The semantic validator on documents built in code: the checks that need a value JSON cannot
//! carry (not a number, an unsupported version) and the guarantees about its reports.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use dutchman_board_core::{Budget, Disposition, Note, Registry, Severity, Stage};
use dutchman_board_model::{
    check, validate, Board, Document, Layer, LayerKind, Point, Region, Side, FORMAT, FORMAT_VERSION,
};
use serde_json::json;

fn codes(doc: &Document) -> Vec<String> {
    validate(doc, &Budget::default())
        .unwrap()
        .into_iter()
        .map(|f| f.code)
        .collect()
}

fn with_board(f: impl FnOnce(&mut Board)) -> Document {
    let mut doc = Document::new("p");
    let mut board = Board::default();
    board.layers.insert(
        "top".into(),
        serde_json::from_value::<Layer>(json!({ "kind": "copper", "side": "top" })).unwrap(),
    );
    f(&mut board);
    doc.boards.insert("b".into(), board);
    doc
}

#[test]
fn an_empty_document_is_valid() {
    let doc = Document::new("p");
    assert_eq!(
        (doc.format.as_str(), doc.format_version.as_str()),
        (FORMAT, FORMAT_VERSION)
    );
    assert!(codes(&doc).is_empty());
    let report = check(&doc, &Budget::default()).unwrap();
    assert!(report.findings.is_empty() && report.notes.is_empty());
    assert_eq!(report.report_version, "1");
}

#[test]
fn the_envelope_is_checked() {
    let mut doc = Document::new("p");
    doc.format = "other.pcb".into();
    assert_eq!(codes(&doc), ["document.format"]);

    let mut doc = Document::new("p");
    doc.format_version = "2.0".into();
    assert_eq!(codes(&doc), ["document.version"]);

    let mut doc = Document::new("p");
    doc.units.length = "inch".into();
    assert_eq!(codes(&doc), ["document.units"]);

    let mut doc = Document::new("p");
    doc.units.angle = "radian".into();
    assert_eq!(codes(&doc), ["document.units"]);

    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let mut doc = Document::new("p");
        doc.tolerances.linear = bad;
        assert_eq!(codes(&doc), ["document.tolerance"], "{bad}");
        let mut doc = Document::new("p");
        doc.tolerances.angular = bad;
        assert_eq!(codes(&doc), ["document.tolerance"], "{bad}");
    }
}

#[test]
fn numbers_that_are_not_finite_are_findings_everywhere_they_can_hide() {
    let nan = f64::NAN;
    let doc = with_board(|b| b.frame.origin = Point::new(nan, 0.0));
    assert!(codes(&doc).contains(&"number.not_finite".to_string()));

    let doc = with_board(|b| {
        b.boundary
            .push(Region::rectangle(0.0, 0.0, f64::INFINITY, 1.0));
    });
    assert!(codes(&doc).contains(&"number.not_finite".to_string()));

    let doc = with_board(|b| {
        let mut text: dutchman_board_model::Text = serde_json::from_value(json!({
            "text": "x", "layer": "top", "anchor": "center", "position": {"x": 0, "y": 0}, "size": 1
        }))
        .unwrap();
        text.rotation = f64::NEG_INFINITY;
        b.texts.insert("t".into(), text);
    });
    assert!(codes(&doc).contains(&"number.not_finite".to_string()));
}

#[test]
fn coordinates_beyond_the_limit_are_findings_but_the_limit_itself_is_allowed() {
    let at_limit = with_board(|b| b.frame.origin = Point::new(100_000.0, -100_000.0));
    assert!(codes(&at_limit).is_empty());
    let beyond = with_board(|b| b.frame.origin = Point::new(100_000.000_001, 0.0));
    assert_eq!(codes(&beyond), ["coordinate.range"]);
}

#[test]
fn every_problem_is_reported_not_only_the_first() {
    let mut doc = with_board(|b| {
        b.layers.insert(
            "empty".into(),
            serde_json::from_value(
                json!({ "kind": "mechanical", "side": "none", "paired_layer": "ghost" }),
            )
            .unwrap(),
        );
    });
    doc.format_version = "9".into();
    doc.project.id = String::new();
    let found = codes(&doc);
    for want in ["document.version", "id.empty", "ref.missing"] {
        assert!(
            found.iter().any(|c| c == want),
            "{want} missing from {found:?}"
        );
    }
}

#[test]
fn reports_are_sorted_and_repeatable() {
    let mut doc = with_board(|_| {});
    doc.project.id = String::new();
    doc.format = "x".into();
    let a = check(&doc, &Budget::default()).unwrap();
    let b = check(&doc, &Budget::default()).unwrap();
    assert_eq!(a, b);
    let mut sorted = a.findings.clone();
    sorted.sort();
    assert_eq!(a.findings, sorted);
    assert_eq!(a.findings.len(), 2);
}

#[test]
fn an_unmapped_layer_is_a_note_not_a_finding() {
    let doc = with_board(|b| {
        b.layers.insert(
            "mystery".into(),
            Layer {
                name: None,
                attributes: Default::default(),
                source_ref: None,
                locked: None,
                source_id: Some("Layer 31".into()),
                kind: LayerKind::Unclassified,
                side: Side::None,
                roles: Default::default(),
                paired_layer: None,
                copper_type: None,
                polarity: None,
                mapping_origin: None,
            },
        );
    });
    let report = check(&doc, &Budget::default()).unwrap();
    assert!(report.findings.is_empty());
    let note = report
        .notes
        .iter()
        .find(|n| n.code == "layer.unmapped")
        .unwrap();
    assert_eq!(
        (note.severity, note.disposition, note.stage),
        (Severity::Degraded, Disposition::Unresolved, Stage::Check)
    );
    assert_eq!(note.objects, ["mystery"]);
    Registry::core().check_note(note).unwrap();
}

#[test]
fn a_note_stored_in_the_document_is_held_to_the_registry() {
    let mut doc = Document::new("p");
    doc.notes.push(Note::new(
        "source.unsupported_dropped",
        Stage::Decode,
        "a record was left out",
    ));
    assert!(codes(&doc).is_empty());
    let mut demoted = Note::new("source.unsupported_dropped", Stage::Decode, "x");
    demoted.severity = Severity::Info;
    doc.notes.push(demoted);
    assert_eq!(codes(&doc), ["note.invalid"]);
}

#[test]
fn a_layer_cannot_be_paired_with_itself_or_across_a_missing_partner() {
    let doc = with_board(|b| {
        let mut layer = b.layers.get("top").unwrap().clone();
        layer.paired_layer = Some("top".into());
        b.layers.insert("top".into(), layer);
    });
    assert!(codes(&doc).contains(&"layer.pair".to_string()));
}

#[test]
fn unknown_pad_number_is_distinct_from_an_empty_number() {
    let mut doc = with_board(|b| {
        b.footprints.insert("fp".into(), serde_json::from_value(json!({"pads":{"p":{"position":{"x":0,"y":0},"padstack":{"layers":{"top":{"state":"shape","shape":{"type":"circle","diameter":1}}}}}}})).unwrap());
    });
    assert!(codes(&doc).is_empty());
    doc.boards
        .get_mut("b")
        .unwrap()
        .footprints
        .get_mut("fp")
        .unwrap()
        .pads
        .get_mut("p")
        .unwrap()
        .number = Some(String::new());
    assert!(codes(&doc).contains(&"id.empty".to_string()));
}

/// A document whose table has `n` zero column widths, each a finding, on the board `id`.
fn zero_widths(id: &str, n: usize) -> Document {
    let mut doc = Document::new("p");
    let board: Board = serde_json::from_value(json!({
        "layers": {"top": {"kind": "copper", "side": "top"}},
        "tables": {"t": {
            "layer": "top", "position": {"x": 0, "y": 0},
            "column_widths": vec![0; n], "row_heights": [], "rows": []
        }}
    }))
    .unwrap();
    doc.boards.insert(id.into(), board);
    doc
}

#[test]
fn a_long_id_is_not_repeated_whole_in_every_finding() {
    // 30,000 bytes of ID and 2,000 findings below it: 60 million bytes of paths when repeated.
    let findings = validate(
        &zero_widths(&"é/".repeat(10_000), 2_000),
        &Budget::default(),
    )
    .unwrap();
    assert_eq!(findings.len(), 2_000);
    let start = format!("/boards/{}...(30000 bytes)/tables/t/", "é~1".repeat(128));
    for finding in &findings {
        assert_eq!(finding.code, "dimension.not_positive");
        assert!(finding.path.starts_with(&start), "{}", finding.path);
    }
    // An ID of 256 characters is still written whole.
    let id = "x".repeat(256);
    let findings = validate(&zero_widths(&id, 1), &Budget::default()).unwrap();
    assert_eq!(
        findings[0].path,
        format!("/boards/{id}/tables/t/column_widths/0")
    );
}

#[test]
fn a_report_larger_than_the_output_limit_refuses() {
    let doc = zero_widths("b", 2_000);
    let budget = Budget {
        max_output_bytes: 50_000,
        ..Budget::default()
    };
    let err = check(&doc, &budget).unwrap_err();
    assert_eq!(
        (err.limit.as_str(), err.allowed),
        ("max_output_bytes", 50_000)
    );
    assert_eq!(codes(&doc).len(), 2_000);
}

#[test]
fn spline_work_counts_the_square_of_the_degree() {
    // The highest degree, 32, from 33 control points: each evaluation blends about 1,000 points.
    let knots = [vec![0; 33], vec![1; 33]].concat();
    let spline = json!({"curve": {
        "type": "spline", "degree": 32,
        "control_points": (0..33).map(|i| json!({"x": i, "y": 0})).collect::<Vec<_>>(),
        "knots": knots
    }});
    let route = |uses: usize| {
        with_board(|b| {
            let route = json!({
                "layer": "top", "path": vec![spline.clone(); uses],
                "width": {"type": "fixed", "width": 0.2}
            });
            b.routes
                .insert("r".into(), serde_json::from_value(route).unwrap());
        })
    };
    let budget = Budget {
        max_work_units: 1_000_000,
        ..Budget::default()
    };
    assert!(validate(&route(1), &budget).unwrap().is_empty());
    let err = validate(&route(200), &budget).unwrap_err();
    assert_eq!(err.limit, "max_work_units");
}

#[test]
fn a_contour_whose_area_overflows_has_no_winding() {
    // The ends meet within the tolerance, but the products of the area are infinite and their sum
    // is not a number.
    for reversed in [false, true] {
        let doc = with_board(|b| {
            let ellipse = json!({
                "curve": {"type": "ellipse", "center": {"x": 0, "y": 0}, "rx": 1e300, "ry": 1e9},
                "reversed": reversed
            });
            b.boundary
                .push(serde_json::from_value(json!({ "outer": [ellipse] })).unwrap());
        });
        assert_eq!(codes(&doc), ["region.winding"], "reversed: {reversed}");
    }
}
