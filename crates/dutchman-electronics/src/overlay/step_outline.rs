//! KiCad's STEP silkscreen outline, reproduced from KiCad's own exports of our CC0 boards.
//!
//! KiCad unites the raw stroke polygons of a silkscreen layer. Its STEP writer then
//! simplifies every ring: a greedy chord pass, then circles through short runs of the
//! surviving vertices. Knockout texts go through the same writer after their ink is cut from
//! the box. We measured these rules on KiCad 10 STEP exports of our own test boards only; see
//! docs/kicad-step-outline.md.
use super::{arcs, Coord, Geometry, LineString, MultiPolygon, Point, Polygon};
use geo::Validation;
use std::f64::consts::PI;

/// A raw vertex is left out when it lies closer than this to the replacing chord.
const CHORD: f64 = 0.003;
/// Every raw vertex under a circle lies closer than this to it.
const RADIAL: f64 = 0.003;
/// On the bottom side, a four-vertex circle whose raw vertices stray further than this
/// gives way to the circle one kept vertex later when that one fits closer.
const CLOSER: f64 = 0.002;
/// Each three-vertex circle of a run agrees with the run's circle to this (center and radius).
const LOCAL: f64 = 0.006;
/// A circle is extended past its first four vertices only by vertices this close to it.
const EXTEND: f64 = 0.0001;
/// Largest turn at a vertex inside a circle, in degrees.
const MAX_TURN_DEG: f64 = 46.0;
/// Longest over shortest chord inside one circle.
const MAX_RATIO: f64 = 4.0;
/// Fewest surviving vertices on one circle.
const MIN_VERTICES: usize = 4;
/// Rings with more vertices are left as they are; runs are bounded too.
const MAX_RING: usize = 20_000;
const MAX_RUN: usize = 256;
/// Vertices this close in height share the top row.
const SAME_ROW: f64 = 5e-7;

fn chord_distance(q: Coord, a: Coord, b: Coord) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length2 = dx * dx + dy * dy;
    let t = if length2 > 0.0 {
        (((q.x - a.x) * dx + (q.y - a.y) * dy) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (q.x - a.x - t * dx).hypot(q.y - a.y - t * dy)
}

#[derive(Clone, Copy, Debug)]
struct Circle {
    x: f64,
    y: f64,
    r: f64,
}

fn circle(a: Coord, b: Coord, c: Coord) -> Option<Circle> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-14 {
        return None;
    }
    let (a2, b2, c2) = (
        a.x * a.x + a.y * a.y,
        b.x * b.x + b.y * b.y,
        c.x * c.x + c.y * c.y,
    );
    let x = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let y = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let r = (a.x - x).hypot(a.y - y);
    (x.is_finite() && y.is_finite() && r.is_finite() && r > 0.0).then_some(Circle { x, y, r })
}

fn off(c: Circle, q: Coord) -> f64 {
    ((q.x - c.x).hypot(q.y - c.y) - c.r).abs()
}

/// One written edge, as indices into the ring (they may run past its length, wrapping).
#[derive(Debug)]
enum Edge {
    Line(usize),
    Arc {
        from: usize,
        middle: usize,
        circle: Circle,
    },
}

/// A ring in KiCad's direction, starting at KiCad's first vertex.
struct Ring<'a> {
    points: &'a [Coord],
    /// Bottom-side ink: overlapping circles go to the later run (see `CLOSER`).
    bottom: bool,
}

impl Ring<'_> {
    fn at(&self, k: usize) -> Option<Coord> {
        self.points.get(k.checked_rem(self.points.len())?).copied()
    }

    /// The greedy chord pass from the first vertex; the last index is the ring length.
    fn chords(&self) -> Option<Vec<usize>> {
        let n = self.points.len();
        let mut kept = vec![0];
        let mut i = 0;
        while i < n {
            let mut j = i + 1;
            while j < n && j - i < MAX_RUN {
                let (a, b) = (self.at(i)?, self.at(j + 1)?);
                let mut fits = true;
                for k in i + 1..=j {
                    if chord_distance(self.at(k)?, a, b) >= CHORD {
                        fits = false;
                        break;
                    }
                }
                if !fits {
                    break;
                }
                j += 1;
            }
            kept.push(j);
            i = j;
        }
        Some(kept)
    }

    /// The circle through the run's first, middle and last kept vertices, when the
    /// whole run qualifies.
    fn fit(&self, run: &[usize], base: bool) -> Option<Circle> {
        let (&first, &last) = (run.first()?, run.last()?);
        let middle = *run.get(run.len() / 2)?;
        let c = circle(self.at(first)?, self.at(middle)?, self.at(last)?)?;
        for k in first + 1..last {
            if off(c, self.at(k)?) >= RADIAL {
                return None;
            }
        }
        let (mut shortest, mut longest) = (f64::INFINITY, 0.0_f64);
        for pair in run.windows(2) {
            if let [a, b] = pair {
                let (p, q) = (self.at(*a)?, self.at(*b)?);
                let length = (q.x - p.x).hypot(q.y - p.y);
                shortest = shortest.min(length);
                longest = longest.max(length);
            }
        }
        if !(shortest > 0.0 && longest / shortest <= MAX_RATIO) {
            return None;
        }
        let mut sign = 0.0_f64;
        for triple in run.windows(3) {
            if let [a, b, d] = triple {
                let (u, v, w) = (self.at(*a)?, self.at(*b)?, self.at(*d)?);
                let cross = (v.x - u.x) * (w.y - v.y) - (v.y - u.y) * (w.x - v.x);
                if cross == 0.0 || cross * sign < 0.0 {
                    return None;
                }
                sign = cross;
                let turn = ((w.y - v.y).atan2(w.x - v.x) - (v.y - u.y).atan2(v.x - u.x) + PI)
                    .rem_euclid(2.0 * PI)
                    - PI;
                if turn.abs().to_degrees() > MAX_TURN_DEG {
                    return None;
                }
                if base {
                    let local = circle(u, v, w)?;
                    if (local.r - c.r).abs() >= LOCAL
                        || (local.x - c.x).hypot(local.y - c.y) >= LOCAL
                    {
                        return None;
                    }
                }
            }
        }
        Some(c)
    }

    /// How far the raw vertices under `run` stray from `c`.
    fn worst(&self, run: &[usize], c: Circle) -> Option<f64> {
        let (&first, &last) = (run.first()?, run.last()?);
        let mut worst = 0.0_f64;
        for k in first + 1..last {
            worst = worst.max(off(c, self.at(k)?));
        }
        Some(worst)
    }

    /// `run` as one circle: four kept vertices that pass the base test, then only
    /// vertices on that same circle.
    fn arc(&self, run: &[usize]) -> Option<Circle> {
        let base_run = run.get(..MIN_VERTICES)?;
        let base = self.fit(base_run, true)?;
        if run.len() == MIN_VERTICES {
            return Some(base);
        }
        for &k in run.get(MIN_VERTICES..)? {
            if off(base, self.at(k)?) >= EXTEND {
                return None;
            }
        }
        self.fit(run, false)
    }

    /// KiCad's written edges for the kept vertices, in order, closing the ring.
    fn edges(&self, kept: &[usize]) -> Option<Vec<Edge>> {
        let last = kept.len().checked_sub(1)?;
        let mut out = Vec::new();
        let mut a = 0;
        while a < last {
            let mut best = None;
            let mut b = a + MIN_VERTICES - 1;
            while b <= last && b - a <= MAX_RUN {
                match self.arc(kept.get(a..=b)?) {
                    Some(c) => best = Some((b, c)),
                    None if best.is_some() => break,
                    None => {}
                }
                b += 1;
            }
            // Of two four-vertex circles one kept vertex apart, KiCad keeps the later one on
            // the bottom side when the earlier strays past `CLOSER` and the later fits closer.
            if self.bottom && best.is_some() {
                let base = kept.get(a..a + MIN_VERTICES)?;
                let stray = self.arc(base).and_then(|c| self.worst(base, c));
                let next = kept.get(a + 1..=a + MIN_VERTICES);
                if let (Some(stray), Some(next)) = (stray, next) {
                    if stray > CLOSER {
                        if let Some(closer) = self.arc(next).and_then(|c| self.worst(next, c)) {
                            if closer < stray {
                                best = None;
                            }
                        }
                    }
                }
            }
            match best {
                Some((b, circle)) => {
                    out.push((
                        a,
                        b,
                        Edge::Arc {
                            from: *kept.get(a)?,
                            middle: *kept.get((a + b).div_ceil(2))?,
                            circle,
                        },
                    ));
                    a = b;
                }
                None => {
                    out.push((a, a + 1, Edge::Line(*kept.get(a)?)));
                    a += 1;
                }
            }
        }
        // An arc running through the first vertex is written as one circle.
        let seam = match (out.last(), out.first()) {
            (Some((a0, _, Edge::Arc { .. })), Some((_, b1, Edge::Arc { .. }))) if out.len() > 2 => {
                Some((*a0, *b1))
            }
            _ => None,
        };
        if let Some((a0, b1)) = seam {
            {
                let n = self.points.len();
                let mut joined = kept.get(a0..last)?.to_vec();
                for &k in kept.get(..=b1)? {
                    joined.push(k.checked_add(n)?);
                }
                if let Some(circle) = self.arc(&joined) {
                    let from = *joined.first()?;
                    let middle = *joined.get(joined.len() / 2)?;
                    out.pop();
                    let mut merged = vec![(
                        a0,
                        b1,
                        Edge::Arc {
                            from,
                            middle,
                            circle,
                        },
                    )];
                    merged.extend(out.into_iter().skip(1));
                    return Some(merged.into_iter().map(|(_, _, e)| e).collect());
                }
            }
        }
        Some(out.into_iter().map(|(_, _, e)| e).collect())
    }
}

/// The written edges as a closed ring of points, arcs followed at the drawing chord.
fn draw(ring: &Ring, edges: &[Edge], geometry: &Geometry) -> Option<Vec<Coord>> {
    let mut out = Vec::new();
    let count = edges.len();
    for (i, edge) in edges.iter().enumerate() {
        match *edge {
            Edge::Line(from) => out.push(ring.at(from)?),
            Edge::Arc {
                from,
                middle,
                circle: c,
            } => {
                let to = match edges.get((i + 1) % count)? {
                    Edge::Line(k) | Edge::Arc { from: k, .. } => ring.at(*k)?,
                };
                let (p, m) = (ring.at(from)?, ring.at(middle)?);
                let start = (p.y - c.y).atan2(p.x - c.x);
                let full = (to.y - c.y).atan2(to.x - c.x) - start;
                let ccw = full.rem_euclid(2.0 * PI);
                let through = ((m.y - c.y).atan2(m.x - c.x) - start).rem_euclid(2.0 * PI);
                let ccw = if ccw <= 1e-12 { 2.0 * PI } else { ccw };
                let sweep = if through < ccw { ccw } else { ccw - 2.0 * PI };
                let center = Point { x: c.x, y: c.y };
                arcs::record(center, c.r);
                let steps = geometry.arc_steps(c.r, sweep.to_degrees());
                out.push(p);
                for k in 1..steps {
                    let angle = start + sweep * (k as f64) / (steps as f64);
                    out.push(Coord {
                        x: c.x + c.r * angle.cos(),
                        y: c.y + c.r * angle.sin(),
                    });
                }
            }
        }
    }
    Some(out)
}

fn signed_area(points: &[Coord]) -> f64 {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<f64>()
        / 2.0
}

/// One ring as KiCad's STEP writes it. Outlines run clockwise and holes counter-clockwise
/// (Y up), starting next to the topmost vertex. `knockout` marks a knockout text's shape,
/// whose holes are the ink. `None` leaves the ring as it was.
fn written(
    ring: &LineString,
    hole: bool,
    knockout: bool,
    bottom: bool,
    geometry: &Geometry,
) -> Option<Vec<Coord>> {
    let mut points: Vec<Coord> = ring.0.clone();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    let n = points.len();
    if !(MIN_VERTICES..=MAX_RING).contains(&n)
        || points.iter().any(|p| !(p.x.is_finite() && p.y.is_finite()))
    {
        return None;
    }
    let area = signed_area(&points);
    if (area > 0.0) != hole {
        points.reverse();
    }
    let top = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let in_row = |k: usize| points.get(k % n).is_some_and(|p| top - p.y <= SAME_ROW);
    // KiCad's ring begins after the top row that holds the leftmost topmost vertex:
    // find that vertex, then the end of its row in ring order.
    let mut last_top = (0..n).filter(|&k| in_row(k)).min_by(|&i, &j| {
        let (x, y) = (
            points.get(i).map_or(0.0, |p| p.x),
            points.get(j).map_or(0.0, |p| p.x),
        );
        x.total_cmp(&y)
    })?;
    let mut steps = 0;
    while in_row(last_top + 1) && steps < n {
        last_top = (last_top + 1) % n;
        steps += 1;
    }
    // Measured: a ring around ink (an outline, or a knockout's hole) starts two vertices
    // before the end of the top row; a ring around a gap in the ink starts at it.
    let first = if hole != knockout {
        last_top
    } else {
        (last_top + n - 2) % n
    };
    points.rotate_left(first);
    let ring = Ring {
        points: &points,
        bottom,
    };
    let kept = ring.chords()?;
    let edges = ring.edges(&kept)?;
    let mut out = draw(&ring, &edges, geometry)?;
    // A ring that its circles would make cross itself (a drill leaving a sliver of a stroke)
    // is written with straight edges only (the drilled "J" of our CC0 silk-clip-drill board).
    if !Polygon::new(LineString::from(out.clone()), vec![]).is_valid() {
        out = kept
            .iter()
            .take(kept.len().saturating_sub(1))
            .map(|&k| ring.at(k))
            .collect::<Option<Vec<_>>>()?;
    }
    if out.len() < 3 {
        return None;
    }
    if signed_area(&out) < 0.0 {
        out.reverse();
    }
    Some(out)
}

/// The united silkscreen stroke ink, or the united knockout boxes with their ink cut out
/// (`knockout`), as KiCad's STEP writer simplifies it.
pub(super) fn step_outline(
    shape: &MultiPolygon,
    knockout: bool,
    bottom: bool,
    geometry: &Geometry,
) -> MultiPolygon {
    let finite = |r: &LineString| r.0.iter().all(|p| p.x.is_finite() && p.y.is_finite());
    if !shape
        .0
        .iter()
        .all(|p| finite(p.exterior()) && p.interiors().iter().all(finite))
    {
        return shape.clone();
    }
    let polygons = shape
        .0
        .iter()
        .map(|p| {
            let exterior = written(p.exterior(), false, knockout, bottom, geometry)
                .map(LineString::from)
                .unwrap_or_else(|| p.exterior().clone());
            let holes = p
                .interiors()
                .iter()
                .map(|h| {
                    written(h, true, knockout, bottom, geometry)
                        .map(|mut r| {
                            r.reverse();
                            LineString::from(r)
                        })
                        .unwrap_or_else(|| h.clone())
                })
                .collect();
            Polygon::new(exterior, holes)
        })
        .collect();
    super::spatial::union(&MultiPolygon::new(polygons))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry() -> Geometry {
        Geometry {
            chord: 0.0005,
            min_sides: super::super::MIN_CIRCLE_SIDES,
            pad_sides: super::super::MIN_CIRCLE_SIDES,
        }
    }

    fn ring(points: &[(f64, f64)]) -> LineString {
        LineString::from(
            points
                .iter()
                .map(|&(x, y)| Coord { x, y })
                .collect::<Vec<_>>(),
        )
    }

    /// Largest distance of a written ring's points from a circle, and how many lie on it.
    fn on_circle(points: &[Coord], cx: f64, cy: f64, r: f64) -> usize {
        points
            .iter()
            .filter(|p| ((p.x - cx).hypot(p.y - cy) - r).abs() < 1e-5)
            .count()
    }

    #[test]
    fn four_concyclic_vertices_become_one_circle() {
        // The inner top of a default-font "2" (KiCad 10 export of our CC0 stk-4layer board,
        // pen 0.125 mm): an isosceles trapezoid, so its four corners share one circle of
        // radius 0.317422 mm that bulges 0.0176 mm above the straight middle edge.
        let hook = [
            (109.741519, -124.602051),
            (109.701073, -124.561605),
            (109.628101, -124.525119),
            (109.419516, -124.525119),
            (109.346544, -124.561605),
            (109.313271, -124.594878),
            (109.2, -124.9),
            (109.9, -124.9),
        ];
        let out = written(&ring(&hook), false, false, false, &geometry()).unwrap();
        let (cx, cy, r) = (109.523809, -124.824919, 0.317422);
        assert!(on_circle(&out, cx, cy, r) >= 8, "{out:?}");
        // KiCad's highest exported point there is (109.540898, -124.507957); the straight
        // edge it replaces is at y = -124.525119.
        let top = out.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        assert!(top > -124.5081 && top <= cy + r + 1e-6, "apex {top}");
    }

    #[test]
    fn a_knockout_hole_is_written_like_the_ink_outline_it_cuts() {
        // Our CC0 silk-plain-O and silk-knockout-O boards differ only in the knockout flag;
        // KiCad 10.0.8 writes the knockout's ink hole with the plain text outline's circles.
        let hook = ring(&[
            (109.741519, -124.602051),
            (109.701073, -124.561605),
            (109.628101, -124.525119),
            (109.419516, -124.525119),
            (109.346544, -124.561605),
            (109.313271, -124.594878),
            (109.2, -124.9),
            (109.9, -124.9),
        ]);
        let same = |a: &[Coord], b: &[Coord]| {
            a.len() == b.len()
                && a.iter()
                    .all(|p| b.iter().any(|q| (p.x - q.x).hypot(p.y - q.y) < 1e-9))
        };
        let outline = written(&hook, false, false, false, &geometry()).unwrap();
        let hole = written(&hook, true, true, false, &geometry()).unwrap();
        assert!(same(&outline, &hole), "{outline:?} {hole:?}");
        // A plain text's hole starts at the end of the top row and keeps no circle here.
        let plain_hole = written(&hook, true, false, false, &geometry()).unwrap();
        assert!(!same(&outline, &plain_hole));
        assert_eq!(plain_hole.len(), 8);
    }

    #[test]
    fn corners_and_long_sides_stay_lines() {
        // A rectangle's corners are concyclic too, but turn 90 degrees.
        let square = [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)];
        let out = written(&ring(&square), false, false, false, &geometry()).unwrap();
        assert_eq!(out.len(), 4, "{out:?}");
        // A line's long side with one cap facet at each end: concyclic, gentle turns,
        // but the chords differ by far more than four times.
        let side = [
            (-0.0342, 0.0034),
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0342, 0.0034),
            (5.0, -0.35),
            (0.0, -0.35),
        ];
        let out = written(&ring(&side), false, false, false, &geometry()).unwrap();
        assert_eq!(out.len(), 6, "{out:?}");
    }

    #[test]
    fn chord_pass_drops_vertices_within_three_microns_only() {
        let points = [
            (0.0, 0.0),
            (0.0, 1.0),
            (0.5, 1.0029),
            (1.0, 1.0),
            (1.0, 0.0),
            (0.5, -0.0031),
        ];
        let out = written(&ring(&points), false, false, false, &geometry()).unwrap();
        assert!(!out.iter().any(|p| (p.y - 1.0029).abs() < 1e-9));
        assert!(out.iter().any(|p| (p.y + 0.0031).abs() < 1e-9));
    }

    #[test]
    fn hostile_rings_are_left_alone() {
        for bad in [
            vec![(0.0, 0.0), (f64::NAN, 1.0), (1.0, 1.0), (1.0, 0.0)],
            vec![(0.0, 0.0), (1.0, 1.0)],
        ] {
            let shape = MultiPolygon::new(vec![Polygon::new(ring(&bad), vec![])]);
            let out = step_outline(&shape, false, false, &geometry());
            assert!(out.0.len() <= shape.0.len());
        }
    }
}
