#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use geo::{Area, MapCoords, Validation};

fn reversed(c: Contour) -> Contour {
    let polygon = contour(&c).unwrap();
    let mut ring = polygon.exterior().clone();
    ring.0.reverse();
    Contour {
        segments: ring
            .lines()
            .map(|l| Segment::Line {
                from: p(l.start.x, l.start.y),
                to: p(l.end.x, l.end.y),
            })
            .collect(),
    }
}

#[test]
fn opposite_holes_cut_their_union_including_past_the_edge() {
    let geometry = Geometry::for_format(false, false);
    for (a, b, expected) in [
        (square(2.0, 2.0, 6.0, 6.0), square(4.0, 2.0, 8.0, 6.0), 76.0),
        (
            square(-2.0, 2.0, 2.0, 6.0),
            square(0.0, 2.0, 4.0, 6.0),
            84.0,
        ),
    ] {
        for holes in [vec![a.clone(), reversed(b.clone())], vec![reversed(a), b]] {
            let mut budget = MAX_HOLE_VERTICES;
            let result = MultiPolygon::new(region(
                &geometry,
                &square(0.0, 0.0, 10.0, 10.0),
                &holes,
                &mut budget,
                &mut HoleCounts::default(),
            ));
            assert!((result.unsigned_area() - expected).abs() < 1e-6);
            assert!(result.is_valid());
        }
    }
}

fn self_touching() -> Polygon {
    // A 4 x 4 frame, with a 2 x 2 counter reached along a doubled bridge.
    Polygon::new(
        LineString::from(vec![
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 0.0),
            (1.0, 1.0),
            (1.0, 3.0),
            (3.0, 3.0),
            (3.0, 1.0),
            (1.0, 1.0),
            (0.0, 0.0),
        ]),
        vec![],
    )
}

#[test]
fn a_self_touching_outline_keeps_its_counter_when_joined() {
    let p = self_touching();
    let other = contour(&square(2.0, 1.0, 5.0, 3.0)).unwrap();
    let expected = p.union(&MultiPolygon::new(vec![])).union(&other);
    let result = spatial::union(&MultiPolygon::new(vec![p, other]));
    assert!((expected.unsigned_area() - 16.0).abs() < 1e-6);
    assert!((result.unsigned_area() - 16.0).abs() < 1e-6);
    assert!(result.is_valid());
}

#[test]
fn letters_fill_overlapping_counters_and_knockouts_cut_the_same_ink() {
    let shell = contour(&square(0.0, 0.0, 4.0, 4.0)).unwrap();
    let mut counter = contour(&square(1.0, 1.0, 3.0, 3.0))
        .unwrap()
        .exterior()
        .clone();
    counter.0.reverse();
    let letter = Polygon::new(shell.exterior().clone(), vec![counter]);
    let mut next = contour(&square(2.0, 1.0, 5.0, 3.0))
        .unwrap()
        .exterior()
        .clone();
    next.0.reverse();
    let ink = vec![letter, Polygon::new(next, vec![])];
    let pile = Pile {
        outlined: ink.clone(),
        ..Pile::default()
    };
    assert!((pile.outlined_union().unsigned_area() - 16.0).abs() < 1e-6);
    let mut t = text_on(3, "", 1.0, p(0.0, 0.0));
    t.knockout_frame = Some(square(-1.0, -1.0, 6.0, 5.0));
    assert!((MultiPolygon::new(knockout(&t, ink.clone())).unsigned_area() - 26.0).abs() < 1e-6);
    t.knockout_frame = None;
    t.knockout_margin = Some(1.0);
    assert!((MultiPolygon::new(knockout(&t, ink)).unsigned_area() - 26.0).abs() < 1e-6);
}

#[test]
fn joined_small_outlines_keep_area_on_both_sides_of_the_spatial_threshold() {
    for count in [3, 5000] {
        let shapes: Vec<_> = (0..count)
            .map(|i| {
                let x = f64::from(i) * 2.0;
                let mut p = contour(&square(x, 0.0, x + 1.0, 1.0)).unwrap();
                if i % 2 == 0 {
                    p.exterior_mut(|r| r.0.reverse());
                }
                p
            })
            .chain([self_touching().map_coords(|c| Coord {
                x: c.x,
                y: c.y + 10.0,
            })])
            .collect();
        let start = std::time::Instant::now();
        let result = spatial::union(&MultiPolygon::new(shapes));
        eprintln!(
            "joined {count} small outlines and one self-touching outline in {:?}",
            start.elapsed()
        );
        assert!((result.unsigned_area() - (f64::from(count) + 12.0)).abs() < 1e-5);
        assert!(result.is_valid());
    }
}

#[test]
fn ordinary_outlines_keep_the_previous_coordinates_and_order() {
    let shapes = vec![
        contour(&square(0.0, 0.0, 4.0, 4.0)).unwrap(),
        contour(&square(2.0, 1.0, 5.0, 3.0)).unwrap(),
    ];
    assert_eq!(joined::union(&shapes), geo::unary_union(&shapes));
    let many = MultiPolygon::new(
        (0..5000)
            .map(|i| {
                let x = f64::from(i) * 2.0;
                contour(&square(x, 0.0, x + 1.0, 1.0)).unwrap()
            })
            .collect(),
    );
    // The spatial path used to return each isolated, valid polygon untouched.
    assert_eq!(spatial::union(&many), many);
}

#[test]
fn long_self_touching_outlines_also_resolve_their_counters() {
    let shape = self_touching();
    let points: Vec<_> = shape
        .exterior()
        .lines()
        .flat_map(|l| {
            (0..40).map(move |i| {
                let t = f64::from(i) / 40.0;
                (
                    l.start.x + t * (l.end.x - l.start.x),
                    l.start.y + t * (l.end.y - l.start.y),
                )
            })
        })
        .collect();
    let shape = Polygon::new(LineString::from(points), vec![]);
    assert!(shape.exterior().0.len() > 256);
    let result = spatial::union(&MultiPolygon::new(vec![shape]));
    assert!((result.unsigned_area() - 12.0).abs() < 1e-6);
}

#[test]
fn dense_mixed_direction_outlines_use_the_bounded_global_fallback() {
    let square = contour(&square(0.0, 0.0, 1.0, 1.0)).unwrap();
    let mut shapes: Vec<_> = (0..5000)
        .map(|i| {
            let mut p = square.clone();
            if i % 2 == 0 {
                p.exterior_mut(|r| r.0.reverse());
            }
            p
        })
        .collect();
    shapes.push(self_touching());
    let shapes = MultiPolygon::new(shapes);
    assert!(spatial::components(&shapes, 0.0).is_none());
    let start = std::time::Instant::now();
    let result = spatial::union(&shapes);
    eprintln!("joined 5000 dense outlines in {:?}", start.elapsed());
    assert!((result.unsigned_area() - 12.0).abs() < 1e-6);
    assert!(result.is_valid());
}

#[test]
fn an_outline_that_overlaps_itself_keeps_the_overlap_and_its_hole() {
    // An 8 x 8 square that runs on around a 4 x 4 corner of its own, as strokes of a letter do.
    let twice = Polygon::new(
        LineString::from(vec![
            (0.0, 0.0),
            (8.0, 0.0),
            (8.0, 8.0),
            (0.0, 8.0),
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (0.0, 0.0),
        ]),
        vec![],
    );
    let hole = contour(&square(5.0, 5.0, 7.0, 7.0)).unwrap();
    for (holes, expected) in [
        (vec![], 64.0),
        (vec![hole.exterior().clone()], 60.0),
        (
            vec![contour(&reversed(square(5.0, 5.0, 7.0, 7.0)))
                .unwrap()
                .exterior()
                .clone()],
            60.0,
        ),
    ] {
        let p = Polygon::new(twice.exterior().clone(), holes);
        let result = joined::union(&[p]);
        assert!((result.unsigned_area() - expected).abs() < 1e-6);
        assert!(result.is_valid());
    }
}

/// The strips of a drawing made of one-pixel rows: a disk with a slot, 120 rows high.
fn strips() -> Vec<Polygon> {
    let mut out = Vec::new();
    for row in 0..120 {
        let y = 80.137 + f64::from(row) * 0.0254;
        let half = (60.0f64.powi(2) - (f64::from(row) - 59.5).powi(2))
            .sqrt()
            .floor()
            * 0.0254;
        for (from, to) in [
            (52.411 - half, 52.411 - 0.254),
            (52.411 + 0.254, 52.411 + half),
        ] {
            if to - from > 0.01 {
                out.push(contour(&square(from, y, to, y + 0.0254)).unwrap());
            }
        }
        if row % 40 == 20 {
            out.push(contour(&square(52.157, y, 52.665, y + 0.0254)).unwrap());
        }
    }
    out
}

#[test]
fn one_outline_that_crosses_itself_does_not_change_the_strips_beside_it() {
    let strips = strips();
    let alone = geo::unary_union(&strips);
    let drawn: f64 = strips.iter().map(Area::unsigned_area).sum();
    assert!((alone.unsigned_area() - drawn).abs() < 1e-3);
    let mut all = strips.clone();
    all.push(self_touching());
    let joined = joined::union(&all);
    assert!((joined.unsigned_area() - drawn - 12.0).abs() < 1e-3);
    // The strips still meet: no gaps between them.
    assert_eq!(joined.0.len(), alone.0.len() + 1);
}

#[test]
fn outlines_that_agree_keep_their_direction_and_corners() {
    let strips: Vec<_> = strips()
        .iter()
        .map(|p| geo::orient::Orient::orient(p, geo::orient::Direction::Reversed))
        .collect();
    assert_eq!(joined::union(&strips), geo::unary_union(&strips));
}
