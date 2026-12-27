//! `k10-via-protection`: blind, buried, and micro vias, and each protection of a via alone.
use super::*;

const BOARD: &[u8] = include_bytes!("../boards/k10-via-protection.kicad_pcb");

struct Via {
    size: f64,
    drill: f64,
    span: Option<[String; 2]>,
    tented: [Option<bool>; 2],
    plugged: [Option<bool>; 2],
    covered: [Option<bool>; 2],
    filled: Option<bool>,
    capped: Option<bool>,
}

fn via(out: &ReadOutcome, x: f64, y: f64) -> Via {
    let found: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                protection,
                net,
                at,
                diameter,
                drill,
                tented,
                layers,
                ..
            } if same(*at, p(x, y)) => {
                assert_eq!(net.as_deref(), Some("A"));
                Some(Via {
                    size: *diameter,
                    drill: *drill,
                    span: layers.map(|(a, b)| [a, b].map(|l| layer(out, l).to_string())),
                    tented: *tented,
                    plugged: protection.plugged,
                    covered: protection.covered,
                    filled: protection.filled,
                    capped: protection.capped,
                })
            }
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "({x}, {y})");
    found.into_iter().next().unwrap()
}

/// The four vias of a row: set on the front, on the back, on both sides, and on neither.
const ROW: [(f64, [bool; 2]); 4] = [
    (5.0, [true, false]),
    (11.0, [false, true]),
    (17.0, [true, true]),
    (23.0, [false, false]),
];
const COVERED: [Option<bool>; 2] = [Some(true); 2];

#[test]
fn each_via_joins_the_layers_kicad_saved() {
    let out = design(BOARD);
    assert_eq!(out.board.copper.len(), 23);
    for (x, span, size, drill) in [
        (5.0, Some(["F.Cu", "In1.Cu"]), 0.8, 0.4),
        (11.0, Some(["In2.Cu", "B.Cu"]), 0.8, 0.4),
        (17.0, Some(["In1.Cu", "In2.Cu"]), 0.8, 0.4),
        (23.0, Some(["F.Cu", "In1.Cu"]), 0.3, 0.1),
        (29.0, Some(["In2.Cu", "B.Cu"]), 0.3, 0.1),
        (35.0, None, 0.8, 0.4),
    ] {
        let read = via(&out, x, 5.0);
        assert_eq!(read.span, span.map(|s| s.map(str::to_string)), "x = {x}");
        assert!(near(read.size, size) && near(read.drill, drill), "x = {x}");
    }
}

#[test]
fn a_via_is_tented_as_it_says_and_else_as_the_board_says() {
    let out = design(BOARD);
    for (x, sides) in ROW {
        assert_eq!(via(&out, x, 11.0).tented, sides.map(Some), "x = {x}");
        // The rows about covering and plugging say nothing about tenting.
        assert_eq!(via(&out, x, 17.0).tented, COVERED, "x = {x}");
        assert_eq!(via(&out, x, 23.0).tented, COVERED, "x = {x}");
    }
    assert_eq!(via(&out, 35.0, 5.0).tented, COVERED);
}

#[test]
fn plugging_filling_and_capping_are_read_apart() {
    let out = design(BOARD);
    for (x, sides) in ROW {
        let read = via(&out, x, 23.0);
        assert_eq!(read.plugged, sides.map(Some), "x = {x}");
        assert_eq!(read.covered, [None, None], "x = {x}");
        assert_eq!((read.filled, read.capped), (None, None), "x = {x}");
        assert_eq!(via(&out, x, 11.0).plugged, [None, None], "x = {x}");
    }
    for (x, y, filled, capped) in [
        (29.0, 11.0, Some(true), None),
        (35.0, 11.0, Some(false), None),
        (29.0, 17.0, None, Some(true)),
        (35.0, 17.0, None, Some(false)),
        (29.0, 23.0, Some(true), Some(true)),
        (35.0, 5.0, None, None),
    ] {
        let read = via(&out, x, y);
        assert_eq!((read.filled, read.capped), (filled, capped), "({x}, {y})");
        assert_eq!(read.plugged, [None, None], "({x}, {y})");
    }
}

/// Covering is a setting of its own: it says nothing about tenting or plugging.
#[test]
fn covering_is_read_on_each_side() {
    let out = design(BOARD);
    for (x, sides) in ROW {
        let read = via(&out, x, 17.0);
        assert_eq!(read.covered, sides.map(Some), "x = {x}");
        assert_eq!(read.plugged, [None, None], "x = {x}");
        assert_eq!((read.filled, read.capped), (None, None), "x = {x}");
        assert_eq!(via(&out, x, 11.0).covered, [None, None], "x = {x}");
    }
    // The board's defaults turn on neither covering nor plugging.
    assert!(!said(&out, "covering"));
    assert!(!said(&out, "board default(s) that turn on via protection"));
}

/// A default that turns a protection on for one side is named.
#[test]
fn a_board_default_that_is_on_is_named() {
    let text = std::str::from_utf8(BOARD).unwrap();
    let (before, after) = text.split_once("(covering").unwrap();
    let changed = format!(
        "{before}(covering{}",
        after.replacen("(back no)", "(back yes)", 1)
    );
    let out = design(changed.as_bytes());
    assert!(said(
        &out,
        "turn on via protection (only each via's own settings are read): covering"
    ));
}
