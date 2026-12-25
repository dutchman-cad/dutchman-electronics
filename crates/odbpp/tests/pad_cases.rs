//! Every pad shape with every kind of hole, pads on the back, and a part on the back, on our own
//! exports (`tests/cases/k10-pad-kinds.README.txt` and `k10-pad-settings.README.txt`).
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

/// A pad's place, its turn, and its corners.
type Wanted<'a> = (Point, f64, &'a [(f64, f64)]);

#[test]
fn trapezoids_and_custom_pads_are_areas_where_kicad_drew_them() {
    let out = read("k10-pad-kinds");
    for side in [Side::Top, Side::Bottom] {
        let layer = copper(&out, side);
        let mut wanted: Vec<Wanted<'_>> = Vec::new();
        for y in [-111.0, -117.0, -123.0, -129.0] {
            wanted.push((Point { x: 137.0, y }, 0.0, &TRAPEZOID));
            wanted.push((Point { x: 143.0, y }, 0.0, &CUSTOM));
        }
        match side {
            Side::Top => {
                let y = -105.0;
                wanted.push((Point { x: 137.0, y }, 0.0, &TRAPEZOID));
                wanted.push((Point { x: 143.0, y }, 0.0, &CUSTOM));
            }
            Side::Bottom => {
                let y = -135.0;
                wanted.push((Point { x: 137.0, y }, 30.0, &TRAPEZOID));
                wanted.push((Point { x: 143.0, y }, 30.0, &CUSTOM));
                // The part on the back.
                let (x, y) = (134.0, -142.0);
                wanted.push((Point { x, y }, 20.0, &TRAPEZOID));
                let (x, y) = (138.698463, -140.289899);
                wanted.push((Point { x, y }, 20.0, &CUSTOM));
            }
        }
        let areas: Vec<Vec<Point>> = out
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer: l,
                    contour,
                    holes,
                    ..
                } if *l == layer => {
                    assert!(holes.is_empty());
                    Some(
                        contour
                            .segments
                            .iter()
                            .map(|s| match s {
                                Segment::Line { from, .. } => *from,
                                other => panic!("not a line: {other:?}"),
                            })
                            .collect(),
                    )
                }
                _ => None,
            })
            .collect();
        assert_eq!(areas.len(), wanted.len(), "{side:?}");
        for (center, turn, corners) in wanted {
            let (sin, cos) = turn.to_radians().sin_cos();
            let on_board = |&(x, y): &(f64, f64)| Point {
                x: center.x + x * cos - y * sin,
                y: center.y + x * sin + y * cos,
            };
            assert!(
                areas.iter().any(|area| area.len() == corners.len()
                    && corners
                        .iter()
                        .all(|c| area.iter().any(|a| same(*a, on_board(c))))),
                "{side:?}: no area at {center:?}"
            );
        }
    }
}

/// A hole inside an area or a pad that is not read is a pad of its own size.
#[test]
fn holes_without_a_plain_pad_stay() {
    let out = read("k10-pad-kinds");
    for x in [131.0, 137.0, 143.0] {
        for (y, hole, plated) in ROWS {
            let at = Point { x, y };
            let found: Vec<_> = out
                .board
                .copper
                .iter()
                .filter_map(|c| match c {
                    CopperItem::Pad {
                        at: a,
                        hole,
                        plated,
                        owner: None,
                        ..
                    } if same(*a, at) => Some((*hole, *plated)),
                    _ => None,
                })
                .collect();
            assert_eq!(found, [(hole, plated)], "{at:?}");
        }
    }
    assert_eq!(out.board.copper.len(), 2 * 22 + 10 + 12 + 12);
}

/// Two things are not read, and notes count them: the symbol of a rectangle with cut corners (5
/// pads in front, 6 behind), and the turned pad 1 of the part on the back.
#[test]
fn what_is_not_read_is_counted() {
    let out = read("k10-pad-kinds");
    for message in [
        "ODB++: 11 copper record(s) are omitted: a symbol that is not understood \
         (rect3000.0x2000.0xc400.0x24)",
        "ODB++: 1 copper record(s) are omitted: a mirrored pad turned by an angle that is not a \
         multiple of 90 degrees",
    ] {
        assert!(
            out.notes.iter().any(|n| n.message == message),
            "no note: {message}"
        );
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

/// `k10-cut-corners.README.txt`: the rectangle and the oval of each part. Those of the turned part on
/// the back are not read, and neither are the twenty pads with cut corners; notes count both.
#[test]
fn turned_pads_in_front_are_read_and_those_behind_are_counted() {
    let out = read("k10-cut-corners");
    let mut pads = 0;
    for (y, turn, side) in [
        (-105.0, 0.0, Side::Top),
        (-112.0, 30.0, Side::Top),
        (-119.0, 0.0, Side::Bottom),
    ] {
        for (x, want) in [(130.0, PadShape::Rectangle), (135.0, PadShape::Oval)] {
            assert!(
                out.board.copper.iter().any(|c| matches!(c,
                    CopperItem::Pad { layer, at, shape, size_x, size_y, rotation_deg, .. }
                    if out.board.layers[*layer].side == Some(side)
                        && same(*at, Point { x, y })
                        && *shape == want
                        && near(*size_x, 3.0)
                        && near(*size_y, 2.0)
                        && near(*rotation_deg, turn))),
                "no {want:?} at ({x}, {y})"
            );
            pads += 1;
        }
    }
    assert_eq!(out.board.copper.len(), pads);
    for message in [
        "ODB++: 20 copper record(s) are omitted: a symbol that is not understood \
         (rect3000.0x2000.0xc400.0x1, rect3000.0x2000.0xc400.0x12, rect3000.0x2000.0xc400.0x2, \
         rect3000.0x2000.0xc400.0x3, rect3000.0x2000.0xc400.0x4)",
        "ODB++: 2 copper record(s) are omitted: a mirrored pad turned by an angle that is not a \
         multiple of 90 degrees",
    ] {
        assert!(
            out.notes.iter().any(|n| n.message == message),
            "no note: {message}"
        );
    }
}
