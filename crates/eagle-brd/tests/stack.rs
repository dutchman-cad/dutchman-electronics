//! The sheets of the stack and what is known about nets, on our CC0 Fusion test boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{InputFormat, StratumKind};
use eagle_brd::Eagle;

const TWO: &str = include_str!("boards/fusion/f03-smd/f03-smd.brd");
const FOUR: &str = include_str!("boards/fusion/f08-4layer/f08-4layer.brd");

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
