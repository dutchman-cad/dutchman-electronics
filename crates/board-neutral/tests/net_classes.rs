//! The net classes of a board in the neutral document and in the KiCad project file. The nets are
//! those of `small-board` and the widths those of `dense-board`, from their README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, DesignRule, InputFormat, NetClass};
use dutchman_board_core::{Budget, Note, Severity};
use dutchman_board_model::{Constraint, Document};
use serde_json::{json, Value};
use std::path::Path;

fn read(name: &str) -> Board {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join(name)).unwrap())
        .unwrap()
        .board
}

fn class(name: &str, nets: &[&str]) -> NetClass {
    NetClass {
        name: name.into(),
        nets: nets.iter().map(|n| n.to_string()).collect(),
    }
}

/// `small-board` with two classes. No copper is on SPARE.
fn small_board() -> Board {
    let mut board = read("small-board.PcbDoc");
    board.net_classes = vec![
        class("POWER", &["GND", "SPARE"]),
        class("D[0..1]", &["SIG", "GND"]),
    ];
    board
}

fn convert(board: &Board) -> Document {
    board_neutral::convert(board, &[]).unwrap()
}

fn about_classes(doc: &Document) -> Vec<&Note> {
    let here = |n: &&Note| n.field_paths.iter().any(|p| p.contains("/netclasses"));
    doc.notes.iter().filter(here).collect()
}

#[test]
fn classes_and_their_nets_are_in_the_document() {
    let doc = convert(&small_board());
    let board = &doc.boards["board"];
    assert_eq!(board.netclasses.len(), 2);
    for (id, name) in [("netclass-0", "POWER"), ("netclass-1", "D[0..1]")] {
        let class = &board.netclasses[id];
        assert_eq!(class.name.as_deref(), Some(name));
        // The file states no width or clearance for a class, so neither do we.
        assert_eq!((class.clearance, class.track_width), (None, None));
        assert_eq!((class.via_diameter, class.via_drill), (None, None));
        assert_eq!((class.diff_pair_gap, class.diff_pair_width), (None, None));
    }
    for (net, classes) in [
        ("GND", &["netclass-0", "netclass-1"][..]),
        ("SPARE", &["netclass-0"][..]),
        ("SIG", &["netclass-1"][..]),
        ("N2", &[][..]),
    ] {
        let found = &board.nets[&format!("net-{net}")];
        assert_eq!(found.net_name, net);
        assert!(found.classes.iter().eq(classes), "{net}: {found:?}");
    }
    assert!(about_classes(&doc).is_empty());

    let bytes = dutchman_board_format_neutral::encode(&doc, &Budget::default())
        .unwrap()
        .bytes;
    let back: Document = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(back.boards["board"].netclasses, board.netclasses);
    assert_eq!(back.boards["board"].nets, board.nets);
}

#[test]
fn classes_reach_the_kicad_project() {
    let doc = convert(&small_board());
    let project = dutchman_board_format_kicad::encode_project(
        &doc,
        "small-board.kicad_pro",
        &Budget::default(),
        false,
    )
    .unwrap();
    let written: Value = serde_json::from_slice(&project.bytes).unwrap();
    let settings = &written["net_settings"];
    let classes = settings["classes"].as_array().unwrap();
    for name in ["POWER", "D[0..1]"] {
        assert!(classes.contains(&json!({ "name": name })), "{classes:?}");
    }
    assert_eq!(
        settings["netclass_assignments"],
        json!({ "GND": ["D[0..1]", "POWER"], "SIG": ["D[0..1]"], "SPARE": ["POWER"] })
    );
}

/// A width rule for one class stays a source record, and a note says that the class lacks it.
#[test]
fn a_class_never_gets_the_numbers_of_a_rule_we_do_not_read() {
    let mut board = read("dense-board.PcbDoc");
    board.net_classes = vec![class("POWER", &["VIN"]), class("FAST", &["SCL"])];
    assert!(about_classes(&convert(&board)).is_empty());

    let width = board.design_rules.iter().find(|r| r.kind == "Width");
    let width = width.unwrap().clone();
    board.design_rules.push(DesignRule {
        name: "Width_POWER".into(),
        scopes: vec!["InNetClass('POWER')".into(), "All".into()],
        board_wide: false,
        ..width
    });
    let doc = convert(&board);
    let notes = about_classes(&doc);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].code, "rule.opaque_retained");
    assert_eq!(notes[0].severity, Severity::Degraded);
    assert_eq!(notes[0].count, 1);
    assert_eq!(notes[0].objects, ["POWER"]);
    let out = &doc.boards["board"];
    let class = &out.netclasses["netclass-0"];
    assert_eq!((class.clearance, class.track_width), (None, None));
    // README.txt, dense-board: 0.150 to 0.500 for the whole board, and it stays the only width.
    let widths: Vec<_> = (out.rules.values())
        .filter_map(|r| match r.constraint {
            Constraint::TrackWidth { min, max, .. } => Some((min.unwrap(), max.unwrap())),
            _ => None,
        })
        .collect();
    assert_eq!(widths.len(), 1);
    assert!((widths[0].0 - 0.150).abs() <= 0.001 && (widths[0].1 - 0.500).abs() <= 0.001);

    // A rule that is off asks for nothing.
    board.design_rules.last_mut().unwrap().enabled = false;
    assert!(about_classes(&convert(&board)).is_empty());
}

#[test]
fn many_classes_stay_within_the_callers_limits() {
    let mut board = small_board();
    let budget = Budget {
        max_work_units: 100_000,
        ..Budget::default()
    };
    assert!(board_neutral::convert_within(&board, &[], &budget).is_ok());
    let names: Vec<String> = (0..1_000).map(|i| format!("N{i}")).collect();
    let nets: Vec<&str> = names.iter().map(String::as_str).collect();
    board.net_classes = vec![class("BIG", &nets); 100];
    let refusal = board_neutral::convert_within(&board, &[], &budget).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

/// KiCad has a class named Default of its own. A class of that name states no clearance on an
/// Altium board, and KiCad would then check none.
#[test]
fn a_class_named_default_keeps_the_clearance_check() {
    let mut board = small_board();
    board.net_classes = vec![class("Default", &["GND"]), class("POWER", &["SIG"])];
    let doc = convert(&board);
    // The document says what the file says.
    assert_eq!(doc.boards["board"].netclasses["netclass-0"].clearance, None);
    let project = dutchman_board_format_kicad::encode_project(
        &doc,
        "small-board.kicad_pro",
        &Budget::default(),
        false,
    )
    .unwrap();
    let written: Value = serde_json::from_slice(&project.bytes).unwrap();
    let settings = &written["net_settings"];
    let classes = settings["classes"].as_array().unwrap();
    assert_eq!(classes.len(), 2);
    let default = classes.iter().find(|c| c["name"] == "Default").unwrap();
    let clearance = default["clearance"].as_f64().unwrap();
    assert!(clearance > 0.0 && clearance <= 0.2, "{clearance}");
    assert_eq!(
        settings["netclass_assignments"],
        json!({ "GND": ["Default"], "SIG": ["POWER"] })
    );
}
