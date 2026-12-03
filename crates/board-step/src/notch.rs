//! Exact planar subtraction for edge openings. All retained walls remain lines or circles.
use super::*;

const MAX_NOTCH_EDGES: usize = 4096;

fn at(e: &Edge2, t: f64) -> Point {
    match e.kind {
        Kind2::Line => Point {
            x: e.start.x + t * (e.end.x - e.start.x),
            y: e.start.y + t * (e.end.y - e.start.y),
        },
        Kind2::Arc {
            center,
            radius,
            ccw,
        } => {
            let a = (e.start.y - center.y).atan2(e.start.x - center.x);
            on_circle(
                center,
                radius,
                a + if ccw { t * sweep(e) } else { -t * sweep(e) },
            )
        }
    }
}

fn parameter(e: &Edge2, p: Point) -> Option<f64> {
    if distance(p, e.start) < TOLERANCE {
        return Some(0.0);
    }
    if distance(p, e.end) < TOLERANCE {
        return Some(1.0);
    }
    let t = match e.kind {
        Kind2::Line => {
            let dx = e.end.x - e.start.x;
            let dy = e.end.y - e.start.y;
            ((p.x - e.start.x) * dx + (p.y - e.start.y) * dy) / (dx * dx + dy * dy)
        }
        Kind2::Arc { center, ccw, .. } => {
            let a = (e.start.y - center.y).atan2(e.start.x - center.x);
            let b = (p.y - center.y).atan2(p.x - center.x);
            (if ccw { b - a } else { a - b }).rem_euclid(2.0 * PI) / sweep(e)
        }
    };
    (t.is_finite() && (0.0..=1.0).contains(&t) && distance(at(e, t), p) < TOLERANCE).then_some(t)
}

fn intersections(a: &Edge2, b: &Edge2) -> Vec<Point> {
    let mut out = vec![a.start, a.end, b.start, b.end];
    match (a.kind, b.kind) {
        (Kind2::Line, Kind2::Line) => {
            let (dx, dy) = (a.end.x - a.start.x, a.end.y - a.start.y);
            let (ex, ey) = (b.end.x - b.start.x, b.end.y - b.start.y);
            let cross = dx * ey - dy * ex;
            if cross.abs() > 1e-12 {
                let t = ((b.start.x - a.start.x) * ey - (b.start.y - a.start.y) * ex) / cross;
                out.push(at(a, t));
            }
        }
        (Kind2::Arc { .. }, Kind2::Line) => return intersections(b, a),
        (Kind2::Line, Kind2::Arc { center, radius, .. }) => {
            let (dx, dy) = (a.end.x - a.start.x, a.end.y - a.start.y);
            let (x, y) = (a.start.x - center.x, a.start.y - center.y);
            let aa = dx * dx + dy * dy;
            let bb = 2.0 * (x * dx + y * dy);
            let cc = x * x + y * y - radius * radius;
            let disc = bb * bb - 4.0 * aa * cc;
            if disc >= 0.0 {
                for t in [
                    (-bb - disc.sqrt()) / (2.0 * aa),
                    (-bb + disc.sqrt()) / (2.0 * aa),
                ] {
                    out.push(at(a, t));
                }
            }
        }
        (
            Kind2::Arc {
                center: c,
                radius: r,
                ..
            },
            Kind2::Arc {
                center: d,
                radius: s,
                ..
            },
        ) => {
            let dist = distance(c, d);
            if dist > 0.0 && dist <= r + s && dist >= (r - s).abs() {
                let along = (r * r - s * s + dist * dist) / (2.0 * dist);
                let h = (r * r - along * along).max(0.0).sqrt();
                let (ux, uy) = ((d.x - c.x) / dist, (d.y - c.y) / dist);
                for sign in [-1.0, 1.0] {
                    out.push(Point {
                        x: c.x + along * ux - sign * h * uy,
                        y: c.y + along * uy + sign * h * ux,
                    });
                }
            }
        }
    }
    out.retain(|p| parameter(a, *p).is_some() && parameter(b, *p).is_some());
    out
}

// Exact ray test: split arcs at their Y extrema, then each monotone piece crosses at most once.
fn contains(edges: &[Edge2], p: Point) -> bool {
    let mut count = 0usize;
    for e in edges {
        let mut ts = vec![0.0, 1.0];
        if let Kind2::Arc { center, radius, .. } = e.kind {
            for angle in [PI / 2.0, 3.0 * PI / 2.0] {
                if let Some(t) = parameter(e, on_circle(center, radius, angle)) {
                    ts.push(t);
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        for pair in ts.windows(2) {
            let [lo, hi] = pair else {
                continue;
            };
            let (a, b) = (at(e, *lo), at(e, *hi));
            if (a.y > p.y) == (b.y > p.y) {
                continue;
            }
            let x = match e.kind {
                Kind2::Line => a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y),
                Kind2::Arc { center, radius, .. } => {
                    let dx = (radius * radius - (p.y - center.y).powi(2)).max(0.0).sqrt();
                    if at(e, (lo + hi) / 2.0).x >= center.x {
                        center.x + dx
                    } else {
                        center.x - dx
                    }
                }
            };
            if x > p.x {
                count = count.saturating_add(1);
            }
        }
    }
    !count.is_multiple_of(2)
}

pub(super) fn internal(outer: &[Edge2], cut: &[Edge2]) -> bool {
    cut.iter().all(|e| {
        contains(outer, e.start)
            && contains(outer, at(e, 0.5))
            && outer.iter().all(|o| intersections(e, o).is_empty())
    })
}

pub(super) fn subtract(outer: &[Edge2], cut: &[Edge2]) -> Option<Vec<Edge2>> {
    if outer.len().saturating_add(cut.len()) > MAX_NOTCH_EDGES {
        return None;
    }
    let mut cut = cut.to_vec();
    if signed_area2(&polygon(&cut)) < 0.0 {
        reverse(&mut cut);
    }
    let mut pieces = Vec::new();
    for (source, other, invert) in [
        (outer, cut.as_slice(), false),
        (cut.as_slice(), outer, true),
    ] {
        for e in source {
            let mut ts = vec![0.0, 1.0];
            for o in other {
                for p in intersections(e, o) {
                    ts.push(parameter(e, p)?);
                }
            }
            ts.sort_by(f64::total_cmp);
            ts.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
            for pair in ts.windows(2) {
                let [lo, hi] = pair else {
                    return None;
                };
                let mid = at(e, (lo + hi) / 2.0);
                // Coincident walls survive only when material remains on their left.
                let probe = if other.iter().any(|o| distance_to_edge(o, mid) < TOLERANCE) {
                    let (a, b) = (at(e, (lo + hi) / 2.0 - 1e-5), at(e, (lo + hi) / 2.0 + 1e-5));
                    let len = distance(a, b);
                    let sign = if invert { -1.0 } else { 1.0 };
                    Point {
                        x: mid.x - sign * (b.y - a.y) / len * TOLERANCE * 4.0,
                        y: mid.y + sign * (b.x - a.x) / len * TOLERANCE * 4.0,
                    }
                } else {
                    mid
                };
                if contains(other, probe) == invert {
                    let mut piece = [Edge2 {
                        start: at(e, *lo),
                        end: at(e, *hi),
                        kind: e.kind,
                    }];
                    if invert {
                        reverse(&mut piece);
                    }
                    pieces.extend(piece);
                    if pieces.len() > MAX_NOTCH_EDGES {
                        return None;
                    }
                }
            }
        }
    }
    // Coincident edges may have contributed the same wall twice.
    let mut unique: Vec<Edge2> = Vec::new();
    for e in pieces {
        if !unique.iter().any(|o| {
            distance(o.start, e.start) < TOLERANCE
                && distance(o.end, e.end) < TOLERANCE
                && distance(at(o, 0.5), at(&e, 0.5)) < TOLERANCE
        }) {
            unique.push(e);
        }
    }
    let mut ordered = vec![unique.first().copied()?];
    unique.remove(0);
    while !unique.is_empty() {
        let end = ordered.last()?.end;
        let mut next = unique
            .iter()
            .enumerate()
            .filter(|(_, e)| distance(e.start, end) < TOLERANCE);
        let (i, _) = next.next()?;
        if next.next().is_some() {
            return None;
        }
        ordered.push(unique.swap_remove(i));
    }
    (distance(ordered.first()?.start, ordered.last()?.end) < TOLERANCE
        && signed_area2(&polygon(&ordered)) > 0.0)
        .then_some(ordered)
}

/// Clip an annular band to one straight board edge, retaining exact cylinders.
pub(super) fn lining(clip: &[Edge2], at: Point, radius: f64, wall: f64) -> Option<Vec<Edge2>> {
    if !wall.is_finite() || wall <= TOLERANCE || radius - wall <= TOLERANCE {
        return None;
    }
    let outer = subtract(clip, &circle_edges(at, radius))?;
    let inner = subtract(clip, &circle_edges(at, radius - wall))?;
    let arc = |edges: Vec<Edge2>, r: f64| {
        let mut arcs: Vec<_> = edges
            .into_iter()
            .filter(|e| {
                matches!(e.kind, Kind2::Arc { center, radius, ccw: false }
                    if center == at && radius == r)
            })
            .collect();
        // Subtraction can split the exposed wall at the circle's original vertices.
        // We join one connected chain, including when it wraps around the outline.
        let start = arcs.iter().position(|e| {
            !arcs
                .iter()
                .any(|previous| distance(previous.end, e.start) < TOLERANCE)
        })?;
        arcs.rotate_left(start);
        for pair in arcs.windows(2) {
            let [a, b] = pair else { return None };
            if distance(a.end, b.start) >= TOLERANCE {
                return None;
            }
        }
        Some(Edge2 {
            end: arcs.last()?.end,
            ..*arcs.first()?
        })
    };
    let mut outside = arc(outer, radius)?;
    let inside = arc(inner, radius - wall)?;
    // Both intersections must lie on the same straight segment. Corner crossings
    // need a different closing contour and remain explicitly reported.
    clip.iter().find(|e| {
        matches!(e.kind, Kind2::Line)
            && [outside.start, outside.end, inside.start, inside.end]
                .iter()
                .all(|p| distance_to_edge(e, *p) < TOLERANCE)
    })?;
    reverse(std::slice::from_mut(&mut outside));
    Some(vec![
        outside,
        Edge2 {
            start: outside.end,
            end: inside.start,
            kind: Kind2::Line,
        },
        inside,
        Edge2 {
            start: inside.end,
            end: outside.start,
            kind: Kind2::Line,
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Vec<Edge2> {
        let p = [
            Point { x, y },
            Point { x: x + w, y },
            Point { x: x + w, y: y + h },
            Point { x, y: y + h },
        ];
        p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(a, b)| Edge2 {
                start: *a,
                end: *b,
                kind: Kind2::Line,
            })
            .collect()
    }
    fn area(edges: &[Edge2]) -> f64 {
        edges
            .iter()
            .map(|e| {
                let chord = (e.start.x * e.end.y - e.end.x * e.start.y) / 2.0;
                if let Kind2::Arc { radius, ccw, .. } = e.kind {
                    let s = sweep(e);
                    chord + if ccw { 1.0 } else { -1.0 } * radius * radius * (s - s.sin()) / 2.0
                } else {
                    chord
                }
            })
            .sum()
    }
    #[test]
    fn rectangle_crossing_and_flush_edge() {
        let outer = rectangle(0.0, 0.0, 10.0, 10.0);
        for cut in [rectangle(8.0, 3.0, 4.0, 4.0), rectangle(8.0, 3.0, 2.0, 4.0)] {
            let result = subtract(&outer, &cut).unwrap();
            assert!((area(&result) - 92.0).abs() < 1e-9);
        }
    }
    #[test]
    fn circles_and_slots_keep_exact_arcs_on_curved_outlines() {
        let outer = circle_edges(Point { x: 0.0, y: 0.0 }, 5.0);
        let cut = circle_edges(Point { x: 5.0, y: 0.0 }, 5.0);
        let result = subtract(&outer, &cut).unwrap();
        // Equal-circle lens: 2 r² acos(1/2) - r² sqrt(3)/2.
        let expected = 25.0 * PI - (50.0 * PI / 3.0 - 25.0 * 3.0_f64.sqrt() / 2.0);
        assert!((area(&result) - expected).abs() < 1e-9);
        assert!(result.iter().all(|e| matches!(e.kind, Kind2::Arc { .. })));
        let slot = contour_edges(
            &Hole::Slot {
                width: 2.0,
                length: 6.0,
                rotation_deg: 35.0,
            }
            .outline(Point { x: 4.0, y: 0.0 }, 0.0),
        )
        .unwrap();
        assert!(subtract(&outer, &slot).is_some());
        let rect = rectangle(3.0, -1.0, 4.0, 2.0);
        assert!(subtract(&outer, &rect).is_some());
    }
    #[test]
    fn multiport_area_derivation() {
        let p = [
            (-3.805, 12.7),
            (3.805, 12.7),
            (3.805, 3.805),
            (12.7, 3.805),
            (12.7, -3.805),
            (3.805, -3.805),
            (3.805, -12.7),
            (-3.805, -12.7),
            (-3.805, -3.805),
            (-12.7, -3.805),
            (-12.7, 3.805),
            (-3.805, 3.805),
        ];
        let mut outer: Vec<_> = p
            .iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(&(x, y), &(u, v))| Edge2 {
                start: Point { x, y },
                end: Point { x: u, y: v },
                kind: Kind2::Line,
            })
            .collect();
        reverse(&mut outer);
        let r = 1.524_f64;
        let a = 0.095_f64; // Hole center 3.9 minus concave corner 3.805.
        let outside =
            2.0 * (PI * r * r / 4.0 + a * (r * r - a * a).sqrt() + r * r * (a / r).asin() + a * a);
        assert!((outside - 4.24508857591084).abs() < 1e-8);
        assert!((area(&outer) - 328.6759).abs() < 1e-8);
        assert!((area(&outer) + outside - 332.920_988_575_910_8).abs() < 1e-8);
        for n in [-3.9, 3.9] {
            outer = subtract(&outer, &circle_edges(Point { x: n, y: n }, r)).unwrap();
        }
        let expected = 328.6759 - 2.0 * PI * r * r + outside;
        assert!((area(&outer) - expected).abs() < 1e-8);
        assert!((expected - 318.3278131779029).abs() < 1e-8);
        assert_eq!(
            outer
                .iter()
                .filter(|e| matches!(e.kind, Kind2::Arc { ccw: false, .. }))
                .count(),
            4
        );
    }

    #[test]
    fn polygon_multiple_crossings_and_split_rejection() {
        let outer = rectangle(0.0, 0.0, 10.0, 10.0);
        let cut = rectangle(8.0, 3.0, 4.0, 4.0);
        let once = subtract(&outer, &cut).unwrap();
        let twice = subtract(&once, &circle_edges(Point { x: 0.0, y: 5.0 }, 1.0)).unwrap();
        assert!((area(&twice) - (92.0 - PI / 2.0)).abs() < 1e-9);
        assert!(subtract(&outer, &rectangle(4.0, -1.0, 2.0, 12.0)).is_none());
        assert_eq!(
            subtract(&outer, &rectangle(11.0, 0.0, 2.0, 2.0)).unwrap(),
            outer
        );
    }
}

#[cfg(test)]
mod castellation_tests {
    use super::*;

    fn area(edges: &[Edge2]) -> f64 {
        edges
            .iter()
            .map(|e| {
                let chord = e.start.x * e.end.y - e.end.x * e.start.y;
                match e.kind {
                    Kind2::Line => chord / 2.0,
                    Kind2::Arc { radius, ccw, .. } => {
                        let angle = sweep(e) * if ccw { 1.0 } else { -1.0 };
                        (chord + radius * radius * (angle - angle.sin())) / 2.0
                    }
                }
            })
            .sum()
    }

    #[test]
    fn half_holes_have_exact_substrate_and_plating_areas() {
        let outer = contour_edges(&crate::tests::rect(0.0, 0.0, 50.0, 30.0)).unwrap();
        let mut notched = outer.clone();
        for x in [10.0, 15.0, 20.0, 25.0] {
            let at = Point { x, y: 0.0 };
            notched = subtract(&notched, &circle_edges(at, 0.5)).unwrap();
            let lining = lining(&outer, at, 0.5, 0.025).unwrap();
            // Half an annulus: pi*(R^2-r^2)/2.
            assert!(
                (area(&lining) - PI * (0.5_f64.powi(2) - 0.475_f64.powi(2)) / 2.0).abs() < 1e-10
            );
        }
        // Four semicircular notches, each pi*0.5^2/2.
        assert!((area(&notched) - (1500.0 - PI / 2.0)).abs() < 1e-9);
    }

    #[test]
    fn split_circle_arcs_join_on_every_straight_board_edge() {
        let outer = contour_edges(&crate::tests::rect(0.0, 0.0, 50.0, 30.0)).unwrap();
        for depth in [-0.2, 0.0, 0.2] {
            // The same circular segment, rotated onto each side of the rectangle.
            let cap = |r: f64| r * r * (depth / r).acos() - depth * (r * r - depth * depth).sqrt();
            let expected = PI * (0.5_f64.powi(2) - 0.475_f64.powi(2)) - cap(0.5) + cap(0.475);
            for at in [
                Point { x: 10.0, y: depth },
                Point {
                    x: 10.0,
                    y: 30.0 - depth,
                },
                Point { x: depth, y: 15.0 },
                Point {
                    x: 50.0 - depth,
                    y: 15.0,
                },
            ] {
                let edges = lining(&outer, at, 0.5, 0.025).unwrap();
                assert_eq!(edges.len(), 4);
                assert!((area(&edges) - expected).abs() < 1e-10, "{at:?}");
                for (a, b) in edges.iter().zip(edges.iter().cycle().skip(1)) {
                    assert!(distance(a.end, b.start) < TOLERANCE);
                }
            }
        }
    }

    #[test]
    fn offset_crossings_clip_both_arcs_at_the_edge() {
        let outer = contour_edges(&crate::tests::rect(0.0, 0.0, 50.0, 30.0)).unwrap();
        for y in [-0.2, 0.2] {
            let edges = lining(&outer, Point { x: 10.0, y }, 0.5, 0.025).unwrap();
            let segment = |r: f64| r * r * (y / r).acos() - y * (r * r - y * y).sqrt();
            // Area above y=0 is disk area less the circular cap below it.
            let expected =
                PI * (0.5_f64.powi(2) - 0.475_f64.powi(2)) - segment(0.5) + segment(0.475);
            assert!((area(&edges) - expected).abs() < 1e-10);
            assert!(edges.iter().all(|e| e.start.y >= -TOLERANCE));
        }
        assert!(lining(&outer, Point { x: 0.1, y: 0.1 }, 0.5, 0.025).is_none());
        assert!(lining(&outer, Point { x: 10.0, y: 0.0 }, 0.02, 0.025).is_none());
    }
}
