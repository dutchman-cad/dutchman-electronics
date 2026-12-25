#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use super::{without, LONGEST};
use dutchman_board_model::{Curve, CurveUse, Point};

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn line(a: Point, b: Point) -> CurveUse {
    CurveUse::new(Curve::Line { start: a, end: b })
}

fn arc(x: f64, y: f64, radius: f64, start_angle: f64, sweep: f64) -> CurveUse {
    CurveUse::new(Curve::Arc {
        center: p(x, y),
        radius,
        start_angle,
        sweep,
    })
}

fn closed(points: &[Point]) -> Vec<CurveUse> {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(&a, &b)| line(a, b)).collect()
}

/// A board of 40 by 30 mm with a corner of 3 mm at the lower right, drawn as 542 short lines.
/// Its curves are the lower edge, those lines, then the right, upper, and left edge.
fn fine_corner() -> Vec<CurveUse> {
    let count = 542;
    let mut points = vec![p(0.0, 0.0)];
    points.extend((0..=count).map(|i| {
        let turn = std::f64::consts::FRAC_PI_2 * f64::from(i) / f64::from(count);
        p(37.0 + 3.0 * turn.sin(), 3.0 - 3.0 * turn.cos())
    }));
    points.extend([p(40.0, 30.0), p(0.0, 30.0)]);
    closed(&points)
}

fn points(contour: &[CurveUse], segments: usize) -> Vec<Point> {
    contour.iter().flat_map(|u| u.sample(segments)).collect()
}

fn distance(q: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((q.x - a.x) * dx + (q.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    q.distance(p(a.x + t * dx, a.y + t * dy))
}

/// No point of one contour is more than [`LONGEST`] from the other one.
fn stays(was: &[CurveUse], is: &[CurveUse]) {
    for (from, to) in [(was, is), (is, was)] {
        let ring = points(to, 64);
        for u in from {
            // Points along each curve, lines too.
            let ends = u.sample(16);
            let along = ends.windows(2).flat_map(|w| {
                (0..=20).map(move |k| {
                    let t = f64::from(k) / 20.0;
                    p(
                        w[0].x + (w[1].x - w[0].x) * t,
                        w[0].y + (w[1].y - w[0].y) * t,
                    )
                })
            });
            for q in along {
                let next = ring.iter().cycle().skip(1);
                let near = ring
                    .iter()
                    .zip(next)
                    .any(|(&a, &b)| distance(q, a, b) <= LONGEST + 1e-9);
                assert!(near, "({}, {}) moved too far", q.x, q.y);
            }
        }
    }
}

fn turned(contour: &[CurveUse], by: usize) -> Vec<CurveUse> {
    let mut out = contour.to_vec();
    out.rotate_left(by);
    out
}

#[test]
fn a_corner_of_short_lines_stays_wherever_the_contour_starts() {
    let corner = fine_corner();
    for by in [0, 1, 2, 100, 271, 542, 543, 545] {
        for any in [false, true] {
            let start = turned(&corner, by);
            // A row of short lines is no slip, and nothing of it can take over an end.
            if let Some(out) = without(&start, any) {
                assert!(any, "{by}: {} curves left", out.len());
                stays(&start, &out);
            }
        }
    }
}

/// The same corner with a step of 0.004 mm that goes out and back in the middle of it.
#[test]
fn only_the_step_that_goes_out_and_back_leaves_a_corner_of_short_lines() {
    let corner = fine_corner();
    let (at, _) = corner[200].endpoints().unwrap();
    let out = p(at.x - 0.003, at.y + 0.003);
    let mut with = corner.clone();
    with.splice(200..200, [line(at, out), line(out, at)]);
    // Also with the contour starting inside the step, and right after it.
    for by in [0, 1, 199, 201, 202, 400] {
        assert_eq!(
            without(&turned(&with, by), false).map(|c| c.len()),
            Some(corner.len()),
            "{by}"
        );
        let found = without(&turned(&with, by), false).unwrap();
        assert!(found.iter().all(|u| corner.contains(u)), "{by}");
        stays(&with, &found);
    }
}

#[test]
fn a_step_beside_a_long_edge_takes_nothing_else_of_a_corner_of_short_lines() {
    let mut with = fine_corner();
    let right = with.len() - 3;
    let (from, to) = with[right].endpoints().unwrap();
    // The right edge runs 0.004 mm too far and a short line comes back.
    let over = p(to.x, to.y + 0.004);
    with[right] = line(from, over);
    with.insert(right + 1, line(over, to));
    for by in [0, right, right + 1, right + 2] {
        let start = turned(&with, by);
        let found = without(&start, false).unwrap();
        assert_eq!(found.len(), start.len() - 1, "{by}");
        stays(&start, &found);
    }
}

/// Steps of 0.009 mm that each go back would together move the end of the long edge by 0.045 mm.
#[test]
fn a_row_of_steps_back_moves_an_end_no_more_than_one_step() {
    let mut with = vec![line(p(0.0, 0.0), p(10.045, 0.0))];
    for i in 0..5 {
        let x = 10.045 - 0.009 * f64::from(i);
        let to = if i == 4 { 10.0 } else { x - 0.009 };
        with.push(line(p(x, 0.0), p(to, 0.0)));
    }
    with.push(line(p(10.0, 0.0), p(10.0, 5.0)));
    with.push(line(p(10.0, 5.0), p(0.0, 5.0)));
    with.push(line(p(0.0, 5.0), p(0.0, 0.0)));
    for any in [false, true] {
        for by in 0..with.len() {
            let start = turned(&with, by);
            if let Some(found) = without(&start, any) {
                assert!(found.len() >= start.len() - 2, "{found:?}");
                stays(&start, &found);
            }
        }
    }
}

/// A slot of 1 mm that goes out and back in steps is part of what was drawn.
#[test]
fn a_long_spike_of_short_steps_is_not_eaten() {
    let mut points = vec![p(0.0, 0.0), p(5.0, 0.0)];
    let up = (1..=125).map(|i| p(5.0, -0.008 * f64::from(i)));
    points.extend(up.clone());
    points.extend(up.rev().skip(1));
    points.extend([p(5.0, 0.0), p(10.0, 0.0), p(10.0, 5.0), p(0.0, 5.0)]);
    let with = closed(&points);
    for any in [false, true] {
        let found = without(&with, any).unwrap_or_else(|| with.clone());
        assert!(found.len() + 4 >= with.len(), "{} curves left", found.len());
        stays(&with, &found);
    }
}

/// A hole that is a circle of short lines and nothing else.
#[test]
fn a_contour_of_short_lines_only_keeps_them() {
    let ring: Vec<Point> = (0..200)
        .map(|i| {
            let turn = std::f64::consts::TAU * f64::from(i) / 200.0;
            p(0.25 * turn.cos(), 0.25 * turn.sin())
        })
        .collect();
    let hole = closed(&ring);
    assert_eq!(without(&hole, false), None);
    let mut with = hole.clone();
    let out = p(ring[50].x, ring[50].y + 0.005);
    with.splice(50..50, [line(ring[50], out), line(out, ring[50])]);
    for by in [0, 49, 51, 120] {
        let found = without(&turned(&with, by), false).unwrap();
        assert_eq!(found.len(), hole.len());
        assert!(found.iter().all(|u| hole.contains(u)));
    }
}

/// A rectangle with rounded corners, each corner followed by a line of 0.005 mm, and one step
/// that goes back under an arc's end.
#[test]
fn arcs_beside_short_lines_stay() {
    let with = vec![
        line(p(2.0, 0.0), p(8.0, 0.0)),
        arc(8.0, 2.0, 2.0, 270.0, 90.0),
        line(p(10.0, 2.0), p(10.0, 2.005)),
        line(p(10.0, 2.005), p(10.0, 6.0)),
        arc(8.0, 6.0, 2.0, 0.0, 90.0),
        line(p(8.0, 8.0), p(8.004, 8.0)),
        line(p(8.004, 8.0), p(2.0, 8.0)),
        arc(2.0, 6.0, 2.0, 90.0, 90.0),
        line(p(0.0, 6.0), p(0.0, 2.0)),
        arc(2.0, 2.0, 2.0, 180.0, 90.0),
    ];
    for by in 0..with.len() {
        let start = turned(&with, by);
        let found = without(&start, false).unwrap();
        // The step along the upper edge turns back; the other short line does not.
        assert_eq!(found.len(), start.len() - 1, "{by}");
        assert_eq!(
            found
                .iter()
                .filter(|u| matches!(u.curve, Curve::Arc { .. }))
                .count(),
            4
        );
        stays(&start, &found);
    }
}
