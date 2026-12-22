//! Copper areas whose holes touch: the same copper as separate contours.
//!
//! A reader lists what it cuts from an area one cut at a time. Altium's plane clearances and
//! thermal reliefs overlap where vias lie close together, and a pour or plane may be cut at its
//! own edge. A list of overlapping holes has no single meaning to a program that fills by
//! counting contours, so we join them. Lines and arcs stay exact: we only cut them where they
//! meet and leave out the parts that do not border copper.
use board_model::{Contour, Point, Segment};
use std::f64::consts::{PI, TAU};

/// Millimeters: points and edges this close are the same.
const SAME: f64 = 1e-6;
/// Millimeters: the pieces that meet at one crossing were cut at points this close.
const MEET: f64 = 1e-5;
/// The most pairs of edges compared for one area. Beyond it the area stays as it was read.
const MAX_PAIRS: usize = 20_000_000;

/// One area: its outer contour and the holes in it.
pub(crate) type Area = (Contour, Vec<Contour>);

/// A line, or an arc of at most half a turn with angles in degrees.
#[derive(Clone, Copy, Debug)]
enum Edge {
    Line {
        from: Point,
        to: Point,
    },
    Arc {
        center: Point,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

/// Smallest x, smallest y, largest x, and largest y.
type Bounds = (f64, f64, f64, f64);

fn gap(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

impl Edge {
    fn at(&self, t: f64) -> Point {
        match *self {
            Edge::Line { from, to } => Point {
                x: from.x + (to.x - from.x) * t,
                y: from.y + (to.y - from.y) * t,
            },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => on_circle(center, radius, start + sweep * t),
        }
    }

    fn part(&self, a: f64, b: f64) -> Edge {
        match *self {
            Edge::Line { .. } => Edge::Line {
                from: self.at(a),
                to: self.at(b),
            },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => Edge::Arc {
                center,
                radius,
                start: start + sweep * a,
                sweep: sweep * (b - a),
            },
        }
    }

    fn reversed(&self) -> Edge {
        match *self {
            Edge::Line { from, to } => Edge::Line { from: to, to: from },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => Edge::Arc {
                center,
                radius,
                start: start + sweep,
                sweep: -sweep,
            },
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Edge::Line { from, to } => gap(from, to),
            Edge::Arc { radius, sweep, .. } => radius * sweep.to_radians().abs(),
        }
    }

    /// The direction of travel at `t`; its length has no meaning.
    fn direction(&self, t: f64) -> (f64, f64) {
        match *self {
            Edge::Line { from, to } => (to.x - from.x, to.y - from.y),
            Edge::Arc { start, sweep, .. } => {
                let (sin, cos) = (start + sweep * t).to_radians().sin_cos();
                (-sin * sweep.signum(), cos * sweep.signum())
            }
        }
    }

    fn bounds(&self) -> Bounds {
        match *self {
            Edge::Line { from, to } => (
                from.x.min(to.x),
                from.y.min(to.y),
                from.x.max(to.x),
                from.y.max(to.y),
            ),
            // The whole circle: a wider box only costs a comparison.
            Edge::Arc { center, radius, .. } => (
                center.x - radius,
                center.y - radius,
                center.x + radius,
                center.y + radius,
            ),
        }
    }

    /// Where `p` lies on this edge, from 0 to 1; `None` when it does not.
    fn locate(&self, p: Point) -> Option<f64> {
        if gap(self.at(0.0), p) <= SAME {
            return Some(0.0);
        }
        if gap(self.at(1.0), p) <= SAME {
            return Some(1.0);
        }
        match *self {
            Edge::Line { from, to } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let t = ((p.x - from.x) * dx + (p.y - from.y) * dy) / (dx * dx + dy * dy);
                ((0.0..=1.0).contains(&t) && gap(self.at(t), p) <= SAME).then_some(t)
            }
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                if (gap(center, p) - radius).abs() > SAME {
                    return None;
                }
                let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
                let along = ((angle - start) * sweep.signum()).rem_euclid(360.0);
                (along <= sweep.abs()).then(|| along / sweep.abs())
            }
        }
    }

    /// The signed angle this edge covers seen from `p`, in radians.
    fn angle_from(&self, p: Point) -> f64 {
        let (a, b) = (self.at(0.0), self.at(1.0));
        let (ax, ay, bx, by) = (a.x - p.x, a.y - p.y, b.x - p.x, b.y - p.y);
        let cross = ax * by - ay * bx;
        let dot = ax * bx + ay * by;
        let chord = cross.atan2(dot);
        match *self {
            Edge::Line { .. } => chord,
            Edge::Arc {
                center,
                radius,
                sweep,
                ..
            } => {
                let turn = sweep.signum();
                if cross == 0.0 && dot < 0.0 {
                    // On the chord itself: the arc passes on its own side.
                    turn * PI
                } else if turn * cross < 0.0 && gap(center, p) < radius {
                    // Between the chord and the arc.
                    chord + turn * TAU
                } else {
                    chord
                }
            }
        }
    }

    /// Twice the area between this edge and the origin, counterclockwise positive.
    fn twice_area(&self) -> f64 {
        let (a, b) = (self.at(0.0), self.at(1.0));
        let chord = a.x * b.y - b.x * a.y;
        match *self {
            Edge::Line { .. } => chord,
            Edge::Arc { radius, sweep, .. } => {
                let turn = sweep.to_radians();
                chord + radius * radius * (turn - turn.sin())
            }
        }
    }

    fn segment(&self) -> Segment {
        match *self {
            Edge::Line { from, to } => Segment::Line { from, to },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => Segment::Arc {
                center,
                radius,
                start_deg: start,
                end_deg: start + sweep,
                clockwise: sweep < 0.0,
            },
        }
    }
}

/// The points two edges share. Where they run along each other, the ends of the shared part.
fn meeting_points(a: &Edge, b: &Edge) -> Vec<Point> {
    let mut found = vec![a.at(0.0), a.at(1.0), b.at(0.0), b.at(1.0)];
    match (*a, *b) {
        (Edge::Line { from, to }, Edge::Line { from: c, to: d }) => {
            let (ux, uy, vx, vy) = (to.x - from.x, to.y - from.y, d.x - c.x, d.y - c.y);
            let cross = ux * vy - uy * vx;
            if cross != 0.0 {
                let t = ((c.x - from.x) * vy - (c.y - from.y) * vx) / cross;
                found.push(a.at(t));
            }
        }
        (Edge::Line { from, to }, Edge::Arc { center, radius, .. })
        | (Edge::Arc { center, radius, .. }, Edge::Line { from, to }) => {
            let length = gap(from, to);
            let (ux, uy) = ((to.x - from.x) / length, (to.y - from.y) / length);
            let along = (center.x - from.x) * ux + (center.y - from.y) * uy;
            let off = (center.x - from.x) * uy - (center.y - from.y) * ux;
            // A line that only touches the circle may miss it by rounding.
            let half = (radius * radius - off * off).max(0.0).sqrt();
            found.extend([along - half, along + half].map(|s| Point {
                x: from.x + ux * s,
                y: from.y + uy * s,
            }));
        }
        (
            Edge::Arc { center, radius, .. },
            Edge::Arc {
                center: other,
                radius: r,
                ..
            },
        ) => {
            let apart = gap(center, other);
            if apart > SAME {
                let (ux, uy) = ((other.x - center.x) / apart, (other.y - center.y) / apart);
                let along = (apart * apart + radius * radius - r * r) / (2.0 * apart);
                let half = (radius * radius - along * along).max(0.0).sqrt();
                found.extend([-half, half].map(|h| Point {
                    x: center.x + ux * along - uy * h,
                    y: center.y + uy * along + ux * h,
                }));
            }
        }
    }
    found.retain(|p| a.locate(*p).is_some() && b.locate(*p).is_some());
    found
}

fn twice_area(edges: &[Edge]) -> f64 {
    edges.iter().map(Edge::twice_area).sum()
}

/// Whether a closed contour goes around `p`.
fn goes_around(edges: &[Edge], p: Point) -> bool {
    edges.iter().map(|e| e.angle_from(p)).sum::<f64>().abs() > PI
}

fn overlap(a: Bounds, b: Bounds) -> bool {
    a.0 <= b.2 + SAME && b.0 <= a.2 + SAME && a.1 <= b.3 + SAME && b.1 <= a.3 + SAME
}

/// A contour that keeps the copper on its left: the outer one runs counterclockwise, and a hole
/// clockwise.
struct Ring {
    edges: Vec<Edge>,
    bounds: Bounds,
    hole: bool,
}

impl Ring {
    fn new(contour: &Contour, hole: bool) -> Option<Ring> {
        let mut edges = Vec::new();
        for segment in &contour.segments {
            match *segment {
                Segment::Line { from, to } => edges.push(Edge::Line { from, to }),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let sweep = segment.sweep_deg()?;
                    let whole = Edge::Arc {
                        center,
                        radius,
                        start: start_deg,
                        sweep,
                    };
                    if sweep.abs() > 180.0 {
                        edges.extend([whole.part(0.0, 0.5), whole.part(0.5, 1.0)]);
                    } else {
                        edges.push(whole);
                    }
                }
            }
        }
        edges.retain(|e| e.length() > SAME);
        let area = twice_area(&edges);
        if !area.is_finite() || area == 0.0 {
            return None;
        }
        if (area > 0.0) == hole {
            edges.reverse();
            for edge in &mut edges {
                *edge = edge.reversed();
            }
        }
        let bounds = edges.iter().map(Edge::bounds).fold(
            (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ),
            |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
        );
        Some(Ring {
            edges,
            bounds,
            hole,
        })
    }
}

/// Whether `edge`, a piece of ring `own` that no other ring crosses, borders copper.
fn borders_copper(rings: &[Ring], own: usize, edge: &Edge) -> bool {
    let middle = edge.at(0.5);
    let (dx, dy) = edge.direction(0.5);
    let place = (middle.x, middle.y, middle.x, middle.y);
    for (i, ring) in rings.iter().enumerate().filter(|(i, _)| *i != own) {
        let near = overlap(ring.bounds, place);
        let along = ring
            .edges
            .iter()
            .filter(|_| near)
            .find_map(|e| e.locate(middle).map(|t| e.direction(t)));
        if let Some((x, y)) = along {
            // Two contours share this edge. Running the same way they border the same copper, so
            // one of them stays; otherwise nothing is left between them.
            if dx * x + dy * y < 0.0 || i < own {
                return false;
            }
        } else if (near && goes_around(&ring.edges, middle)) == ring.hole {
            return false;
        }
    }
    true
}

/// One piece of a cut contour, with the index of the piece that follows it there.
struct Piece {
    edge: Edge,
    next: usize,
    kept: bool,
}

/// Joins the kept pieces into closed contours. `None` when one of them has no continuation.
fn join(mut pieces: Vec<Piece>) -> Option<Vec<Vec<Edge>>> {
    let mut loops = Vec::new();
    for first in 0..pieces.len() {
        let mut edges = Vec::new();
        let mut at = first;
        while let Some(piece) = pieces.get_mut(at).filter(|p| p.kept) {
            piece.kept = false;
            let (edge, own) = (piece.edge, piece.next);
            edges.push(edge);
            let end = edge.at(1.0);
            let open = |i: usize| i == first || pieces.get(i).is_some_and(|p| p.kept);
            let next = if open(own) {
                own
            } else {
                pieces
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| open(*i))
                    .map(|(i, p)| (i, gap(p.edge.at(0.0), end)))
                    .filter(|(_, d)| *d <= MEET)
                    .min_by(|a, b| a.1.total_cmp(&b.1))?
                    .0
            };
            if next == first {
                break;
            }
            at = next;
        }
        if !edges.is_empty() {
            loops.push(edges);
        }
    }
    Some(loops)
}

/// The same copper as areas whose contours do not cross, overlap, or lie inside another hole.
/// Copper that the holes cut off from the rest is an area of its own; the largest comes first.
///
/// `None` when the area already is that way, or when its contours cannot be joined; the caller
/// then keeps the area as it was read.
pub(crate) fn separate(contour: &Contour, holes: &[Contour]) -> Option<Vec<Area>> {
    if holes.is_empty() {
        return None;
    }
    let mut rings = vec![Ring::new(contour, false)?];
    for hole in holes {
        rings.push(Ring::new(hole, true)?);
    }

    // Where each edge of each ring meets another ring.
    let mut cuts: Vec<Vec<Vec<f64>>> = rings
        .iter()
        .map(|r| vec![Vec::new(); r.edges.len()])
        .collect();
    let mut touched = vec![false; rings.len()];
    let mut pairs = 0usize;
    for (i, a) in rings.iter().enumerate() {
        for (j, b) in rings.iter().enumerate().skip(i + 1) {
            if !overlap(a.bounds, b.bounds) {
                continue;
            }
            pairs = pairs.saturating_add(a.edges.len().saturating_mul(b.edges.len()));
            if pairs > MAX_PAIRS {
                return None;
            }
            for (m, e) in a.edges.iter().enumerate() {
                let box_e = e.bounds();
                for (n, f) in b.edges.iter().enumerate() {
                    if !overlap(box_e, f.bounds()) {
                        continue;
                    }
                    for p in meeting_points(e, f) {
                        for (ring, index, edge) in [(i, m, e), (j, n, f)] {
                            if let Some(flag) = touched.get_mut(ring) {
                                *flag = true;
                            }
                            let list = cuts.get_mut(ring).and_then(|c| c.get_mut(index));
                            if let (Some(t), Some(list)) = (edge.locate(p), list) {
                                list.push(t);
                            }
                        }
                    }
                }
            }
        }
    }

    let mut loops: Vec<Vec<Edge>> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut changed = false;
    for (i, ((ring, cuts), touched)) in rings.iter().zip(&mut cuts).zip(&touched).enumerate() {
        if !touched {
            // Nothing meets this ring, so it borders copper as a whole or not at all.
            if borders_copper(&rings, i, ring.edges.first()?) {
                loops.push(ring.edges.clone());
            } else {
                changed = true;
            }
            continue;
        }
        changed = true;
        let start = pieces.len();
        for (edge, cuts) in ring.edges.iter().zip(cuts) {
            cuts.sort_by(f64::total_cmp);
            let mut from = 0.0;
            for t in cuts.iter().copied().chain([1.0]) {
                let part = edge.part(from, t);
                let rest = edge.part(t, 1.0);
                // The last part takes whatever is left, however short.
                if t < 1.0 && (part.length() <= SAME || rest.length() <= SAME) {
                    continue;
                }
                if part.length() > 0.0 {
                    pieces.push(Piece {
                        kept: borders_copper(&rings, i, &part),
                        edge: part,
                        next: pieces.len() + 1,
                    });
                }
                from = t;
            }
        }
        if let Some(last) = pieces.last_mut() {
            last.next = start;
        }
    }
    if !changed {
        return None;
    }
    loops.extend(join(pieces)?);

    // Contours without an area are what is left of two holes that only touch.
    let mut sized: Vec<(f64, Vec<Edge>)> = loops
        .into_iter()
        .map(|edges| (twice_area(&edges), edges))
        .filter(|(area, _)| area.abs() > SAME * SAME)
        .collect();
    sized.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (outer, inner): (Vec<_>, Vec<_>) = sized.into_iter().partition(|(area, _)| *area > 0.0);
    let mut areas: Vec<(Vec<Edge>, Vec<Contour>)> = outer
        .into_iter()
        .map(|(_, edges)| (edges, Vec::new()))
        .collect();
    for (_, hole) in inner {
        let place = hole.first()?.at(0.5);
        // The smallest area around the hole is the one it was cut from.
        let (_, holes) = areas
            .iter_mut()
            .rev()
            .find(|(edges, _)| goes_around(edges, place))?;
        holes.push(drawn(&hole));
    }
    (!areas.is_empty()).then(|| {
        areas
            .into_iter()
            .map(|(edges, holes)| (drawn(&edges), holes))
            .collect()
    })
}

fn drawn(edges: &[Edge]) -> Contour {
    Contour {
        segments: edges.iter().map(Edge::segment).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
        let corners = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
        let next = corners.iter().cycle().skip(1);
        Contour {
            segments: corners
                .iter()
                .zip(next)
                .map(|(&from, &to)| Segment::Line { from, to })
                .collect(),
        }
    }

    fn circle(center: Point, radius: f64) -> Contour {
        Contour {
            segments: vec![Segment::Arc {
                center,
                radius,
                start_deg: 0.0,
                end_deg: 360.0,
                clockwise: false,
            }],
        }
    }

    /// The copper of one area: its outer contour less its holes.
    fn area(area: &Area) -> f64 {
        let of = |c: &Contour| twice_area(&Ring::new(c, false).unwrap().edges) / 2.0;
        of(&area.0) - area.1.iter().map(of).sum::<f64>()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-9, "{a} != {b}");
    }

    #[test]
    fn holes_that_are_apart_stay_as_they_were() {
        let holes = [circle(p(3.0, 5.0), 1.0), square(6.0, 4.0, 8.0, 6.0)];
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &holes).is_none());
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &[]).is_none());
    }

    #[test]
    fn two_overlapping_circles_become_one_hole_of_their_arcs() {
        let holes = [circle(p(4.0, 5.0), 1.0), circle(p(5.0, 5.0), 1.0)];
        let found = separate(&square(0.0, 0.0, 10.0, 10.0), &holes).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.len(), 1);
        // The lens two unit circles one apart share is 2 pi / 3 - sqrt(3) / 2.
        let lens = 2.0 * PI / 3.0 - 3f64.sqrt() / 2.0;
        near(area(&found[0]), 100.0 - (2.0 * PI - lens));
        for segment in &found[0].1[0].segments {
            let Segment::Arc { center, radius, .. } = segment else {
                panic!("{segment:?}")
            };
            assert!(center.y == 5.0 && (center.x == 4.0 || center.x == 5.0));
            near(*radius, 1.0);
        }
    }

    #[test]
    fn holes_that_share_an_edge_or_lie_in_each_other_join() {
        let board = square(0.0, 0.0, 10.0, 10.0);
        let side_by_side = [square(2.0, 2.0, 4.0, 4.0), square(4.0, 2.0, 6.0, 4.0)];
        let nested = [square(2.0, 2.0, 6.0, 4.0), circle(p(4.0, 3.0), 0.5)];
        let twice = [square(2.0, 2.0, 6.0, 4.0), square(2.0, 2.0, 6.0, 4.0)];
        for holes in [side_by_side, nested, twice] {
            let found = separate(&board, &holes).unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].1.len(), 1);
            near(area(&found[0]), 92.0);
        }
    }

    #[test]
    fn a_hole_across_the_edge_becomes_a_notch() {
        let found = separate(
            &square(0.0, 0.0, 10.0, 10.0),
            &[circle(p(0.0, 5.0), 1.0), circle(p(20.0, 5.0), 1.0)],
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].1.is_empty());
        near(area(&found[0]), 100.0 - PI / 2.0);
    }

    #[test]
    fn copper_that_is_cut_off_is_an_area_of_its_own() {
        // Four bars around a 2 by 2 island, which has a hole of its own.
        let holes = [
            square(3.0, 3.0, 7.0, 4.0),
            square(3.0, 6.0, 7.0, 7.0),
            square(3.0, 3.0, 4.0, 7.0),
            square(6.0, 3.0, 7.0, 7.0),
            circle(p(5.0, 5.0), 0.5),
        ];
        let found = separate(&square(0.0, 0.0, 10.0, 10.0), &holes).unwrap();
        assert_eq!(found.len(), 2);
        near(area(&found[0]), 100.0 - 16.0);
        near(area(&found[1]), 4.0 - PI / 4.0);
        assert_eq!((found[0].1.len(), found[1].1.len()), (1, 1));
    }

    #[test]
    fn contours_without_an_area_are_left_as_read() {
        let flat = square(2.0, 2.0, 2.0, 4.0);
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &[flat]).is_none());
        let holes = [circle(p(2.0, 2.0), f64::NAN), circle(p(2.0, 2.0), 1.0)];
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &holes).is_none());
        // Nothing is left of an area that one hole covers.
        let all = [square(-1.0, -1.0, 11.0, 11.0)];
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &all).is_none());
    }
}
