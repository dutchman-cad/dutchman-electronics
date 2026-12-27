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

/// The corners of the rectangle with two cut corners, of the trapezoid, and of the custom pad, in
/// the pad's own frame. The board rounds the other two corners of the first by 0.2, which the file
/// does not say.
fn own_corners(column: usize) -> &'static [(f64, f64)] {
    match column {
        4 => &[
            (-1.5, 0.6),
            (-1.5, -1.0),
            (1.1, -1.0),
            (1.5, -0.6),
            (1.5, 1.0),
            (-1.1, 1.0),
        ],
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
    check_outline(contour, own_corners(want.column), want.at, want.turn);
}

/// Checks that a contour of straight lines has these corners, given in a pad's own frame.
fn check_outline(contour: &Contour, corners: &[(f64, f64)], at: Point, turn: f64) {
    let got: Vec<Point> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            other => panic!("not a line: {other:?}"),
        })
        .collect();
    assert_eq!(got.len(), corners.len(), "{got:?}");
    let (sin, cos) = turn.to_radians().sin_cos();
    for (x, y) in corners {
        let corner = Point {
            x: at.x + x * cos - y * sin,
            y: at.y + x * sin + y * cos,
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

/// No hole is left over beside the pads, and a note counts the pads whose sharp corners may be round.
#[test]
fn pads_with_cut_corners_hold_their_holes() {
    let out = read(KINDS_C);
    assert!(out.board.copper.iter().all(|c| matches!(
        c,
        CopperItem::Pad { owner: Some(_), .. } | CopperItem::PolygonPad { owner: Some(_), .. }
    )));
    assert_eq!(
        counted(&out, "with cut corners have their other corners"),
        11
    );
    assert_eq!(counted(&out, "unsupported pad shape"), 0);
    assert_eq!(counted(&out, "unsupported mask opening shape"), 0);
    assert_eq!(counted(&out, "unsupported paste shape"), 0);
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

/// The outline of a pad of `k10-cut-corners` in its own frame. `cut` says which corners are cut: top
/// left, top right, bottom right, bottom left.
fn cut_corners(cut: [bool; 4]) -> Vec<(f64, f64)> {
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

const CUTS: [(f64, [bool; 4]); 5] = [
    (105.0, [true, false, false, false]),
    (110.0, [false, true, false, false]),
    (115.0, [false, false, true, false]),
    (120.0, [false, false, false, true]),
    (125.0, [true, true, false, false]),
];

const PARTS: [(&str, f64, f64, Side); 4] = [
    ("U1", -105.0, 0.0, Side::Top),
    ("U2", -112.0, 30.0, Side::Top),
    ("U3", -119.0, 0.0, Side::Bottom),
    ("U4", -126.0, 30.0, Side::Bottom),
];

/// `k10-cut-corners.README.txt`: each pad loses the corner it names, on both sides and turned, and
/// the rectangle and the oval beside them keep their turn.
#[test]
fn each_pad_loses_the_corner_it_names() {
    let b = include_str!("cases/k10-cut-corners-b.xml");
    let c = include_str!("cases/k10-cut-corners-c.xml");
    for out in [read(c), read(&as_revision_c(b))] {
        assert_eq!(out.board.copper.len(), 28);
        assert_eq!(out.board.mask_openings.len(), 28);
        for (part, y, turn, side) in PARTS {
            for (i, (x, cut)) in CUTS.into_iter().enumerate() {
                let center = Point { x, y };
                let found: Vec<_> = out
                    .board
                    .copper
                    .iter()
                    .filter(|c| matches!(c, CopperItem::PolygonPad { at, .. } if same(*at, center)))
                    .collect();
                let [CopperItem::PolygonPad {
                    layer,
                    shapes,
                    number,
                    owner,
                    hole: None,
                    ..
                }] = found.as_slice()
                else {
                    panic!("{part} {center:?}: {found:?}");
                };
                assert_eq!(out.board.layers[*layer].side, Some(side));
                assert_eq!(owner.as_deref(), Some(part));
                assert_eq!(number.as_deref(), Some((i + 1).to_string().as_str()));
                let [shape] = shapes.as_slice() else {
                    panic!("{part} {center:?}: {shapes:?}");
                };
                check_outline(shape, &cut_corners(cut), center, turn);
            }
            for (x, want) in [(130.0, PadShape::Rectangle), (135.0, PadShape::Oval)] {
                let center = Point { x, y };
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
        }
        assert_eq!(counted(&out, "unsupported pad shape"), 0);
        assert_eq!(
            counted(&out, "with cut corners have their other corners"),
            20
        );
    }
}

/// A cut that does not fit, a corner that is neither cut nor uncut, and a shape that names no cut
/// corner are left out, and notes count the shape and its pads.
#[test]
fn cut_corners_that_cannot_be_used_are_counted() {
    let c = include_str!("cases/k10-cut-corners-c.xml");
    let first = "chamfer=\"0.40\" upperLeft=\"true\"/>";
    assert_eq!(c.matches(first).count(), 1);
    for odd in [
        "chamfer=\"1.1\" upperLeft=\"true\"/>",
        "chamfer=\"-1\" upperLeft=\"true\"/>",
        "chamfer=\"0.40\" upperLeft=\"maybe\"/>",
        "chamfer=\"0.40\"/>",
    ] {
        let out = read(&c.replace(first, odd));
        assert_eq!(out.board.copper.len(), 24, "{odd}");
        assert_eq!(
            counted(
                &out,
                "dictionary shapes with cut corners that cannot be used omitted"
            ),
            1,
            "{odd}"
        );
        assert_eq!(counted(&out, "unsupported pad shape (RECTCHAMFERED_1)"), 4);
    }
}
