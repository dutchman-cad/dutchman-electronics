//! Component classes from the board that is read to the KiCad board that is written. The parts and
//! classes are those of the README.txt of each test board.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, InputFormat};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::Document;
use std::collections::BTreeMap;

const KICAD: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/component-classes.kicad_pcb");
const ALTIUM: &[u8] =
    include_bytes!("../../altium-pcbdoc/tests/boards/variants-project/variants-board.PcbDoc");

/// Each class with the designators of its parts, sorted.
fn classes(board: &Board) -> BTreeMap<String, Vec<String>> {
    (board.part_classes.iter())
        .map(|class| {
            let mut parts: Vec<String> = (class.parts.iter())
                .map(|&part| board.components[part].designator.clone())
                .collect();
            parts.sort();
            (class.name.clone(), parts)
        })
        .collect()
}

fn expected(classes: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
    (classes.iter())
        .map(|(name, parts)| {
            let parts = parts.iter().map(|part| part.to_string()).collect();
            (name.to_string(), parts)
        })
        .collect()
}

fn kicad_board() -> Document {
    let read = kicad_pcb::KiCad.read(KICAD).unwrap();
    board_neutral::convert_read(&read).unwrap()
}

fn about_groups(notes: &[Note]) -> Vec<&Note> {
    let here = |n: &&Note| n.field_paths.iter().any(|p| p.contains("/groups"));
    notes.iter().filter(here).collect()
}

fn write_and_read(doc: &Document) -> (Board, Vec<Note>) {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    let again = kicad_pcb::KiCad.read(&written.bytes).unwrap().board;
    (again, written.notes)
}

#[test]
fn a_kicad_board_keeps_its_classes() {
    // README.txt: R1 is in "front panel" and "power", R2 in "power", and R3 in no class.
    let ours = expected(&[("front panel", &["R1"]), ("power", &["R1", "R2"])]);
    let read = kicad_pcb::KiCad.read(KICAD).unwrap();
    assert_eq!(classes(&read.board), ours);
    assert!(
        read.notes.iter().all(|n| !n.message.contains("class")),
        "{:?}",
        read.notes
    );

    let (again, notes) = write_and_read(&kicad_board());
    assert_eq!(classes(&again), ours);
    assert!(about_groups(&notes).is_empty(), "{notes:?}");
}

#[test]
fn an_altium_class_reaches_the_kicad_board() {
    // README.txt, step 5: the component class "variants" with R1 and R2.
    let ours = expected(&[("variants", &["R1", "R2"])]);
    let read = altium_pcbdoc::Altium.read(ALTIUM).unwrap();
    assert_eq!(classes(&read.board), ours);
    let doc = board_neutral::convert_read(&read).unwrap();
    // The reader's note about outputs without classes is not true of this one.
    assert!(
        doc.notes.iter().all(|n| !n.message.contains("class")),
        "{:?}",
        doc.notes
    );
    let (again, notes) = write_and_read(&doc);
    assert_eq!(classes(&again), ours);
    assert!(about_groups(&notes).is_empty(), "{notes:?}");
}

#[test]
fn the_neutral_document_holds_a_class_as_a_marked_group() {
    let doc = kicad_board();
    let groups = &doc.boards["board"].groups;
    let mut names: Vec<&str> = (groups.values())
        .filter_map(|group| group.component_class())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["front panel", "power"]);
    let bytes = dutchman_board_format_neutral::encode(&doc, &Budget::default())
        .unwrap()
        .bytes;
    let back: Document = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(&back.boards["board"].groups, groups);
}

#[test]
fn a_group_that_says_more_is_not_taken_for_a_class() {
    let mut doc = kicad_board();
    for group in doc.boards.get_mut("board").unwrap().groups.values_mut() {
        group.locked = Some(true);
    }
    let (again, notes) = write_and_read(&doc);
    assert!(again.part_classes.is_empty());
    assert!(!about_groups(&notes).is_empty(), "{notes:?}");
}

#[test]
fn a_class_without_parts_is_not_lost_in_silence() {
    let mut read = kicad_pcb::KiCad.read(KICAD).unwrap();
    read.board.part_classes.push(board_model::PartClass {
        name: "spare".into(),
        parts: Default::default(),
    });
    let doc = board_neutral::convert_read(&read).unwrap();
    let groups = &doc.boards["board"].groups;
    assert!(groups.values().any(|g| g.name.as_deref() == Some("spare")));
    // The footprints hold a class in KiCad, so one without parts has no place there.
    let (again, notes) = write_and_read(&doc);
    assert_eq!(again.part_classes.len(), 2);
    assert_eq!(about_groups(&notes).len(), 1, "{notes:?}");
}

#[test]
fn circuit_json_names_the_classes_it_leaves_out() {
    let doc = kicad_board();
    let circuit = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let notes = about_groups(&circuit.notes);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].field_paths.len(), 2);
    for name in ["front panel", "power"] {
        assert!(notes[0].message.contains(name), "{}", notes[0].message);
    }
}

#[test]
fn a_class_without_a_name_is_left_out_with_a_note() {
    let mut read = kicad_pcb::KiCad.read(KICAD).unwrap();
    // README.txt: R1 and R2 are in "power".
    let power = (read.board.part_classes.iter_mut())
        .find(|class| class.name == "power")
        .unwrap();
    power.name.clear();
    let doc = board_neutral::convert_read(&read).unwrap();
    let said: Vec<&Note> = (doc.notes.iter())
        .filter(|n| n.message.contains("class without a name is omitted"))
        .collect();
    assert_eq!(said.len(), 1, "{:?}", doc.notes);
    assert_eq!(said[0].code, "target.feature_dropped");
    assert!(said[0].message.contains("its 2 part(s)"), "{said:?}");
    let (again, _) = write_and_read(&doc);
    assert_eq!(classes(&again), expected(&[("front panel", &["R1"])]));
}
