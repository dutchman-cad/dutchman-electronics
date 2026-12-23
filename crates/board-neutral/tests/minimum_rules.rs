//! Rules for the distance between holes, the ring around a hole, and the distance from the
//! board's edge, on a board whose own rules its README.txt records.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, DesignRule, InputFormat, RuleConstraint};
use dutchman_board_core::Budget;
use dutchman_board_model::{BoardMinimum, Constraint, Document};
use serde_json::Value;
use std::path::Path;

fn dense_board() -> Board {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join("dense-board.PcbDoc")).unwrap())
        .unwrap()
        .board
}

/// A rule for every object, of a kind of its own.
fn add(board: &mut Board, name: &str, kind: &str, priority: i32, constraint: RuleConstraint) {
    board.design_rules.push(DesignRule {
        name: name.into(),
        kind: kind.into(),
        scopes: vec!["All".into(), "All".into()],
        board_wide: true,
        enabled: true,
        priority: Some(priority),
        constraint: Some(constraint),
        ..DesignRule::default()
    });
}

fn convert(board: &Board) -> Document {
    board_neutral::convert(board, &[]).unwrap()
}

fn minimums(doc: &Document) -> Value {
    let project = dutchman_board_format_kicad::encode_project(
        doc,
        "dense-board.kicad_pro",
        &Budget::default(),
        false,
    )
    .unwrap();
    let project: Value = serde_json::from_slice(&project.bytes).unwrap();
    project["board"]["design_settings"]["rules"].clone()
}

fn named<'a>(doc: &'a Document, name: &str) -> Option<&'a Constraint> {
    let rules = &doc.boards["board"].rules;
    let found = rules.values().find(|r| r.name.as_deref() == Some(name));
    found.map(|r| &r.constraint)
}

fn near(value: &Value, want: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - want).abs() <= 0.001, "{value} != {want}");
}

#[test]
fn each_kind_reaches_the_document_and_the_kicad_project() {
    let mut board = dense_board();
    // README.txt, dense-board: vias 0.600 with a hole of 0.300, so their ring is 0.150.
    add(
        &mut board,
        "Ring",
        "MinimumAnnularRing",
        -1,
        RuleConstraint::AnnularRing { min: 0.12 },
    );
    add(
        &mut board,
        "Edge",
        "BoardOutlineClearance",
        -1,
        RuleConstraint::EdgeClearance { min: 0.2 },
    );
    let doc = convert(&board);
    // The board's own rule, at Altium's 10 mil.
    let holes = named(&doc, "HoleToHoleClearance").and_then(Constraint::as_board_minimum);
    assert!(
        matches!(holes, Some((BoardMinimum::HoleToHole, mm)) if (mm - 0.254).abs() <= 0.001),
        "{holes:?}"
    );
    assert_eq!(
        named(&doc, "Ring").and_then(Constraint::as_board_minimum),
        Some((BoardMinimum::AnnularRing, 0.12))
    );
    assert_eq!(
        named(&doc, "Edge"),
        Some(&Constraint::EdgeClearance { min: 0.2 })
    );
    let findings = dutchman_board_model::validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    let written = minimums(&doc);
    near(&written["min_hole_to_hole"], 0.254);
    near(&written["min_via_annular_width"], 0.12);
    near(&written["min_copper_edge_clearance"], 0.2);
}

#[test]
fn a_rule_that_is_off_or_ranked_below_another_is_not_set() {
    let mut board = dense_board();
    add(
        &mut board,
        "off",
        "MinimumAnnularRing",
        0,
        RuleConstraint::AnnularRing { min: 0.14 },
    );
    board.design_rules.last_mut().unwrap().enabled = false;
    add(
        &mut board,
        "low",
        "MinimumAnnularRing",
        -2,
        RuleConstraint::AnnularRing { min: 0.13 },
    );
    add(
        &mut board,
        "high",
        "MinimumAnnularRing",
        -1,
        RuleConstraint::AnnularRing { min: 0.11 },
    );
    let doc = convert(&board);
    assert!(named(&doc, "off").is_none() && named(&doc, "low").is_none());
    near(&minimums(&doc)["min_via_annular_width"], 0.11);
    assert!(doc
        .notes
        .iter()
        .any(|n| n.message.contains("ranks above")
            && n.objects.iter().any(|o| o.starts_with("low ("))));
}

#[test]
fn the_note_names_the_kinds_that_are_left() {
    let doc = convert(&dense_board());
    let note = doc
        .notes
        .iter()
        .find(|n| n.message.contains("we cannot read yet"))
        .unwrap();
    assert!(note.message.contains("routing vias"), "{}", note.message);
    assert!(
        note.message.contains("diff pairs routing"),
        "{}",
        note.message
    );
    assert!(!note.message.contains("hole to hole"), "{}", note.message);

    let mut board = dense_board();
    let mut hostile = board.design_rules[0].clone();
    hostile.kind = "\u{7}".repeat(100_000);
    hostile.constraint = None;
    hostile.board_wide = true;
    hostile.enabled = true;
    board.design_rules = vec![hostile];
    let doc = convert(&board);
    assert!(doc
        .notes
        .iter()
        .any(|n| n.message.ends_with("The kinds are: another kind.")));
}
