//! Every pad shape with every kind of hole, pads on the back, a part on the back, and pads with cut
//! corners, on our own exports (`tests/cases/k10-pad-kinds.README.txt`,
//! `k10-pad-settings.README.txt`, and `k10-cut-corners.README.txt`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use board_model::{
    Contour, CopperItem, Graphic, Hole, LayerKind, PadShape, Point, ReadError, ReadOutcome,
    Segment, Side,
};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::PathBuf;

struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn read(name: &str) -> ReadOutcome {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/cases")
        .join(name);
    let root = Folder(folder);
    let job = read_job(
        &std::fs::read(root.0.join(INFO_PATH)).unwrap(),
        &std::fs::read(root.0.join(MATRIX_PATH)).unwrap(),
    )
    .unwrap();
    job.read(&root).unwrap()
}

const COLUMNS: [f64; 7] = [107.0, 113.0, 119.0, 125.0, 131.0, 137.0, 143.0];
const ROUND: Option<Hole> = Some(Hole::Round { diameter: 0.8 });
const SLOT: Option<Hole> = Some(Hole::Slot {
    width: 0.6,
    length: 1.2,
    rotation_deg: 0.0,
});
/// A 3 x 2 rectangle with its top left and bottom right corners cut by 0.4.
const CUT: [(f64, f64); 6] = [
    (-1.5, -1.0),
    (1.1, -1.0),
    (1.5, -0.6),
    (1.5, 1.0),
    (-1.1, 1.0),
    (-1.5, 0.6),
];
const TRAPEZOID: [(f64, f64); 4] = [(-1.5, -1.3), (1.5, -0.7), (1.5, 0.7), (-1.5, 1.3)];
const CUSTOM: [(f64, f64); 5] = [
    (1.8, -0.5),
    (1.0, -1.0),
    (-1.0, -1.0),
    (-1.0, 1.0),
    (1.8, 1.0),
];

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn same(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

fn copper(out: &ReadOutcome, side: Side) -> usize {
    out.board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Copper && l.side == Some(side))
        .unwrap()
}

/// The rows of holes of U1 on both sides: Y, the hole, and whether it is plated.
const ROWS: [(f64, Option<Hole>, bool); 4] = [
    (-111.0, ROUND, true),
    (-117.0, SLOT, true),
    (-123.0, ROUND, false),
    (-129.0, SLOT, false),
];

#[test]
fn plain_pads_keep_their_shape_their_turn_and_their_hole() {
    let out = read("k10-pad-kinds");
    for side in [Side::Top, Side::Bottom] {
        let layer = copper(&out, side);
        // Center, column, turn, hole, and plating.
        let mut wanted = Vec::new();
        for (column, x) in COLUMNS.into_iter().enumerate().take(4) {
            for (y, hole, plated) in ROWS {
                wanted.push((Point { x, y }, column, 0.0, hole, plated));
            }
            let (y, turn) = match side {
                Side::Top => (-105.0, 0.0),
                Side::Bottom => (-135.0, 30.0),
            };
            wanted.push((Point { x, y }, column, turn, None, false));
        }
        for x in [107.0, 113.0] {
            wanted.push((Point { x, y: -140.0 }, 3, 0.0, ROUND, true));
        }
        let mut found = 0;
        for (center, column, turn, want_hole, want_plated) in &wanted {
            let pads: Vec<_> = out
                .board
                .copper
                .iter()
                .filter(|c| {
                    matches!(c, CopperItem::Pad { layer: l, at, .. }
                        if *l == layer && same(*at, *center))
                })
                .collect();
            let [CopperItem::Pad {
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                ..
            }] = pads.as_slice()
            else {
                panic!("{side:?} {center:?}: {pads:?}");
            };
            let (x, y) = if *column == 0 { (2.4, 2.4) } else { (3.0, 2.0) };
            assert!(near(*size_x, x) && near(*size_y, y), "{center:?}");
            assert!(
                match (column, shape) {
                    (0, PadShape::Round) | (1, PadShape::Oval) | (2, PadShape::Rectangle) => true,
                    (3, PadShape::RoundedRectangle { radius_ratio }) => near(*radius_ratio, 0.25),
                    _ => false,
                },
                "{center:?}: {shape:?}"
            );
            // The turn of a circle is not kept.
            assert!(
                *column == 0 || near(*rotation_deg, *turn),
                "{center:?}: {rotation_deg}"
            );
            assert_eq!((*hole, *plated), (*want_hole, *want_plated), "{center:?}");
            found += 1;
        }
        assert_eq!(found, 22);
    }
}

/// A pad that is drawn by its outline, from the README.txt of the board.
struct Drawn {
    part: &'static str,
    number: Option<String>,
    at: Point,
    turn: f64,
    corners: &'static [(f64, f64)],
    hole: Option<Hole>,
    plated: bool,
}

/// The pads of the last three columns on one side: cut corners, trapezoids, and custom pads.
fn drawn(side: Side) -> Vec<Drawn> {
    let mut out = Vec::new();
    let mut add = |part, number: Option<String>, (x, y), turn, corners, hole, plated| {
        out.push(Drawn {
            part,
            number,
            at: Point { x, y },
            turn,
            corners,
            hole,
            plated,
        });
    };
    for (x, letter, corners) in [
        (COLUMNS[4], 'E', CUT.as_slice()),
        (COLUMNS[5], 'F', TRAPEZOID.as_slice()),
        (COLUMNS[6], 'G', CUSTOM.as_slice()),
    ] {
        for (y, hole, plated) in ROWS {
            let number = match y {
                y if near(y, -111.0) => Some(format!("2{letter}")),
                y if near(y, -117.0) => Some(format!("3{letter}")),
                _ => None,
            };
            add("U1", number, (x, y), 0.0, corners, hole, plated);
        }
        let (part, number, y, turn) = match side {
            Side::Top => ("U1", format!("1{letter}"), -105.0, 0.0),
            Side::Bottom => ("U2", format!("B{letter}"), -135.0, 30.0),
        };
        add(part, Some(number), (x, y), turn, corners, None, false);
    }
    if side == Side::Bottom {
        // The part on the back.
        for (number, at, corners) in [
            ("2", (129.301537, -143.710101), CUT.as_slice()),
            ("3", (134.0, -142.0), TRAPEZOID.as_slice()),
            ("4", (138.698463, -140.289899), CUSTOM.as_slice()),
        ] {
            add("U3", Some(number.into()), at, 20.0, corners, None, false);
        }
    }
    out
}

/// Whether an outline has these corners of its pad's frame, at `at` and turned by `turn`.
fn has_corners(shapes: &[Contour], at: Point, turn: f64, corners: &[(f64, f64)]) -> bool {
    let [contour] = shapes else {
        return false;
    };
    let got: Vec<Point> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            other => panic!("not a line: {other:?}"),
        })
        .collect();
    let (sin, cos) = turn.to_radians().sin_cos();
    got.len() == corners.len()
        && corners.iter().all(|(x, y)| {
            let corner = Point {
                x: at.x + x * cos - y * sin,
                y: at.y + x * sin + y * cos,
            };
            got.iter().any(|g| same(*g, corner))
        })
}

#[test]
fn drawn_pads_have_their_corners_their_names_and_their_holes() {
    let out = read("k10-pad-kinds");
    for (side, count) in [(Side::Top, 15), (Side::Bottom, 18)] {
        let layer = copper(&out, side);
        let wanted = drawn(side);
        assert_eq!(wanted.len(), count);
        let found = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::PolygonPad { layer: l, .. } if *l == layer))
            .count();
        assert_eq!(found, count, "{side:?}");
        for want in wanted {
            let pads: Vec<_> = out
                .board
                .copper
                .iter()
                .filter(|c| {
                    matches!(c, CopperItem::PolygonPad { layer: l, at, .. }
                        if *l == layer && same(*at, want.at))
                })
                .collect();
            let [CopperItem::PolygonPad {
                number,
                shapes,
                hole,
                plated,
                owner,
                ..
            }] = pads.as_slice()
            else {
                panic!("{side:?} {:?}: {pads:?}", want.at);
            };
            assert_eq!(*number, want.number, "{:?}", want.at);
            assert_eq!(owner.as_deref(), Some(want.part), "{:?}", want.at);
            assert_eq!((*hole, *plated), (want.hole, want.plated), "{:?}", want.at);
            assert!(
                has_corners(shapes, want.at, want.turn, want.corners),
                "{side:?} {:?}: {shapes:?}",
                want.at
            );
        }
    }
    // Each hole is in its pad, so no pad of a bare hole is added.
    assert_eq!(out.board.copper.len(), 37 + 41);
    // The first pad of the part on the back is a plain rounded rectangle.
    let first = Point {
        x: 124.603074,
        y: -145.420201,
    };
    assert!(out.board.copper.iter().any(|c| matches!(c,
        CopperItem::Pad { at, shape: PadShape::RoundedRectangle { .. }, rotation_deg, owner, .. }
        if same(*at, first) && near(*rotation_deg, 20.0) && owner.as_deref() == Some("U3"))));
}

/// No copper record is left out. A note counts the pads with cut corners whose other corners we
/// draw sharp: 5 in front and 6 behind on `k10-pad-kinds`, and five on each of the four parts of
/// `k10-cut-corners`.
#[test]
fn no_copper_record_is_left_out_and_sharp_corners_are_counted() {
    for (name, pads) in [("k10-pad-kinds", 5 + 6), ("k10-cut-corners", 4 * 5)] {
        let out = read(name);
        assert!(!out
            .notes
            .iter()
            .any(|n| n.message.contains("copper record(s) are omitted")));
        let sharp = format!(
            "ODB++: {pads} pad(s) with cut corners have their other corners drawn sharp; the file \
             does not say whether those are rounded"
        );
        assert!(out.notes.iter().any(|n| n.message == sharp), "{name}");
    }
}

/// The center and the size of an outline that is not turned.
fn measured(contour: &Contour) -> (Point, [f64; 2]) {
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    for segment in &contour.segments {
        if let Segment::Line { from, to } = segment {
            for p in [from, to] {
                low = [low[0].min(p.x), low[1].min(p.y)];
                high = [high[0].max(p.x), high[1].max(p.y)];
            }
        }
    }
    let center = Point {
        x: (low[0] + high[0]) / 2.0,
        y: (low[1] + high[1]) / 2.0,
    };
    (center, [high[0] - low[0], high[1] - low[1]])
}

#[test]
fn mask_and_paste_openings_have_the_sizes_the_pads_ask_for() {
    let out = read("k10-pad-settings");
    let plain = [3.0, 2.0];
    for (side, y) in [(Side::Top, -106.0), (Side::Bottom, -114.0)] {
        let mask: Vec<_> = out
            .board
            .mask_openings
            .iter()
            .filter(|o| o.side == side)
            .map(|o| measured(&o.contour))
            .collect();
        let paste: Vec<_> = out
            .board
            .graphics
            .iter()
            .filter_map(|g| match g {
                Graphic::Area { layer, contour, .. }
                    if out.board.layers[*layer].kind == LayerKind::Paste
                        && out.board.layers[*layer].side == Some(side) =>
                {
                    Some(measured(contour))
                }
                _ => None,
            })
            .collect();
        assert_eq!((mask.len(), paste.len()), (10, 10), "{side:?}");
        let mut x = 100.0;
        for i in 0..10 {
            x += 4.5;
            let at = Point { x, y };
            let open = if i == 0 { [3.2, 2.2] } else { plain };
            let pasted = match i {
                1 => [2.9, 1.9],
                2 => [2.4, 1.6],
                3 => [2.3, 1.5],
                _ => plain,
            };
            for (openings, want) in [(&mask, open), (&paste, pasted)] {
                let (_, got) = openings
                    .iter()
                    .find(|(center, _)| same(*center, at))
                    .unwrap_or_else(|| panic!("no opening at {at:?}"));
                assert!(
                    got.iter().zip(want).all(|(g, w)| near(*g, w)),
                    "{at:?}: {got:?} {want:?}"
                );
            }
        }
    }
}

/// `k10-cut-corners.README.txt`: each part has five rectangles with cut corners, a rectangle, and
/// an oval, turned or not, in front and behind.
#[test]
fn cut_corners_and_turns_are_read_on_both_sides() {
    let out = read("k10-cut-corners");
    assert_eq!(out.board.copper.len(), 4 * 7);
    assert_eq!(out.board.mask_openings.len(), 4 * 7);
    for (part, y, turn, side) in [
        ("U1", -105.0, 0.0, Side::Top),
        ("U2", -112.0, 30.0, Side::Top),
        ("U3", -119.0, 0.0, Side::Bottom),
        ("U4", -126.0, 30.0, Side::Bottom),
    ] {
        let layer = copper(&out, side);
        // The cut corners: top left, top right, bottom right, and bottom left.
        for (name, x, cut) in [
            ("1", 105.0, [true, false, false, false]),
            ("2", 110.0, [false, true, false, false]),
            ("3", 115.0, [false, false, true, false]),
            ("4", 120.0, [false, false, false, true]),
            ("5", 125.0, [true, true, false, false]),
        ] {
            let mut corners = Vec::new();
            let signs = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
            for ((sx, sy), cut) in signs.into_iter().zip(cut) {
                if cut {
                    corners.push((sx * 1.1, sy));
                    corners.push((sx * 1.5, sy * 0.6));
                } else {
                    corners.push((sx * 1.5, sy));
                }
            }
            let at = Point { x, y };
            assert!(
                out.board.copper.iter().any(|c| matches!(c,
                    CopperItem::PolygonPad { layer: l, at: a, number, shapes, owner, .. }
                    if *l == layer
                        && same(*a, at)
                        && number.as_deref() == Some(name)
                        && owner.as_deref() == Some(part)
                        && has_corners(shapes, at, turn, &corners))),
                "{part} {name}"
            );
        }
        for (x, want) in [(130.0, PadShape::Rectangle), (135.0, PadShape::Oval)] {
            // A rectangle and an oval look the same after half a turn.
            assert!(
                out.board.copper.iter().any(|c| matches!(c,
                    CopperItem::Pad { layer: l, at, shape, size_x, size_y, rotation_deg, owner, .. }
                    if *l == layer
                        && same(*at, Point { x, y })
                        && *shape == want
                        && near(*size_x, 3.0)
                        && near(*size_y, 2.0)
                        && near((rotation_deg - turn + 90.0).rem_euclid(180.0), 90.0)
                        && owner.as_deref() == Some(part))),
                "{part}: no {want:?} at ({x}, {y})"
            );
        }
    }
}
