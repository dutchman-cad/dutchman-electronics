//! Our own boards for cases that rested on hand-written files, one module for each. KiCad 10.0.9
//! saved every board, and its README.txt states each number checked here, to 0.001 mm.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

mod copper_polygons;
mod custom_rules;
mod cut_corners;
mod diff_pair;
mod footprint_dimensions;
mod keepouts;
mod pad_kinds;
mod pad_settings;
mod via_protection;
mod zero_strokes;
mod zero_strokes_everywhere;

use board_model::{Contour, CopperItem, Point, ReadOutcome, Segment};

const TOLERANCE: f64 = 0.001;

/// A read that keeps everything the board states.
fn design(bytes: &[u8]) -> ReadOutcome {
    kicad_pcb::read_for_design(bytes, &Default::default()).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn same(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

/// A point of a README.txt: from the board's top left corner, Y down.
fn p(x: f64, y: f64) -> Point {
    Point {
        x: 100.0 + x,
        y: -(100.0 + y),
    }
}

fn layer(out: &ReadOutcome, index: usize) -> &str {
    &out.board.layers[index].name
}

/// The corners of a contour of straight lines.
fn corners(c: &Contour) -> Vec<Point> {
    c.segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

/// Checks that a contour of straight lines has these corners, whichever comes first.
fn check_corners(c: &Contour, want: &[Point]) {
    let got = corners(c);
    assert_eq!(got.len(), want.len(), "{got:?}");
    for w in want {
        assert!(got.iter().any(|g| same(*g, *w)), "{w:?} is not in {got:?}");
    }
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
    let twice: f64 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    (twice / 2.0).abs()
}

/// The pad with this owner and number, and its place in the list of copper.
fn pad<'a>(out: &'a ReadOutcome, part: &str, name: &str) -> (usize, &'a CopperItem) {
    let mut found = out.board.copper.iter().enumerate().filter(|(_, c)| {
        matches!(c, CopperItem::Pad { owner, number, .. }
            | CopperItem::PolygonPad { owner, number, .. }
            if owner.as_deref() == Some(part) && number.as_deref() == Some(name))
    });
    let first = found
        .next()
        .unwrap_or_else(|| panic!("no pad {name} of {part}"));
    assert!(found.next().is_none(), "two pads {name} of {part}");
    first
}

/// Whether a note says this.
fn said(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}
