//! Four facts of the KiCad reader, each on our CC0 board that KiCad 10.0.9 saved: which thickness
//! counts, footprint mask and paste margins, a filled zone with a round outline, and a round drill
//! with an offset. The reader is compared with KiCad's own exports of the same boards
//! (tests/gerber/saved-facts). Model coordinates are those of the Gerbers: the page with Y up.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::indexing_slicing
)]

use board_model::{Board, Contour, CopperItem, Hole, InputFormat, PadPaste, Point, Segment};
use kicad_pcb::KiCad;
use std::collections::HashMap;

const TOLERANCE: f64 = 0.001;

fn file(path: &str) -> String {
    let path = format!("{}/tests/{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).unwrap()
}

fn read(name: &str) -> (Board, Vec<String>) {
    let out = KiCad
        .read(file(&format!("boards/{name}.kicad_pcb")).as_bytes())
        .unwrap();
    let notes = out.notes.iter().map(|n| n.message.clone()).collect();
    (out.board, notes)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn same(a: Point, b: Point) -> bool {
    near(a.x, b.x) && near(a.y, b.y)
}

/// The number after `letter` in a Gerber or Excellon line.
fn value(line: &str, letter: char) -> f64 {
    let rest = &line[line.find(letter).unwrap() + 1..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.'))
        .unwrap_or(rest.len());
    rest[..end].parse().unwrap()
}

/// A Gerber point in the format 4.6, millimeters.
fn gerber_point(line: &str) -> Point {
    Point {
        x: value(line, 'X') / 1e6,
        y: value(line, 'Y') / 1e6,
    }
}

/// The width and height of the box of an aperture, from the apertures these exports use.
fn aperture_size(shape: &str, numbers: &[f64]) -> (f64, f64) {
    match (shape, numbers) {
        ("C", [d]) => (*d, *d),
        ("R" | "O", [w, h]) => (*w, *h),
        ("RoundRect", [radius, corners @ ..]) => {
            let most = |first: usize| {
                corners[first..8]
                    .iter()
                    .step_by(2)
                    .fold(0.0_f64, |m, v| m.max(v.abs()))
            };
            (2.0 * (most(0) + radius), 2.0 * (most(1) + radius))
        }
        ("RotRect", [w, h, angle]) => {
            let (sin, cos) = angle.to_radians().sin_cos();
            (
                (w * cos).abs() + (h * sin).abs(),
                (w * sin).abs() + (h * cos).abs(),
            )
        }
        ("HorizOval", [w, x1, y1, x2, y2, ..]) => ((x2 - x1).abs() + w, (y2 - y1).abs() + w),
        _ => panic!("an aperture we do not expect: {shape} {numbers:?}"),
    }
}

/// Every flash of a Gerber: where, and how wide and high.
fn flashes(name: &str) -> Vec<(Point, f64, f64)> {
    let mut apertures = HashMap::new();
    let mut current = (0.0, 0.0);
    let mut found = Vec::new();
    for line in file(&format!("gerber/saved-facts/{name}")).lines() {
        if let Some(rest) = line.strip_prefix("%ADD") {
            let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap();
            let (code, rest) = rest.split_at(digits);
            let (shape, numbers) = rest.trim_end_matches("*%").split_once(',').unwrap();
            let numbers: Vec<f64> = numbers.split('X').map(|n| n.parse().unwrap()).collect();
            apertures.insert(format!("D{code}*"), aperture_size(shape, &numbers));
        } else if let Some(&size) = apertures.get(line) {
            current = size;
        } else if line.starts_with('X') && line.ends_with("D03*") {
            found.push((gerber_point(line), current.0, current.1));
        }
    }
    found
}

#[test]
fn the_stack_up_and_not_the_general_thickness_makes_the_board() {
    // KiCad 10.0.9's STEP and GLB exports give these body heights (README.txt).
    for (name, total, body) in [
        ("k10-stack-over", 2.0, 1.91),
        ("k10-stack-under", 1.2, 1.11),
    ] {
        let (board, notes) = read(name);
        assert!(near(board.thickness.unwrap(), total), "{name}");
        assert!(near(board.stack.unwrap().body_top, body), "{name}");
        let note = format!(
            "the stack-up adds up to {total:.3} mm but the board says 1.600 mm; \
             using {total:.3} mm as KiCad does"
        );
        assert!(notes.contains(&note), "{notes:?}");
    }
}

#[test]
fn mask_and_paste_openings_are_those_kicad_plots() {
    let (board, _) = read("k10-footprint-margins");
    let mask = flashes("k10-footprint-margins-F_Mask.gbr");
    let paste = flashes("k10-footprint-margins-F_Paste.gbr");
    assert_eq!((mask.len(), paste.len()), (16, 16));
    let mut pads = 0;
    for (index, item) in board.copper.iter().enumerate() {
        let CopperItem::Pad {
            at,
            size_x,
            size_y,
            mask_expansion,
            ..
        } = item
        else {
            panic!("only surface pads: {item:?}");
        };
        pads += 1;
        let grow = mask_expansion[0]
            .or(board.solder_mask_expansion)
            .unwrap_or(0.0);
        let pasted = match board.pad_paste.get(&index) {
            Some(PadPaste::Own(e) | PadPaste::Rule(e)) => *e,
            other => panic!("paste of the pad at {at:?}: {other:?}"),
        };
        for (openings, e) in [(&mask, grow), (&paste, pasted)] {
            let (_, width, height) = openings.iter().find(|f| same(f.0, *at)).unwrap();
            assert!(near(size_x + 2.0 * e, *width), "{at:?} {e} {width}");
            assert!(near(size_y + 2.0 * e, *height), "{at:?} {e} {height}");
        }
    }
    assert_eq!(pads, 16);
}

/// The points of a contour, arcs sampled.
fn outline(contour: &Contour) -> Vec<Point> {
    let mut points = Vec::new();
    for segment in &contour.segments {
        match *segment {
            Segment::Line { from, to } => points.extend([from, to]),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = segment.sweep_deg().unwrap();
                for i in 0..=3600 {
                    let (sin, cos) = (start_deg + sweep * f64::from(i) / 3600.0)
                        .to_radians()
                        .sin_cos();
                    points.push(Point {
                        x: center.x + radius * cos,
                        y: center.y + radius * sin,
                    });
                }
            }
        }
    }
    points
}

fn area(points: &[Point]) -> f64 {
    let twice: f64 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    (twice / 2.0).abs()
}

/// The box of some points: its center, width, and height.
fn bounds(points: &[Point]) -> (Point, f64, f64) {
    let (mut lo, mut hi) = (points[0], points[0]);
    for p in points {
        lo = Point {
            x: lo.x.min(p.x),
            y: lo.y.min(p.y),
        };
        hi = Point {
            x: hi.x.max(p.x),
            y: hi.y.max(p.y),
        };
    }
    let center = Point {
        x: (lo.x + hi.x) / 2.0,
        y: (lo.y + hi.y) / 2.0,
    };
    (center, hi.x - lo.x, hi.y - lo.y)
}

/// How far `p` is from the line between `a` and `b`.
fn distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}

#[test]
fn a_filled_zone_with_a_round_outline_covers_what_kicad_plots() {
    let mut rings: Vec<Vec<Point>> = Vec::new();
    let mut inside = false;
    for line in file("gerber/saved-facts/k10-zone-arcs-F_Cu.gbr").lines() {
        // The fill has no arcs, in the Gerber as in the file.
        assert!(!line.starts_with("G02") && !line.starts_with("G03"));
        match line {
            "G36*" => {
                inside = true;
                rings.push(Vec::new());
            }
            "G37*" => inside = false,
            _ if inside && line.starts_with('X') => {
                rings.last_mut().unwrap().push(gerber_point(line));
            }
            _ => {}
        }
    }
    assert_eq!(rings.len(), 3);
    let (board, _) = read("k10-zone-arcs");
    let regions: Vec<(&Contour, &Vec<Contour>)> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { contour, holes, .. } => Some((contour, holes)),
            _ => None,
        })
        .collect();
    assert_eq!(regions.len(), 3);
    for ring in &rings {
        let (center, ..) = bounds(ring);
        let (contour, holes) = regions
            .iter()
            .find(|(c, _)| {
                let (at, ..) = bounds(&outline(c));
                same(at, center)
            })
            .unwrap();
        let loops: Vec<Vec<Point>> = std::iter::once(*contour)
            .chain(holes.iter())
            .map(outline)
            .collect();
        let copper = area(&loops[0]) - loops[1..].iter().map(|h| area(h)).sum::<f64>();
        assert!(near(copper, area(ring)), "{copper} {}", area(ring));
        // Every corner we read is one of KiCad's, and every one of KiCad's is on our edge.
        for p in loops.iter().flatten() {
            assert!(ring.iter().any(|q| same(*p, *q)), "{p:?}");
        }
        for p in ring {
            let on_edge = loops.iter().any(|l| {
                l.iter()
                    .zip(l.iter().cycle().skip(1))
                    .any(|(a, b)| distance(*p, *a, *b) <= TOLERANCE)
            });
            assert!(on_edge, "{p:?}");
        }
    }
}

#[test]
fn an_offset_round_drill_stays_while_the_copper_moves() {
    let (board, _) = read("k10-round-drill-offset");
    let drills: Vec<Point> = file("gerber/saved-facts/k10-round-drill-offset.drl")
        .lines()
        .filter(|l| l.starts_with('X'))
        .map(|l| Point {
            x: value(l, 'X'),
            y: value(l, 'Y'),
        })
        .collect();
    assert_eq!(drills.len(), 9);
    for side in ["F_Cu", "B_Cu"] {
        let copper = flashes(&format!("k10-round-drill-offset-{side}.gbr"));
        assert_eq!(copper.len(), 9);
        let mut matched = 0;
        for item in &board.copper {
            let CopperItem::PolygonPad {
                at, shapes, hole, ..
            } = item
            else {
                panic!("only pads with an offset: {item:?}");
            };
            assert!(drills.iter().any(|d| same(*d, *at)), "{at:?}");
            assert!(matches!(hole, Some(Hole::Round { diameter }) if near(*diameter, 0.8)));
            let (center, width, height) = bounds(&outline(&shapes[0]));
            assert!(
                copper
                    .iter()
                    .any(|f| same(f.0, center) && near(f.1, width) && near(f.2, height)),
                "{side}: {at:?} {center:?} {width} {height}"
            );
            matched += 1;
        }
        assert_eq!(matched, 9);
    }
    // The box of a turned rectangle is the same either way: its corner tells which way it turned.
    let (sin, cos) = 30.0_f64.to_radians().sin_cos();
    for (x, y) in [(108.583_013, -116.009_808), (108.283_013, -129.490_192)] {
        let corner = Point {
            x: x + 1.5 * cos - sin,
            y: y + 1.5 * sin + cos,
        };
        let found = board.copper.iter().any(|c| match c {
            CopperItem::PolygonPad { shapes, .. } => {
                outline(&shapes[0]).iter().any(|p| same(*p, corner))
            }
            _ => false,
        });
        assert!(found, "{corner:?}");
    }
}
