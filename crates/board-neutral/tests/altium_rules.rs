//! Altium design rules in the neutral document, against the boards' README.txt numbers.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, ReadOutcome, RuleConstraint};
use dutchman_board_core::{Budget, Note, Severity};
use dutchman_board_model::{Constraint, Document, Rule, Selector};
use std::path::Path;

fn read(name: &str) -> ReadOutcome {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join(name)).unwrap())
        .unwrap()
}

fn convert(source: &ReadOutcome) -> Document {
    board_neutral::convert(&source.board, &source.notes).unwrap()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 0.001, "{a} != {b}");
}

fn rule<'a>(doc: &'a Document, name: &str) -> Option<&'a Rule> {
    let rules = &doc.boards["board"].rules;
    rules.values().find(|r| r.name.as_deref() == Some(name))
}

fn records(doc: &Document) -> &Vec<serde_json::Value> {
    doc.extensions[board_neutral::SOURCE_RULES].value["rules"]
        .as_array()
        .unwrap()
}

/// The one note that names this rule.
fn note<'a>(doc: &'a Document, name: &str) -> &'a Note {
    let start = format!("{name} (");
    let found: Vec<_> = doc
        .notes
        .iter()
        .filter(|n| n.code == "rule.opaque_retained")
        .filter(|n| n.objects.iter().any(|o| o.starts_with(&start)))
        .collect();
    assert_eq!(found.len(), 1, "{name}");
    found[0]
}

#[test]
fn board_wide_rules_keep_their_recorded_numbers() {
    // README.txt, dense-board: width 0.150 to 0.500 (0.200 preferred), clearance 0.254,
    // hole size up to 3.500.
    let doc = convert(&read("dense-board.PcbDoc"));
    assert_eq!(doc.boards["board"].rules.len(), 3);
    let width = rule(&doc, "Width").unwrap();
    assert_eq!(width.scope, [Selector::All]);
    assert_eq!(width.priority, Some(-1));
    assert_eq!(width.attributes["source_kind"], "Width");
    assert_eq!(width.attributes["source_scope"], "All; All");
    let Constraint::TrackWidth {
        min: Some(min),
        preferred: Some(preferred),
        max: Some(max),
    } = width.constraint
    else {
        panic!("{:?}", width.constraint)
    };
    near(min, 0.150);
    near(preferred, 0.200);
    near(max, 0.500);
    let clearance = rule(&doc, "Clearance").unwrap();
    assert_eq!(clearance.scope, [Selector::All]);
    let Constraint::Clearance { min } = clearance.constraint else {
        panic!("{:?}", clearance.constraint)
    };
    near(min, 0.254);
    let hole = rule(&doc, "HoleSize").unwrap();
    assert_eq!(hole.scope, [Selector::All]);
    let Constraint::HoleSize {
        min: Some(min),
        max: Some(max),
    } = hole.constraint
    else {
        panic!("{:?}", hole.constraint)
    };
    near(min, 0.0254);
    near(max, 3.5);
}

#[test]
fn a_width_that_differs_by_layer_leaves_only_the_shared_values() {
    let mut source = read("dense-board.PcbDoc");
    for rule in &mut source.board.design_rules {
        if let Some(RuleConstraint::TrackWidth { max, .. }) = &mut rule.constraint {
            *max = None;
        }
    }
    let doc = convert(&source);
    let Constraint::TrackWidth {
        min: Some(min),
        preferred: Some(_),
        max: None,
    } = rule(&doc, "Width").unwrap().constraint
    else {
        panic!("{:?}", rule(&doc, "Width"))
    };
    near(min, 0.150);
    let note = note(&doc, "Width");
    assert_eq!(note.severity, Severity::Info);
    assert!(note.message.contains("differ by layer"), "{}", note.message);
    // The source record keeps what the neutral rule leaves out.
    let record = records(&doc).iter().find(|r| r["name"] == "Width").unwrap();
    assert!(record["fields"]["MAXLIMIT"].is_string());
}

#[test]
fn unread_rules_keep_their_record_and_get_a_note() {
    let source = read("dense-board.PcbDoc");
    let doc = convert(&source);
    let records = records(&doc);
    assert_eq!(records.len(), source.board.design_rules.len());
    for name in ["RoutingVias", "DiffPairsRouting", "HoleToHoleClearance"] {
        assert!(rule(&doc, name).is_none(), "{name}");
        assert_eq!(note(&doc, name).severity, Severity::Info);
        let record = records.iter().find(|r| r["name"] == name).unwrap();
        assert_eq!(record["fields"]["RULEKIND"], name);
        assert!(record.get("rule").is_none(), "{name}");
    }
    // Every rule is either a neutral rule or named by exactly one note.
    let retained: u64 = doc
        .notes
        .iter()
        .filter(|n| n.code == "rule.opaque_retained")
        .map(|n| n.count)
        .sum();
    let typed = records.iter().filter(|r| r.get("rule").is_some()).count();
    assert_eq!(typed, 3);
    assert_eq!(usize::try_from(retained).unwrap() + typed, records.len());
}

#[test]
fn a_narrower_scope_never_becomes_a_board_wide_rule() {
    // README.txt, plane-polygon-connect: PlaneConnect_N is for the free pad N only.
    let doc = convert(&read("plane-polygon-connect.PcbDoc"));
    assert!(rule(&doc, "PlaneConnect_N").is_none());
    let objects = &note(&doc, "PlaneConnect_N").objects;
    let label = "PlaneConnect_N (PlaneConnect): IsPad And (Name = 'Free-N'); All";
    assert!(objects.iter().any(|o| o == label), "{objects:?}");

    // The recorded width rule with a scope no board shows, beside the one for every object.
    let mut source = read("dense-board.PcbDoc");
    let rules = &mut source.board.design_rules;
    let mut narrow = rules.iter().find(|r| r.name == "Width").unwrap().clone();
    narrow.name = "Width_GND".into();
    narrow.scopes = vec!["InNet('GND')".into(), "All".into()];
    narrow.board_wide = false;
    let mut off = narrow.clone();
    off.name = "Width_off".into();
    off.board_wide = true;
    off.enabled = false;
    rules.extend([narrow, off]);
    let doc = convert(&source);
    assert_eq!(doc.boards["board"].rules.len(), 3);
    assert_eq!(note(&doc, "Width_GND").severity, Severity::Degraded);
    assert_eq!(note(&doc, "Width_off").severity, Severity::Info);
}

#[test]
fn rules_survive_the_neutral_file() {
    let doc = convert(&read("dense-board.PcbDoc"));
    let budget = Budget::default();
    let bytes = dutchman_board_format_neutral::encode(&doc, &budget)
        .unwrap()
        .bytes;
    let back: Document = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(back.boards["board"].rules, doc.boards["board"].rules);
    assert_eq!(back.extensions, doc.extensions);
}

#[test]
fn a_reader_without_rules_adds_nothing() {
    let mut source = read("one-track.PcbDoc");
    source.board.design_rules.clear();
    let doc = convert(&source);
    assert!(doc.extensions.is_empty());
    assert!(doc.boards["board"].rules.is_empty());
}
