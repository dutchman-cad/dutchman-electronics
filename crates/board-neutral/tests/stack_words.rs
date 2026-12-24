//! A KiCad board keeps the words of its stack through the neutral document: core or prepreg, the
//! colors of the solder mask and silkscreen, and the material values of each sheet. The numbers
//! are those of the README.txt of our board `stackup-4layer-2p4-resaved`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, ReadOutcome, StratumKind};
use dutchman_board_core::Budget;
use dutchman_board_model::Side;
use std::path::Path;

fn read(bytes: &[u8]) -> ReadOutcome {
    kicad_pcb::KiCad.read(bytes).unwrap()
}

#[test]
fn the_words_of_the_stack_survive_kicad_to_kicad() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/boards/stackup-4layer-2p4-resaved.kicad_pcb");
    let source = read(&std::fs::read(path).unwrap());
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();

    let board = &doc.boards["board"];
    let word = |colors: &std::collections::BTreeMap<Side, dutchman_board_model::Color>,
                side: Side| { colors[&side].source.clone().unwrap() };
    assert_eq!(word(&board.appearance.solder_mask, Side::Top), "Red");
    assert_eq!(word(&board.appearance.solder_mask, Side::Bottom), "Blue");
    assert_eq!(word(&board.appearance.silkscreen, Side::Top), "White");
    assert_eq!(word(&board.appearance.silkscreen, Side::Bottom), "Yellow");
    assert!(!doc
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p == "/appearance")));

    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    assert!(!written.notes.iter().any(|n| n
        .field_paths
        .iter()
        .any(|p| p.contains("/appearance/") || p.ends_with("/dielectric_type"))));
    let back = read(&written.bytes).board;

    assert_eq!(
        back.appearance.color_words,
        source.board.appearance.color_words
    );
    let sheets: Vec<_> = back
        .strata
        .iter()
        .filter(|s| s.kind == StratumKind::Dielectric)
        .collect();
    let kinds: Vec<_> = sheets
        .iter()
        .map(|s| s.dielectric_type.as_deref().unwrap())
        .collect();
    assert_eq!(kinds, ["prepreg", "core", "prepreg"]);
    for (sheet, thickness) in sheets.iter().zip([0.3, 1.3, 0.5]) {
        assert!((sheet.thickness - thickness).abs() <= 0.001);
        assert_eq!(sheet.material.as_deref(), Some("FR4"));
        assert_eq!(sheet.dielectric_constant, Some(4.2));
        assert_eq!(sheet.loss_tangent, Some(0.018));
    }
    for mask in back
        .strata
        .iter()
        .filter(|s| s.kind == StratumKind::SolderMask)
    {
        assert_eq!(mask.material.as_deref(), Some("LPI"));
        assert_eq!(mask.dielectric_constant, Some(3.3));
        assert_eq!(mask.loss_tangent, Some(0.0));
    }
}
