//! A pad outline moved inward, for a solder mask opening smaller than the pad.
//!
//! A convex polygon moved inward is the part of it that lies at least that far inside the line of
//! each of its edges, so clipping it by one half plane for each edge gives it exactly. An arc is
//! already a chain of chords here.
use geo::{Coord, LineString, Polygon};

/// The most corners of an outline that we shrink: the work grows with their square.
const MAX_CORNERS: usize = 1024;
/// Millimeters: corners closer than this are one.
const SAME: f64 = 1e-9;
/// Square millimeters: less than this is nothing left.
const SLIVER: f64 = 1e-9;

/// `outline` moved inward by `by` mm. `None` when we cannot do it: the outline has a hole, is not
/// convex, or has too many corners. `Some(None)` when nothing is left of it.
pub(super) fn shrunk(outline: &Polygon, by: f64) -> Option<Option<Polygon>> {
    if !(by.is_finite() && by >= 0.0 && outline.interiors().is_empty()) {
        return None;
    }
    let corners = convex_corners(outline)?;
    let mut left = corners.clone();
    for (a, b) in edges(&corners) {
        left = clipped(&left, a, b, by);
        if left.len() < 3 {
            return Some(None);
        }
    }
    Some(
        (twice_area(&left) > 2.0 * SLIVER).then(|| Polygon::new(LineString::new(left), Vec::new())),
    )
}

/// Each edge of a ring given by its corners, the closing one included.
fn edges(ring: &[Coord]) -> impl Iterator<Item = (Coord, Coord)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

fn twice_area(ring: &[Coord]) -> f64 {
    let Some(&first) = ring.first() else {
        return 0.0;
    };
    edges(ring)
        .map(|(a, b)| (a.x - first.x) * (b.y - first.y) - (b.x - first.x) * (a.y - first.y))
        .sum()
}

/// The corners of a convex outline, counter-clockwise and each once. `None` for any other.
fn convex_corners(outline: &Polygon) -> Option<Vec<Coord>> {
    let near = |a: Coord, b: Coord| (a.x - b.x).hypot(a.y - b.y) <= SAME;
    let mut ring: Vec<Coord> = Vec::new();
    for &point in &outline.exterior().0 {
        if !(point.x.is_finite() && point.y.is_finite()) {
            return None;
        }
        if ring.last().is_none_or(|&last| !near(last, point)) {
            if ring.len() > MAX_CORNERS {
                return None;
            }
            ring.push(point);
        }
    }
    while ring.len() > 1
        && ring
            .first()
            .zip(ring.last())
            .is_some_and(|(&a, &b)| near(a, b))
    {
        ring.pop();
    }
    if ring.len() < 3 || ring.len() > MAX_CORNERS {
        return None;
    }
    if twice_area(&ring) < 0.0 {
        ring.reverse();
    }
    // Every turn is to the left, and all of them together make one full turn, not two as on a
    // star.
    let mut turned = 0.0;
    for ((a, b), (_, c)) in edges(&ring).zip(edges(&ring).skip(1).chain(edges(&ring).take(1))) {
        let (x, y) = (b.x - a.x, b.y - a.y);
        let (next_x, next_y) = (c.x - b.x, c.y - b.y);
        let cross = x * next_y - y * next_x;
        if cross < -SAME * x.hypot(y).max(next_x.hypot(next_y)) {
            return None;
        }
        turned += cross.atan2(x * next_x + y * next_y);
    }
    ((turned - std::f64::consts::TAU).abs() < 1e-3).then_some(ring)
}

/// The part of a convex ring at least `by` to the left of the line from `a` to `b`.
fn clipped(ring: &[Coord], a: Coord, b: Coord, by: f64) -> Vec<Coord> {
    let length = (b.x - a.x).hypot(b.y - a.y);
    let (nx, ny) = ((a.y - b.y) / length, (b.x - a.x) / length);
    let inside = |p: Coord| (p.x - a.x) * nx + (p.y - a.y) * ny - by;
    let mut out = Vec::new();
    for (from, to) in edges(ring) {
        let (here, there) = (inside(from), inside(to));
        if here >= 0.0 {
            out.push(from);
        }
        if (here >= 0.0) != (there >= 0.0) {
            let t = here / (here - there);
            out.push(Coord {
                x: from.x + (to.x - from.x) * t,
                y: from.y + (to.y - from.y) * t,
            });
        }
    }
    out
}
