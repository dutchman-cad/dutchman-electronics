//! The check with exact round shapes against the check that samples them, on generated boards.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use std::f64::consts::{PI, TAU};

use super::*;
use crate::{Hole, Layer, PadShape, Side, StackPosition};

/// A small generator with a fixed seed (xorshift), so that every run makes the same boards.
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
    fn angle(&mut self) -> f64 {
        // Every fourth angle is a multiple of 45 degrees, as on real boards.
        if self.below(4) == 0 {
            PI / 4.0 * self.below(8) as f64
        } else {
            self.between(0.0, TAU)
        }
    }
    fn point(&mut self, reach: f64) -> Point {
        Point {
            x: self.between(-reach, reach),
            y: self.between(-reach, reach),
        }
    }
}

fn from(p: Point, angle: f64, distance: f64) -> Point {
    Point {
        x: p.x + distance * angle.cos(),
        y: p.y + distance * angle.sin(),
    }
}

/// Top, a plane, an inner copper layer, bottom, and the layer of through pads.
fn layers() -> Vec<Layer> {
    let layer = |name: &str, kind, side, depth: Option<f64>| Layer {
        name: name.into(),
        kind,
        side,
        position: depth.map(|depth| StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    };
    vec![
        layer("top", LayerKind::Copper, Some(Side::Top), Some(0.0)),
        layer("plane", LayerKind::Plane, None, Some(0.5)),
        layer("inner", LayerKind::Copper, None, Some(1.0)),
        layer("bottom", LayerKind::Copper, Some(Side::Bottom), Some(1.5)),
        layer("all", LayerKind::Copper, None, None),
    ]
}

fn board(copper: Vec<CopperItem>) -> Board {
    Board {
        layers: layers(),
        copper,
        ..Board::default()
    }
}

fn track(net: Option<String>, layer: usize, ends: [Point; 2], width: f64) -> CopperItem {
    CopperItem::Track {
        layer,
        from: ends[0],
        to: ends[1],
        width,
        net,
    }
}

fn via(net: Option<String>, at: Point, diameter: f64, drill: f64) -> CopperItem {
    CopperItem::Via {
        protection: Default::default(),
        at,
        diameter,
        drill,
        layers: None,
        net,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

fn polygon_pad(net: Option<String>, at: Point, shapes: Vec<Contour>, hole: Hole) -> CopperItem {
    CopperItem::PolygonPad {
        number: None,
        layer: 4,
        at,
        shapes,
        bottom: None,
        inner: vec![],
        hole: Some(hole),
        plated: true,
        net,
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

fn plain_pad(net: Option<String>, at: Point, shape: PadShape, size: [f64; 2]) -> CopperItem {
    CopperItem::Pad {
        number: None,
        layer: 0,
        at,
        shape,
        size_x: size[0],
        size_y: size[1],
        rotation_deg: 0.0,
        bottom: None,
        inner: vec![],
        hole: None,
        plated: false,
        net,
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}

fn circle(at: Point, radius: f64) -> Contour {
    Hole::Round {
        diameter: 2.0 * radius,
    }
    .outline(at, 0.0)
}

fn rectangle(at: Point, size: [f64; 2], turn: f64) -> Contour {
    crate::pad_mapping::outline(PadShape::Rectangle, size[0], size[1], at, turn)
}

/// The findings of the sampled check, or why it stopped.
fn sampled(board: &Board, chord: f64) -> Result<Connectivity, &'static str> {
    sampled::contacts(board, 100_000_000, 100_000_000_000, chord).map(findings)
}

fn random_item(r: &mut Random) -> CopperItem {
    let net = match r.below(5) {
        0 => None,
        n => Some(format!("N{n}")),
    };
    let at = r.point(4.0);
    let layer = r.below(4) as usize;
    let width = r.between(0.05, 0.8);
    match r.below(12) {
        0..=3 => {
            let (angle, length) = (r.angle(), r.between(0.0, 3.0));
            track(net, layer, [at, from(at, angle, length)], width)
        }
        4 | 5 => CopperItem::TrackArc {
            layer,
            center: at,
            radius: r.between(0.02, 2.5),
            start_deg: r.between(-360.0, 720.0),
            end_deg: r.between(-360.0, 720.0),
            width,
            net,
        },
        6 | 7 => {
            let drill = r.between(0.2, 0.8);
            let mut item = via(net, at, drill + r.between(-0.1, 0.6), drill);
            if let CopperItem::Via { layers, .. } = &mut item {
                *layers = [None, Some((0, 2)), Some((3, 1))][r.below(3) as usize];
            }
            item
        }
        8 | 9 => {
            let turn = r.angle().to_degrees();
            let size = [r.between(1.5, 5.0), r.between(1.5, 3.0)];
            let hole = r.between(0.1, 0.7);
            let holes = match r.below(4) {
                0 => vec![],
                1 => vec![rectangle(at, [hole, 1.2], turn)],
                _ => vec![circle(at, hole)],
            };
            let contour = if holes.is_empty() && r.below(2) == 0 {
                circle(at, size[1] / 2.0)
            } else {
                rectangle(at, size, turn)
            };
            CopperItem::Region {
                layer,
                contour,
                holes,
                net,
            }
        }
        n => {
            let size = [r.between(0.3, 2.0), r.between(0.3, 2.0)];
            let turn = r.angle().to_degrees();
            let shape = [
                PadShape::Round,
                PadShape::Oval,
                PadShape::Rectangle,
                PadShape::RoundedRectangle { radius_ratio: 0.25 },
                PadShape::RoundedRectangle { radius_ratio: 0.5 },
            ][r.below(5) as usize];
            let across = r.between(0.2, 0.9);
            let hole = match r.below(5) {
                0 | 1 => None,
                2 => Some(Hole::Round { diameter: across }),
                3 => Some(Hole::Square {
                    side: across,
                    rotation_deg: r.between(0.0, 90.0),
                }),
                _ => Some(Hole::Slot {
                    width: across,
                    length: across + r.between(0.0, 0.8),
                    rotation_deg: r.between(0.0, 180.0),
                }),
            };
            if n == 11 {
                // The land may lie beside its hole.
                let land = from(at, r.angle(), r.between(0.0, 0.3));
                let outline = crate::pad_mapping::outline(shape, size[0], size[1], land, turn);
                let hole = hole.unwrap_or(Hole::Round { diameter: across });
                let mut item = polygon_pad(net, at, vec![outline], hole);
                if let CopperItem::PolygonPad { plated, .. } = &mut item {
                    *plated = r.below(3) > 0;
                }
                return item;
            }
            let mut item = plain_pad(net, at, shape, size);
            if let CopperItem::Pad {
                layer: own,
                rotation_deg,
                hole: own_hole,
                plated,
                bottom,
                ..
            } = &mut item
            {
                *own = if hole.is_some() { 4 } else { layer };
                *rotation_deg = turn;
                *own_hole = hole;
                *plated = r.below(3) > 0;
                *bottom = (r.below(3) == 0).then_some((PadShape::Oval, size[1], size[0]));
            }
            item
        }
    }
}

/// Three thousand random boards: wherever the sampled check finishes, this one finds the same.
/// Copper that the chords miss by less than their error is judged by much finer chords.
#[test]
fn random_boards_have_the_findings_of_the_sampled_check() {
    let mut r = Random(0x5eed_cafe_f00d_0001);
    let (mut finished, mut refused, mut close, mut shorts) = (0, 0, 0, 0);
    for case in 0..3_000 {
        let count = 2 + r.below(9);
        let board = board((0..count).map(|_| random_item(&mut r)).collect());
        let new = analyze(&board);
        let old = sampled(&board, CHORD_ERROR);
        match &old {
            Ok(old) => {
                finished += 1;
                shorts += usize::from(!old.shorts.is_empty());
            }
            Err(_) => refused += 1,
        }
        if new != old {
            close += 1;
            let fine = sampled(&board, CHORD_ERROR / 1_000.0);
            // A drill past an edge by no more than the error of the chords does not cross it.
            if new.is_ok() && fine == Err("a drill partly crosses its land boundary") {
                continue;
            }
            assert_eq!(new, fine, "{case}: {old:?} {:?}", board.copper);
        }
    }
    println!("{finished} finished, {shorts} with shorts, {refused} refused, {close} close");
    assert!(finished > 1_500 && shorts > 500 && refused > 100 && close <= 10);
}

/// Two items, of the nets A and B, whose copper is `gap` apart.
fn pair(kind: usize, gap: f64, r: &mut Random) -> [CopperItem; 2] {
    let (a, b) = (Some("A".to_owned()), Some("B".to_owned()));
    let at = r.point(50.0);
    let angle = r.angle();
    let side = angle + PI / 2.0;
    let (wide, narrow) = (r.between(0.1, 1.0), r.between(0.1, 0.6));
    let reach = (wide + narrow) / 2.0 + gap;
    let length = r.between(0.5, 5.0);
    let along = track(
        a.clone(),
        0,
        [from(at, angle, -length), from(at, angle, length)],
        wide,
    );
    let near = from(from(at, angle, r.between(-0.4, 0.4)), side, reach);
    let ring = r.between(1.0, 4.0);
    let region = |contour, holes| CopperItem::Region {
        layer: 0,
        contour,
        holes,
        net: Some("A".into()),
    };
    let away = |distance: f64| {
        let start = from(at, angle, distance);
        track(b.clone(), 0, [start, from(start, angle, 2.0)], narrow)
    };
    match kind {
        // Beside a track: a parallel one, one that leaves at an angle, and a via.
        0 => [
            along,
            track(b, 0, [near, from(near, angle, length)], narrow),
        ],
        1 => {
            let turn = side + r.between(-1.2, 1.2);
            [along, track(b, 0, [near, from(near, turn, 2.0)], narrow)]
        }
        2 => [along, via(b, near, narrow, narrow / 2.0)],
        // Past the end of a track, and beside a via.
        3 => [along, away(length + reach)],
        4 => [via(a, at, wide, wide / 2.0), away(reach)],
        // Outside and inside an arc track.
        5 | 6 => {
            let turn = angle.to_degrees();
            let arc = CopperItem::TrackArc {
                layer: 0,
                center: at,
                radius: ring + 1.0,
                start_deg: turn - r.between(5.0, 170.0),
                end_deg: turn + r.between(5.0, 170.0),
                width: wide,
                net: a,
            };
            if kind == 5 {
                [arc, away(ring + 1.0 + reach)]
            } else {
                let spot = from(at, angle, ring + 1.0 - reach);
                [arc, via(b, spot, narrow, narrow / 2.0)]
            }
        }
        // Two arc tracks, back to back.
        7 => {
            let arc = |center, turn: f64, width, net| CopperItem::TrackArc {
                layer: 0,
                center,
                radius: ring,
                start_deg: turn.to_degrees() - 40.0,
                end_deg: turn.to_degrees() + 40.0,
                width,
                net,
            };
            [
                arc(at, angle, wide, a),
                arc(from(at, angle, 2.0 * ring + reach), angle + PI, narrow, b),
            ]
        }
        // Beside the straight edge of an area and of a pad, both turned.
        8 => [
            region(rectangle(at, [2.0 * ring, 2.0], angle.to_degrees()), vec![]),
            away(ring + narrow / 2.0 + gap),
        ],
        9 => {
            let shape = PadShape::RoundedRectangle { radius_ratio: 0.25 };
            let mut pad = plain_pad(a, at, shape, [2.0, 1.0]);
            if let CopperItem::Pad { rotation_deg, .. } = &mut pad {
                *rotation_deg = angle.to_degrees();
            }
            [pad, away(1.0 + narrow / 2.0 + gap)]
        }
        // Inside the square hole of an area: a track end that reaches for its edge.
        10 => {
            let turn = angle.to_degrees();
            let hole = rectangle(at, [2.0 * ring, 2.0 * ring], turn);
            let end = from(at, angle, ring - narrow / 2.0 - gap);
            [
                region(rectangle(at, [20.0, 20.0], turn), vec![hole]),
                track(b, 0, [at, end], narrow),
            ]
        }
        // Inside the hole of a pad: the ring is copper, the hole is not.
        _ => {
            let hole = Hole::Round {
                diameter: 2.0 * ring,
            };
            let end = from(at, angle, ring - narrow / 2.0 - gap);
            [
                polygon_pad(a, at, vec![circle(at, ring + 1.0)], hole),
                track(b, 0, [at, end], narrow),
            ]
        }
    }
}

/// Copper that overlaps by 0.001 mm is one island and copper 0.001 mm apart is not, in the
/// sampled check as well; copper that just touches is one island.
#[test]
fn a_micrometer_decides_at_every_angle() {
    let mut r = Random(0x5eed_cafe_f00d_0002);
    for case in 0..1_800 {
        let kind = case % 12;
        for gap in [-0.001, 0.001] {
            let board = board(pair(kind, gap, &mut r).into());
            let new = analyze(&board);
            assert_eq!(
                new,
                sampled(&board, CHORD_ERROR),
                "{kind} {gap}: {:?}",
                board.copper
            );
            let short = !new.unwrap().shorts.is_empty();
            assert_eq!(short, gap < 0.0, "{kind} {gap}: {:?}", board.copper);
        }
        let board = board(pair(kind, 0.0, &mut r).into());
        let shorts = analyze(&board).unwrap().shorts.len();
        assert_eq!(shorts, 1, "{kind} touching: {:?}", board.copper);
    }
}

/// A plane's hole decides whether it reaches a barrel, for round and oblong drills.
#[test]
fn a_barrel_meets_its_plane_only_where_the_hole_reaches_it() {
    let mut r = Random(0x5eed_cafe_f00d_0003);
    for case in 0..600 {
        let at = r.point(50.0);
        let turn = r.angle().to_degrees();
        let gap = [-0.001, 0.0, 0.001][case % 3];
        let (width, length) = (r.between(0.3, 1.0), r.between(1.1, 2.0));
        let (hole, clearance) = if case % 2 == 0 {
            (
                Hole::Round { diameter: width },
                Hole::Round {
                    diameter: width + 2.0 * gap,
                },
            )
        } else {
            let slot = |by: f64| Hole::Slot {
                width: width + by,
                length: length + by,
                rotation_deg: turn,
            };
            (slot(0.0), slot(2.0 * gap))
        };
        let board = board(vec![
            polygon_pad(Some("A".into()), at, vec![circle(at, 1.5)], hole),
            CopperItem::Region {
                layer: 1,
                contour: rectangle(at, [9.0, 9.0], 0.0),
                holes: vec![clearance.outline(at, 0.0)],
                net: Some("B".into()),
            },
        ]);
        let new = analyze(&board);
        assert_eq!(new, sampled(&board, CHORD_ERROR), "{:?}", board.copper);
        assert_eq!(!new.unwrap().shorts.is_empty(), gap <= 0.0);
    }
}

/// Round shapes cost no curve points, and layers share the shapes of a pad: 20,000 tracks, and
/// pads with drawn outlines on 32 layers, finish.
#[test]
fn many_round_shapes_and_shared_outlines_finish() {
    let copper: Vec<_> = (0..20_000u32)
        .map(|i| {
            let start = Point {
                x: f64::from(i % 200),
                y: f64::from(i / 200),
            };
            track(
                Some(format!("N{}", i / 200)),
                0,
                [start, from(start, 0.0, 1.0)],
                0.2,
            )
        })
        .collect();
    let result = analyze(&board(copper)).unwrap();
    assert_eq!(result.nets.len(), 100);
    assert!(result.nets.values().all(|&n| n == 1) && result.shorts.is_empty());

    let sides = 20_000;
    let corner = |i: usize| {
        from(
            Point { x: 0.0, y: 0.0 },
            TAU * (i % sides) as f64 / sides as f64,
            2.0,
        )
    };
    let outline = Contour {
        segments: (0..sides)
            .map(|i| Segment::Line {
                from: corner(i),
                to: corner(i + 1),
            })
            .collect(),
    };
    let at = Point { x: 0.0, y: 0.0 };
    let hole = Hole::Round { diameter: 1.0 };
    let mut board = board(vec![polygon_pad(Some("A".into()), at, vec![outline], hole)]);
    let inner = board.layers[2].clone();
    board
        .layers
        .extend(std::iter::repeat_n(inner, 60).collect::<Vec<_>>());
    let result = analyze(&board).unwrap();
    assert_eq!(result.nets.get("A"), Some(&1));
}

/// A slot as large as its oval pad takes the whole land, and a round drill that touches both
/// edges of a band lies in it: neither crosses an edge.
#[test]
fn a_drill_that_only_touches_the_edge_does_not_cross_it() {
    let at = Point { x: 16.0, y: -3.0 };
    for turn in [0.0, 30.0, 90.0, 217.0] {
        for plated in [false, true] {
            let mut pad = plain_pad(Some("A".into()), at, PadShape::Oval, [2.4, 1.0]);
            if let CopperItem::Pad {
                layer,
                rotation_deg,
                hole,
                plated: own,
                ..
            } = &mut pad
            {
                (*layer, *rotation_deg, *own) = (4, turn, plated);
                *hole = Some(Hole::Slot {
                    width: 1.0,
                    length: 2.4,
                    rotation_deg: 0.0,
                });
            }
            let result = analyze(&board(vec![pad])).unwrap();
            assert_eq!(result.nets.get("A"), plated.then_some(&1), "{turn}");
        }
        let band = crate::pad_mapping::outline(PadShape::Rectangle, 3.0, 0.8, at, turn);
        let hole = Hole::Round { diameter: 0.8 };
        let pad = polygon_pad(Some("A".into()), at, vec![band], hole);
        let result = analyze(&board(vec![pad])).unwrap();
        assert_eq!(result.nets.get("A"), Some(&1), "{turn}");
    }
}

/// A contour's points are stored once, whether its segments are lines, arcs, or both.
#[test]
fn a_ring_stores_each_point_once() {
    let points = |contour: &Contour| {
        let mut budget = Budget {
            point_work: false,
            vertices: 0,
            work: 0,
            max_vertices: 1_000,
            max_work: 0,
        };
        let ring = budget.ring(contour).unwrap();
        assert!(budget.vertices <= ring.0.len());
        assert_eq!(ring.0.first(), ring.0.last());
        ring.0.len()
    };
    let at = Point { x: 3.0, y: 4.0 };
    assert_eq!(points(&rectangle(at, [2.0, 1.0], 30.0)), 5);
    // Each of the two half circles has its chords and no more.
    let half = (PI / (2.0 * (1.0f64 - CHORD_ERROR / 0.5).acos())).ceil() as usize;
    assert_eq!(points(&circle(at, 0.5)), 2 * half + 1);
}
