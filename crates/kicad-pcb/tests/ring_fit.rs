//! Exact dimensions from the original CC0 ring-fit probe READMEs: one custom pad whose unfilled
//! circle primitive is read as a whole ring, for both widths of the pair.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Contour, CopperItem, InputFormat, Point, Segment};
use kicad_pcb::KiCad;

/// A contour as a closed ring of points, arcs cut every 0.25 degrees at most.
fn ring_of(c: &Contour) -> Vec<Point> {
    let mut ring = Vec::new();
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
                for k in 0..1440 {
                    let a = (start_deg + sweep * f64::from(k) / 1440.0).to_radians();
                    ring.push(Point {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
    }
    ring
}

/// Even-odd point-in-polygon test.
fn inside(ring: &[Point], p: Point) -> bool {
    let mut odd = false;
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            odd = !odd;
        }
    }
    odd
}

#[test]
fn ring_probe_pair_reads_whole_rings_and_changes_only_width() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut inputs = Vec::new();
    for (suffix, width, inner, outer) in [(30, 0.3, 1.05, 1.35), (20, 0.2, 1.1, 1.3)] {
        let path = dir.join(format!("ring-fit-{suffix}.kicad_pcb"));
        let bytes = std::fs::read(path).unwrap();
        let outcome = KiCad.read(&bytes).unwrap();
        let board = &outcome.board;
        assert!((board.thickness.unwrap() - 1.6).abs() < 0.001);
        assert_eq!(board.solder_mask_expansion, Some(0.0));
        let pads: Vec<_> = board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::PolygonPad { at, shapes, .. } => Some((*at, shapes)),
                _ => None,
            })
            .collect();
        assert_eq!(pads.len(), 1);
        let (at, shapes) = pads[0];
        assert!((at.x - 125.0).abs() < 0.001 && (at.y + 115.0).abs() < 0.001);
        // The anchor and both ring edges are circles about the pad's center.
        let mut radii = Vec::new();
        for contour in shapes {
            for s in &contour.segments {
                if let Segment::Arc { center, radius, .. } = *s {
                    if (center.x - 125.0).abs() < 0.001 && (center.y + 115.0).abs() < 0.001 {
                        radii.push(radius);
                    }
                }
            }
        }
        for r in [0.25, inner, outer] {
            assert!(radii.iter().any(|x| (x - r).abs() < 0.001), "{r}");
        }
        // The whole ring is copper all the way round, and nothing past its edges is.
        let rings: Vec<Vec<Point>> = shapes.iter().map(ring_of).collect();
        let covered = |r: f64, deg: f64| {
            let a = deg.to_radians();
            let p = Point {
                x: 125.0 + r * a.cos(),
                y: -115.0 + r * a.sin(),
            };
            rings.iter().any(|ring| inside(ring, p))
        };
        for k in 0..720 {
            let deg = f64::from(k) / 2.0;
            for r in [inner + 0.002, (inner + outer) / 2.0, outer - 0.002] {
                assert!(covered(r, deg), "r {r} at {deg} degrees");
            }
            for r in [0.25 + 0.002, inner - 0.002, outer + 0.002] {
                assert!(!covered(r, deg), "r {r} at {deg} degrees");
            }
        }
        inputs.push(
            String::from_utf8(bytes)
                .unwrap()
                .replace(&format!("(width {width})"), "(width WIDTH)"),
        );
    }
    assert_eq!(inputs[0], inputs[1]);
}
