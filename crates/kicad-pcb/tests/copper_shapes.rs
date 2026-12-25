//! Shapes drawn on copper (`gr_*` and `fp_*` on a copper layer) against our own KiCad 10 boards.
//! Every number is in the board's README.txt, read back with KiCad's scripting (page
//! coordinates; model x = 100 + X, model y = -(100 + Y)).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use board_model::{
    Contour, CopperItem, Graphic, InputFormat, MaskOpening, Point, ReadOutcome, Segment, Severity,
    Side,
};
use kicad_pcb::KiCad;

fn board(name: &str) -> ReadOutcome {
    let path = format!(
        "{}/tests/boards/{name}.kicad_pcb",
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

fn layer(o: &ReadOutcome, name: &str) -> usize {
    o.board.layers.iter().position(|l| l.name == name).unwrap()
}

/// The corners of a polygon, as KiCad's (x, y).
fn corners(c: &Contour) -> Vec<(f64, f64)> {
    c.segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, .. } => (from.x - 100.0, -from.y - 100.0),
            Segment::Arc { .. } => panic!("a polygon has straight sides"),
        })
        .collect()
}

/// True when the polygon has exactly these corners, in any order and from any start.
fn has_corners(c: &Contour, wanted: &[(f64, f64)]) -> bool {
    let found = corners(c);
    found.len() == wanted.len()
        && wanted
            .iter()
            .all(|w| found.iter().any(|f| near(f.0, w.0) && near(f.1, w.1)))
}

/// The regions on a layer: (contour, holes).
fn regions<'a>(o: &'a ReadOutcome, name: &str) -> Vec<(&'a Contour, &'a Vec<Contour>)> {
    let l = layer(o, name);
    o.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } if *layer == l => Some((contour, holes)),
            _ => None,
        })
        .collect()
}

/// The one loss of these boards: the shapes of a part no longer move with it.
const NO_TIE: &str = "their tie to the part is omitted";

#[test]
fn filled_copper_shapes_are_regions_and_their_strokes_tracks() {
    let o = board("k10-copper-shapes");
    assert!(
        o.notes
            .iter()
            .all(|n| n.severity == Severity::Info || n.message.contains(NO_TIE)),
        "{:?}",
        o.notes
    );
    let top = regions(&o, "F.Cu");
    let bottom = regions(&o, "B.Cu");
    // Board: the L, the rectangle and the circle on F.Cu, the triangle on B.Cu. U1: a circle and a
    // rectangle on F.Cu. U2 (flipped): a triangle on B.Cu.
    assert_eq!(top.len(), 5);
    assert_eq!(bottom.len(), 2);
    assert!(top.iter().chain(&bottom).all(|(_, holes)| holes.is_empty()));
    let polygon = |list: &[(&Contour, &Vec<Contour>)], wanted: &[(f64, f64)]| {
        assert!(
            list.iter().any(
                |(c, _)| c.segments.iter().all(|s| matches!(s, Segment::Line { .. }))
                    && has_corners(c, wanted)
            ),
            "{wanted:?}"
        );
    };
    polygon(
        &top,
        &[
            (5.0, 5.0),
            (15.0, 5.0),
            (15.0, 8.0),
            (8.0, 8.0),
            (8.0, 12.0),
            (5.0, 12.0),
        ],
    );
    polygon(
        &top,
        &[(20.0, 5.0), (28.0, 5.0), (28.0, 12.0), (20.0, 12.0)],
    );
    polygon(
        &top,
        &[(22.0, 20.5), (25.0, 20.5), (25.0, 23.5), (22.0, 23.5)],
    );
    polygon(&bottom, &[(42.0, 4.0), (47.0, 4.0), (44.5, 10.0)]);
    // U2's triangle, turned 150 by its footprint (30, then the flip), as KiCad gives its corners.
    polygon(
        &bottom,
        &[(39.0, 20.2679), (34.9019, 21.366), (40.0981, 24.366)],
    );
    // The circles are exact: one full arc each.
    for (x, y, r) in [(36.0, 8.5, 3.0), (20.0, 22.0, 1.5)] {
        assert!(
            top.iter().any(|(c, _)| matches!(
                c.segments.as_slice(),
                [Segment::Arc { center, radius, start_deg, end_deg, .. }]
                    if at(*center, x, y) && near(*radius, r) && start_deg == end_deg
            )),
            "circle about ({x}, {y})"
        );
    }
    // The strokes: the filled rectangle's 0.2 (4 sides), the triangle's 0.3 (3) and the open
    // rectangle's 0.25 (4), as tracks on the shapes' edges. The shapes without a stroke have none.
    let tracks: Vec<(usize, Point, Point, f64)> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => Some((*layer, *from, *to, *width)),
            _ => None,
        })
        .collect();
    assert_eq!(tracks.len(), 11);
    let count = |l: &str, w: f64| {
        tracks
            .iter()
            .filter(|(layer_, _, _, width)| *layer_ == layer(&o, l) && near(*width, w))
            .count()
    };
    assert_eq!(count("F.Cu", 0.2), 4);
    assert_eq!(count("B.Cu", 0.3), 3);
    assert_eq!(count("F.Cu", 0.25), 4);
    for (x, y) in [(5.0, 16.0), (12.0, 16.0), (12.0, 22.0), (5.0, 22.0)] {
        assert!(tracks
            .iter()
            .any(|(_, from, _, w)| near(*w, 0.25) && at(*from, x, y)));
    }
    assert!(
        !o.board
            .copper
            .iter()
            .any(|c| matches!(c, CopperItem::TrackArc { .. })),
        "the filled circles have no stroke"
    );
}

/// The area of a polygon (its corners only; fills are polygons).
fn polygon_area(c: &Contour) -> f64 {
    let pts: Vec<Point> = c
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, .. } => from,
            Segment::Arc { .. } => panic!("fills are polygons"),
        })
        .collect();
    let n = pts.len();
    ((0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f64>()
        / 2.0)
        .abs()
}

#[test]
fn a_footprints_zones_are_copper_in_board_coordinates() {
    let o = board("k10-footprint-zone");
    // U1's zone on F.Cu, U2's (flipped) on B.Cu, each with the gap round the footprint's hole:
    // KiCad's fill covers 118.2093 mm2, and its corners nearest the hole lie 0.7509 to 0.7541
    // from the hole's center (the 0.5 hole and KiCad's hole clearance of 0.25).
    for (layer_name, cx, cy, ring) in [
        (
            "F.Cu",
            13.0,
            15.0,
            [(7.0, 10.0), (19.0, 10.0), (19.0, 20.0), (7.0, 20.0)],
        ),
        (
            "B.Cu",
            36.0,
            15.0,
            [
                (43.6962, 13.6699),
                (33.3038, 7.6699),
                (28.3038, 16.3301),
                (38.6962, 22.3301),
            ],
        ),
    ] {
        let found = regions(&o, layer_name);
        assert_eq!(found.len(), 1, "{layer_name}");
        let (contour, holes) = found[0];
        assert_eq!(holes.len(), 1, "{layer_name}");
        let copper = polygon_area(contour) - polygon_area(&holes[0]);
        assert!((copper - 118.2093).abs() < 0.001, "{layer_name}: {copper}");
        for s in &holes[0].segments {
            let Segment::Line { from, .. } = *s else {
                panic!("fills are polygons")
            };
            let d = (from.x - 100.0 - cx).hypot(-from.y - 100.0 - cy);
            assert!(
                (0.7509 - 0.001..=0.7541 + 0.001).contains(&d),
                "{layer_name}: {d}"
            );
        }
        // The outer contour follows the zone's outline (its corners rounded off by the minimum
        // width): every outline corner is within 0.13 of the fill's corners.
        let pts = corners(contour);
        for (x, y) in ring {
            assert!(
                pts.iter().any(|p| (p.0 - x).hypot(p.1 - y) < 0.13),
                "{layer_name}: ({x}, {y})"
            );
        }
    }
    // U2's keep-out rule area holds no copper and is read as a keepout; nothing is lost.
    assert_eq!(o.board.keepouts.len(), 1);
    let other: Vec<&str> = o
        .notes
        .iter()
        .filter(|n| n.severity != Severity::Info)
        .map(|n| n.message.as_str())
        .collect();
    assert!(other.is_empty(), "{other:?}");
}

#[test]
fn filled_silkscreen_shapes_are_areas_and_their_strokes_lines() {
    // k10-silk-filled: k10-copper-shapes's shapes on F.SilkS and B.SilkS.
    let o = board("k10-silk-filled");
    assert!(
        o.notes.iter().all(|n| n.severity == Severity::Info),
        "{:?}",
        o.notes
    );
    let areas = |name: &str| {
        let l = layer(&o, name);
        o.board
            .graphics
            .iter()
            .filter_map(|g| match g {
                Graphic::Area {
                    layer,
                    contour,
                    holes,
                    owner,
                } if *layer == l => Some((contour, holes, owner.as_deref())),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let top = areas("F.SilkS");
    let bottom = areas("B.SilkS");
    assert_eq!(top.len(), 5);
    assert_eq!(bottom.len(), 2);
    assert!(top
        .iter()
        .chain(&bottom)
        .all(|(_, holes, _)| holes.is_empty()));
    let polygon = |list: &[(&Contour, &Vec<Contour>, Option<&str>)],
                   wanted: &[(f64, f64)],
                   owner: Option<&str>| {
        assert!(
            list.iter().any(|(c, _, o)| *o == owner
                && c.segments.iter().all(|s| matches!(s, Segment::Line { .. }))
                && has_corners(c, wanted)),
            "{wanted:?}"
        );
    };
    polygon(
        &top,
        &[
            (5.0, 5.0),
            (15.0, 5.0),
            (15.0, 8.0),
            (8.0, 8.0),
            (8.0, 12.0),
            (5.0, 12.0),
        ],
        None,
    );
    polygon(
        &top,
        &[(20.0, 5.0), (28.0, 5.0), (28.0, 12.0), (20.0, 12.0)],
        None,
    );
    polygon(
        &top,
        &[(22.0, 20.5), (25.0, 20.5), (25.0, 23.5), (22.0, 23.5)],
        Some("U1"),
    );
    polygon(&bottom, &[(42.0, 4.0), (47.0, 4.0), (44.5, 10.0)], None);
    polygon(
        &bottom,
        &[(39.0, 20.2679), (34.9019, 21.366), (40.0981, 24.366)],
        Some("U2"),
    );
    for (x, y, r, owner) in [(36.0, 8.5, 3.0, None), (20.0, 22.0, 1.5, Some("U1"))] {
        assert!(
            top.iter().any(|(c, _, o)| *o == owner
                && matches!(
                    c.segments.as_slice(),
                    [Segment::Arc { center, radius, start_deg, end_deg, .. }]
                        if at(*center, x, y) && near(*radius, r) && start_deg == end_deg
                )),
            "circle about ({x}, {y})"
        );
    }
    // The strokes, as lines on the shapes' edges: 4 of 0.2 (the filled rectangle), 3 of 0.3 (the
    // triangle) and 4 of 0.25 (the rectangle that is not filled); no arcs (the circles have none).
    let lines: Vec<(usize, Point, f64)> = o
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line {
                layer, from, width, ..
            } => Some((*layer, *from, *width)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 11);
    let count = |l: &str, w: f64| {
        lines
            .iter()
            .filter(|(layer_, _, width)| *layer_ == layer(&o, l) && near(*width, w))
            .count()
    };
    assert_eq!(count("F.SilkS", 0.2), 4);
    assert_eq!(count("B.SilkS", 0.3), 3);
    assert_eq!(count("F.SilkS", 0.25), 4);
    assert!(!o
        .board
        .graphics
        .iter()
        .any(|g| matches!(g, Graphic::Arc { .. })));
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

#[test]
fn shapes_on_the_mask_layers_open_the_mask() {
    use std::f64::consts::PI;
    let o = board("k10-mask-shapes");
    assert!(
        o.notes
            .iter()
            .all(|n| n.severity == Severity::Info || n.message.contains(NO_TIE)),
        "{:?}",
        o.notes
    );
    let side = |s: Side| {
        o.board
            .mask_openings
            .iter()
            .filter(|m| m.side == s)
            .collect::<Vec<_>>()
    };
    let top = side(Side::Top);
    let bottom = side(Side::Bottom);
    // Top: the L; the rectangle's fill and the four bands of its 0.2 stroke; the filled circle
    // (its fill and stroke, one disc); the line; the arc; the open circle (a ring). Bottom: the
    // triangle and U1's rectangle.
    assert_eq!(top.len(), 10);
    assert_eq!(bottom.len(), 2);
    let polygon = |list: &[&MaskOpening], wanted: &[(f64, f64)]| {
        assert!(
            list.iter().any(|m| m.holes.is_empty()
                && m.contour
                    .segments
                    .iter()
                    .all(|s| matches!(s, Segment::Line { .. }))
                && has_corners(&m.contour, wanted)),
            "{wanted:?}"
        );
    };
    polygon(
        &top,
        &[
            (5.0, 5.0),
            (15.0, 5.0),
            (15.0, 8.0),
            (8.0, 8.0),
            (8.0, 12.0),
            (5.0, 12.0),
        ],
    );
    polygon(
        &top,
        &[(20.0, 5.0), (28.0, 5.0), (28.0, 12.0), (20.0, 12.0)],
    );
    polygon(&bottom, &[(42.0, 4.0), (47.0, 4.0), (44.5, 10.0)]);
    // U1's rectangle, turned 150 by its footprint (30, then the flip), as KiCad gives it.
    polygon(
        &bottom,
        &[
            (42.4821, 21.701),
            (39.0179, 19.701),
            (37.5179, 22.299),
            (40.9821, 24.299),
        ],
    );
    // The filled circle with its 0.2 stroke: one disc of radius 3.1 about (36, 8.5).
    assert!(top.iter().any(|m| matches!(
        m.contour.segments.as_slice(),
        [Segment::Arc { center, radius, start_deg, end_deg, .. }]
            if at(*center, 36.0, 8.5) && near(*radius, 3.1) && start_deg == end_deg
    ) && m.holes.is_empty()));
    // The open circle: a ring of 2 +- 0.15 about (30, 20), pi * (2.15^2 - 1.85^2) = 3.770 mm2
    // (KiCad's polygon, with its facets: 3.764).
    let ring = top.iter().find(|m| m.holes.len() == 1).unwrap();
    let ring_area = area(&ring.contour) - area(&ring.holes[0]);
    assert!((ring_area - PI * 1.2).abs() < 0.001, "{ring_area}");
    // The band of a stroke has round ends. The line (5,16) to (15,16), width 0.5:
    // 10 * 0.5 + pi * 0.25^2 = 5.196 mm2 (KiCad: 5.196). The arc, a half circle of radius 2,
    // width 0.4: pi * 2 * 0.4 + pi * 0.2^2 = 2.639 mm2 (KiCad: 2.635).
    let areas: Vec<f64> = top
        .iter()
        .filter(|m| m.holes.is_empty())
        .map(|m| area(&m.contour))
        .collect();
    for want in [5.0 + PI * 0.0625, PI * 0.8 + PI * 0.04] {
        assert!(
            areas.iter().any(|a| (a - want).abs() < 0.001),
            "{want}: {areas:?}"
        );
    }
    // The rectangle's stroke: four bands 0.2 wide along its sides, each side's length * 0.2 plus
    // pi * 0.1^2 for the two half circles. With the fill they open (8.2 x 7.2 less the four
    // corners' (1 - pi/4) * 0.1^2): 59.031 mm2, as KiCad gives.
    for len in [8.0, 7.0] {
        let want = len * 0.2 + PI * 0.01;
        let n = areas.iter().filter(|a| (*a - want).abs() < 0.001).count();
        assert_eq!(n, 2, "{len}: {areas:?}");
    }
}

#[test]
fn step_omits_only_footprint_owned_zone_copper() {
    for (name, regions) in [
        ("zone-owner-board", 1),
        ("zone-owner-footprint", 0),
        ("k10-footprint-zone", 0),
    ] {
        let bytes = std::fs::read(format!(
            "{}/tests/boards/{name}.kicad_pcb",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let normal = KiCad.read(&bytes).unwrap();
        assert!(normal
            .board
            .copper
            .iter()
            .any(|c| matches!(c, CopperItem::Region { .. })));
        let step = kicad_pcb::read_for_step(&bytes, &Default::default()).unwrap();
        assert_eq!(
            step.board
                .copper
                .iter()
                .filter(|c| matches!(c, CopperItem::Region { .. }))
                .count(),
            regions
        );
        assert_eq!(
            step.notes
                .iter()
                .any(|n| n.message.contains("omitted to match KiCad STEP")),
            regions == 0
        );
    }
}

/// The shapes as KiCad 10.0.9 saved them on a board we made with its scripting: a square and a
/// circle on GND, and a square without a net. The stroke on the last square is our own change.
#[test]
fn a_shape_on_copper_keeps_its_net() {
    let text = r#"(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")
        (general (thickness 1.6))
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 70 40) (stroke (width 0.05) (type default)) (fill no) (layer "Edge.Cuts"))
        (gr_poly (pts (xy 10 10) (xy 30 10) (xy 30 30) (xy 10 30))
            (stroke (width 0) (type default)) (fill yes) (layer "F.Cu") (net "GND"))
        (gr_poly (pts (xy 40 10) (xy 50 10) (xy 50 20) (xy 40 20))
            (stroke (width 0) (type default)) (fill yes) (layer "F.Cu"))
        (gr_circle (center 60 15) (end 63 15)
            (stroke (width 0) (type default)) (fill yes) (layer "B.Cu") (net "GND"))
        (gr_poly (pts (xy 40 25) (xy 50 25) (xy 50 35) (xy 40 35))
            (stroke (width 0.2) (type default)) (fill yes) (layer "F.Cu") (net "VCC")))"#;
    let o = KiCad.read(text.as_bytes()).unwrap();
    let nets = |region: bool| -> Vec<Option<&str>> {
        o.board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Region { .. }) == region)
            .map(CopperItem::net)
            .collect()
    };
    let mut areas = nets(true);
    areas.sort();
    assert_eq!(areas, [None, Some("GND"), Some("GND"), Some("VCC")]);
    // The stroke round the last square is copper of the same net.
    assert_eq!(nets(false), [Some("VCC"); 4]);
}
