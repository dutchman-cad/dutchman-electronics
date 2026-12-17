//! Expected dimensions and derivations are in k10-feature-sweep.README.txt.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
use board_model::{Contour, CopperItem, Graphic, InputFormat, Segment, Severity};
use kicad_pcb::KiCad;

const BOARD: &[u8] = include_bytes!("boards/k10-feature-sweep.kicad_pcb");

#[test]
fn rounded_graphics_keep_their_four_exact_corners() {
    let o = KiCad.read(BOARD).unwrap();
    let top = o
        .board
        .layers
        .iter()
        .position(|l| l.name == "F.Cu")
        .unwrap();
    let c = o
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::Region { layer, contour, .. } if *layer == top => Some(contour),
            _ => None,
        })
        .unwrap();
    assert_eq!(c.segments.len(), 8);
    let centers: Vec<_> = c
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc { center, radius, .. } => {
                assert!((*radius - 1.0).abs() < 0.001);
                Some((center.x, center.y))
            }
            _ => None,
        })
        .collect();
    for expected in [
        (117.0, -114.0),
        (123.0, -114.0),
        (123.0, -117.0),
        (117.0, -117.0),
    ] {
        assert!(centers
            .iter()
            .any(|p| (p.0 - expected.0).hypot(p.1 - expected.1) < 0.001));
    }
    assert_eq!(centers.len(), 4);
    assert_eq!(
        o.board
            .graphics
            .iter()
            .filter(|g| matches!(g, Graphic::Arc { radius, .. } if (*radius-1.0).abs()<0.001))
            .count(),
        4
    );
}

#[test]
fn curves_are_open_strokes_and_follow_the_cubic() {
    let o = KiCad.read(BOARD).unwrap();
    let contour = o
        .board
        .graphics
        .iter()
        .find_map(|g| match g {
            Graphic::Path {
                layer,
                contour,
                width,
                ..
            } if o.board.layers[*layer].name == "F.Cu" => {
                assert!((*width - 0.2).abs() < 0.001);
                Some(contour)
            }
            _ => None,
        })
        .unwrap();
    let segments: Vec<_> = contour
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => (from, to),
            _ => panic!("Bezier centerline uses chords"),
        })
        .collect();
    // B'(0)=(12,18), |B' x B''|=1296. The measured curvature step
    // sqrt(8*0.005*sqrt(468)/1296) has a retained midpoint.
    let first_t = (0.04 * 468_f64.sqrt() / 1296.0).sqrt() / 2.0;
    assert_eq!(segments.len(), 49);
    assert!((segments[0].1.x - (128.0 + 12.0 * first_t)).abs() < 0.000001);
    assert_eq!(segments.first().unwrap().0.x, 128.0);
    assert_eq!(segments.last().unwrap().1.x, 140.0);
    assert!(segments.windows(2).all(|s| s[0].1 == s[1].0));
    for i in 0..=1000 {
        let t = f64::from(i) / 1000.0;
        // X is linear because control X coordinates are evenly spaced.
        let x = 128.0 + 12.0 * t;
        let y = -(117.0 - 18.0 * t * (1.0 - t) * (1.0 - 2.0 * t));
        let distance = segments
            .iter()
            .map(|(a, b)| {
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let u = (((x - a.x) * dx + (y - a.y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (x - a.x - u * dx).hypot(y - a.y - u * dy)
            })
            .fold(f64::INFINITY, f64::min);
        assert!(distance <= 0.006, "{t}: {distance}");
    }
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.contains("2 Bezier curve(s)")));
    assert!(!o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("curve")));
}

#[test]
fn hatched_fill_keeps_its_holes_and_rule_area_clearance() {
    let o = KiCad.read(BOARD).unwrap();
    let bottom = o
        .board
        .layers
        .iter()
        .position(|l| l.name == "B.Cu")
        .unwrap();
    let regions: Vec<_> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } if *layer == bottom => Some((contour, holes)),
            _ => None,
        })
        .collect();
    assert!(!regions.is_empty());
    fn signed_area(c: &Contour) -> f64 {
        c.segments
            .iter()
            .map(|s| match s {
                Segment::Line { from: a, to: b } => (a.x * b.y - b.x * a.y) / 2.0,
                _ => panic!("saved zone fill uses polygon vertices"),
            })
            .sum()
    }
    let area: f64 = regions
        .iter()
        .map(|(c, h)| signed_area(c).abs() - h.iter().map(signed_area).map(f64::abs).sum::<f64>())
        .sum();
    assert!((area - 155.7860677273865).abs() < 0.001, "{area}");
    assert!(regions.iter().any(|(_, h)| !h.is_empty()));
}

#[test]
fn malformed_curves_and_radii_are_reported() {
    let text = String::from_utf8_lossy(BOARD);
    for (old, new) in [
        ("(radius 1)", "(radius -1)"),
        ("(xy 128 117)", "(xy bad 117)"),
    ] {
        let o = KiCad.read(text.replace(old, new).as_bytes()).unwrap();
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("unreadable numbers")));
    }
}

#[test]
fn rounded_footprint_graphics_follow_the_footprint_rotation() {
    let bytes = br#"(kicad_pcb (version 20260206) (generator_version "10.0")
        (layers (0 "F.Cu" signal) (1 "F.SilkS" user))
        (footprint "test:Rounded" (at 10 20 90) (layer "F.Cu")
            (fp_rect (start -4 -2.5) (end 4 2.5) (radius 1)
                (stroke (width 0) (type default)) (fill yes) (layer "F.SilkS"))))"#;
    let o = KiCad.read(bytes).unwrap();
    let contour = o
        .board
        .graphics
        .iter()
        .find_map(|g| match g {
            Graphic::Area { contour, .. } => Some(contour),
            _ => None,
        })
        .unwrap();
    let centers: Vec<_> = contour
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc { center, .. } => Some(*center),
            _ => None,
        })
        .collect();
    for (x, y) in [(11.5, -23.0), (11.5, -17.0), (8.5, -17.0), (8.5, -23.0)] {
        assert!(centers.iter().any(|p| (p.x - x).hypot(p.y - y) < 0.001));
    }
}
