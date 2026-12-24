//! `k10-cut-corners`: rectangles with one cut corner each, turned and not, in front and behind.
use super::*;
use board_model::PadShape;

const BOARD: &[u8] = include_bytes!("../boards/k10-cut-corners.kicad_pcb");

/// The outline of a pad in its own frame (center at the origin, Y up). `cut` says which corners are
/// cut: top left, top right, bottom right, bottom left.
fn outline(cut: [bool; 4]) -> Vec<(f64, f64)> {
    let signs = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    let mut points = Vec::new();
    for ((sx, sy), cut) in signs.into_iter().zip(cut) {
        if cut {
            points.push((sx * 1.1, sy));
            points.push((sx * 1.5, sy * 0.6));
        } else {
            points.push((sx * 1.5, sy));
        }
    }
    points
}

#[test]
fn each_pad_loses_the_corner_it_names() {
    let out = design(BOARD);
    assert_eq!(out.board.copper.len(), 28);
    for (part, y, turn, side) in [
        ("U1", 5.0, 0.0, "F.Cu"),
        ("U2", 12.0, 30.0, "F.Cu"),
        ("U3", 19.0, 0.0, "B.Cu"),
        ("U4", 26.0, 30.0, "B.Cu"),
    ] {
        for (name, x, cut) in [
            ("1", 5.0, [true, false, false, false]),
            ("2", 10.0, [false, true, false, false]),
            ("3", 15.0, [false, false, true, false]),
            ("4", 20.0, [false, false, false, true]),
            ("5", 25.0, [true, true, false, false]),
        ] {
            let CopperItem::PolygonPad {
                layer: l,
                at,
                shapes,
                hole: None,
                ..
            } = pad(&out, part, name).1
            else {
                panic!("{part} {name} is no outline");
            };
            assert_eq!(layer(&out, *l), side);
            assert!(same(*at, p(x, y)), "{part} {name}: {at:?}");
            let [contour] = shapes.as_slice() else {
                panic!("{part} {name}: {shapes:?}");
            };
            let (sin, cos) = f64::to_radians(turn).sin_cos();
            let want: Vec<Point> = outline(cut)
                .into_iter()
                .map(|(px, py)| Point {
                    x: at.x + px * cos - py * sin,
                    y: at.y + px * sin + py * cos,
                })
                .collect();
            check_corners(contour, &want);
        }
        for (name, x, want) in [
            ("6", 30.0, PadShape::Rectangle),
            ("7", 35.0, PadShape::Oval),
        ] {
            let CopperItem::Pad {
                layer: l,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                ..
            } = pad(&out, part, name).1
            else {
                panic!("{part} {name} is an outline");
            };
            assert_eq!((layer(&out, *l), *shape), (side, want));
            assert!(same(*at, p(x, y)), "{part} {name}: {at:?}");
            assert!(near(*size_x, 3.0) && near(*size_y, 2.0));
            assert!(near(*rotation_deg, turn), "{part} {name}: {rotation_deg}");
        }
    }
}
