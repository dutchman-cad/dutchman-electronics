//! What a KiCad via says about filling, capping, plugging, and covering goes through the neutral
//! document into a new KiCad board. The boards are our own `k10-via-protection` and `k10-via-fill`,
//! and their README.txt files name the settings.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{Board, CopperItem, InputFormat, ReadOutcome, ViaProtection};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::Document;

const EACH_ALONE: &[u8] =
    include_bytes!("../../kicad-pcb/tests/boards/k10-via-protection.kicad_pcb");
const FILL: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-via-fill.kicad_pcb");

/// A via's place in micrometers, its protection, and its tenting.
type Via = ((i64, i64), ViaProtection, [Option<bool>; 2]);

fn vias(board: &Board) -> Vec<Via> {
    let um = |mm: f64| (mm * 1000.0).round() as i64;
    let mut found: Vec<Via> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via {
                at,
                protection,
                tented,
                ..
            } => Some(((um(at.x), um(at.y)), *protection, *tented)),
            _ => None,
        })
        .collect();
    found.sort_by_key(|(place, ..)| *place);
    found
}

fn read(bytes: &[u8]) -> ReadOutcome {
    kicad_pcb::KiCad.read(bytes).unwrap()
}

/// Whether a note names the protection of a via, here or in a writer.
fn named(notes: &[Note]) -> bool {
    let mut paths = notes.iter().flat_map(|n| &n.field_paths);
    paths.any(|p| p.contains("/protection"))
}

/// The vias of the source and of the KiCad board that comes back.
fn trip(bytes: &[u8]) -> (Vec<Via>, Vec<Via>, Document) {
    let source = read(bytes);
    let doc = board_neutral::convert_read(&source).unwrap();
    assert!(!named(&doc.notes));
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    assert!(!named(&written.notes));
    let back = read(&written.bytes);
    (vias(&source.board), vias(&back.board), doc)
}

#[test]
fn every_via_comes_back_with_its_settings() {
    for (bytes, count, stated) in [(EACH_ALONE, 23, 13), (FILL, 5, 5)] {
        let (source, back, doc) = trip(bytes);
        assert_eq!(source.len(), count);
        let says = |v: &&Via| !v.1.is_unknown();
        assert_eq!(source.iter().filter(says).count(), stated);
        assert_eq!(back, source);
        // The document says the same as the source.
        let kept = doc.boards["board"].vias.values();
        assert_eq!(kept.filter(|v| !v.protection.is_unknown()).count(), stated);
    }
}

/// Numbers from the README.txt files, so that a mistake made twice does not pass.
#[test]
fn the_recorded_settings_are_in_the_new_board() {
    let none = ViaProtection::default();
    let (_, back, _) = trip(EACH_ALONE);
    let at = |x: i64, y: i64| {
        let place = (100_000 + x * 1000, -(100_000 + y * 1000));
        back.iter().find(|v| v.0 == place).unwrap().1
    };
    for (x, sides) in [
        (5, [true, false]),
        (11, [false, true]),
        (17, [true, true]),
        (23, [false, false]),
    ] {
        let sides = sides.map(Some);
        let covered = ViaProtection {
            covered: sides,
            ..none
        };
        let plugged = ViaProtection {
            plugged: sides,
            ..none
        };
        // The row about tenting says nothing about protection.
        assert_eq!([at(x, 11), at(x, 17), at(x, 23)], [none, covered, plugged]);
    }
    for (x, y, filled, capped) in [
        (29, 11, Some(true), None),
        (35, 11, Some(false), None),
        (29, 17, None, Some(true)),
        (35, 17, None, Some(false)),
        (29, 23, Some(true), Some(true)),
        (35, 5, None, None),
    ] {
        let expected = ViaProtection {
            filled,
            capped,
            ..none
        };
        assert_eq!(at(x, y), expected, "({x}, {y})");
    }

    let (_, back, _) = trip(FILL);
    for (place, filled, capped, plugged) in [
        ((110_000, -110_000), false, false, false),
        ((120_000, -110_000), true, false, false),
        ((130_000, -110_000), true, true, false),
        ((110_000, -120_000), false, false, true),
        ((120_000, -120_000), true, false, false),
    ] {
        let found = back.iter().find(|v| v.0 == place).unwrap().1;
        let expected = ViaProtection {
            filled: Some(filled),
            capped: Some(capped),
            plugged: [Some(plugged); 2],
            covered: [Some(false); 2],
        };
        assert_eq!(found, expected, "{place:?}");
    }
}

/// One side alone, in the form KiCad 10.0.9 saves: the other side stays unknown.
#[test]
fn a_side_that_says_nothing_stays_unknown() {
    let source = br#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 20) (stroke (width 0.1) (type solid)) (fill no)
            (layer "Edge.Cuts"))
        (via (at 10 10) (size 0.8) (drill 0.3) (layers "F.Cu" "B.Cu")
            (covering (front yes) (back none)) (plugging (front none) (back no)))
        (via (at 20 10) (size 0.8) (drill 0.3) (layers "F.Cu" "B.Cu")))"#;
    let (source, back, _) = trip(source);
    let one = ViaProtection {
        covered: [Some(true), None],
        plugged: [None, Some(false)],
        ..ViaProtection::default()
    };
    let found: Vec<_> = back.iter().map(|v| v.1).collect();
    assert_eq!(found, [one, ViaProtection::default()]);
    assert_eq!(back, source);
}

/// `default_via_plugged` of Circuit JSON says that every via is plugged. It goes to KiCad and back
/// to Circuit JSON without a note.
#[test]
fn vias_that_circuit_json_plugs_are_plugged_in_kicad() {
    let source = br#"[
        {"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":20,"height":10,
            "thickness":1.6,"num_layers":2,"default_via_plugged":true},
        {"type":"pcb_via","pcb_via_id":"v","x":2,"y":1,"outer_diameter":0.6,
            "hole_diameter":0.3,"layers":["top","bottom"]}]"#;
    let read_circuit = |bytes: &[u8]| tscircuit_json::CircuitJson.read(bytes).unwrap();
    let doc = board_neutral::convert_read(&read_circuit(source)).unwrap();
    let plugged = ViaProtection {
        plugged: [Some(true); 2],
        ..ViaProtection::default()
    };
    let kicad = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let circuit = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    for (board, notes) in [
        (read(&kicad.bytes).board, kicad.notes),
        (read_circuit(&circuit.bytes).board, circuit.notes),
    ] {
        let found: Vec<_> = vias(&board).iter().map(|v| v.1).collect();
        assert_eq!(found, [plugged]);
        assert!(!named(&notes));
    }
}

/// Circuit JSON has no element for the settings of one via, so each one that is stated has a note.
#[test]
fn circuit_json_names_each_setting_it_loses() {
    let doc = board_neutral::convert_read(&read(EACH_ALONE)).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let count = |property: &str| {
        let end = format!("/protection/{property}");
        let paths = written.notes.iter().flat_map(|n| &n.field_paths);
        paths.filter(|p| p.ends_with(&end)).count()
    };
    let counts = ["filled", "capped", "plugged", "covered"].map(count);
    assert_eq!(counts, [3, 3, 4, 4]);
}
