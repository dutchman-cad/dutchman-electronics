//! The solids the generic bodies are built from: boxes, convex hulls (tapered molded bodies,
//! tapered pins), a hull cut by half-spaces (chamfered corners), a round pin-1 pit, and the
//! S-shaped gull-wing lead of jscad-electronics' `SmdChipLead`.
//!
//! The hull is computed exactly from corner points (every plane through three points that has
//! all points on one side, then the corners on each plane in order), so a body is a solid of
//! planar faces, never a mesh.

use board_model::{Contour, Point, Segment};
use board_step::{Axis, Polyhedron, Shape, Solid};

pub(crate) type V3 = [f64; 3];

/// Two points closer than this (mm) are one point.
const SAME: f64 = 1e-9;
/// How far (mm) a point may lie off a plane and still be on it.
const ON_PLANE: f64 = 1e-7;
/// The most corner points a hull is built from (the work grows with the cube of it).
const MAX_HULL_POINTS: usize = 64;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V3) -> Option<V3> {
    let n = dot(a, a).sqrt();
    (n > 1e-12).then(|| scale(a, 1.0 / n))
}

fn distance(a: V3, b: V3) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

// ---------------------------------------------------------------------------------------------
// Boxes and contours
// ---------------------------------------------------------------------------------------------

/// A closed polygon contour through the points, in order. Neighbors closer than 1e-7 mm are
/// merged first.
pub(crate) fn contour(points: &[(f64, f64)]) -> Contour {
    let mut kept: Vec<Point> = Vec::new();
    for &(x, y) in points {
        let p = Point { x, y };
        if kept
            .last()
            .is_none_or(|q| (q.x - p.x).hypot(q.y - p.y) > 1e-7)
        {
            kept.push(p);
        }
    }
    while kept.len() > 1
        && kept
            .first()
            .zip(kept.last())
            .is_some_and(|(a, b)| (a.x - b.x).hypot(a.y - b.y) <= 1e-7)
    {
        kept.pop();
    }
    // A point on the straight line between its neighbors adds nothing, and the writer takes two
    // collinear edges of one outline for edges that touch.
    let mut i = 0;
    while kept.len() > 3 && i < kept.len() {
        let n = kept.len();
        let at = |k: usize| kept.get(k % n).copied();
        let (Some(a), Some(b), Some(c)) = (
            at(i.saturating_add(n).saturating_sub(1)),
            at(i),
            at(i.saturating_add(1)),
        ) else {
            break;
        };
        let (u, v) = ((b.x - a.x, b.y - a.y), (c.x - b.x, c.y - b.y));
        let cross = u.0 * v.1 - u.1 * v.0;
        let scale = u.0.hypot(u.1) * v.0.hypot(v.1);
        if cross.abs() <= 1e-9 * scale && u.0 * v.0 + u.1 * v.1 > 0.0 {
            kept.remove(i);
            i = 0;
        } else {
            i = i.saturating_add(1);
        }
    }
    let segments = kept
        .iter()
        .zip(kept.iter().cycle().skip(1))
        .map(|(a, b)| Segment::Line { from: *a, to: *b })
        .collect();
    Contour { segments }
}

/// A box from its low corner to its high corner, as a z-extrusion.
pub(crate) fn cuboid(lo: V3, hi: V3) -> Shape {
    Shape::Extrusion(Solid {
        outline: contour(&[
            (lo[0], lo[1]),
            (hi[0], lo[1]),
            (hi[0], hi[1]),
            (lo[0], hi[1]),
        ]),
        openings: Vec::new(),
        axis: Axis::Z,
        from: lo[2],
        to: hi[2],
    })
}

/// A box about `center`, `size` across (jscad's `Cuboid`).
pub(crate) fn cuboid_at(center: V3, size: V3) -> Shape {
    let half = scale(size, 0.5);
    cuboid(sub(center, half), add(center, half))
}

/// A box with a square hole straight through it, as a z-extrusion.
pub(crate) fn tube(lo: V3, hi: V3, hole: f64) -> Shape {
    let (cx, cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    let h = hole / 2.0;
    Shape::Extrusion(Solid {
        outline: contour(&[
            (lo[0], lo[1]),
            (hi[0], lo[1]),
            (hi[0], hi[1]),
            (lo[0], hi[1]),
        ]),
        // The hole runs clockwise.
        openings: vec![contour(&[
            (cx - h, cy - h),
            (cx - h, cy + h),
            (cx + h, cy + h),
            (cx + h, cy - h),
        ])],
        axis: Axis::Z,
        from: lo[2],
        to: hi[2],
    })
}

/// The eight corners of a box about `center`.
pub(crate) fn box_corners(center: V3, size: V3) -> Vec<V3> {
    let half = scale(size, 0.5);
    let mut out = Vec::new();
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                out.push([
                    center[0] + sx * half[0],
                    center[1] + sy * half[1],
                    center[2] + sz * half[2],
                ]);
            }
        }
    }
    out
}

/// The corners of a thin horizontal slab, `size_x` by `size_y` across and 0.01 mm thick, about
/// (`cx`, `cy`, `z`): jscad's `Cuboid` slice of a `Hull`.
pub(crate) fn slab(cx: f64, cy: f64, z: f64, size_x: f64, size_y: f64) -> Vec<V3> {
    box_corners([cx, cy, z], [size_x, size_y, 0.01])
}

// ---------------------------------------------------------------------------------------------
// Convex hulls
// ---------------------------------------------------------------------------------------------

/// The plane's two axes in it, so that (u, v, n) is right-handed.
fn basis(n: V3) -> Option<(V3, V3)> {
    let helper = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = unit(cross(helper, n))?;
    Some((u, cross(n, u)))
}

/// The strict convex hull of 2D points, counter-clockwise (Andrew's monotone chain).
fn hull_2d(mut points: Vec<(f64, f64, V3)>) -> Vec<V3> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let turn = |o: &(f64, f64, V3), a: &(f64, f64, V3), b: &(f64, f64, V3)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut chain: Vec<(f64, f64, V3)> = Vec::new();
    for pass in 0..2 {
        let start = chain.len();
        let order: Vec<&(f64, f64, V3)> = if pass == 0 {
            points.iter().collect()
        } else {
            points.iter().rev().collect()
        };
        for p in order {
            while chain.len() >= start.saturating_add(2) {
                let (Some(b), Some(a)) = (
                    chain.get(chain.len().saturating_sub(1)),
                    chain.get(chain.len().saturating_sub(2)),
                ) else {
                    break;
                };
                if turn(a, b, p) <= 1e-12 {
                    chain.pop();
                } else {
                    break;
                }
            }
            chain.push(*p);
        }
        chain.pop();
    }
    chain.into_iter().map(|c| c.2).collect()
}

/// The convex hull of the points as a [`Polyhedron`]; `None` when they do not span a volume
/// or there are too many.
pub(crate) fn hull(points: &[V3]) -> Option<Polyhedron> {
    let mut pts: Vec<V3> = Vec::new();
    for p in points {
        if !p.iter().all(|v| v.is_finite()) {
            return None;
        }
        if !pts.iter().any(|q| distance(*q, *p) < SAME) {
            pts.push(*p);
        }
    }
    if pts.len() < 4 || pts.len() > MAX_HULL_POINTS {
        return None;
    }
    // Every plane that holds all the points on one side.
    let mut planes: Vec<(V3, f64)> = Vec::new();
    for (i, a) in pts.iter().enumerate() {
        for (j, b) in pts.iter().enumerate().skip(i.saturating_add(1)) {
            for c in pts.iter().skip(j.saturating_add(1)) {
                let Some(n) = unit(cross(sub(*b, *a), sub(*c, *a))) else {
                    continue;
                };
                let d = dot(n, *a);
                let (mut lo, mut hi) = (0.0f64, 0.0f64);
                for p in &pts {
                    let s = dot(n, *p) - d;
                    lo = lo.min(s);
                    hi = hi.max(s);
                }
                let (n, d) = if hi <= ON_PLANE {
                    (n, d)
                } else if lo >= -ON_PLANE {
                    (scale(n, -1.0), -d)
                } else {
                    continue;
                };
                if !planes
                    .iter()
                    .any(|(m, e)| dot(*m, n) > 1.0 - 1e-9 && (e - d).abs() < ON_PLANE)
                {
                    planes.push((n, d));
                }
            }
        }
    }
    let mut faces: Vec<Vec<V3>> = Vec::new();
    for (n, d) in &planes {
        let (u, v) = basis(*n)?;
        let on: Vec<(f64, f64, V3)> = pts
            .iter()
            .filter(|p| (dot(*n, **p) - d).abs() < ON_PLANE)
            .map(|p| (dot(*p, u), dot(*p, v), *p))
            .collect();
        if on.len() < 3 {
            continue;
        }
        let ring = hull_2d(on);
        if ring.len() >= 3 {
            faces.push(ring);
        }
    }
    if faces.len() < 4 {
        return None;
    }
    // A corner of one face that lies along the edge of another is a corner of that edge too.
    let corners: Vec<V3> = {
        let mut all: Vec<V3> = Vec::new();
        for p in faces.iter().flatten() {
            if !all.iter().any(|q| distance(*q, *p) < SAME) {
                all.push(*p);
            }
        }
        all
    };
    let faces = faces
        .into_iter()
        .map(|face| {
            let mut out = Vec::new();
            for (i, a) in face.iter().enumerate() {
                out.push(*a);
                let Some(b) = face.get(i.saturating_add(1) % face.len()) else {
                    continue;
                };
                let edge = sub(*b, *a);
                let length = dot(edge, edge);
                let mut between: Vec<(f64, V3)> = corners
                    .iter()
                    .filter_map(|c| {
                        let t = dot(sub(*c, *a), edge) / length;
                        let off = distance(add(*a, scale(edge, t)), *c);
                        (t > 1e-9 && t < 1.0 - 1e-9 && off < ON_PLANE).then_some((t, *c))
                    })
                    .collect();
                between.sort_by(|x, y| x.0.total_cmp(&y.0));
                out.extend(between.into_iter().map(|(_, c)| c));
            }
            out
        })
        .collect();
    Some(Polyhedron {
        faces,
        pits: Vec::new(),
    })
}

/// A face's outward plane: unit normal and offset.
fn plane_of(face: &[V3]) -> Option<(V3, f64)> {
    let mut n = [0.0; 3];
    for (i, a) in face.iter().enumerate() {
        let b = face.get(i.saturating_add(1) % face.len())?;
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let n = unit(n)?;
    Some((n, dot(n, *face.first()?)))
}

/// The solid cut by the half-spaces `dot(n, p) <= d`: its corners are where three planes meet
/// inside all the others, and its hull is the result.
pub(crate) fn cut(solid: &Polyhedron, extra: &[(V3, f64)]) -> Option<Polyhedron> {
    let mut planes: Vec<(V3, f64)> = solid.faces.iter().filter_map(|f| plane_of(f)).collect();
    planes.extend_from_slice(extra);
    let mut corners: Vec<V3> = Vec::new();
    for (i, (ni, di)) in planes.iter().enumerate() {
        for (j, (nj, dj)) in planes.iter().enumerate().skip(i.saturating_add(1)) {
            for (nk, dk) in planes.iter().skip(j.saturating_add(1)) {
                let det = dot(*ni, cross(*nj, *nk));
                if det.abs() < 1e-9 {
                    continue;
                }
                let x = scale(
                    add(
                        add(scale(cross(*nj, *nk), *di), scale(cross(*nk, *ni), *dj)),
                        scale(cross(*ni, *nj), *dk),
                    ),
                    1.0 / det,
                );
                if planes.iter().all(|(n, d)| dot(*n, x) <= d + ON_PLANE)
                    && !corners.iter().any(|q| distance(*q, x) < SAME)
                {
                    corners.push(x);
                }
            }
        }
    }
    hull(&corners)
}

/// Clip a convex face to `dot(n, p) <= d`, retaining its winding.
fn clip(face: &[V3], n: V3, d: f64) -> Vec<V3> {
    let mut out = Vec::new();
    for (a, b) in face.iter().zip(face.iter().cycle().skip(1)) {
        let (da, db) = (dot(n, *a) - d, dot(n, *b) - d);
        if da <= SAME {
            out.push(*a);
        }
        if (da < -SAME && db > SAME) || (da > SAME && db < -SAME) {
            out.push(add(*a, scale(sub(*b, *a), da / (da - db))));
        }
    }
    out.dedup_by(|a, b| distance(*a, *b) < SAME);
    if out
        .first()
        .zip(out.last())
        .is_some_and(|(a, b)| distance(*a, *b) < SAME)
    {
        out.pop();
    }
    if plane_of(&out).is_none() {
        out.clear();
    }
    out
}

/// Subtract the native ChipBody cutter, without moving it. JSCAD's default cylinder is a
/// 32-sided prism, 0.25 mm high. These planar faces reproduce that solid exactly in STEP.
/// We partition faces into convex pieces so even an enclosed pit needs no bridged face loop.
pub(crate) fn pit(solid: &mut Polyhedron, at: V3, radius: f64) -> Option<()> {
    if !at.iter().all(|v| v.is_finite()) || !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let ring: Vec<V3> = (0..32)
        .map(|i| {
            let a = f64::from(i) * std::f64::consts::TAU / 32.0;
            [
                at[0] + radius * a.cos(),
                at[1] + radius * a.sin(),
                at[2] - 0.125,
            ]
        })
        .collect();
    let top: Vec<V3> = ring.iter().map(|p| [p[0], p[1], at[2] + 0.125]).collect();
    let mut bottom = ring.clone();
    bottom.reverse();
    let mut cutter = vec![bottom, top.clone()];
    for i in 0..32usize {
        let j = i.saturating_add(1) % 32;
        cutter.push(vec![
            *ring.get(i)?,
            *ring.get(j)?,
            *top.get(j)?,
            *top.get(i)?,
        ]);
    }
    let planes: Vec<_> = cutter.iter().map(|f| plane_of(f)).collect::<Option<_>>()?;
    let body_planes: Vec<_> = solid
        .faces
        .iter()
        .map(|f| plane_of(f))
        .collect::<Option<_>>()?;
    let mut faces = Vec::new();
    for face in &solid.faces {
        let mut inside = face.clone();
        for (n, d) in &planes {
            let outside = clip(&inside, scale(*n, -1.0), -*d);
            if !outside.is_empty() {
                faces.push(outside);
            }
            inside = clip(&inside, *n, *d);
            if inside.is_empty() {
                break;
            }
        }
    }
    for face in cutter {
        let mut face = face;
        for (n, d) in &body_planes {
            face = clip(&face, *n, *d);
            if face.is_empty() {
                break;
            }
        }
        if !face.is_empty() {
            face.reverse();
            faces.push(face);
        }
    }
    // The face partitions create T-junctions; split every shared edge at all its corners.
    let mut corners: Vec<V3> = Vec::new();
    for p in faces.iter().flatten() {
        if !corners.iter().any(|q| distance(*p, *q) < SAME) {
            corners.push(*p);
        }
    }
    for face in &mut faces {
        let mut split = Vec::new();
        for (a, b) in face.iter().zip(face.iter().cycle().skip(1)) {
            split.push(*a);
            let edge = sub(*b, *a);
            let length = dot(edge, edge);
            let mut between: Vec<_> = corners
                .iter()
                .filter_map(|p| {
                    let t = dot(sub(*p, *a), edge) / length;
                    (t > SAME && t < 1.0 - SAME && distance(add(*a, scale(edge, t)), *p) < SAME)
                        .then_some((t, *p))
                })
                .collect();
            between.sort_by(|a, b| a.0.total_cmp(&b.0));
            split.extend(between.into_iter().map(|(_, p)| p));
        }
        *face = split;
    }
    solid.faces = faces;
    Some(())
}

/// The corners of a solid moved by `at`.
pub(crate) fn shift(points: &[V3], at: V3) -> Vec<V3> {
    points.iter().map(|p| add(*p, at)).collect()
}

/// The points turned about the x axis by `deg` degrees, counter-clockwise.
pub(crate) fn turn_x(points: &[V3], deg: f64) -> Vec<V3> {
    let (s, c) = deg.to_radians().sin_cos();
    points
        .iter()
        .map(|p| [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c])
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Leads
// ---------------------------------------------------------------------------------------------

/// A stroke widened to a polygon, as jscad-electronics' `getExpandedStroke` does: the points of
/// the path pushed out by half the width on each side. At a bend the two sides meet in a true
/// miter (jscad's bevel joins double back on themselves where the bend is gentle, which a solid
/// cannot be built from; the outline is otherwise the same).
pub(crate) fn expanded_stroke(path: &[(f64, f64)], width: f64) -> Vec<(f64, f64)> {
    let (mut left, mut right) = stroke_sides(path, width);
    right.reverse();
    left.extend(right);
    left
}

/// The two sides of [`expanded_stroke`], each from the start of the path to its end.
type StrokeSides = (Vec<(f64, f64)>, Vec<(f64, f64)>);

fn stroke_sides(path: &[(f64, f64)], width: f64) -> StrokeSides {
    let half = width / 2.0;
    let normal = |a: (f64, f64), b: (f64, f64)| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        (-dy / length, dx / length)
    };
    let (mut left, mut right): StrokeSides = (Vec::new(), Vec::new());
    let mut push = |p: (f64, f64), n: (f64, f64), reach: f64| {
        left.push((p.0 + n.0 * reach, p.1 + n.1 * reach));
        right.push((p.0 - n.0 * reach, p.1 - n.1 * reach));
    };
    let (Some(&first), Some(&second)) = (path.first(), path.get(1)) else {
        return (Vec::new(), Vec::new());
    };
    push(first, normal(first, second), half);
    for w in path.windows(3) {
        let (Some(&prev), Some(&cur), Some(&next)) = (w.first(), w.get(1), w.get(2)) else {
            continue;
        };
        let (np, nn) = (normal(prev, cur), normal(cur, next));
        let miter = (np.0 + nn.0, np.1 + nn.1);
        let miter_length = miter.0.hypot(miter.1);
        let along = (miter.0 / miter_length, miter.1 / miter_length);
        // How far out the miter point lies so each side keeps half the width.
        let cosine = along.0 * np.0 + along.1 * np.1;
        push(cur, along, (half / cosine.max(0.3)).min(half * 3.0));
    }
    if let (Some(&a), Some(&b)) = (
        path.get(path.len().saturating_sub(2)),
        path.get(path.len().saturating_sub(1)),
    ) {
        push(b, normal(a, b), half);
    }
    (left, right)
}

/// Where the segments `a0 a1` and `b0 b1` cross, if they do (not at an end point).
fn crossing(a0: (f64, f64), a1: (f64, f64), b0: (f64, f64), b1: (f64, f64)) -> Option<(f64, f64)> {
    let (r, s) = ((a1.0 - a0.0, a1.1 - a0.1), (b1.0 - b0.0, b1.1 - b0.1));
    let denominator = r.0 * s.1 - r.1 * s.0;
    if denominator.abs() < 1e-15 {
        return None;
    }
    let (qp0, qp1) = (b0.0 - a0.0, b0.1 - a0.1);
    let t = (qp0 * s.1 - qp1 * s.0) / denominator;
    let u = (qp0 * r.1 - qp1 * r.0) / denominator;
    (t > 1e-9 && t < 1.0 - 1e-9 && u > 1e-9 && u < 1.0 - 1e-9)
        .then_some((a0.0 + t * r.0, a0.1 + t * r.1))
}

/// A widened path's side with its loops cut off: where the path bends more tightly than half
/// its width, the side doubles back on itself, and the loop between the two crossings goes.
fn without_loops(side: &mut Vec<(f64, f64)>) {
    'again: for _ in 0..side.len() {
        for i in 0..side.len().saturating_sub(1) {
            for j in i.saturating_add(2)..side.len().saturating_sub(1) {
                let (Some(&a0), Some(&a1), Some(&b0), Some(&b1)) = (
                    side.get(i),
                    side.get(i.saturating_add(1)),
                    side.get(j),
                    side.get(j.saturating_add(1)),
                ) else {
                    continue;
                };
                if let Some(x) = crossing(a0, a1, b0, b1) {
                    let tail = side.split_off(j.saturating_add(1));
                    side.truncate(i.saturating_add(1));
                    side.push(x);
                    side.extend(tail);
                    continue 'again;
                }
            }
        }
        return;
    }
}

/// A gull-wing lead: its size, and the S-curve it follows (jscad-electronics' `SmdChipLead`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lead {
    /// Across the lead (the extrusion length).
    pub width: f64,
    /// Of the strip.
    pub thickness: f64,
    pub contact: f64,
    /// How far the lead runs from its tip toward the body.
    pub distance: f64,
    /// How high it climbs.
    pub height: f64,
    /// The length of the bend; 0.3 of the distance when none is given.
    pub curve: Option<f64>,
}

/// The lead's height above its first point at `x` along it.
fn s_curve(x: f64, l: &Lead) -> f64 {
    let mut curve = l.curve.filter(|c| *c != 0.0).unwrap_or(l.distance * 0.3);
    let flat = l.distance - l.contact - curve;
    if flat < 0.0 {
        curve += flat;
    }
    let start = l.contact * 0.75;
    let end = l.contact + curve + (l.distance - l.contact - curve) * 0.25;
    if x <= start {
        return 0.0;
    }
    if x >= end || end <= start {
        return l.height;
    }
    let t = (x - start) / (end - start);
    l.height / (1.0 + (-10.0 * (t - 0.5)).exp())
}

/// Whether two edges of the closed polygon cross or touch (neighbors share a corner and are
/// skipped).
fn crosses_itself(points: &[(f64, f64)]) -> bool {
    let n = points.len();
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    for i in 0..n {
        let (Some(&a0), Some(&a1)) = (points.get(i), points.get(i.saturating_add(1) % n)) else {
            return true;
        };
        for j in i.saturating_add(2)..n {
            if i == 0 && j.saturating_add(1) == n {
                continue;
            }
            let (Some(&b0), Some(&b1)) = (points.get(j), points.get(j.saturating_add(1) % n))
            else {
                return true;
            };
            // Collinear edges on separate stretches of a flat contact do not
            // intersect. Orientation tests alone cannot distinguish them.
            if a0.0.max(a1.0) < b0.0.min(b1.0) - 1e-9
                || b0.0.max(b1.0) < a0.0.min(a1.0) - 1e-9
                || a0.1.max(a1.1) < b0.1.min(b1.1) - 1e-9
                || b0.1.max(b1.1) < a0.1.min(a1.1) - 1e-9
            {
                continue;
            }
            let (d1, d2) = (side(b0, b1, a0), side(b0, b1, a1));
            let (d3, d4) = (side(a0, a1, b0), side(a0, a1, b1));
            // As the STEP writer judges it: edges that touch count as crossing.
            let apart = |u: f64, v: f64| (u > 1e-6 && v > 1e-6) || (u < -1e-6 && v < -1e-6);
            if !apart(d1, d2) && !apart(d3, d4) {
                return true;
            }
        }
    }
    false
}

/// The lead's profile in (along, up): the S-curve through fifteen points, widened by its
/// thickness. Where the curve bends more tightly than half the thickness the loops of the
/// widened sides are cut off; if the two sides still cross, the strip is the curve moved up and
/// down by half its thickness instead.
pub(crate) fn lead_profile(l: &Lead) -> Vec<(f64, f64)> {
    let path: Vec<(f64, f64)> = (0..15)
        .map(|i| {
            let x = f64::from(i) / 14.0 * l.distance;
            (x, s_curve(x, l))
        })
        .collect();
    let (mut left, mut right) = stroke_sides(&path, l.thickness);
    without_loops(&mut left);
    without_loops(&mut right);
    right.reverse();
    left.extend(right);
    if !crosses_itself(&left) {
        return left;
    }
    let half = l.thickness / 2.0;
    let mut out: Vec<(f64, f64)> = path.iter().map(|(x, y)| (*x, y + half)).collect();
    out.extend(path.iter().rev().map(|(x, y)| (*x, y - half)));
    out
}

/// Which way a lead points: its tip is the first point of the profile, and it runs toward the
/// body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Toward {
    /// Toward +x (a lead on the left of the body).
    East,
    /// Toward -x.
    West,
    /// Toward +y.
    North,
    /// Toward -y.
    South,
}

/// A lead with its tip at `at` (the tip's height is the strip's middle), running `toward`. The
/// strip stands `thickness / 2` below `at` and the lead is `width` across, centered on `at`.
pub(crate) fn lead(l: &Lead, at: V3, toward: Toward) -> Shape {
    let profile = lead_profile(l);
    let half = l.width / 2.0;
    match toward {
        Toward::East | Toward::West => {
            let sign = if toward == Toward::East { 1.0 } else { -1.0 };
            // Axis::Y sketches (z, x).
            Shape::Extrusion(Solid {
                outline: contour(
                    &profile
                        .iter()
                        .map(|(along, up)| (at[2] + up, at[0] + sign * along))
                        .collect::<Vec<_>>(),
                ),
                openings: Vec::new(),
                axis: Axis::Y,
                from: at[1] - half,
                to: at[1] + half,
            })
        }
        Toward::North | Toward::South => {
            let sign = if toward == Toward::North { 1.0 } else { -1.0 };
            // Axis::X sketches (y, z).
            Shape::Extrusion(Solid {
                outline: contour(
                    &profile
                        .iter()
                        .map(|(along, up)| (at[1] + sign * along, at[2] + up))
                        .collect::<Vec<_>>(),
                ),
                openings: Vec::new(),
                axis: Axis::X,
                from: at[0] - half,
                to: at[0] + half,
            })
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Extents
// ---------------------------------------------------------------------------------------------

/// The smallest box about the shapes: (min, max). `None` for no shapes.
#[cfg(test)]
pub(crate) fn extent(shapes: &[Shape]) -> Option<(V3, V3)> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut take = |p: V3| {
        for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
            *l = l.min(v);
            *h = h.max(v);
        }
    };
    for shape in shapes {
        match shape {
            Shape::Polyhedron(p) => p.faces.iter().flatten().for_each(|c| take(*c)),
            Shape::Extrusion(s) => {
                for seg in &s.outline.segments {
                    let (a, b) = match *seg {
                        Segment::Line { from, to } => (from, to),
                        Segment::Arc { center, radius, .. } => (
                            Point {
                                x: center.x - radius,
                                y: center.y - radius,
                            },
                            Point {
                                x: center.x + radius,
                                y: center.y + radius,
                            },
                        ),
                    };
                    for q in [a, b] {
                        let (p0, p1) = match s.axis {
                            Axis::Z => ([q.x, q.y, s.from], [q.x, q.y, s.to]),
                            Axis::X => ([s.from, q.x, q.y], [s.to, q.x, q.y]),
                            Axis::Y => ([q.y, s.from, q.x], [q.y, s.to, q.x]),
                        };
                        take(p0);
                        take(p1);
                    }
                }
            }
        }
    }
    lo[0].is_finite().then_some((lo, hi))
}
