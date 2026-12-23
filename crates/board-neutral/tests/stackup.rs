//! The stack of our Altium boards in the neutral document and in both written targets, against the
//! numbers in the boards' README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, ReadOutcome, StratumKind};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::{Document, LayerKind, Side};
use std::path::Path;

fn read(name: &str) -> ReadOutcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(root.join(format!("{name}.PcbDoc"))).unwrap())
        .unwrap()
}

fn convert(source: &ReadOutcome) -> Document {
    board_neutral::convert(&source.board, &source.notes).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn noted<'a>(notes: &'a [Note], path: &str) -> Vec<&'a Note> {
    notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == path))
        .collect()
}

/// The sheets of the written KiCad board that have a thickness, as name and thickness. The stack
/// must list each layer of the layer table that lies in it, or KiCad ignores the whole stack.
fn kicad(doc: &Document) -> Vec<(String, f64)> {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let Some((head, stack)) = text.split_once("(setup (stackup\n") else {
        return Vec::new();
    };
    // A board setting, such as the mask margin, may follow the stack.
    let sheets = stack.split_once("\n)").unwrap().0;
    for name in ["SilkS", "Paste", "Mask"] {
        for name in [format!("\"F.{name}\""), format!("\"B.{name}\"")] {
            assert_eq!(head.contains(&name), sheets.contains(&name), "{name}");
        }
    }
    stack
        .lines()
        .take_while(|line| line.starts_with("(layer "))
        .filter_map(|line| {
            let name = line.split('"').nth(1).unwrap().to_string();
            let (_, thickness) = line.split_once("(thickness ")?;
            // Material values may follow the thickness.
            let thickness = thickness.split(')').next()?;
            Some((name, thickness.parse().unwrap()))
        })
        .collect()
}

const TWO: [(&str, f64); 5] = [
    ("F.Mask", 0.010),
    ("F.Cu", 0.035),
    ("dielectric 1", 1.510),
    ("B.Cu", 0.035),
    ("B.Mask", 0.010),
];
const FOUR: [(&str, f64); 9] = [
    ("F.Mask", 0.010),
    ("F.Cu", 0.035),
    ("dielectric 1", 0.071),
    ("In1.Cu", 0.035),
    ("dielectric 2", 1.510),
    ("In2.Cu", 0.035),
    ("dielectric 3", 0.071),
    ("B.Cu", 0.035),
    ("B.Mask", 0.010),
];

#[test]
fn recorded_stacks_reach_the_document_and_kicad() {
    let mut flex = TWO;
    flex[2].1 = 0.100;
    for (name, wanted, sum) in [
        ("one-track", &TWO[..], 1.6),
        ("one-resistor", &TWO[..], 1.6),
        ("four-layer", &FOUR[..], 1.812),
        ("four-layer-planes", &FOUR[..], 1.812),
        ("flex", &flex[..], 0.19),
        // The rigid stack, which the flat board is read with.
        ("rigid-flex", &TWO[..], 1.6),
    ] {
        let doc = convert(&read(name));
        let board = &doc.boards["board"];
        let stackup = board.stackup.as_ref().unwrap();
        assert!(near(stackup.nominal_thickness.unwrap(), sum), "{name}");
        assert_eq!(stackup.strata.len(), wanted.len(), "{name}");
        let mut depth = 0.0;
        for (sheet, (called, thickness)) in stackup.strata.iter().zip(wanted) {
            assert!(
                near(sheet.thickness.unwrap(), *thickness),
                "{name} {called}"
            );
            assert!(near(sheet.z_top.unwrap(), -depth), "{name} {called}");
            depth += sheet.thickness.unwrap();
            assert!(near(sheet.z_bottom.unwrap(), -depth), "{name} {called}");
            let layer = sheet.layer.as_ref().map(|id| &board.layers[id]);
            let found = layer.map(|l| (l.kind, l.side));
            let expected = match *called {
                "F.Mask" => Some((LayerKind::SolderMask, Side::Top)),
                "B.Mask" => Some((LayerKind::SolderMask, Side::Bottom)),
                "F.Cu" => Some((LayerKind::Copper, Side::Top)),
                "B.Cu" => Some((LayerKind::Copper, Side::Bottom)),
                inner if inner.ends_with(".Cu") => Some((LayerKind::Copper, Side::Internal)),
                _ => None,
            };
            assert_eq!(found, expected, "{name} {called}");
        }
        assert!(near(depth, sum), "{name}");
        assert!(noted(&doc.notes, "/strata").is_empty(), "{name}");
        let written = kicad(&doc);
        assert_eq!(written.len(), wanted.len(), "{name}");
        for (got, want) in written.iter().zip(wanted) {
            assert_eq!(got.0, want.0, "{name}");
            assert!(near(got.1, want.1), "{name}: {got:?}");
        }
    }
}

#[test]
fn material_and_dielectric_constant_stay_on_their_sheet() {
    let doc = convert(&read("one-track"));
    let strata = &doc.boards["board"].stackup.as_ref().unwrap().strata;
    assert_eq!(strata[2].name.as_deref(), Some("Dielectric 1"));
    assert_eq!(strata[2].material.as_deref(), Some("FR-4"));
    assert!(near(strata[2].dielectric_constant.unwrap(), 4.8));
    assert!(strata[1].material.is_none() && strata[1].dielectric_constant.is_none());
}

/// Only the copper is placed, and the rest is one sheet of unknown thickness.
fn assert_unresolved(doc: &Document, copper: usize) {
    let strata = &doc.boards["board"].stackup.as_ref().unwrap().strata;
    let unknown = strata.iter().filter(|s| s.thickness.is_none()).count();
    assert_eq!((strata.len(), unknown), (copper + 1, 1));
    assert!(kicad(doc).is_empty());
}

#[test]
fn sheets_that_do_not_fill_the_board_are_noted_and_not_used() {
    let mut source = read("one-track");
    // 1.6 mm of sheets, by README.txt.
    source.board.thickness = Some(1.62);
    let doc = convert(&source);
    let notes = noted(&doc.notes, "/strata");
    assert_eq!(notes.len(), 1);
    assert!(notes[0].message.contains("1.600 mm") && notes[0].message.contains("1.620 mm"));
    let stackup = doc.boards["board"].stackup.as_ref().unwrap();
    assert!(near(stackup.nominal_thickness.unwrap(), 1.62));
    assert_unresolved(&doc, 2);
    // Within the tolerance the sheets stand.
    source.board.thickness = Some(1.6005);
    let doc = convert(&source);
    assert!(noted(&doc.notes, "/strata").is_empty());
    assert_eq!(kicad(&doc).len(), 5);
}

#[test]
fn a_board_without_sheets_keeps_its_interior_unresolved() {
    let mut source = read("four-layer");
    source.board.strata.clear();
    assert_unresolved(&convert(&source), 4);
}

#[test]
fn a_second_mask_on_a_face_has_no_layer() {
    let mut source = read("one-track");
    let mask = source.board.strata[0].clone();
    assert_eq!(mask.kind, StratumKind::SolderMask);
    source.board.thickness = source.board.thickness.map(|t| t + mask.thickness);
    source.board.strata.insert(1, mask);
    let doc = convert(&source);
    let strata = &doc.boards["board"].stackup.as_ref().unwrap().strata;
    assert!(strata[0].layer.is_some() && strata[1].layer.is_none());
    assert_eq!(noted(&doc.notes, "/strata/1/kind").len(), 1);
    // The added sheet moves the copper down, and the document's heights follow its positions.
    assert!(near(strata[2].z_top.unwrap(), -0.01));
    assert!(kicad(&doc).is_empty());
}

#[test]
fn circuit_json_says_that_it_has_no_place_for_the_sheets() {
    let doc = convert(&read("four-layer"));
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    // Each sheet with a thickness has one note that names it at that field.
    let strata = &doc.boards["board"].stackup.as_ref().unwrap().strata;
    assert!(strata.iter().any(|s| s.thickness.is_some()));
    for (i, sheet) in strata.iter().enumerate() {
        let path = format!("/boards/board/stackup/strata/{i}/thickness");
        let notes = noted(&written.notes, &path);
        assert_eq!(
            notes.len(),
            usize::from(sheet.thickness.is_some()),
            "{path}"
        );
        assert!(notes.iter().all(|n| n.code == "target.feature_dropped"));
    }
    let elements: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
    let board = elements.iter().find(|e| e["type"] == "pcb_board").unwrap();
    assert!(near(board["thickness"].as_f64().unwrap(), 1.812));
    assert_eq!(board["num_layers"], 4);
}
