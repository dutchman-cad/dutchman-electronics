//! Copper areas whose holes overlap, cover each other, or reach past the outline.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use std::collections::VecDeque;
use std::f64::consts::TAU;

use geo::Contains;

use super::holes::{copper, Unmerged};
use super::*;
use crate::{Hole, Layer, PadShape, Side};

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn circle(x: f64, y: f64, radius: f64) -> Contour {
    Hole::Round {
        diameter: 2.0 * radius,
    }
    .outline(at(x, y), 0.0)
}

/// A rectangle around (`x`, `y`).
fn bar(x: f64, y: f64, size: [f64; 2]) -> Contour {
    crate::pad_mapping::outline(PadShape::Rectangle, size[0], size[1], at(x, y), 0.0)
}

/// A 20 x 20 plane of the net P around the middle.
fn plane(holes: Vec<Contour>) -> CopperItem {
    CopperItem::Region {
        layer: 0,
        contour: bar(0.0, 0.0, [20.0, 20.0]),
        holes,
        net: Some("P".into()),
    }
}

/// A via with a 0.4 drill and a 0.8 land.
fn via(net: &str, x: f64, y: f64) -> CopperItem {
    CopperItem::Via {
        protection: Default::default(),
        at: at(x, y),
        diameter: 0.8,
        drill: 0.4,
        layers: None,
        net: Some(net.into()),
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

fn track(net: &str, from: Point, to: Point) -> CopperItem {
    CopperItem::Track {
        layer: 0,
        from,
        to,
        width: 0.2,
        net: Some(net.into()),
    }
}

fn board(kind: LayerKind, copper: Vec<CopperItem>) -> Board {
    let layer = |name: &str, kind, side| Layer {
        name: name.into(),
        kind,
        side: Some(side),
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    };
    Board {
        layers: vec![
            layer("one", kind, Side::Top),
            layer("two", LayerKind::Copper, Side::Bottom),
        ],
        copper,
        ..Board::default()
    }
}

/// The findings, the same with the copper listed in either order and for both kinds of layer.
fn found(copper: Vec<CopperItem>) -> Connectivity {
    let mut all = Vec::new();
    for kind in [LayerKind::Plane, LayerKind::Copper] {
        let mut board = board(kind, copper.clone());
        for _ in 0..2 {
            let (result, notes) = check(&board);
            assert!(result.complete, "{notes:?}");
            all.push(result);
            board.copper.reverse();
        }
    }
    assert!(all.iter().all(|result| *result == all[0]), "{all:?}");
    all.swap_remove(0)
}

#[test]
fn vias_in_overlapping_clearances_are_not_shorted_to_the_plane() {
    let result = found(vec![
        via("A", -0.45, 0.0),
        via("B", 0.45, 0.0),
        plane(vec![circle(-0.45, 0.0, 0.7), circle(0.45, 0.0, 0.7)]),
    ]);
    assert!(result.shorts.is_empty(), "{result:?}");
    assert_eq!(result.isolated.get("P"), Some(&1));
    // A track in the part that both holes share, and one across both.
    for x in [0.05, 0.6] {
        let result = found(vec![
            track("A", at(-x, 0.0), at(x, 0.0)),
            plane(vec![circle(-0.45, 0.0, 0.8), circle(0.45, 0.0, 0.8)]),
        ]);
        assert!(result.shorts.is_empty(), "{result:?}");
    }
}

#[test]
fn a_hole_stated_twice_or_inside_another_stays_a_hole() {
    let half_turned = Contour {
        segments: circle(0.0, 0.0, 1.0).segments.into_iter().rev().collect(),
    };
    for holes in [
        vec![circle(0.0, 0.0, 1.0); 2],
        vec![circle(0.0, 0.0, 1.0); 3],
        vec![circle(0.0, 0.0, 1.0), half_turned],
        vec![bar(0.0, 0.0, [2.0, 2.0]), circle(0.0, 0.0, 1.0)],
        vec![circle(0.0, 0.0, 0.3), circle(0.0, 0.0, 1.0)],
        vec![circle(0.0, 0.0, 1.0), circle(0.2, 0.0, 0.3)],
        vec![
            circle(0.0, 0.0, 0.3),
            circle(0.0, 0.0, 1.0),
            circle(0.0, 0.0, 0.5),
        ],
    ] {
        let result = found(vec![via("A", 0.0, 0.0), plane(holes)]);
        assert!(result.shorts.is_empty(), "{result:?}");
        assert_eq!(result.isolated.get("P"), Some(&1));
    }
}

#[test]
fn a_hole_past_the_outline_adds_no_copper_outside() {
    let result = found(vec![
        // In the hole on both sides of the plane's edge, and past it.
        via("A", 9.6, 0.0),
        via("B", 10.6, 0.0),
        // In a hole that is wholly outside.
        via("C", 15.0, 0.0),
        plane(vec![circle(10.0, 0.0, 1.5), circle(15.0, 0.0, 1.0)]),
    ]);
    assert!(result.shorts.is_empty(), "{result:?}");
    // A hole as large as the area, or larger, leaves nothing of it.
    for size in [20.0, 30.0] {
        let result = found(vec![
            via("A", 0.0, 0.0),
            plane(vec![bar(0.0, 0.0, [size, size])]),
        ]);
        assert!(result.shorts.is_empty() && result.isolated.is_empty());
        assert_eq!(result.nets.len(), 1);
    }
}

#[test]
fn holes_that_cut_an_area_in_two_part_its_vias() {
    let halves = |more: Vec<CopperItem>| {
        // Two holes that overlap in the middle and reach past the outline at both ends.
        let mut copper = vec![
            plane(vec![
                bar(0.0, 6.0, [1.0, 14.0]),
                bar(0.0, -6.0, [1.0, 14.0]),
            ]),
            via("P", -5.0, 0.0),
            via("P", 5.0, 0.0),
        ];
        copper.extend(more);
        found(copper)
    };
    let result = halves(vec![]);
    assert_eq!(result.nets.get("P"), Some(&2));
    assert!(result.isolated.is_empty());
    let bridge = track("P", at(-1.0, 3.0), at(1.0, 3.0));
    assert_eq!(halves(vec![bridge]).nets.get("P"), Some(&1));
    // A track of another net shorts one side only.
    let result = halves(vec![track("A", at(3.0, 3.0), at(4.0, 3.0))]);
    assert_eq!(result.shorts, vec![vec!["A", "P"]]);
    assert_eq!(result.nets.get("P"), Some(&2));
}

/// Eight clearances in a ring around a via of the plane's own net.
fn ring_of_clearances(radius: f64) -> Vec<Contour> {
    (0..8)
        .map(|i| {
            let angle = TAU * f64::from(i) / 8.0;
            circle(2.0 * angle.cos(), 2.0 * angle.sin(), radius)
        })
        .collect()
}

#[test]
fn a_ring_of_clearances_parts_a_via_from_its_plane() {
    // The middles are 1.53 apart, so a radius of 0.8 closes the ring and one of 0.7 does not.
    for (radius, islands) in [(0.8, 2), (0.7, 1)] {
        let mut holes = ring_of_clearances(radius);
        // A hole by itself inside the ring, and one outside.
        holes.push(circle(0.6, 0.0, 0.1));
        holes.push(circle(6.0, 0.0, 0.5));
        let result = found(vec![
            via("P", 0.0, 0.0),
            via("P", 5.0, 5.0),
            via("A", 6.0, 0.0),
            plane(holes),
        ]);
        assert_eq!(result.nets.get("P"), Some(&islands), "{radius}");
        assert!(result.shorts.is_empty() && result.isolated.is_empty());
    }
}

/// Square holes that share only their corners leave no copper between them.
#[test]
fn copper_that_meets_in_a_point_is_apart() {
    let square = |x: f64, y: f64| bar(x, y, [2.0, 2.0]);
    let holes = vec![
        square(2.0, 0.0),
        square(0.0, 2.0),
        square(-2.0, 0.0),
        square(0.0, -2.0),
    ];
    let result = found(vec![via("P", 0.0, 0.0), via("P", 6.0, 6.0), plane(holes)]);
    assert_eq!(result.nets.get("P"), Some(&2));
}

/// The four pieces of air of a thermal relief around the middle, with spokes at 45 degrees.
fn relief(x: f64, y: f64) -> Vec<Contour> {
    (0..4)
        .map(|i| {
            let middle = 90.0 * f64::from(i);
            let (inner, outer, half) = (0.6, 0.9, 35.0);
            let on = |radius: f64, turn: f64| {
                let (sin, cos) = (middle + turn).to_radians().sin_cos();
                at(x + radius * cos, y + radius * sin)
            };
            let arc = |radius: f64, from: f64, to: f64| Segment::Arc {
                center: at(x, y),
                radius,
                start_deg: middle + from,
                end_deg: middle + to,
                clockwise: from > to,
            };
            Contour {
                segments: vec![
                    arc(outer, -half, half),
                    Segment::Line {
                        from: on(outer, half),
                        to: on(inner, half),
                    },
                    arc(inner, half, -half),
                    Segment::Line {
                        from: on(inner, -half),
                        to: on(outer, -half),
                    },
                ],
            }
        })
        .collect()
}

#[test]
fn a_relief_keeps_its_spokes_beside_overlapping_clearances() {
    let mut holes = relief(0.0, 0.0);
    // A clearance over one spoke of the four, with a via of another net in it.
    holes.push(circle(0.9, 0.9, 0.5));
    let copper = |holes| {
        vec![
            via("P", 0.0, 0.0),
            via("P", 5.0, 5.0),
            via("A", 0.9, 0.9),
            plane(holes),
        ]
    };
    let result = found(copper(holes.clone()));
    assert_eq!(result.nets.get("P"), Some(&1));
    assert!(result.shorts.is_empty() && result.isolated.is_empty());
    // With a clearance over each spoke, the via is on a part of its own.
    for (x, y) in [(-0.9, 0.9), (-0.9, -0.9), (0.9, -0.9)] {
        holes.push(circle(x, y, 0.5));
    }
    let result = found(copper(holes));
    assert_eq!(result.nets.get("P"), Some(&2));
}

/// A plane with no hole for its own via, beside clearances that overlap.
#[test]
fn a_via_that_touches_the_plane_beside_overlapping_holes_still_counts() {
    let holes = vec![circle(1.0, 0.0, 0.7), circle(2.0, 0.0, 0.7)];
    for (net, shorts) in [("A", 1), ("P", 0)] {
        let result = found(vec![via(net, 0.0, 0.0), plane(holes.clone())]);
        assert_eq!(result.shorts.len(), shorts);
        assert_eq!(result.nets.get("P"), Some(&1));
    }
    // One that reaches past its clearance, into the plane, and one that just touches the edge.
    for (x, short) in [(2.4, true), (2.3, true), (2.29, false)] {
        let mut touching = via("A", x, 0.0);
        if let CopperItem::Via { drill, .. } = &mut touching {
            *drill = 0.8;
        }
        let result = found(vec![touching, plane(holes.clone())]);
        assert_eq!(!result.shorts.is_empty(), short, "{x}");
    }
}

/// Scraps between clearances are not counted unless the whole area touches nothing.
#[test]
fn an_area_in_many_parts_counts_once() {
    let holes = ring_of_clearances(0.8);
    let alone = found(vec![plane(holes.clone())]);
    assert_eq!(alone.isolated.get("P"), Some(&1));
    for x in [0.0, 6.0] {
        let result = found(vec![via("P", x, 0.0), plane(holes.clone())]);
        assert_eq!(result.nets.get("P"), Some(&1));
        assert!(result.isolated.is_empty(), "{result:?}");
    }
    // The pieces of one item are one island to a reader that asks for islands.
    let board = board(LayerKind::Copper, vec![plane(holes)]);
    assert_eq!(islands(&board), Ok(vec![vec![0]]));
}

/// Bars across each other: every one meets half of the others.
fn grille(bars: u32) -> Board {
    let holes = (0..bars)
        .flat_map(|i| {
            let along = -9.0 + 18.0 * f64::from(i) / f64::from(bars);
            [
                bar(along, 0.0, [0.001, 19.0]),
                bar(0.0, along, [19.0, 0.001]),
            ]
        })
        .collect();
    board(LayerKind::Copper, vec![plane(holes)])
}

#[test]
fn many_overlapping_holes_stop_at_the_budget() {
    let cells = grille(20);
    let small = contacts(&cells, MAX_VERTICES, MAX_WORK).unwrap();
    assert_eq!(small.items.len(), 19 * 19 + 1);
    assert_eq!(findings(small).isolated.get("P"), Some(&1));
    let reason = "more than 20,000,000 contact work units";
    let board = grille(200);
    let stopped = contacts(&board, MAX_VERTICES, 100_000);
    assert_eq!(stopped.err(), Some(reason));
    let (result, notes) = check(&grille(1_200));
    assert_eq!(result, Connectivity::default());
    assert_eq!(
        notes[0].message,
        format!("Copper connectivity was not checked: {reason}")
    );
}

/// An area whose holes keep apart takes no work and keeps every point, also where the boxes of
/// its holes meet.
#[test]
fn separate_holes_cost_nothing_and_stay_as_they_are() {
    let mut holes = relief(0.0, 0.0);
    holes.push(circle(3.0, 0.0, 0.5));
    holes.push(circle(3.8, 0.8, 0.5));
    let contour = bar(0.0, 0.0, [20.0, 20.0]);
    let mut budget = Budget {
        vertices: 0,
        work: 0,
        max_vertices: MAX_VERTICES,
        max_work: 0,
    };
    let area = budget.polygon(&contour, &holes).unwrap();
    assert!(matches!(copper(&area, &mut budget), Ok(None)));
    assert_eq!(budget.work, 0);
}

/// A small generator with a fixed seed (xorshift), so that every run makes the same areas.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 20) % n
    }
    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Whether a point lies in a ring, by counting crossings.
fn inside(ring: &LineString<f64>, p: Coord<f64>) -> bool {
    ring.lines()
        .filter(|l| (l.start.y > p.y) != (l.end.y > p.y))
        .filter(|l| {
            let along = (p.y - l.start.y) / (l.end.y - l.start.y);
            l.start.x + along * (l.end.x - l.start.x) > p.x
        })
        .count()
        % 2
        == 1
}

/// Rings with corners on whole numbers: they cross themselves, have no area, repeat points, and
/// share edges and corners. Every point is in one part when it is copper, and in none when not.
#[test]
fn odd_rings_give_the_stated_copper() {
    let mut r = Random(0x5eed_cafe_f00d_0004);
    let (mut merged, mut copper_points) = (0, 0);
    for case in 0..4_000 {
        let mut ring = |corners: u64, reach: u64| {
            let mut points: Vec<Coord<f64>> = (0..corners)
                .map(|_| Coord {
                    x: r.below(reach) as f64,
                    y: r.below(reach) as f64,
                })
                .collect();
            points.push(points[0]);
            LineString::new(points)
        };
        let count = 1 + case % 6;
        let holes: Vec<_> = (0..count).map(|i| ring(2 + (case + i) % 6, 8)).collect();
        let outline = if case % 3 == 0 {
            ring(6, 8)
        } else {
            geo::Rect::new(Coord { x: 1.0, y: 1.0 }, Coord { x: 7.0, y: 6.0 })
                .to_polygon()
                .exterior()
                .clone()
        };
        let area = Polygon::new(outline, holes);
        let mut budget = Budget {
            vertices: 0,
            work: 0,
            max_vertices: MAX_VERTICES,
            max_work: MAX_WORK,
        };
        let parts = match copper(&area, &mut budget) {
            Ok(None) => vec![area.clone()],
            Ok(Some(found)) => {
                merged += 1;
                assert!(found.moved < 1e-6);
                found.parts
            }
            Err(Unmerged::Stopped(reason)) => panic!("{case}: {reason}"),
            Err(Unmerged::Failed) => panic!("{case}: failed for {area:?}"),
        };
        for _ in 0..60 {
            let p = Coord {
                x: r.between(-0.5, 8.5),
                y: r.between(-0.5, 8.5),
            };
            let spot = geo::Rect::new(
                Coord {
                    x: p.x - 1e-4,
                    y: p.y - 1e-4,
                },
                Coord {
                    x: p.x + 1e-4,
                    y: p.y + 1e-4,
                },
            );
            let rings = || std::iter::once(area.exterior()).chain(area.interiors());
            // Too close to an edge to say.
            if rings().any(|ring| ring.lines().any(|l| spot.intersects(&l))) {
                continue;
            }
            let expected =
                inside(area.exterior(), p) && !area.interiors().iter().any(|h| inside(h, p));
            let within = parts
                .iter()
                .filter(|part| {
                    let holes = part.interiors().iter().filter(|h| inside(h, p)).count();
                    (usize::from(inside(part.exterior(), p)) + holes) % 2 == 1
                })
                .count();
            assert_eq!(within, usize::from(expected), "{case} {p:?}: {area:?}");
            copper_points += usize::from(expected);
        }
    }
    assert!(
        merged > 1_000 && copper_points > 2_000,
        "{merged} {copper_points}"
    );
}

/// A hole that crosses itself touches another one at a corner, and both reach past the outline. The
/// small triangle of copper between them stays.
#[test]
fn copper_between_a_hole_that_touches_itself_and_another_stays() {
    let ring = |points: &[[f64; 2]]| {
        LineString::new(points.iter().map(|&[x, y]| Coord { x, y }).collect())
    };
    let area = Polygon::new(
        ring(&[[1., 1.], [7., 1.], [7., 6.], [1., 6.], [1., 1.]]),
        vec![
            ring(&[
                [3., 4.],
                [4., 5.],
                [2., 4.],
                [2., 1.],
                [7., 7.],
                [0., 7.],
                [3., 4.],
            ]),
            ring(&[[3., 4.], [2., 5.], [5., 7.], [3., 4.]]),
        ],
    );
    let mut budget = Budget {
        vertices: 0,
        work: 0,
        max_vertices: MAX_VERTICES,
        max_work: MAX_WORK,
    };
    let Ok(Some(found)) = copper(&area, &mut budget) else {
        panic!("not merged");
    };
    let p = Coord { x: 3.6, y: 4.7 };
    let around = |part: &&Polygon<f64>| inside(part.exterior(), p);
    assert_eq!(
        found.parts.iter().filter(around).count(),
        1,
        "{:?}",
        found.parts
    );
}

/// A round or rectangular shape, with the distance of a point from its edge, above zero inside.
#[derive(Clone, Copy)]
enum Plain {
    Round(Point, f64),
    Box(Point, [f64; 2]),
}
impl Plain {
    fn random(r: &mut Random) -> Self {
        let middle = at(r.between(-3.2, 3.2), r.between(-3.2, 3.2));
        if r.below(2) == 0 {
            Self::Round(middle, r.between(0.3, 1.3))
        } else {
            Self::Box(middle, [r.between(0.3, 5.0), r.between(0.3, 2.0)])
        }
    }
    fn contour(self) -> Contour {
        match self {
            Self::Round(p, radius) => circle(p.x, p.y, radius),
            Self::Box(p, size) => bar(p.x, p.y, size),
        }
    }
    fn depth(self, p: Point) -> f64 {
        match self {
            Self::Round(c, radius) => radius - (p.x - c.x).hypot(p.y - c.y),
            Self::Box(c, [w, h]) => {
                let (x, y) = ((p.x - c.x).abs() - w / 2.0, (p.y - c.y).abs() - h / 2.0);
                -(x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0))
            }
        }
    }
}

const SIDE: usize = 134;
const PITCH: f64 = 0.05;

/// Which vias copper of an area joins, by filling a grid of sample points. `by` makes the copper
/// thinner than it is (above zero) or thicker (below). A thinner area joins only what the real one
/// joins, a thicker one all that it joins, so where both agree the answer is certain.
fn sampled_shorts(
    outline: Plain,
    holes: &[Plain],
    vias: &[(Point, f64)],
    by: f64,
) -> Vec<Vec<String>> {
    let point = |i: usize| {
        let on = |n: usize| (n as f64 - SIDE as f64 / 2.0) * PITCH;
        at(on(i % SIDE), on(i / SIDE))
    };
    let mut open: Vec<bool> = (0..SIDE * SIDE)
        .map(|i| {
            let p = point(i);
            outline.depth(p) >= by && holes.iter().all(|hole| -hole.depth(p) >= by)
        })
        .collect();
    let mut shorts: Vec<BTreeSet<String>> = Vec::new();
    for start in 0..open.len() {
        if !std::mem::take(&mut open[start]) {
            continue;
        }
        let mut names = BTreeSet::new();
        let mut next = VecDeque::from([start]);
        while let Some(i) = next.pop_front() {
            let p = point(i);
            for (n, (c, radius)) in vias.iter().enumerate() {
                if (p.x - c.x).hypot(p.y - c.y) <= radius - by.min(0.0) {
                    names.insert(format!("N{n}"));
                }
            }
            let (x, y) = (i % SIDE, i / SIDE);
            for (dx, dy) in [
                (0, 1),
                (1, 0),
                (1, 2),
                (2, 1),
                (0, 0),
                (0, 2),
                (2, 0),
                (2, 2),
            ] {
                // Thin copper only steps straight, thick copper also across corners.
                if by > 0.0 && dx != 1 && dy != 1 {
                    continue;
                }
                let (x, y) = (x + dx, y + dy);
                if x == 0 || y == 0 || x > SIDE || y > SIDE {
                    continue;
                }
                let to = (y - 1) * SIDE + x - 1;
                if std::mem::take(&mut open[to]) {
                    next.push_back(to);
                }
            }
        }
        if names.is_empty() {
            continue;
        }
        names.insert("P".into());
        // A via on two parts joins them.
        let (joined, apart): (Vec<_>, Vec<_>) = shorts
            .into_iter()
            .partition(|other: &BTreeSet<String>| other.intersection(&names).count() > 1);
        names.extend(joined.into_iter().flatten());
        shorts = apart;
        shorts.push(names);
    }
    let mut shorts: Vec<Vec<String>> = shorts
        .into_iter()
        .map(|names| names.into_iter().collect())
        .collect();
    shorts.sort();
    shorts
}

/// Random areas with holes that overlap, against sample points. The vias are of nets of their
/// own, so the shorts tell which of them share a part.
#[test]
fn random_areas_agree_with_sample_points() {
    let mut r = Random(0x5eed_cafe_f00d_0005);
    let (mut certain, mut in_parts) = (0, 0);
    for case in 0..300 {
        let outline = Plain::Box(at(0.0, 0.0), [6.0, 6.0]);
        let holes: Vec<Plain> = (0..3 + r.below(9)).map(|_| Plain::random(&mut r)).collect();
        let mut vias: Vec<(Point, f64)> = Vec::new();
        for _ in 0..7 {
            let (p, radius) = (
                at(r.between(-3.3, 3.3), r.between(-3.3, 3.3)),
                r.between(0.1, 0.3),
            );
            let apart =
                |(c, other): &(Point, f64)| (p.x - c.x).hypot(p.y - c.y) > radius + other + 0.01;
            if vias.iter().all(apart) {
                vias.push((p, radius));
            }
        }
        let expected = sampled_shorts(outline, &holes, &vias, PITCH);
        if expected != sampled_shorts(outline, &holes, &vias, -PITCH) {
            continue;
        }
        certain += 1;
        in_parts += usize::from(expected.len() > 1);
        let mut copper = vec![CopperItem::Region {
            layer: 0,
            contour: outline.contour(),
            holes: holes.iter().map(|hole| hole.contour()).collect(),
            net: Some("P".into()),
        }];
        for (n, (p, radius)) in vias.iter().enumerate() {
            let mut one = via(&format!("N{n}"), p.x, p.y);
            if let CopperItem::Via {
                diameter, drill, ..
            } = &mut one
            {
                (*diameter, *drill) = (2.0 * radius, *radius);
            }
            copper.push(one);
        }
        let (result, notes) = check(&board(LayerKind::Copper, copper));
        assert!(result.complete, "{case}: {notes:?}");
        assert_eq!(result.shorts, expected, "{case}");
        let islands = (!expected.is_empty()).then_some(expected.len());
        assert_eq!(result.nets.get("P").copied(), islands, "{case}");
    }
    assert!(certain > 20 && in_parts > 2, "{certain} {in_parts}");
}

/// The parts are valid polygons apart from each other: none lies in another.
#[test]
fn parts_do_not_lie_in_each_other() {
    let mut budget = Budget {
        vertices: 0,
        work: 0,
        max_vertices: MAX_VERTICES,
        max_work: MAX_WORK,
    };
    let mut holes = ring_of_clearances(0.8);
    holes.push(circle(0.0, 0.0, 0.3));
    let contour = bar(0.0, 0.0, [20.0, 20.0]);
    let area = budget.polygon(&contour, &holes).unwrap();
    let Ok(Some(merged)) = copper(&area, &mut budget) else {
        panic!("the holes overlap");
    };
    let [outer, inner] = merged.parts.as_slice() else {
        panic!("{}", merged.parts.len());
    };
    assert_eq!((outer.interiors().len(), inner.interiors().len()), (1, 1));
    assert_eq!(outer.exterior(), area.exterior());
    assert!(!outer.contains(inner) && !outer.intersects(inner));
}

mod holes_probe {
    use super::*;
    use geo::{Area, BooleanOps, MultiPolygon};

    type Way = fn(&Polygon<f64>, &[LineString<f64>]) -> MultiPolygon<f64>;

    fn clean(ring: &LineString<f64>) -> MultiPolygon<f64> {
        Polygon::new(ring.clone(), Vec::new()).union(&MultiPolygon::<f64>::new(Vec::new()))
    }
    /// Today's way.
    fn unary(solid: &Polygon<f64>, holes: &[LineString<f64>]) -> MultiPolygon<f64> {
        let all: Vec<Polygon<f64>> = holes.iter().flat_map(|h| clean(h).0).collect();
        solid.difference(&geo::unary_union(&all))
    }
    fn united_in_pairs(holes: &[LineString<f64>]) -> MultiPolygon<f64> {
        let mut level: Vec<MultiPolygon<f64>> = holes.iter().map(clean).collect();
        while level.len() > 1 {
            level = level
                .chunks(2)
                .map(|pair| match pair {
                    [a, b] => a.union(b),
                    _ => pair[0].clone(),
                })
                .collect();
        }
        level.pop().unwrap_or(MultiPolygon::new(Vec::new()))
    }
    fn pairs(solid: &Polygon<f64>, holes: &[LineString<f64>]) -> MultiPolygon<f64> {
        solid.difference(&united_in_pairs(holes))
    }
    fn one_by_one(solid: &Polygon<f64>, holes: &[LineString<f64>]) -> MultiPolygon<f64> {
        let mut left = solid.union(&MultiPolygon::<f64>::new(Vec::new()));
        for hole in holes {
            left = left.difference(&Polygon::new(hole.clone(), Vec::new()));
        }
        left
    }
    fn count(parts: &MultiPolygon<f64>, p: Coord<f64>) -> usize {
        parts
            .iter()
            .filter(|part| {
                let holes = part.interiors().iter().filter(|h| inside(h, p)).count();
                (usize::from(inside(part.exterior(), p)) + holes) % 2 == 1
            })
            .count()
    }

    #[test]
    fn holes_probe_one_case() {
        let ring = |points: &[(f64, f64)]| {
            LineString::new(points.iter().map(|&(x, y)| Coord { x, y }).collect())
        };
        let solid = ring(&[(7., 1.), (7., 6.), (1., 6.), (1., 1.), (7., 1.)]);
        let holes = [
            ring(&[(3., 4.), (4., 5.), (2., 4.), (2., 1.), (7., 7.), (0., 7.), (3., 4.)]),
            ring(&[(6., 3.), (2., 1.), (7., 1.), (7., 6.), (3., 7.), (5., 2.), (3., 7.), (6., 3.)]),
            ring(&[(7., 1.), (6., 5.), (7., 1.)]),
            ring(&[(3., 4.), (2., 5.), (5., 7.), (3., 4.)]),
            ring(&[(1., 6.), (6., 1.), (4., 6.), (5., 3.), (1., 6.)]),
        ];
        let p = Coord { x: 3.9689101401591556, y: 4.97279840452036 };
        for h in &holes {
            println!("CLEAN at p {} {:?}", count(&clean(h), p), clean(h));
        }
        let all: Vec<Polygon<f64>> = holes.iter().flat_map(|h| clean(h).0).collect();
        let a = geo::unary_union(&all);
        let b = united_in_pairs(&holes);
        println!("UNARY at p {} area {} {a:?}", count(&a, p), a.unsigned_area());
        println!("PAIRS at p {} area {} {b:?}", count(&b, p), b.unsigned_area());
        let solid = Polygon::new(solid, Vec::new());
        for (name, way) in [("unary", unary as Way), ("pairs", pairs), ("one", one_by_one)] {
            let left = way(&solid, &holes);
            println!("LEFT {name} at p {} {left:?}", count(&left, p));
        }
    }

    #[test]
    fn holes_probe_many_cases() {
        let mut r = Random(0x5eed_cafe_f00d_0104);
        let mut bad = [0usize; 3];
        let mut bad_cases = [0usize; 3];
        for case in 0..20_000u64 {
            let mut ring = |corners: u64| {
                let mut points: Vec<Coord<f64>> = (0..corners)
                    .map(|_| Coord { x: r.below(8) as f64, y: r.below(8) as f64 })
                    .collect();
                points.push(points[0]);
                LineString::new(points)
            };
            let holes: Vec<_> = (0..1 + case % 6).map(|i| ring(2 + (case + i) % 6)).collect();
            let solid = Polygon::new(
                if case % 3 == 0 {
                    ring(6)
                } else {
                    ring_of_box()
                },
                Vec::new(),
            );
            let ways: [Way; 3] = [unary, pairs, one_by_one];
            let left = ways.map(|way| way(&solid, &holes));
            let mut hit = [false; 3];
            for _ in 0..60 {
                let p = Coord { x: r.between(-0.5, 8.5), y: r.between(-0.5, 8.5) };
                let lo = Coord { x: p.x - 1e-4, y: p.y - 1e-4 };
                let hi = Coord { x: p.x + 1e-4, y: p.y + 1e-4 };
                let spot = geo::Rect::new(lo, hi);
                let near = |ring: &LineString<f64>| ring.lines().any(|l| spot.intersects(&l));
                if near(solid.exterior()) || holes.iter().any(near) {
                    continue;
                }
                let copper = inside(solid.exterior(), p) && !holes.iter().any(|h| inside(h, p));
                for k in 0..3 {
                    if count(&left[k], p) != usize::from(copper) {
                        bad[k] += 1;
                        hit[k] = true;
                    }
                }
            }
            for k in 0..3 {
                bad_cases[k] += usize::from(hit[k]);
            }
        }
        println!("MANY wrong points {bad:?} wrong cases {bad_cases:?} (unary, pairs, one by one)");
    }

    fn ring_of_box() -> LineString<f64> {
        geo::Rect::new(Coord { x: 1.0, y: 1.0 }, Coord { x: 7.0, y: 6.0 })
            .to_polygon()
            .exterior()
            .clone()
    }
}
