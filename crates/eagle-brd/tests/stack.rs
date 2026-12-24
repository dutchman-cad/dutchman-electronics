//! The sheets of the stack and what is known about nets, on our CC0 Fusion test boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{InputFormat, Severity, StratumKind};
use eagle_brd::Eagle;

const TWO: &str = include_str!("boards/fusion/f03-smd/f03-smd.brd");
const FOUR: &str = include_str!("boards/fusion/f08-4layer/f08-4layer.brd");
const BLIND: &str = include_str!("boards/fusion/f09-blind-buried/f09-blind-buried.brd");

/// Each sheet from the top down: its thickness, and whether it is copper.
fn sheets(board: &str) -> Vec<(bool, f64)> {
    let out = Eagle.read(board.as_bytes()).unwrap();
    out.board
        .strata
        .iter()
        .map(|s| {
            let copper = s.kind == StratumKind::Copper;
            assert_eq!(copper, s.layer.is_some());
            (copper, s.thickness)
        })
        .collect()
}

fn near(board: &str, expected: &[(bool, f64)]) {
    let found = sheets(board);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(a.0 == b.0 && (a.1 - b.1).abs() < 0.001, "{found:?}");
    }
}

/// f03 saves mtCopper 0.035 mm and 1.5 mm below layer 1. f08 saves 0.035 and 0.0175 mm for
/// layers 1 and 2, 0.035 mm for 15 and 16, and 0.2, 1, and 0.2 mm below layers 1, 2, and 15.
#[test]
fn the_dielectrics_of_the_design_rules_are_sheets() {
    near(TWO, &[(true, 0.035), (false, 1.5), (true, 0.035)]);
    near(
        FOUR,
        &[
            (true, 0.035),
            (false, 0.2),
            (true, 0.0175),
            (false, 1.0),
            (true, 0.035),
            (false, 0.2),
            (true, 0.035),
        ],
    );
}

#[test]
fn a_board_without_the_dielectric_array_lists_no_sheets() {
    let board = TWO.replace("name=\"mtIsolate\"", "name=\"mtOther\"");
    assert!(sheets(&board).is_empty());
}

/// The one signal of f03 names no pad, so its pads are on no net. A pad that two signals name
/// is on a net that nothing says.
#[test]
fn a_pad_that_no_signal_names_is_on_no_net() {
    assert!(Eagle.read(TWO.as_bytes()).unwrap().board.nets_stated);
    let named = r#"<signal name="A"><contactref element="R1" pad="1"/></signal><signal name="B"><contactref element="R1" pad="1"/></signal></signals>"#;
    let contested = TWO.replace("</signals>", named);
    assert!(!Eagle.read(contested.as_bytes()).unwrap().board.nets_stated);
}

/// What each dielectric is said to be, and whether a note says that it is left out.
fn kinds(board: &str) -> (Vec<Option<String>>, bool) {
    let out = Eagle.read(board.as_bytes()).unwrap();
    let kinds = out
        .board
        .strata
        .iter()
        .filter(|s| s.kind == StratumKind::Dielectric)
        .map(|s| s.dielectric_type.clone())
        .collect();
    let noted = out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("Core or prepreg"));
    (kinds, noted)
}

fn said(words: &[&str]) -> (Vec<Option<String>>, bool) {
    (words.iter().map(|w| Some((*w).into())).collect(), false)
}

/// f03 saves (1*16) for its one core. f08 saves (1+2*15+16) and f09 ([2:1+(2*15)+16]), and the
/// design tables of both give a prepreg, a core, and a prepreg.
#[test]
fn layer_setup_says_core_or_prepreg() {
    assert_eq!(kinds(TWO), said(&["core"]));
    assert_eq!(kinds(FOUR), said(&["prepreg", "core", "prepreg"]));
    assert_eq!(kinds(BLIND), said(&["prepreg", "core", "prepreg"]));
    for (setup, words) in [
        ("(1*2+15*16)", ["core", "prepreg", "core"]),
        ("[2:(1+(2*15)+16):15]", ["prepreg", "core", "prepreg"]),
    ] {
        let board = FOUR.replace("(1+2*15+16)", setup);
        assert_eq!(kinds(&board), said(&words), "{setup}");
    }
}

/// Two cores cannot share a copper layer, and a rule that does not join the layers of the stack
/// one by one says nothing we can use.
#[test]
fn a_layer_setup_that_is_no_build_leaves_the_dielectrics_unsaid() {
    for setup in ["(1*2*15*16)", "(1*2+15+16*)", "(1,2,15,16)", "(1+15*2+16)"] {
        let board = FOUR.replace("(1+2*15+16)", setup);
        assert_eq!(kinds(&board), (vec![None, None, None], true), "{setup}");
    }
}
