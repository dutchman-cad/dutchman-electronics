//! `k10-pad-kinds`: every pad shape with every kind of hole, pads of one side only, and a part on
//! the back.
use super::*;
use board_model::{Hole, PadShape};

const BOARD: &[u8] = include_bytes!("../boards/k10-pad-kinds.kicad_pcb");

const LETTERS: [&str; 7] = ["A", "B", "C", "D", "E", "F", "G"];
const COLUMNS: [f64; 7] = [7.0, 13.0, 19.0, 25.0, 31.0, 37.0, 43.0];
const ROUND: Option<Hole> = Some(Hole::Round { diameter: 0.8 });

/// The slot of a pad that is not turned.
fn slot() -> Option<Hole> {
    Some(Hole::Slot {
        width: 0.6,
        length: 1.2,
        rotation_deg: 0.0,
    })
}

/// A point of the pad's own frame (center at the origin, Y up), on the board.
fn placed((x, y): (f64, f64), at: Point, turn: f64) -> Point {
    let (sin, cos) = turn.to_radians().sin_cos();
    Point {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    }
}

/// Checks the shape of a column, A to G, at this place and turn.
fn check_shape(
    item: &CopperItem,
    column: usize,
    center: Point,
    turn: f64,
    said_hole: Option<Hole>,
) {
    let on = |list: &[(f64, f64)]| -> Vec<Point> {
        list.iter().map(|&q| placed(q, center, turn)).collect()
    };
    match item {
        CopperItem::Pad {
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole,
            bottom: None,
            ..
        } => {
            assert!(same(*at, center), "{at:?}");
            let (want, x, y) = match column {
                0 => (PadShape::Round, 2.4, 2.4),
                1 => (PadShape::Oval, 3.0, 2.0),
                2 => (PadShape::Rectangle, 3.0, 2.0),
                3 => (PadShape::RoundedRectangle { radius_ratio: 0.25 }, 3.0, 2.0),
                _ => panic!("column {column} is a plain pad"),
            };
            assert_eq!(*shape, want, "column {column}");
            assert!(near(*size_x, x) && near(*size_y, y), "column {column}");
            assert!(near(*rotation_deg, turn), "column {column}");
            assert_eq!(*hole, said_hole, "column {column}");
        }
        CopperItem::PolygonPad {
            at,
            shapes,
            hole,
            bottom: None,
            ..
        } => {
            assert!(same(*at, center), "{at:?}");
            assert_eq!(*hole, said_hole, "column {column}");
            match (column, shapes.as_slice()) {
                (4, [shape]) => {
                    // Two corners cut by 0.4, and two rounded to 0.2.
                    let round = (1.0 - std::f64::consts::FRAC_PI_4) * 0.2 * 0.2;
                    assert!(near(area(shape), 6.0 - 0.4 * 0.4 - 2.0 * round));
                    for cut in [[(-1.1, 1.0), (-1.5, 0.6)], [(1.1, -1.0), (1.5, -0.6)]] {
                        let ends = on(&cut);
                        assert!(
                            shape.segments.iter().any(|s| matches!(s,
                                Segment::Line { from, to }
                                if same(*from, ends[0]) && same(*to, ends[1])
                                    || same(*from, ends[1]) && same(*to, ends[0]))),
                            "no cut corner {cut:?} in {shape:?}"
                        );
                    }
                }
                (5, [shape]) => check_corners(
                    shape,
                    &on(&[(-1.5, -1.3), (1.5, -0.7), (1.5, 0.7), (-1.5, 1.3)]),
                ),
                (6, [anchor, drawn]) => {
                    check_corners(
                        anchor,
                        &on(&[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]),
                    );
                    check_corners(
                        drawn,
                        &on(&[
                            (-1.0, 1.0),
                            (1.8, 1.0),
                            (1.8, -0.5),
                            (1.0, -1.0),
                            (-1.0, -1.0),
                        ]),
                    );
                }
                _ => panic!("column {column}: {shapes:?}"),
            }
        }
        other => panic!("column {column}: {other:?}"),
    }
}

/// A pad's layer, plating, and covered mask.
fn facts<'a>(out: &'a ReadOutcome, item: &CopperItem) -> (&'a str, bool, [Option<bool>; 2]) {
    match item {
        CopperItem::Pad {
            layer: l,
            plated,
            tented,
            ..
        }
        | CopperItem::PolygonPad {
            layer: l,
            plated,
            tented,
            ..
        } => (layer(out, *l), *plated, *tented),
        other => panic!("not a pad: {other:?}"),
    }
}

#[test]
fn every_shape_has_every_kind_of_hole() {
    let out = design(BOARD);
    assert_eq!(out.board.copper.len(), 48);
    for (row, y, on, hole) in [
        ("1", 5.0, "F.Cu", None),
        ("2", 11.0, "*.Cu", ROUND),
        ("3", 17.0, "*.Cu", slot()),
    ] {
        for (column, x) in COLUMNS.into_iter().enumerate() {
            let name = format!("{row}{}", LETTERS[column]);
            let (_, item) = pad(&out, "U1", &name);
            check_shape(item, column, p(x, y), 0.0, hole);
            assert_eq!(
                facts(&out, item),
                (on, hole.is_some(), [None, None]),
                "{name}"
            );
        }
    }
}

#[test]
fn unplated_holes_keep_the_copper_around_them_and_have_no_number() {
    let out = design(BOARD);
    let unnumbered: Vec<_> = out
        .board
        .copper
        .iter()
        .filter(|c| c.pad_number() == Some(""))
        .collect();
    assert_eq!(unnumbered.len(), 14);
    for (y, hole) in [(23.0, ROUND), (29.0, slot())] {
        for (column, x) in COLUMNS.into_iter().enumerate() {
            let item = unnumbered
                .iter()
                .find(|c| match c {
                    CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => {
                        same(*at, p(x, y))
                    }
                    _ => false,
                })
                .unwrap_or_else(|| panic!("no pad at ({x}, {y})"));
            check_shape(item, column, p(x, y), 0.0, hole);
            assert_eq!(facts(&out, item), ("*.Cu", false, [None, None]));
        }
    }
}

#[test]
fn a_front_part_has_turned_pads_on_the_back_only() {
    let out = design(BOARD);
    for (column, x) in COLUMNS.into_iter().enumerate() {
        let (_, item) = pad(&out, "U2", &format!("B{}", LETTERS[column]));
        check_shape(item, column, p(x, 35.0), 30.0, None);
        assert_eq!(facts(&out, item), ("B.Cu", false, [None, None]));
    }
    // Copper on both sides, the mask open on one.
    for (name, x, covered) in [
        ("F", 7.0, [None, Some(true)]),
        ("B", 13.0, [Some(true), None]),
    ] {
        let (_, item) = pad(&out, "U2", name);
        check_shape(item, 3, p(x, 40.0), 0.0, ROUND);
        assert_eq!(facts(&out, item), ("*.Cu", true, covered), "{name}");
    }
}

#[test]
fn a_part_on_the_back_has_the_shapes_kicad_plots() {
    let out = design(BOARD);
    for (name, column, x, y) in [
        ("1", 3, 24.603074, 45.420201),
        ("2", 4, 29.301537, 43.710101),
        ("3", 5, 34.0, 42.0),
        ("4", 6, 38.698463, 40.289899),
    ] {
        let (_, item) = pad(&out, "U3", name);
        check_shape(item, column, p(x, y), 20.0, None);
        assert_eq!(facts(&out, item), ("B.Cu", false, [None, None]), "{name}");
    }
    // The corners of KiCad's Gerber plot.
    let shapes = |name| match pad(&out, "U3", name).1 {
        CopperItem::PolygonPad { shapes, .. } => shapes,
        other => panic!("{other:?}"),
    };
    check_corners(
        &shapes("3")[0],
        &[
            p(33.035087, 43.734631),
            p(35.648953, 42.144755),
            p(35.170125, 40.829185),
            p(32.145835, 41.291430),
        ],
    );
    check_corners(
        &shapes("4")[1],
        &[
            p(40.560920, 40.144109),
            p(39.980175, 40.887571),
            p(38.100791, 41.571611),
            p(37.416751, 39.692227),
            p(40.047890, 38.734570),
        ],
    );
}
