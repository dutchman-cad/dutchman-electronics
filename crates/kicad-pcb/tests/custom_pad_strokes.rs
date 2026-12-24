//! The primitives of custom pads in files that KiCad has not saved again, and input that is broken
//! or very large. What KiCad draws for them is in `k10-pad-strokes.README.txt`; the board itself
//! is held against KiCad's export in `dutchman-electronics/tests/kicad_pad_strokes.rs`.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{Contour, CopperItem, InputFormat, Segment};
use kicad_pcb::KiCad;

/// The contours of the one custom pad, anchor first, and the reader's notes. The pad has a circle
/// anchor of 0.2 at page (110, 110).
fn pad(primitives: &str) -> (Vec<Contour>, Vec<String>) {
    let text = format!(
        "(kicad_pcb (version 20241229) (generator \"test\") (general (thickness 1.6)) \
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) \
         (footprint \"a:b\" (layer \"F.Cu\") (at 110 110) \
         (pad \"1\" smd custom (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") \
         (options (clearance outline) (anchor circle)) (primitives {primitives}))))"
    );
    let outcome = KiCad.read(text.as_bytes()).unwrap();
    let shapes = outcome
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::PolygonPad { shapes, .. } => Some(shapes.clone()),
            _ => None,
        })
        .unwrap();
    let notes = outcome.notes.iter().map(|n| n.message.clone()).collect();
    (shapes, notes)
}

/// The farthest the copper reaches from the pad's center along x, to the right.
fn right(shapes: &[Contour]) -> f64 {
    let mut most = f64::MIN;
    for s in shapes.iter().flat_map(|c| &c.segments) {
        match *s {
            Segment::Line { from, to } => most = most.max(from.x).max(to.x),
            Segment::Arc { center, radius, .. } => {
                // Every arc asked about here reaches its rightmost point.
                most = most.max(center.x + radius);
            }
        }
    }
    most - 110.0
}

const ELL: &str = "(pts (xy 0 0) (xy 2 0) (xy 2 1) (xy 1 1) (xy 1 2) (xy 0 2))";

#[test]
fn without_a_fill_token_a_polygon_is_filled_and_a_circle_only_when_it_has_no_width() {
    // A filled polygon is its inside and, with a width, a band on each of its six edges.
    let (shapes, notes) = pad(&format!("(gr_poly {ELL} (width 0.2))"));
    assert_eq!(shapes.len(), 8, "{shapes:?}");
    assert!((right(&shapes) - 2.1).abs() < 1e-9);
    assert!(!notes.iter().any(|n| n.contains("custom pad")), "{notes:?}");
    let (shapes, _) = pad(&format!("(gr_poly {ELL} (width 0))"));
    assert_eq!(shapes.len(), 2);
    // A circle of width 0 is a disk; one with a width is a ring of two half bands.
    let (shapes, _) = pad("(gr_circle (center 0 0) (end 1.5 0) (width 0))");
    assert_eq!(shapes.len(), 2);
    assert!((right(&shapes) - 1.5).abs() < 1e-9);
    let (shapes, _) = pad("(gr_circle (center 0 0) (end 1.5 0) (width 0.2))");
    assert_eq!(shapes.len(), 3);
    assert!((right(&shapes) - 1.6).abs() < 1e-9);
    // The same for a rectangle.
    let (shapes, _) = pad("(gr_rect (start -1 -0.5) (end 1.5 1) (width 0))");
    assert_eq!(shapes.len(), 2);
    let (shapes, _) = pad("(gr_rect (start -1 -0.5) (end 1.5 1) (width 0.2))");
    assert_eq!(shapes.len(), 5);
}

#[test]
fn an_outline_or_a_path_of_width_zero_is_drawn_a_tenth_wide() {
    for primitive in [
        "(gr_line (start 0 0) (end 2 0) (width 0))",
        "(gr_rect (start -1 -0.5) (end 2 1) (width 0) (fill no))",
        "(gr_circle (center 0 0) (end 2 0) (width 0) (fill no))",
    ] {
        let (shapes, notes) = pad(primitive);
        assert!((right(&shapes) - 2.05).abs() < 1e-9, "{primitive}");
        assert!(!notes.iter().any(|n| n.contains("custom pad")), "{notes:?}");
    }
}

#[test]
fn a_filled_circle_grows_by_half_its_width_and_a_path_ignores_fill() {
    let (shapes, _) = pad("(gr_circle (center 1 0) (end 2 0) (width 0.4) (fill yes))");
    assert_eq!(shapes.len(), 2);
    assert!((right(&shapes) - 2.2).abs() < 1e-9);
    let (shapes, _) = pad("(gr_line (start 0 0) (end 2 0) (width 0.4) (fill yes))");
    assert_eq!(shapes.len(), 2);
}

#[test]
fn a_curve_is_drawn_and_said_to_be_chords() {
    let (shapes, notes) = pad("(gr_curve (pts (xy 0 0) (xy 1 -2) (xy 2 2) (xy 3 0)) (width 0.3))");
    assert!(shapes.len() > 4);
    // The end cap: half the width and the chords' error past the last point.
    assert!((right(&shapes) - 3.151).abs() < 1e-9, "{}", right(&shapes));
    assert!(
        notes.iter().any(|n| n.contains("drawn as chords")),
        "{notes:?}"
    );
    assert!(!notes.iter().any(|n| n.contains("omitted")), "{notes:?}");
}

#[test]
fn a_broken_primitive_is_named_and_the_rest_of_the_pad_is_kept() {
    let broken = [
        "(gr_poly (width 0.2) (fill yes))",
        "(gr_poly (pts (xy 0 0) (xy 2 0)) (width 0.3) (fill yes))",
        "(gr_poly (pts (xy a b) (xy) (arc)) (width 0.3))",
        "(gr_line (start 0 0) (width 0.3))",
        "(gr_line (start 0 0) (end 1 0) (width -1))",
        "(gr_line (start 0 0) (end 1 0) (width nan))",
        "(gr_circle (center 0 0) (end 0 0) (width 0.3))",
        "(gr_circle (center 0 0) (end 1e400 0) (width 0.3))",
        "(gr_rect (start 0 0) (end 1 1) (radius -1) (width 0.3))",
        "(gr_curve (pts (xy 0 0) (xy 1 1)) (width 0.3))",
        "(gr_bbox (start 0 0) (end 1 1))",
        "(gr_vector (start 0 0) (end 1 1))",
        "nonsense",
    ];
    for primitive in broken {
        let (shapes, notes) = pad(&format!(
            "{primitive} (gr_line (start 0 0) (end 2 0) (width 0.4))"
        ));
        assert_eq!(shapes.len(), 2, "{primitive}");
        assert!(
            notes
                .iter()
                .any(|n| n.contains("custom pad primitive") && n.contains("omitted")),
            "{primitive}: {notes:?}"
        );
    }
}

/// A filled polygon with `corners` corners on a circle of radius 2.
fn round_polygon(corners: u32) -> String {
    let points: String = (0..corners)
        .map(|i| {
            let (s, c) = (f64::from(i) / f64::from(corners) * std::f64::consts::TAU).sin_cos();
            format!("(xy {:.6} {:.6})", 2.0 * c, 2.0 * s)
        })
        .collect();
    format!("(gr_poly (pts {points}) (width 0.2) (fill yes))")
}

#[test]
fn very_many_primitives_and_corners_are_bounded_and_said() {
    let many = "(gr_line (start 0 0) (end 2 0) (width 0.4)) ".repeat(20_000);
    let (shapes, notes) = pad(&many);
    assert_eq!(shapes.len(), 257);
    assert!(
        notes.iter().any(|n| n.contains("past the 256")),
        "{notes:?}"
    );
    // The inside of a filled shape stays when its edge is past the limit.
    let (shapes, notes) = pad(&round_polygon(10_000));
    assert_eq!(shapes.len(), 2);
    assert!(
        notes.iter().any(|n| n.contains("past 4096 contours")),
        "{notes:?}"
    );
    // Primitives after the pad is full are left out.
    let (shapes, notes) = pad(&round_polygon(1_000).repeat(10));
    assert!(shapes.len() <= 4097, "{}", shapes.len());
    assert!(
        notes.iter().any(|n| n.contains("past 4096 contours")),
        "{notes:?}"
    );
}

/// 600 pads with one wide Bezier curve each, far more straight pieces than the 500,000 that the
/// pads of one board may take.
#[test]
fn the_curves_of_all_pads_share_one_limit() {
    let pads: String = (0..600)
        .map(|i| {
            format!(
                "(pad \"{i}\" smd custom (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") \
                 (options (clearance outline) (anchor circle)) (primitives (gr_curve \
                 (pts (xy 0 0) (xy 0 4000) (xy 4000 4000) (xy 4000 0)) (width 0.3))))"
            )
        })
        .collect();
    let text = format!(
        "(kicad_pcb (version 20241229) (generator \"test\") (general (thickness 1.6)) \
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) \
         (footprint \"a:b\" (layer \"F.Cu\") (at 110 110) {pads}))"
    );
    let outcome = KiCad.read(text.as_bytes()).unwrap();
    let contours: usize = outcome
        .board
        .copper
        .iter()
        .map(|c| match c {
            CopperItem::PolygonPad { shapes, .. } => shapes.len(),
            _ => 0,
        })
        .sum();
    // The anchors are 600 of them.
    assert!(contours > 600 && contours <= 500_600, "{contours}");
    assert!(outcome
        .notes
        .iter()
        .any(|n| n.message.contains("past the 500,000 straight pieces")));
    // A curve left out for the limit is not also called unreadable.
    assert!(!outcome
        .notes
        .iter()
        .any(|n| n.message.contains("unreadable or no copper shape")));
}
