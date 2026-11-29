//! KiCad's oval drills against k10-oval-drills: every number is in its README.txt, read back with
//! KiCad's scripting (page coordinates; model x = 100 + X, model y = -(100 + Y)). KiCad gives each
//! slot as the segment between the centers of its two end circles, and a width.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use board_model::{CopperItem, Hole, InputFormat, Point, ReadOutcome, Segment, Severity};
use kicad_pcb::KiCad;

fn board() -> ReadOutcome {
    let path = format!(
        "{}/tests/boards/k10-oval-drills.kicad_pcb",
        env!("CARGO_MANIFEST_DIR")
    );
    KiCad.read(&std::fs::read(path).unwrap()).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// KiCad's (x, y) on the page as a model point.
fn model(x: f64, y: f64) -> Point {
    Point {
        x: 100.0 + x,
        y: -(100.0 + y),
    }
}

fn same(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

/// A pad's center, hole, its turn on the board (the pad's plus the hole's own for a plain pad;
/// the hole's alone for a polygon pad, which has no turn of its own) and whether it is plated.
fn hole_at(o: &ReadOutcome, x: f64, y: f64) -> (Hole, f64, bool) {
    let at = model(x, y);
    o.board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::Pad {
                at: p,
                hole: Some(h),
                rotation_deg,
                plated,
                ..
            } if same(*p, at) => Some((*h, rotation_deg + h.rotation_deg(), *plated)),
            CopperItem::PolygonPad {
                at: p,
                hole: Some(h),
                plated,
                ..
            } if same(*p, at) => Some((*h, h.rotation_deg(), *plated)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no pad with a hole at ({x}, {y})"))
}

/// The centers of a slot's two end circles on the board.
fn ends(center: Point, length: f64, width: f64, turn_deg: f64) -> (Point, Point) {
    let half = (length - width) / 2.0;
    let (s, c) = turn_deg.to_radians().sin_cos();
    (
        Point {
            x: center.x - half * c,
            y: center.y - half * s,
        },
        Point {
            x: center.x + half * c,
            y: center.y + half * s,
        },
    )
}

#[test]
fn oval_drills_are_slots_where_kicad_has_them() {
    let o = board();
    // (pad at, KiCad's slot segment from, to, width, plated)
    let pads = [
        ((10.0, 10.0), (9.4, 10.0), (10.6, 10.0), 0.8, true),
        ((18.0, 10.0), (18.0, 9.4), (18.0, 10.6), 0.8, true),
        ((26.0, 10.0), (25.4804, 10.3), (26.5196, 9.7), 0.8, true),
        ((34.0, 10.0), (33.6, 10.0), (34.4, 10.0), 0.8, true),
        ((41.0, 10.0), (40.3, 10.0), (41.7, 10.0), 1.0, false),
        ((10.0, 18.0), (10.0, 18.4), (10.0, 17.6), 0.8, true),
        ((28.4641, 24.0), (28.9837, 24.3), (27.9445, 23.7), 0.8, true),
        (
            (21.5359, 20.0),
            (21.2359, 20.5196),
            (21.8359, 19.4804),
            0.8,
            true,
        ),
    ];
    for ((x, y), a, b, width, plated) in pads {
        let (hole, turn, is_plated) = hole_at(&o, x, y);
        let Hole::Slot {
            width: w, length, ..
        } = hole
        else {
            panic!("({x}, {y}): {hole:?}")
        };
        assert!(near(w, width), "({x}, {y}): width {w}");
        assert_eq!(is_plated, plated, "({x}, {y})");
        let (a, b) = (model(a.0, a.1), model(b.0, b.1));
        // The slot is as long as KiCad's segment plus the width.
        let segment = (a.x - b.x).hypot(a.y - b.y);
        assert!(near(length, segment + width), "({x}, {y}): length {length}");
        let (p, q) = ends(model(x, y), length, w, turn);
        assert!(
            (same(p, a) && same(q, b)) || (same(p, b) && same(q, a)),
            "({x}, {y}): ends {p:?} {q:?}, KiCad's {a:?} {b:?}"
        );
    }
    // The vertical slots (`(drill oval 0.8 2)`) are slots along x turned 90 in the pad.
    for (x, y) in [(18.0, 10.0), (21.5359, 20.0)] {
        assert!(near(hole_at(&o, x, y).0.rotation_deg(), 90.0), "({x}, {y})");
    }
    for (x, y) in [(10.0, 10.0), (26.0, 10.0), (41.0, 10.0), (28.4641, 24.0)] {
        assert!(near(hole_at(&o, x, y).0.rotation_deg(), 0.0), "({x}, {y})");
    }
}

#[test]
fn a_drill_offset_moves_the_copper_and_keeps_the_hole() {
    // Pad 4: hole at (34,10), copper (the 3 x 2 rectangle) where KiCad has it, (32.9,9) to
    // (35.9,11), 0.4 to the right. Pad 6, the same pad turned 90 at (10,18): the offset turns
    // with it, the copper at (9,16.1) to (11,19.1), 0.4 up.
    let o = board();
    for ((x, y), corners_wanted) in [
        (
            (34.0, 10.0),
            [(32.9, 9.0), (35.9, 9.0), (35.9, 11.0), (32.9, 11.0)],
        ),
        (
            (10.0, 18.0),
            [(9.0, 16.1), (11.0, 16.1), (11.0, 19.1), (9.0, 19.1)],
        ),
    ] {
        let pad = o
            .board
            .copper
            .iter()
            .find(|c| matches!(c, CopperItem::PolygonPad { at, .. } if same(*at, model(x, y))))
            .unwrap_or_else(|| panic!("({x}, {y}) is drawn as its outline"));
        let CopperItem::PolygonPad { shapes, hole, .. } = pad else {
            panic!("found as a polygon pad")
        };
        assert!(matches!(hole, Some(Hole::Slot { length, .. }) if near(*length, 1.6)));
        assert_eq!(shapes.len(), 1);
        let corners: Vec<Point> = shapes[0]
            .segments
            .iter()
            .map(|s| match *s {
                Segment::Line { from, .. } => from,
                Segment::Arc { .. } => panic!("a rectangle has straight sides"),
            })
            .collect();
        assert_eq!(corners.len(), 4);
        for (cx, cy) in corners_wanted {
            assert!(
                corners.iter().any(|c| same(*c, model(cx, cy))),
                "({x}, {y}): ({cx}, {cy}) not in {corners:?}"
            );
        }
    }
}

/// U2's pad 3, on the flipped footprint turned 150: a 3 x 2 rectangle with
/// `(drill oval 1.6 0.8 (offset 0.4 0))`, as U1's pad 4. KiCad keeps its hole at the pad's
/// position (22.5, 26.3301), a slot from (22.8464, 26.5301) to (22.1536, 26.1301), 0.8 wide, and
/// draws its copper on B.Cu with the corners (22.9526, 27.7462), (20.3546, 26.2462),
/// (21.3546, 24.5141) and (23.9526, 26.0141), centered at (22.1536, 26.1301): the offset turned
/// by the pad's 150 with no mirroring of its own.
#[test]
fn a_drill_offset_on_a_flipped_footprint_turns_with_the_pad() {
    let o = board();
    let (x, y) = (22.5, 26.3301);
    let (hole, turn, plated) = hole_at(&o, x, y);
    let Hole::Slot { width, length, .. } = hole else {
        panic!("{hole:?}")
    };
    assert!(near(width, 0.8) && near(length, 1.6) && plated, "{hole:?}");
    let (a, b) = (model(22.8464, 26.5301), model(22.1536, 26.1301));
    let (p, q) = ends(model(x, y), length, width, turn);
    assert!(
        (same(p, a) && same(q, b)) || (same(p, b) && same(q, a)),
        "ends {p:?} {q:?}, KiCad's {a:?} {b:?}"
    );
    let pad = o
        .board
        .copper
        .iter()
        .find(|c| matches!(c, CopperItem::PolygonPad { at, .. } if same(*at, model(x, y))))
        .unwrap_or_else(|| panic!("({x}, {y}) is drawn as its outline"));
    let CopperItem::PolygonPad { shapes, .. } = pad else {
        panic!("found as a polygon pad")
    };
    let [shape] = shapes.as_slice() else {
        panic!("{shapes:?}")
    };
    let corners: Vec<Point> = shape
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, .. } => from,
            Segment::Arc { .. } => panic!("a rectangle has straight sides"),
        })
        .collect();
    assert_eq!(corners.len(), 4);
    for (cx, cy) in [
        (22.9526, 27.7462),
        (20.3546, 26.2462),
        (21.3546, 24.5141),
        (23.9526, 26.0141),
    ] {
        assert!(
            corners.iter().any(|c| same(*c, model(cx, cy))),
            "({cx}, {cy}) not in {corners:?}"
        );
    }
    let center = Point {
        x: corners.iter().map(|c| c.x).sum::<f64>() / 4.0,
        y: corners.iter().map(|c| c.y).sum::<f64>() / 4.0,
    };
    assert!(same(center, model(22.1536, 26.1301)), "{center:?}");
}

#[test]
fn the_notes_say_what_was_read() {
    let o = board();
    let messages: Vec<&str> = o
        .notes
        .iter()
        .filter(|n| {
            n.message.contains("drill")
                || n.message.contains("slot")
                || n.severity != Severity::Info
        })
        .map(|n| n.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "2 oval drill(s) longer along the pad's y axis than its x axis were read as slots turned 90 degrees in the pad",
            "3 pad(s) whose copper is set off from the hole (a drill offset) were drawn as outlines where the copper lies; the hole stays at the pad's position",
        ]
    );
}
