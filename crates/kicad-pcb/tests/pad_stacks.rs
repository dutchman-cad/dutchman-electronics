//! KiCad 10 pad stacks (`(padstack (mode front_inner_back) ...)`) against k10-padstack: every
//! number is in its README.txt, read back with KiCad's scripting (page coordinates; model
//! x = 100 + X, model y = -(100 + Y)).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use board_model::{
    Contour, CopperItem, InputFormat, PadShape, Point, ReadOutcome, Segment, Severity,
};
use kicad_pcb::KiCad;

fn board() -> ReadOutcome {
    let path = format!(
        "{}/tests/boards/k10-padstack.kicad_pcb",
        env!("CARGO_MANIFEST_DIR")
    );
    KiCad.read(&std::fs::read(path).unwrap()).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn at(p: Point, x: f64, y: f64) -> bool {
    near(p.x, 100.0 + x) && near(p.y, -(100.0 + y))
}

/// The area of a contour (Green's theorem, arcs sampled finely).
fn area(c: &Contour) -> f64 {
    let mut ring: Vec<Point> = Vec::new();
    for s in &c.segments {
        match *s {
            Segment::Line { from, .. } => ring.push(from),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap();
                for k in 0..2000 {
                    let a = (start_deg + sweep * f64::from(k) / 2000.0).to_radians();
                    ring.push(Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    let n = ring.len();
    ((0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        / 2.0)
        .abs()
}

/// The pad at KiCad's (x, y).
fn pad_at(o: &ReadOutcome, x: f64, y: f64) -> &CopperItem {
    o.board
        .copper
        .iter()
        .find(|c| match c {
            CopperItem::Pad { at: p, .. } | CopperItem::PolygonPad { at: p, .. } => at(*p, x, y),
            _ => false,
        })
        .unwrap_or_else(|| panic!("no pad at ({x}, {y})"))
}

#[test]
fn the_back_shape_of_a_pad_stack_is_the_pads_bottom() {
    let o = board();
    let all = o
        .board
        .layers
        .iter()
        .position(|l| l.name == "*.Cu")
        .unwrap();
    // (x, y, front shape and size, back shape and size), KiCad's shapes on F.Cu and B.Cu.
    let plain = [
        (
            10.0,
            12.0,
            (PadShape::Round, 2.0, 2.0),
            (PadShape::Rectangle, 3.0, 1.5),
            0.0,
        ),
        (
            20.0,
            12.0,
            (PadShape::Rectangle, 2.0, 2.0),
            (PadShape::Oval, 3.0, 1.6),
            0.0,
        ),
        (
            30.0,
            12.0,
            (PadShape::Round, 1.8, 1.8),
            (PadShape::RoundedRectangle { radius_ratio: 0.25 }, 2.4, 1.6),
            0.0,
        ),
        // U2, flipped: KiCad gives its F.Cu the rectangle and its B.Cu the circle.
        (
            25.0,
            22.0,
            (PadShape::Rectangle, 3.0, 1.5),
            (PadShape::Round, 2.0, 2.0),
            180.0,
        ),
    ];
    for (x, y, front, back, rot) in plain {
        let CopperItem::Pad {
            layer,
            shape,
            size_x,
            size_y,
            bottom,
            rotation_deg,
            hole: drill,
            plated,
            ..
        } = pad_at(&o, x, y)
        else {
            panic!("({x}, {y}) is a plain pad")
        };
        assert_eq!(*layer, all, "({x}, {y})");
        assert!(
            *plated
                && drill
                    .and_then(|h| h.round_diameter())
                    .is_some_and(|d| near(d, 0.8)),
            "({x}, {y})"
        );
        assert_eq!(*shape, front.0, "({x}, {y})");
        assert!(
            near(*size_x, front.1) && near(*size_y, front.2),
            "({x}, {y})"
        );
        let (bs, bw, bh) = bottom.unwrap();
        assert_eq!(bs, back.0, "({x}, {y})");
        assert!(near(bw, back.1) && near(bh, back.2), "({x}, {y})");
        assert!(near(*rotation_deg, rot), "({x}, {y})");
    }
    // Pad 4, turned 30: a rounded rectangle 2 x 1.6 (ratio 0.25) on the front over a trapezoid
    // 2 x 1.6 with delta (0.4, 0) on the back, so both are outlines. The front covers
    // 3.2 - (4 - pi) * 0.4^2 = 3.063 mm2 (KiCad's facets: 3.054); the back 3.2, as KiCad gives.
    let CopperItem::PolygonPad { shapes, bottom, .. } = pad_at(&o, 40.0, 12.0) else {
        panic!("pad 4 is drawn as outlines")
    };
    let front: f64 = shapes.iter().map(area).sum();
    let expected = 3.2 - (4.0 - std::f64::consts::PI) * 0.16;
    assert!((front - expected).abs() < 0.001, "{front} {expected}");
    let back = bottom.as_ref().unwrap();
    assert_eq!(back.len(), 1);
    assert!((area(&back[0]) - 3.2).abs() < 0.001, "{}", area(&back[0]));
    assert!(back[0]
        .segments
        .iter()
        .all(|s| matches!(s, Segment::Line { .. })));
    // Inner geometry is retained separately, with no duplicate drills.
    for (x, y, diameter) in [(10.0, 12.0, 1.2), (25.0, 22.0, 2.0)] {
        let CopperItem::Pad { inner, .. } = pad_at(&o, x, y) else {
            panic!("plain pad")
        };
        assert_eq!(inner.len(), 2);
        assert!(inner.windows(2).all(|w| w[0].0 < w[1].0));
        for (layer, contours) in inner {
            assert!(o.board.layers[*layer].side.is_none());
            let actual: f64 = contours.iter().map(area).sum();
            assert!((actual - std::f64::consts::PI * diameter * diameter / 4.0).abs() < 0.001);
        }
    }
    assert!(o.notes.iter().all(|n| n.severity == Severity::Info));
}
