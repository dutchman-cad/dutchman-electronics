//! The outline against the numbers of our own boards.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{Contour, InputFormat, Outline, Point, ReadOutcome, Segment};
use gencad::Gencad;

const SHAPES: &str = include_str!("boards/k10-outline-shapes.cad");
const RESISTOR: &str = include_str!("boards/k10-one-resistor.cad");

fn read(text: &str) -> ReadOutcome {
    Gencad.read(text.as_bytes()).unwrap()
}

/// The corners of a contour of straight pieces.
fn corners(c: &Contour) -> Vec<Point> {
    c.segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            Segment::Arc { .. } => panic!("no curve is written as an arc"),
        })
        .collect()
}

fn has(c: &Contour, x: f64, y: f64) -> bool {
    corners(c)
        .iter()
        .any(|p| (p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001)
}

fn rectangle(outline: &Outline, x: [f64; 2], y: [f64; 2]) {
    assert_eq!(outline.outer.segments.len(), 4);
    for x in x {
        for y in y {
            assert!(has(&outline.outer, x, y), "({x}, {y})");
        }
    }
    assert!(outline.cutouts.is_empty());
}

#[test]
fn a_rectangle_lies_where_the_board_has_it() {
    rectangle(
        &read(RESISTOR).board.outline,
        [100.0, 150.0],
        [-100.0, -130.0],
    );
}

#[test]
fn negative_coordinates_and_a_stored_origin_give_the_page_point() {
    rectangle(
        &read(include_str!("boards/gencad-negative.cad"))
            .board
            .outline,
        [-50.0, 0.0],
        [0.0, 30.0],
    );
    for same in [
        include_str!("boards/gencad-origin.cad"),
        include_str!("boards/gencad-origin.stored.cad"),
    ] {
        rectangle(&read(same).board.outline, [100.0, 150.0], [-100.0, -130.0]);
    }
    // Here the file does not say where the page was: the drill origin (110, 125) is the zero.
    rectangle(
        &read(include_str!("boards/gencad-origin.used.cad"))
            .board
            .outline,
        [-10.0, 40.0],
        [-5.0, 25.0],
    );
}

/// The numbers are those of crates/kicad-pcb/tests/boards/outline-shapes.README.txt.
#[test]
fn a_rounded_corner_and_three_cutouts() {
    let outline = read(SHAPES).board.outline;
    // The corner at the upper right has a radius of 4 about (146, -104).
    for p in corners(&outline.outer) {
        if p.x > 146.0 && p.y > -104.0 {
            let r = (p.x - 146.0).hypot(p.y + 104.0);
            // KiCad wrote the arc as short lines, whose ends lie a little beside it.
            assert!((r - 4.0).abs() < 0.003, "{r}");
        }
    }
    assert!(has(&outline.outer, 100.0, -130.0));
    assert_eq!(outline.cutouts.len(), 3);
    let sizes: Vec<usize> = outline.cutouts.iter().map(|c| c.segments.len()).collect();
    let circle = outline
        .cutouts
        .iter()
        .find(|c| c.segments.len() > 4)
        .unwrap();
    for p in corners(circle) {
        let r = (p.x - 110.0).hypot(p.y + 115.0);
        assert!((r - 1.5).abs() < 0.003, "{r}");
    }
    assert!(sizes.contains(&3) && sizes.contains(&4), "{sizes:?}");
}

#[test]
fn an_empty_outline_is_said() {
    let (before, rest) = RESISTOR.split_once("$BOARD").unwrap();
    let (_, after) = rest.split_once("$ENDBOARD").unwrap();
    let out = read(&format!("{before}$BOARD\n$ENDBOARD{after}"));
    assert_eq!(out.board.outline, Outline::default());
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("the outline is omitted")));
}

#[test]
fn an_arc_and_an_open_line_in_the_outline() {
    let circle = "ARC 5 -4.5 5 -4.5 4.9 -4.5\nLINE 4.1 -4.1 4.2 -4.1\n$ENDBOARD";
    let out = read(&RESISTOR.replacen("$ENDBOARD", circle, 1));
    let [cutout] = &out.board.outline.cutouts[..] else {
        panic!("one cutout: {:?}", out.board.outline.cutouts);
    };
    let Segment::Arc { center, radius, .. } = cutout.segments[0] else {
        panic!("a circle: {cutout:?}");
    };
    assert!((center.x - 124.46).abs() < 1e-9 && (radius - 2.54).abs() < 1e-9);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message == "1 outline piece(s) that close no contour omitted"));
}

#[test]
fn a_damaged_number_is_an_error_that_names_the_line() {
    for bad in [
        "LINE 1 2 3",
        "LINE 1 2 3 x",
        "LINE 1 2 3 nan",
        "LINE 1 2 3 1e300",
    ] {
        let text = RESISTOR.replacen("$BOARD\n", &format!("$BOARD\n{bad}\n"), 1);
        let error = Gencad.read(text.as_bytes()).unwrap_err().to_string();
        assert!(error.contains("line 12"), "{bad}: {error}");
    }
}
