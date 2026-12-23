//! An outline with pieces shorter than the 0.005 mm joining tolerance. The board is made by
//! hand here: a 10 x 5 mm rectangle whose two left corners each have a 0.003 mm line, one of
//! them first in the file.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{InputFormat, Point, Segment};
use kicad_pcb::KiCad;

#[test]
fn a_piece_shorter_than_the_tolerance_stays_in_its_contour() {
    let lines = [
        ((0.0, 0.0), (0.003, 0.0)),
        ((0.003, 0.0), (10.0, 0.0)),
        ((10.0, 0.0), (10.0, 5.0)),
        ((10.0, 5.0), (0.003, 5.0)),
        // The long side comes before the short piece that leads to it.
        ((0.0, 5.0), (0.0, 0.0)),
        ((0.003, 5.0), (0.0, 5.0)),
    ];
    let mut text = String::from(
        "(kicad_pcb (version 20260206) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) \
         (25 \"Edge.Cuts\" user))",
    );
    for ((x0, y0), (x1, y1)) in lines {
        text.push_str(&format!(
            "(gr_line (start {x0} {y0}) (end {x1} {y1}) (layer \"Edge.Cuts\"))"
        ));
    }
    text.push(')');
    let outline = KiCad.read(text.as_bytes()).unwrap().board.outline;
    assert!(outline.cutouts.is_empty(), "{:?}", outline.cutouts);
    let ends: Vec<(Point, Point)> = outline
        .outer
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => (from, to),
            Segment::Arc { .. } => panic!("{s:?}"),
        })
        .collect();
    assert_eq!(ends.len(), 6);
    for (i, (_, to)) in ends.iter().enumerate() {
        let next = ends[(i + 1) % ends.len()].0;
        assert!((to.x - next.x).abs() < 0.001 && (to.y - next.y).abs() < 0.001);
    }
}
