//! Exact unions of convex drill outlines. We split only at analytic intersections.
use super::*;

fn cross(a: Point, b: Point) -> f64 {
    a.x * b.y - a.y * b.x
}
fn sub(a: Point, b: Point) -> Point {
    Point {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}
fn at(e: Edge2, t: f64) -> Point {
    match e.kind {
        Kind2::Line => Point {
            x: e.start.x + t * (e.end.x - e.start.x),
            y: e.start.y + t * (e.end.y - e.start.y),
        },
        Kind2::Arc {
            center,
            radius,
            ccw,
        } => on_circle(
            center,
            radius,
            (e.start.y - center.y).atan2(e.start.x - center.x)
                + t * sweep(&e) * if ccw { 1.0 } else { -1.0 },
        ),
    }
}
fn parameter(e: Edge2, p: Point) -> Option<f64> {
    let t = match e.kind {
        Kind2::Line => {
            let d = sub(e.end, e.start);
            let q = sub(p, e.start);
            (q.x * d.x + q.y * d.y) / (d.x * d.x + d.y * d.y)
        }
        Kind2::Arc { center, ccw, .. } => {
            if distance(e.start, p) < 1e-8 {
                return Some(0.0);
            }
            let a = (e.start.y - center.y).atan2(e.start.x - center.x);
            let b = (p.y - center.y).atan2(p.x - center.x);
            (if ccw { b - a } else { a - b }).rem_euclid(2.0 * PI) / sweep(&e)
        }
    };
    (-1e-8..=1.0 + 1e-8)
        .contains(&t)
        .then_some(t.clamp(0.0, 1.0))
}
fn intersections(a: Edge2, b: Edge2) -> Vec<Point> {
    let mut out = Vec::new();
    match (a.kind, b.kind) {
        (Kind2::Line, Kind2::Line) => {
            let d = sub(a.end, a.start);
            let e = sub(b.end, b.start);
            let det = cross(d, e);
            if det.abs() > 1e-12 {
                let t = cross(sub(b.start, a.start), e) / det;
                out.push(at(a, t));
            } else if cross(sub(b.start, a.start), d).abs() < 1e-9 {
                out.extend(
                    [a.start, a.end, b.start, b.end]
                        .into_iter()
                        .filter(|p| cross(sub(*p, a.start), d).abs() < 1e-9),
                );
            }
        }
        (Kind2::Line, Kind2::Arc { center, radius, .. }) => {
            let d = sub(a.end, a.start);
            let q = sub(a.start, center);
            let aa = d.x * d.x + d.y * d.y;
            let bb = 2.0 * (q.x * d.x + q.y * d.y);
            let cc = q.x * q.x + q.y * q.y - radius * radius;
            let raw_disc = bb * bb - 4.0 * aa * cc;
            let scale = (bb * bb).abs().max((4.0 * aa * cc).abs()).max(1.0);
            let disc = if raw_disc.abs() < 1e-12 * scale {
                0.0
            } else {
                raw_disc
            };
            if disc >= -1e-10 {
                for t in [
                    (-bb - disc.max(0.0).sqrt()) / (2.0 * aa),
                    (-bb + disc.max(0.0).sqrt()) / (2.0 * aa),
                ] {
                    out.push(at(a, t));
                }
            }
        }
        (Kind2::Arc { .. }, Kind2::Line) => return intersections(b, a),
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
            let len = distance(c, d);
            if len < 1e-10 {
                if (r - s).abs() < 1e-9 {
                    out.extend([a.start, a.end, b.start, b.end]);
                }
            } else if len <= r + s + 1e-9 && len >= (r - s).abs() - 1e-9 {
                let x = (r * r - s * s + len * len) / (2.0 * len);
                let h2 = r * r - x * x;
                let h = if h2.abs() < 1e-12 * (r * r).max(1.0) {
                    0.0
                } else {
                    h2.max(0.0).sqrt()
                };
                let v = Point {
                    x: (d.x - c.x) / len,
                    y: (d.y - c.y) / len,
                };
                for sign in [-1.0, 1.0] {
                    out.push(Point {
                        x: c.x + x * v.x - sign * h * v.y,
                        y: c.y + x * v.y + sign * h * v.x,
                    });
                }
            }
        }
    }
    out.retain(|p| parameter(a, *p).is_some() && parameter(b, *p).is_some());
    out
}
fn includes(h: Drill, p: Point) -> bool {
    let q = sub(p, h.at);
    match h.shape {
        None | Some(Hole::Round { .. }) => q.x.hypot(q.y) < h.radius - 1e-9,
        Some(Hole::Square { side, rotation_deg }) => {
            let (s, c) = rotation_deg.to_radians().sin_cos();
            (q.x * c + q.y * s).abs() < side / 2.0 - 1e-9
                && (-q.x * s + q.y * c).abs() < side / 2.0 - 1e-9
        }
        Some(Hole::Slot {
            width,
            length,
            rotation_deg,
        }) => {
            let (s, c) = rotation_deg.to_radians().sin_cos();
            let x = q.x * c + q.y * s;
            let y = -q.x * s + q.y * c;
            (x.abs() - (length - width).max(0.0) / 2.0)
                .max(0.0)
                .hypot(y)
                < width / 2.0 - 1e-9
        }
    }
}
pub(super) fn meets(a: Drill, b: Drill) -> bool {
    if distance(a.at, b.at) > a.radius + b.radius + TOLERANCE {
        return false;
    }
    includes(a, b.at)
        || includes(b, a.at)
        || hole_edges(a).iter().any(|e| {
            hole_edges(b)
                .iter()
                .any(|f| !intersections(*e, *f).is_empty())
        })
}
/// Whether a contact removes a wall over a finite length, rather than at one point.
pub(super) fn overlaps(a: Drill, b: Drill) -> bool {
    if includes(a, b.at) || includes(b, a.at) {
        return true;
    }
    for (h, other) in [(a, b), (b, a)] {
        for edge in hole_edges(h) {
            let mut cuts = vec![0.0, 1.0];
            for e in hole_edges(other) {
                cuts.extend(
                    intersections(edge, e)
                        .into_iter()
                        .filter_map(|p| parameter(edge, p)),
                );
            }
            cuts.sort_by(f64::total_cmp);
            if cuts.windows(2).any(|pair| {
                let [lo, hi] = pair else { return false };
                hi - lo > 1e-9 && includes(other, at(edge, (lo + hi) / 2.0))
            }) {
                return true;
            }
        }
    }
    // A shared straight wall has no interior sample, but its union is a simple loop.
    outline(&[a, b]).is_some()
}
pub(super) fn boundaries(holes: &[Drill]) -> Option<Vec<Vec<Edge2>>> {
    if holes.len() > MAX_MERGED_HOLES {
        return None;
    }
    let walls: Vec<_> = holes.iter().copied().map(hole_edges).collect();
    let mut pieces = Vec::new();
    for (i, edges) in walls.iter().enumerate() {
        for &edge in edges {
            let mut cuts = vec![0.0, 1.0];
            for other in &walls {
                for &e in other {
                    cuts.extend(
                        intersections(edge, e)
                            .into_iter()
                            .filter_map(|p| parameter(edge, p)),
                    );
                }
            }
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
            for pair in cuts.windows(2) {
                let [lo, hi] = pair else { return None };
                if hi - lo < 1e-10 {
                    continue;
                }
                let mid = at(edge, (lo + hi) / 2.0);
                if holes
                    .iter()
                    .enumerate()
                    .any(|(j, h)| j != i && includes(*h, mid))
                {
                    continue;
                }
                let piece = Edge2 {
                    start: at(edge, *lo),
                    end: at(edge, *hi),
                    kind: edge.kind,
                };
                // Shared edges in opposite directions are interior; equal directions are duplicates.
                if let Some(k) = pieces.iter().position(|e: &Edge2| {
                    distance(e.start, piece.end) < 1e-8
                        && distance(e.end, piece.start) < 1e-8
                        && distance(at(*e, 0.5), mid) < 1e-8
                }) {
                    pieces.remove(k);
                    continue;
                }
                if !pieces.iter().any(|e: &Edge2| {
                    distance(e.start, piece.start) < 1e-8
                        && distance(e.end, piece.end) < 1e-8
                        && distance(at(*e, 0.5), mid) < 1e-8
                }) {
                    pieces.push(piece);
                }
                if pieces.len() > MAX_UNION_EDGES {
                    return None;
                }
            }
        }
    }
    let mut loops = Vec::new();
    while let Some(first) = pieces.pop() {
        let mut ordered = vec![first];
        while distance(ordered.last()?.end, first.start) >= 1e-8 {
            let end = ordered.last()?.end;
            let k = pieces.iter().position(|e| distance(e.start, end) < 1e-8)?;
            ordered.push(pieces.remove(k));
        }
        for (i, e) in ordered.iter().enumerate() {
            if ordered
                .iter()
                .skip(i.saturating_add(1))
                .any(|f| distance(e.start, f.start) < 1e-8)
            {
                return None;
            }
        }
        loops.push(ordered);
    }
    (!loops.is_empty()).then_some(loops)
}

pub(super) fn outline(holes: &[Drill]) -> Option<Vec<Edge2>> {
    let mut loops = boundaries(holes)?;
    if loops.len() == 1 {
        loops.pop()
    } else {
        None
    }
}

pub(super) fn contour(edges: &[Edge2]) -> Contour {
    Contour {
        segments: edges
            .iter()
            .map(|e| match e.kind {
                Kind2::Line => Segment::Line {
                    from: e.start,
                    to: e.end,
                },
                Kind2::Arc {
                    center,
                    radius,
                    ccw,
                } => Segment::Arc {
                    center,
                    radius,
                    start_deg: (e.start.y - center.y)
                        .atan2(e.start.x - center.x)
                        .to_degrees(),
                    end_deg: (e.end.y - center.y).atan2(e.end.x - center.x).to_degrees(),
                    clockwise: !ccw,
                },
            })
            .collect(),
    }
}

/// We inset straight walls with mitered convex corners and round concave corners.
/// Circular walls retain their centers and lose exactly the lining thickness.
pub(super) fn inset(edges: &[Edge2], wall: f64) -> Option<Vec<Edge2>> {
    let mut shifted = Vec::new();
    for &e in edges {
        let moved = match e.kind {
            Kind2::Line => {
                let d = sub(e.end, e.start);
                let len = d.x.hypot(d.y);
                let v = Point {
                    x: -wall * d.y / len,
                    y: wall * d.x / len,
                };
                Edge2 {
                    start: Point {
                        x: e.start.x + v.x,
                        y: e.start.y + v.y,
                    },
                    end: Point {
                        x: e.end.x + v.x,
                        y: e.end.y + v.y,
                    },
                    kind: e.kind,
                }
            }
            Kind2::Arc {
                center,
                radius,
                ccw,
            } => {
                let r = radius - if ccw { wall } else { -wall };
                if r <= TOLERANCE {
                    return None;
                }
                let move_point = |p: Point| Point {
                    x: center.x + (p.x - center.x) * r / radius,
                    y: center.y + (p.y - center.y) * r / radius,
                };
                Edge2 {
                    start: move_point(e.start),
                    end: move_point(e.end),
                    kind: Kind2::Arc {
                        center,
                        radius: r,
                        ccw,
                    },
                }
            }
        };
        shifted.push(moved);
    }
    for i in 0..shifted.len() {
        let j = (i + 1) % shifted.len();
        let a = *shifted.get(i)?;
        let b = *shifted.get(j)?;
        if matches!((a.kind, b.kind), (Kind2::Line, Kind2::Line)) {
            let d = sub(a.end, a.start);
            let e = sub(b.end, b.start);
            let det = cross(d, e);
            if det > 1e-10 {
                let t = cross(sub(b.start, a.start), e) / det;
                let p = at(a, t);
                shifted.get_mut(i)?.end = p;
                shifted.get_mut(j)?.start = p;
            }
        }
    }
    let mut out = Vec::new();
    for (i, &e) in shifted.iter().enumerate() {
        out.push(e);
        let next = shifted.get((i + 1) % shifted.len())?;
        if distance(e.end, next.start) > 1e-8 {
            out.push(Edge2 {
                start: e.end,
                end: next.start,
                kind: Kind2::Arc {
                    center: edges.get(i)?.end,
                    radius: wall,
                    ccw: false,
                },
            });
        }
    }
    if out.iter().any(|e| !finite(e.start) || !finite(e.end)) {
        return None;
    }
    // A collapsed offset can turn inside out without crossing itself (a square
    // inset beyond half its width). Every retained wall must still clear the drill.
    if out.iter().any(|e| {
        [e.start, at(*e, 0.5)].iter().any(|p| {
            edges
                .iter()
                .any(|original| distance_to_edge(original, *p) < wall - 1e-8)
        })
    }) {
        return None;
    }
    // An inward offset can cross itself at a neck narrower than twice the wall.
    // We refuse that lining rather than emit an intersecting shell.
    for (i, &a) in out.iter().enumerate() {
        for (j, &b) in out.iter().enumerate().skip(i.saturating_add(2)) {
            if i == 0 && j.saturating_add(1) == out.len() {
                continue;
            }
            if !intersections(a, b).is_empty() {
                return None;
            }
        }
    }
    let area = signed_area2(&polygon(&out));
    let original = signed_area2(&polygon(edges));
    ((original > 0.0 && area > TOLERANCE && area < original) || (original < 0.0 && area < original))
        .then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drill(x: f64, y: f64, shape: Hole) -> Drill {
        Drill {
            at: Point { x, y },
            radius: shape.bounding_diameter() / 2.0,
            shape: Some(shape),
            plated: true,
            span: None,
            unplaced: false,
        }
    }
    #[test]
    fn shared_square_edges_disappear_and_the_lining_closes() {
        let holes = [
            drill(
                0.0,
                0.0,
                Hole::Square {
                    side: 2.0,
                    rotation_deg: 0.0,
                },
            ),
            drill(
                2.0,
                0.0,
                Hole::Square {
                    side: 2.0,
                    rotation_deg: 0.0,
                },
            ),
        ];
        let edges = outline(&holes).unwrap();
        // Two 2 x 2 squares sharing one edge enclose 8 mm2. The inset is
        // 3.95 x 1.95, so the 1.6 mm high lining holds (8 - 7.7025)*1.6 mm3.
        assert!((super::super::tests::exact_area(&edges) - 8.0).abs() < 1e-9);
        let inner = inset(&edges, 0.025).unwrap();
        assert!((super::super::tests::exact_area(&inner) - 7.7025).abs() < 1e-9);
        let lining = tubes_and_unions(
            &[],
            &[UnionTube {
                outline: Some(contour(&edges)),
                islands: vec![],
                circles: vec![],
                wall: 0.025,
                span: None,
            }],
            0.0,
            1.6,
            "shared square lining",
        )
        .unwrap();
        super::super::tests::export_step("shared-square-lining", &lining.text);
        super::super::tests::check_topology(&lining.text);
        for (a, b) in inner.iter().zip(inner.iter().cycle().skip(1)) {
            assert!(distance(a.end, b.start) < 1e-9);
        }
    }
    #[test]
    fn oversized_or_nonfinite_offsets_are_refused() {
        let edges = outline(&[drill(
            0.0,
            0.0,
            Hole::Square {
                side: 2.0,
                rotation_deg: 0.0,
            },
        )])
        .unwrap();
        for wall in [1.1, 3.0, 100.0, f64::MAX, f64::INFINITY, f64::NAN] {
            assert!(inset(&edges, wall).is_none(), "wall {wall}");
        }
    }

    #[test]
    fn coincident_and_contained_shaped_drills_keep_the_exact_boundary() {
        let square = Hole::Square {
            side: 2.0,
            rotation_deg: 30.0,
        };
        for holes in [
            vec![drill(0.0, 0.0, square), drill(0.0, 0.0, square)],
            vec![
                drill(0.0, 0.0, square),
                drill(0.0, 0.0, Hole::Round { diameter: 1.0 }),
            ],
        ] {
            let edges = outline(&holes).unwrap();
            assert!((super::super::tests::exact_area(&edges) - 4.0).abs() < 1e-9);
            let inner = inset(&edges, 0.025).unwrap();
            // A 2 mm square inset by 0.025 mm has a 1.95 mm side.
            assert!((super::super::tests::exact_area(&inner) - 1.95 * 1.95).abs() < 1e-9);
        }
    }

    #[test]
    fn point_contacts_are_distinct_from_shared_edges() {
        let square = Hole::Square {
            side: 2.0,
            rotation_deg: 0.0,
        };
        let a = drill(0.0, 0.0, square);
        let corner = drill(2.0, 2.0, square);
        let shared_edge = drill(2.0, 0.0, square);
        assert!(meets(a, corner));
        assert!(!overlaps(a, corner));
        assert!(overlaps(a, shared_edge));
        let round = drill(1.5, 0.0, Hole::Round { diameter: 1.0 });
        assert!(meets(a, round));
        assert!(!overlaps(a, round));
    }

    #[test]
    fn rotated_slot_unions_keep_their_circular_walls() {
        for angle in [0.0_f64, 30.0, 90.0, 173.0] {
            let (s, c) = angle.to_radians().sin_cos();
            let shape = Hole::Slot {
                width: 1.0,
                length: 3.0,
                rotation_deg: angle,
            };
            let holes = [drill(0.0, 0.0, shape), drill(c, s, shape)];
            let edges = outline(&holes).unwrap_or_else(|| panic!("angle {angle}"));
            // The union is a capsule 4 mm long, 1 mm wide: rectangle 3 x 1
            // plus a circle of radius 0.5. Rotation preserves this area.
            assert!((super::super::tests::exact_area(&edges) - (3.0 + PI / 4.0)).abs() < 1e-8);
            assert!(edges
                .iter()
                .any(|e| matches!(e.kind,Kind2::Arc{radius,..} if radius==0.5)));
            let tube = UnionTube {
                outline: Some(contour(&edges)),
                islands: vec![],
                circles: vec![],
                wall: 0.025,
                span: None,
            };
            let out = tubes_and_unions(&[], &[tube], 0.0, 1.6, "slot union").unwrap();
            super::super::tests::export_step(&format!("rotated-slot-lining-{angle}"), &out.text);
            super::super::tests::check_topology(&out.text);
        }
    }
}
