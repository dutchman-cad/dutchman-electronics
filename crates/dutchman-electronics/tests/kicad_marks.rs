//! KiCad to KiCad keeps footprint marks, net ties, locks, and groups, on our CC0 board
//! `k10-marks`. The numbers are those of its README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#![cfg(feature = "kicad")]

use dutchman_board_core::Budget;
use kicad_pcb::sexpr::{parse, Node};
use std::collections::BTreeMap;

const BOARD: &str = include_str!("../../kicad-pcb/tests/boards/k10-marks.kicad_pcb");

fn written(text: &str) -> String {
    let read = kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let out = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    String::from_utf8(out.bytes).unwrap()
}

fn said<'a>(node: &'a Node, name: &str) -> &'a str {
    node.child(name).and_then(|c| c.str_at(0)).unwrap_or("")
}

fn reference(footprint: &Node) -> &str {
    footprint
        .children("property")
        .find(|p| p.str_at(0) == Some("Reference"))
        .and_then(|p| p.str_at(1))
        .unwrap_or("")
}

/// A name for one object of the board that does not depend on its ID.
fn name(node: &Node) -> String {
    let head = node.head().unwrap_or("");
    match head {
        "footprint" => reference(node).to_string(),
        "group" => format!("group {}", node.str_at(0).unwrap_or("")),
        "gr_text" => format!("text {}", node.str_at(0).unwrap_or("")),
        "zone" => format!("zone {}", said(node, "name")),
        _ => {
            // The writer may draw an arc from its other end, so an arc goes by its middle.
            let at = ["mid", "start", "at"].iter().find_map(|p| node.child(p));
            let (x, y) = at.and_then(Node::pair).unwrap_or((0.0, 0.0));
            format!("{head} {x} {y}")
        }
    }
}

#[derive(Debug, Default, PartialEq)]
struct Summary {
    /// The `attr` words of each footprint, but for its mounting kind.
    words: BTreeMap<String, Vec<String>>,
    locked: Vec<String>,
    /// The members of each group.
    groups: BTreeMap<String, Vec<String>>,
}

fn summary(text: &str) -> Summary {
    let root = parse(text).unwrap();
    let ids: BTreeMap<&str, String> = root
        .args()
        .iter()
        .filter_map(|n| Some((n.child("uuid")?.str_at(0)?, name(n))))
        .collect();
    let mut found = Summary::default();
    for node in root.args() {
        if node.head() == Some("footprint") && !reference(node).is_empty() {
            let mut words: Vec<String> = node
                .child("attr")
                .map_or(&[][..], Node::args)
                .iter()
                .filter_map(Node::text)
                .filter(|w| !matches!(*w, "smd" | "through_hole"))
                .map(str::to_string)
                .collect();
            words.sort();
            found.words.insert(reference(node).to_string(), words);
        }
        if said(node, "locked") == "yes" {
            found.locked.push(name(node));
        }
        if node.head() == Some("group") {
            let mut members: Vec<String> = node
                .child("members")
                .map_or(&[][..], Node::args)
                .iter()
                .filter_map(|m| ids.get(m.text()?).cloned())
                .collect();
            members.sort();
            found
                .groups
                .insert(node.str_at(0).unwrap_or("").to_string(), members);
        }
    }
    found.locked.sort();
    found
}

#[test]
fn kicad_to_kicad_keeps_the_marks_twice() {
    let original = summary(BOARD);
    assert_eq!(
        original.words["R8"],
        [
            "allow_missing_courtyard",
            "board_only",
            "dnp",
            "exclude_from_bom",
            "exclude_from_pos_files"
        ]
    );
    assert_eq!(
        original.groups["Power"],
        [
            "R1",
            "gr_line 104 132",
            "group Inner",
            "segment 118 120",
            "via 124 120"
        ]
    );
    assert_eq!(original.locked.len(), 11, "{:?}", original.locked);
    let once = written(BOARD);
    assert_eq!(summary(&once), original);
    let twice = written(&once);
    assert_eq!(summary(&twice), original);
}

#[test]
fn a_net_tie_stays_inside_its_footprint() {
    let once = written(BOARD);
    let root = parse(&once).unwrap();
    let tie = root
        .children("footprint")
        .find(|f| reference(f) == "NT1")
        .unwrap();
    assert_eq!(said(tie, "net_tie_pad_groups"), "1,2");
    assert_eq!(tie.children("fp_poly").count(), 1);
    assert!(!root.children("gr_poly").any(|p| said(p, "layer") == "F.Cu"));
}

#[test]
fn the_document_states_the_marks_and_no_longer_calls_them_lost() {
    let read = kicad_pcb::read_for_design(BOARD.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let board = &document.boards["board"];
    let part = |name: &str| {
        board
            .components
            .values()
            .find(|c| c.designator == name)
            .unwrap()
    };
    assert_eq!(part("R2").exclude_from_bom, Some(true));
    assert_eq!(part("R3").exclude_from_position_files, Some(true));
    assert_eq!(part("R4").board_only, Some(true));
    assert_eq!(part("R1").board_only, None);
    assert_eq!(part("J1").locked, Some(true));
    for words in [
        "not retained",
        "locked flag(s) (editor",
        "editor group(s) of the board",
    ] {
        assert!(
            !document.notes.iter().any(|n| n.message.contains(words)),
            "{words}: {:?}",
            document.notes
        );
    }
}
