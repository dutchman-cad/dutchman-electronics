//! KiCad to KiCad writes dimensions as dimensions again. The board is `k10-dimension-arrows`
//! of the KiCad reader's test boards; the numbers are those of its README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#![cfg(feature = "kicad")]
use board_model::{Dimension, ReadOutcome};
use kicad_pcb::Variables;

const SOURCE: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-dimension-arrows.kicad_pcb");

fn design(bytes: &[u8]) -> ReadOutcome {
    kicad_pcb::read_for_design(bytes, &Variables::default()).unwrap()
}

fn write(read: &ReadOutcome) -> (dutchman_board_model::Document, String) {
    let document = board_neutral::convert_read(read).unwrap();
    let written =
        dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
    (document, String::from_utf8(written.bytes).unwrap())
}

/// Each dimension without the places of its lines and text, in an order that does not matter.
fn said(read: &ReadOutcome) -> Vec<String> {
    let mut found: Vec<String> = read
        .board
        .dimensions
        .iter()
        .map(|d| {
            let d = Dimension {
                layer: 0,
                graphics: Vec::new(),
                text: None,
                ..d.clone()
            };
            format!("{d:?}")
        })
        .collect();
    found.sort();
    found
}

/// The lines and texts on the layers that the board's README.txt names.
fn drawn(read: &ReadOutcome) -> (usize, usize) {
    let named = |i: usize| {
        let name = read.board.layers.get(i).map(|l| l.name.as_str());
        matches!(name, Some("Cmts.User" | "F.Adhes" | "B.Adhes"))
    };
    let lines = read
        .board
        .graphics
        .iter()
        .filter(|g| matches!(g, board_model::Graphic::Line { layer, .. } if named(*layer)));
    let texts = read.board.texts.iter().filter(|t| named(t.layer));
    (lines.count(), texts.count())
}

#[test]
fn every_dimension_is_written_again() {
    let first = design(SOURCE);
    let (document, text) = write(&first);
    assert_eq!(text.matches("(dimension (type ").count(), 13);
    let back = design(text.as_bytes());
    assert_eq!(said(&back), said(&first));
    assert_eq!(drawn(&back), drawn(&first));
    // 67 strokes on Cmts.User and one line on each adhesive layer; 11 dimension texts and "glue".
    assert_eq!(drawn(&first), (69, 13));
    // What was said about drawings is not true of the KiCad board.
    for words in ["do not follow the board", "without the line to their text"] {
        let note = document
            .notes
            .iter()
            .find(|n| n.message.contains(words))
            .unwrap();
        assert!(dutchman_board_format_kicad::keeps_shared_setting(
            &document, note
        ));
        // Asked again and again, the settings are read once and the answer stays.
        let kept = dutchman_board_format_kicad::SharedSettings::new(&document);
        assert!(kept.keeps(note) && kept.keeps(note));
    }
    let (_, third) = write(&back);
    assert_eq!(write(&design(third.as_bytes())).1, third);
}

#[test]
fn a_changed_line_is_written_as_it_is() {
    let (mut document, _) = write(&design(SOURCE));
    let records = document
        .extensions
        .get_mut(board_neutral::DIMENSIONS)
        .unwrap()
        .value
        .get_mut("dimensions")
        .unwrap();
    records[0]["lines"][0][0] = serde_json::json!(0.0);
    let written =
        dutchman_board_format_kicad::encode(&document, &Default::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert_eq!(text.matches("(dimension (type ").count(), 12);
    let note = document
        .notes
        .iter()
        .find(|n| n.message.contains("do not follow the board"))
        .unwrap();
    assert!(!dutchman_board_format_kicad::keeps_shared_setting(
        &document, note
    ));
}

#[test]
fn a_line_with_another_width_or_style_is_written_as_it_is() {
    // Numbers: the board has 13 dimensions; one of them has one changed line, so 12 are left.
    let (document, _) = write(&design(SOURCE));
    let id = document.extensions[board_neutral::DIMENSIONS].value["dimensions"][0]["graphics"][0]
        .as_str()
        .unwrap()
        .to_string();
    let changes: [fn(&mut dutchman_board_model::Graphic); 3] = [
        |g| g.stroke.as_mut().unwrap().width += 0.05,
        |g| g.stroke.as_mut().unwrap().style = Some(dutchman_board_model::StrokeStyle::Dashed),
        |g| g.locked = Some(true),
    ];
    for change in changes {
        let mut changed = document.clone();
        let board = changed.boards.values_mut().next().unwrap();
        change(board.graphics.get_mut(&id).unwrap());
        let written =
            dutchman_board_format_kicad::encode(&changed, &Default::default(), false).unwrap();
        let text = String::from_utf8(written.bytes).unwrap();
        assert_eq!(text.matches("(dimension (type ").count(), 12);
    }
}
