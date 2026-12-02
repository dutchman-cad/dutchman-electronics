//! Exact circular edge cutouts on polygon outlines, retaining the circular wall.
use super::*;

pub(super) fn circular_notch(outer: &[Edge2], cut: &[Edge2]) -> Option<Vec<Edge2>> {
    if outer.len() > 4096 {
        return None;
    }
    let Kind2::Arc { center, radius, .. } = cut.first()?.kind else {
        return None;
    };
    if cut.iter().any(|e| !matches!(e.kind, Kind2::Arc { center: c, radius: r, .. } if c == center && r == radius))
        { return None; }
    let poly = polygon(outer);
    let mut pieces = Vec::new();
    let mut crossings = Vec::new();
    for edge in outer {
        if let Kind2::Arc {
            center: other,
            radius: r,
            ..
        } = edge.kind
        {
            if distance(center, other) <= radius + r + TOLERANCE {
                return None;
            }
            pieces.push(*edge);
            continue;
        }
        let dx = edge.end.x - edge.start.x;
        let dy = edge.end.y - edge.start.y;
        let x = edge.start.x - center.x;
        let y = edge.start.y - center.y;
        let a = dx * dx + dy * dy;
        if a < TOLERANCE * TOLERANCE {
            return None;
        }
        let b = 2.0 * (x * dx + y * dy);
        let c = x * x + y * y - radius * radius;
        let discriminant = b * b - 4.0 * a * c;
        let mut params = vec![0.0, 1.0];
        if discriminant > TOLERANCE * TOLERANCE {
            for t in [
                (-b - discriminant.sqrt()) / (2.0 * a),
                (-b + discriminant.sqrt()) / (2.0 * a),
            ] {
                if t > TOLERANCE && t < 1.0 - TOLERANCE {
                    params.push(t);
                    crossings.push(Point {
                        x: edge.start.x + t * dx,
                        y: edge.start.y + t * dy,
                    });
                }
            }
        }
        params.sort_by(f64::total_cmp);
        for pair in params.windows(2) {
            let [lo, hi] = pair else {
                return None;
            };
            let mid = (lo + hi) / 2.0;
            if (x + mid * dx).hypot(y + mid * dy) > radius {
                pieces.push(Edge2 {
                    start: Point {
                        x: edge.start.x + lo * dx,
                        y: edge.start.y + lo * dy,
                    },
                    end: Point {
                        x: edge.start.x + hi * dx,
                        y: edge.start.y + hi * dy,
                    },
                    kind: Kind2::Line,
                });
            }
        }
    }
    let [a, b] = crossings.as_slice() else {
        return None;
    };
    let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x);
    let start = angle(*a);
    let sweep = (start - angle(*b)).rem_euclid(2.0 * PI);
    let mid = start - sweep / 2.0;
    let (a, b) = if inside(
        &poly,
        Point {
            x: center.x + radius * mid.cos(),
            y: center.y + radius * mid.sin(),
        },
    ) {
        (*a, *b)
    } else {
        (*b, *a)
    };
    pieces.push(Edge2 {
        start: a,
        end: b,
        kind: Kind2::Arc {
            center,
            radius,
            ccw: false,
        },
    });
    let mut ordered = vec![pieces.pop()?];
    while !pieces.is_empty() {
        let end = ordered.last()?.end;
        let next = pieces
            .iter()
            .position(|e| distance(e.start, end) < TOLERANCE)?;
        ordered.push(pieces.swap_remove(next));
    }
    (distance(ordered.first()?.start, ordered.last()?.end) < TOLERANCE).then_some(ordered)
}

/// Clip an annular band to one straight board edge, retaining exact cylinders.
pub(super) fn lining(clip: &[Edge2], at: Point, radius: f64, wall: f64) -> Option<Vec<Edge2>> {
    if !wall.is_finite() || wall <= TOLERANCE || radius - wall <= TOLERANCE {
        return None;
    }
    let outer = circular_notch(clip, &circle_edges(at, radius))?;
    let inner = circular_notch(clip, &circle_edges(at, radius - wall))?;
    let arc = |edges: Vec<Edge2>, r: f64| {
        edges.into_iter().find(
            |e| matches!(e.kind, Kind2::Arc { center, radius, .. } if center == at && radius == r),
        )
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
    #[test]
    fn circle_across_corner_becomes_an_exact_notch() {
        let points = [
            Point { x: 0.0, y: 0.0 },
            Point { x: 4.0, y: 0.0 },
            Point { x: 4.0, y: 4.0 },
            Point { x: 0.0, y: 4.0 },
        ];
        let outer: Vec<_> = points
            .iter()
            .enumerate()
            .map(|(i, p)| Edge2 {
                start: *p,
                end: points[(i + 1) % 4],
                kind: Kind2::Line,
            })
            .collect();
        let result = circular_notch(&outer, &circle_edges(Point { x: 3.9, y: 3.9 }, 1.0)).unwrap();
        assert_eq!(
            result
                .iter()
                .filter(|e| matches!(e.kind, Kind2::Arc { ccw: false, .. }))
                .count(),
            1
        );
        assert!(signed_area2(&polygon(&result)) < signed_area2(&points));
        let twice = circular_notch(&result, &circle_edges(Point { x: 0.1, y: 0.1 }, 1.0)).unwrap();
        assert_eq!(
            twice
                .iter()
                .filter(|e| matches!(e.kind, Kind2::Arc { ccw: false, .. }))
                .count(),
            2
        );
        assert!(circular_notch(&outer, &circle_edges(Point { x: 10.0, y: 10.0 }, 1.0)).is_none());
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
            notched = circular_notch(&notched, &circle_edges(at, 0.5)).unwrap();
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
