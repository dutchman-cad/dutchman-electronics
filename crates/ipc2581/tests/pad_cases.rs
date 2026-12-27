//! Every pad shape with every kind of hole, pads on the back, and a part on the back, on our own
//! exports (`tests/cases/k10-pad-kinds.README.txt` and `k10-pad-settings.README.txt`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use board_model::{
    Contour, CopperItem, Detection, Graphic, Hole, InputFormat, LayerKind, PadShape, Point,
    ReadError, ReadOutcome, Segment, Side,
};
use ipc2581::Ipc2581;

const KINDS_B: &str = include_str!("cases/k10-pad-kinds-b.xml");
const KINDS_C: &str = include_str!("cases/k10-pad-kinds-c.xml");
const SETTINGS_B: &str = include_str!("cases/k10-pad-settings-b.xml");
const SETTINGS_C: &str = include_str!("cases/k10-pad-settings-c.xml");

const COLUMNS: [f64; 7] = [107.0, 113.0, 119.0, 125.0, 131.0, 137.0, 143.0];
const ROUND: Option<Hole> = Some(Hole::Round { diameter: 0.8 });
const SLOT: Option<Hole> = Some(Hole::Slot {
    width: 0.6,
    length: 1.2,
    rotation_deg: 0.0,
});
/// The column of the rectangle with two cut corners.
const CUT: usize = 4;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn same(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

fn read(text: &str) -> ReadOutcome {
    Ipc2581.read(text.as_bytes()).unwrap()
}

/// A revision B export with its root saying that it is revision C, and with the step type that
/// revision C states and revision B does not.
fn as_revision_c(text: &str) -> String {
    assert_eq!(text.matches("revision=\"B\"").count(), 1);
    assert_eq!(text.matches("<Step name=").count(), 1);
    text.replace("revision=\"B\"", "revision=\"C\"")
        .replace("<Step name=", "<Step type=\"BOARD\" name=")
}

/// One pad of the board on one copper layer.
struct Want {
    part: &'static str,
    number: Option<String>,
    column: usize,
    at: Point,
    turn: f64,
    hole: Option<Hole>,
    plated: bool,
}

/// The pads of `k10-pad-kinds` on one side, from the README.txt of the board.
fn wanted(side: Side) -> Vec<Want> {
    let mut out = Vec::new();
    let mut add = |part, number: Option<String>, column, (x, y), turn, hole, plated| {
        out.push(Want {
            part,
            number,
            column,
            at: Point { x, y },
            turn,
            hole,
            plated,
        });
    };
    for (column, x) in COLUMNS.into_iter().enumerate() {
        let letter = ["A", "B", "C", "D", "E", "F", "G"][column];
        let named = |row: &str| Some(format!("{row}{letter}"));
        match side {
            Side::Top => add("U1", named("1"), column, (x, -105.0), 0.0, None, false),
            Side::Bottom => add("U2", named("B"), column, (x, -135.0), 30.0, None, false),
        }
        add("U1", named("2"), column, (x, -111.0), 0.0, ROUND, true);
        add("U1", named("3"), column, (x, -117.0), 0.0, SLOT, true);
        add("U1", None, column, (x, -123.0), 0.0, ROUND, false);
        add("U1", None, column, (x, -129.0), 0.0, SLOT, false);
    }
    for (name, x) in [("F", 107.0), ("B", 113.0)] {
        add("U2", Some(name.into()), 3, (x, -140.0), 0.0, ROUND, true);
    }
    if side == Side::Bottom {
        for (name, column, at) in [
            ("1", 3, (124.603074, -145.420201)),
            ("2", 4, (129.301537, -143.710101)),
            ("3", 5, (134.0, -142.0)),
            ("4", 6, (138.698463, -140.289899)),
        ] {
            add("U3", Some(name.into()), column, at, 20.0, None, false);
        }
    }
    out
}

/// The corners of the trapezoid and of the custom pad, in the pad's own frame.
fn own_corners(column: usize) -> &'static [(f64, f64)] {
    match column {
        5 => &[(-1.5, -1.3), (1.5, -0.7), (1.5, 0.7), (-1.5, 1.3)],
        6 => &[
            (1.8, -0.5),
            (1.0, -1.0),
            (-1.0, -1.0),
            (-1.0, 1.0),
            (1.8, 1.0),
        ],
        _ => panic!("column {column} has no corners"),
    }
}

fn check_corners(contour: &Contour, want: &Want) {
    let got: Vec<Point> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            other => panic!("not a line: {other:?}"),
        })
        .collect();
    let corners = own_corners(want.column);
    assert_eq!(got.len(), corners.len(), "{got:?}");
    let (sin, cos) = want.turn.to_radians().sin_cos();
    for (x, y) in corners {
        let corner = Point {
            x: want.at.x + x * cos - y * sin,
            y: want.at.y + x * sin + y * cos,
        };
        assert!(
            got.iter().any(|g| same(*g, corner)),
            "{corner:?} is not in {got:?}"
        );
    }
}

/// Checks the pads of one side. `slots` is whether the export says where its slots are.
fn check_side(out: &ReadOutcome, side: Side, slots: bool) {
    let layer = out
        .board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Copper && l.side == Some(side))
        .unwrap();
    let pads: Vec<&CopperItem> = out
        .board
        .copper
        .iter()
        .filter(|c| {
            matches!(c, CopperItem::Pad { layer: l, owner: Some(_), .. }
                | CopperItem::PolygonPad { layer: l, owner: Some(_), .. } if *l == layer)
        })
        .collect();
    let mut checked = 0;
    for want in wanted(side) {
        let found: Vec<_> = pads
            .iter()
            .filter(|c| match c {
                CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => {
                    same(*at, want.at)
                }
                _ => false,
            })
            .collect();
        if want.column == CUT {
            assert!(found.is_empty(), "{found:?}");
            continue;
        }
        let [item] = found.as_slice() else {
            panic!("{side:?} {:?}: {found:?}", want.at);
        };
        let slot = matches!(want.hole, Some(Hole::Slot { .. }));
        let (hole, plated) = if slot && !slots {
            (None, false)
        } else {
            (want.hole, want.plated)
        };
        match item {
            CopperItem::Pad {
                number,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole: got,
                plated: lined,
                owner,
                ..
            } => {
                assert_eq!(*number, want.number, "{:?}", want.at);
                assert_eq!(owner.as_deref(), Some(want.part), "{:?}", want.at);
                assert_eq!((*got, *lined), (hole, plated), "{:?}", want.at);
                let (x, y) = if want.column == 0 {
                    (2.4, 2.4)
                } else {
                    (3.0, 2.0)
                };
                assert!(near(*size_x, x) && near(*size_y, y), "{:?}", want.at);
                assert!(near(*rotation_deg, want.turn), "{:?}", want.at);
                assert!(
                    match (want.column, shape) {
                        (0, PadShape::Round) | (1, PadShape::Oval) | (2, PadShape::Rectangle) =>
                            true,
                        (3, PadShape::RoundedRectangle { radius_ratio }) =>
                            near(*radius_ratio, 0.25),
                        _ => false,
                    },
                    "{:?}: {shape:?}",
                    want.at
                );
            }
            CopperItem::PolygonPad {
                number,
                shapes,
                hole: got,
                plated: lined,
                owner,
                ..
            } => {
                assert_eq!(*number, want.number, "{:?}", want.at);
                assert_eq!(owner.as_deref(), Some(want.part), "{:?}", want.at);
                assert_eq!((*got, *lined), (hole, plated), "{:?}", want.at);
                let [contour] = shapes.as_slice() else {
                    panic!("{:?}: {shapes:?}", want.at);
                };
                check_corners(contour, &want);
            }
            other => panic!("{other:?}"),
        }
        checked += 1;
    }
    assert_eq!(pads.len(), checked, "{side:?}");
}

/// The count that starts each note with these words, added up.
fn counted(out: &ReadOutcome, words: &str) -> usize {
    out.notes
        .iter()
        .filter(|n| n.message.contains(words))
        .map(|n| {
            let count = n.message.split(' ').next().unwrap();
            count.parse::<usize>().unwrap()
        })
        .sum()
}

#[test]
fn every_pad_keeps_its_shape_its_turn_and_its_hole() {
    let out = read(KINDS_C);
    check_side(&out, Side::Top, true);
    check_side(&out, Side::Bottom, true);
}

/// `RectCham` is not read: a note counts each such pad, on each layer, and its hole stays.
#[test]
fn pads_with_cut_corners_are_counted_and_keep_their_holes() {
    let out = read(KINDS_C);
    assert_eq!(
        counted(&out, "unsupported pad shape (RECTCHAMFERED_"),
        5 + 6
    );
    for (y, hole, plated) in [
        (-111.0, ROUND, true),
        (-117.0, SLOT, true),
        (-123.0, ROUND, false),
        (-129.0, SLOT, false),
    ] {
        let at = Point { x: COLUMNS[CUT], y };
        let bare: Vec<_> = out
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
        assert_eq!(bare, [(hole, plated)], "{at:?}");
    }
}

#[test]
fn revision_b_is_refused() {
    assert_eq!(Ipc2581.detect(KINDS_B.as_bytes(), None), Detection::No);
    let refused = Ipc2581.read(KINDS_B.as_bytes());
    assert!(matches!(refused, Err(ReadError::NotYet(why)) if why == "IPC-2581 revision B"));
}

/// Read as if it were revision C, KiCad's revision B export gives the same pads. Its slots have no
/// place in the file, so they are missing, and a note counts them.
#[test]
fn a_revision_b_export_has_the_same_pads_and_no_place_for_its_slots() {
    let out = read(&as_revision_c(KINDS_B));
    check_side(&out, Side::Top, false);
    check_side(&out, Side::Bottom, false);
    assert_eq!(counted(&out, "slot cavities that cannot be read"), 14);
}

/// The size and the corner radius of an outline that is not turned.
fn measured(contour: &Contour) -> (Point, [f64; 3]) {
    let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
    let mut corner = 0.0;
    for segment in &contour.segments {
        match segment {
            Segment::Line { from, to } => {
                for p in [from, to] {
                    low = [low[0].min(p.x), low[1].min(p.y)];
                    high = [high[0].max(p.x), high[1].max(p.y)];
                }
            }
            Segment::Arc { radius, .. } => corner = *radius,
        }
    }
    let center = Point {
        x: (low[0] + high[0]) / 2.0,
        y: (low[1] + high[1]) / 2.0,
    };
    (center, [high[0] - low[0], high[1] - low[1], corner])
}

#[test]
fn mask_and_paste_openings_have_the_sizes_the_pads_ask_for() {
    check_openings(&read(SETTINGS_C));
    check_openings(&read(&as_revision_c(SETTINGS_B)));
}

fn check_openings(out: &ReadOutcome) {
    let plain = [3.0, 2.0, 0.5];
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
            let open = if i == 0 { [3.2, 2.2, 0.6] } else { plain };
            let pasted = match i {
                1 => [2.9, 1.9, 0.45],
                2 => [2.4, 1.6, 0.3],
                3 => [2.3, 1.5, 0.25],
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

/// `k10-cut-corners.README.txt`: the rectangle and the oval of each part keep their turn, also on a
/// part on the back, and the twenty pads with cut corners are counted.
#[test]
fn turned_pads_of_both_sides_keep_their_turn_beside_the_cut_ones() {
    let b = include_str!("cases/k10-cut-corners-b.xml");
    let c = include_str!("cases/k10-cut-corners-c.xml");
    for out in [read(c), read(&as_revision_c(b))] {
        let mut wanted = Vec::new();
        for (part, y, turn, side) in [
            ("U1", -105.0, 0.0, Side::Top),
            ("U2", -112.0, 30.0, Side::Top),
            ("U3", -119.0, 0.0, Side::Bottom),
            ("U4", -126.0, 30.0, Side::Bottom),
        ] {
            for (x, shape) in [(130.0, PadShape::Rectangle), (135.0, PadShape::Oval)] {
                wanted.push((part, Point { x, y }, turn, side, shape));
            }
        }
        assert_eq!(out.board.copper.len(), wanted.len());
        for (part, center, turn, side, want) in wanted {
            assert!(
                out.board.copper.iter().any(|c| matches!(c,
                    CopperItem::Pad { layer, at, shape, size_x, size_y, rotation_deg, owner, .. }
                    if out.board.layers[*layer].side == Some(side)
                        && same(*at, center)
                        && *shape == want
                        && near(*size_x, 3.0)
                        && near(*size_y, 2.0)
                        && near(*rotation_deg, turn)
                        && owner.as_deref() == Some(part))),
                "{part}: no {want:?} at {center:?}"
            );
        }
        assert_eq!(counted(&out, "unsupported pad shape (RECTCHAMFERED_"), 20);
    }
}
