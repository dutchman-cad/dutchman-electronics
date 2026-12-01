//! KiCad's STEP silkscreen outline, reproduced from KiCad's own exports of our CC0 boards.
//!
//! KiCad unites the raw stroke polygons of a silkscreen layer. Its STEP writer then
//! simplifies every ring: a greedy chord pass, then circles through runs of the surviving
//! vertices. Knockout texts go through the same writer after their ink is cut from the box.
//! We measured these rules on KiCad 10 STEP exports of our own test boards and of
//! CC0 probe polygons that differ by one number; see docs/kicad-step-outline.md.
use super::{arcs, Coord, Geometry, LineString, MultiPolygon, Point, Polygon};
use geo::{BooleanOps, BoundingRect, Rect, Validation};
use std::f64::consts::PI;

/// A raw vertex is left out when it lies closer than this to the replacing chord.
const CHORD: f64 = 0.003;
/// Every vertex of a circle after its first three lies this close to the circle through them.
const ALONG: f64 = 0.001;
/// Every chord of a circle lies within this factor of the circle's first chord.
const MAX_RATIO: f64 = 5.0;
/// Largest turn at a vertex inside a circle, in degrees.
const MAX_TURN_DEG: f64 = 46.0;
/// A turn of this much or more, in degrees, keeps a circle only where both of its chords
/// are shorter than `LONG_CHORD`.
const SHARP_TURN_DEG: f64 = 30.0;
const LONG_CHORD: f64 = 0.1;
/// Fewest surviving vertices on one circle.
const MIN_VERTICES: usize = 4;
/// The circle pass starts this many raw vertices before the chord pass's start.
const CIRCLE_LEAD: usize = 3;
/// Rings with more vertices are left as they are; runs are bounded too.
const MAX_RING: usize = 20_000;
const MAX_RUN: usize = 256;
/// Vertices this close in height share the top row.
const SAME_ROW: f64 = 5e-7;
/// A cut ring's vertex this close to a ring's circle-pass start is that start.
const SAME_VERTEX: f64 = 1e-6;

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

fn length(a: Coord, b: Coord) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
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

/// A ring in KiCad's direction, starting where KiCad's circle pass starts.
struct Ring<'a> {
    points: &'a [Coord],
}

/// The greedy chord pass from the first vertex; the last index is the ring length.
fn chords(points: &[Coord]) -> Option<Vec<usize>> {
    let n = points.len();
    let at = |k: usize| points.get(k.checked_rem(n)?).copied();
    let mut kept = vec![0];
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        while j < n && j - i < MAX_RUN {
            let (a, b) = (at(i)?, at(j + 1)?);
            let mut fits = true;
            for k in i + 1..=j {
                if chord_distance(at(k)?, a, b) >= CHORD {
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

impl Ring<'_> {
    fn at(&self, k: usize) -> Option<Coord> {
        self.points.get(k.checked_rem(self.points.len())?).copied()
    }

    /// The circle KiCad writes for the run of kept vertices `run`, when the run qualifies:
    /// the vertices after the first three lie on the circle through those three, every chord
    /// is within `MAX_RATIO` of the first, and the ring turns the same way at every inner
    /// vertex, gently (`MAX_TURN_DEG`, `SHARP_TURN_DEG`). The circle written goes through the
    /// run's first, middle (the earlier of two) and last vertices.
    fn arc(&self, run: &[usize]) -> Option<Circle> {
        if run.len() < MIN_VERTICES {
            return None;
        }
        let points = run
            .iter()
            .map(|&k| self.at(k))
            .collect::<Option<Vec<_>>>()?;
        let (p0, p1, p2) = (*points.first()?, *points.get(1)?, *points.get(2)?);
        let start = circle(p0, p1, p2)?;
        if points.iter().skip(3).any(|&q| off(start, q) > ALONG) {
            return None;
        }
        let chords: Vec<f64> = points
            .windows(2)
            .map(|w| match w {
                [a, b] => length(*a, *b),
                _ => 0.0,
            })
            .collect();
        let first = *chords.first()?;
        if first.is_nan()
            || first <= 0.0
            || chords
                .iter()
                .any(|&c| c > MAX_RATIO * first || c * MAX_RATIO < first)
        {
            return None;
        }
        let mut sign = 0.0_f64;
        for (i, triple) in points.windows(3).enumerate() {
            if let [u, v, w] = triple {
                let cross = (v.x - u.x) * (w.y - v.y) - (v.y - u.y) * (w.x - v.x);
                if cross == 0.0 || cross * sign < 0.0 {
                    return None;
                }
                sign = cross;
                let turn = ((w.y - v.y).atan2(w.x - v.x) - (v.y - u.y).atan2(v.x - u.x) + PI)
                    .rem_euclid(2.0 * PI)
                    - PI;
                let turn = turn.abs().to_degrees();
                if turn > MAX_TURN_DEG {
                    return None;
                }
                let longest = chords
                    .get(i)
                    .copied()
                    .unwrap_or(0.0)
                    .max(chords.get(i + 1).copied().unwrap_or(0.0));
                if turn >= SHARP_TURN_DEG && longest >= LONG_CHORD {
                    return None;
                }
            }
        }
        let middle = *points.get((points.len() - 1) / 2)?;
        circle(p0, middle, *points.last()?)
    }

    /// KiCad's written edges for the kept vertices, in order, closing the ring. A circle is
    /// grown as far as it qualifies; the edge after a circle is always a line. A circle that
    /// reaches the end of the ring may run on over the lines the ring began with.
    fn edges(&self, kept: &[usize]) -> Option<Vec<Edge>> {
        let last = kept.len().checked_sub(1)?;
        let n = self.points.len();
        // Kept position `i` as a ring index; past `last` it wraps onto the ring's start.
        let index = |i: usize| -> Option<usize> {
            if i <= last {
                kept.get(i).copied()
            } else {
                kept.get(i - last)?.checked_add(n)
            }
        };
        let mut out: Vec<(usize, Edge)> = Vec::new();
        let mut a = 0;
        while a < last {
            // Over the ring's start a circle may only cover the lines before the first circle.
            let first_arc = out.iter().find_map(|(s, e)| match e {
                Edge::Arc { .. } => Some(*s),
                Edge::Line(_) => None,
            });
            let limit = last + first_arc.unwrap_or(0);
            let mut best = None;
            let mut b = a + MIN_VERTICES - 1;
            while b <= limit && b - a <= MAX_RUN {
                let run = (a..=b).map(index).collect::<Option<Vec<_>>>()?;
                match self.arc(&run) {
                    Some(c) => best = Some((b, c, run)),
                    None if best.is_some() => break,
                    None => {}
                }
                b += 1;
            }
            match best {
                Some((b, circle, run)) => {
                    let edge = Edge::Arc {
                        from: *run.first()?,
                        middle: *run.get((run.len() - 1) / 2)?,
                        circle,
                    };
                    if b > last {
                        let cut = b - last;
                        out.retain(|(s, _)| *s >= cut);
                        out.push((a, edge));
                        break;
                    }
                    out.push((a, edge));
                    a = b;
                    if a < last {
                        out.push((a, Edge::Line(index(a)?)));
                        a += 1;
                    }
                }
                None => {
                    out.push((a, Edge::Line(index(a)?)));
                    a += 1;
                }
            }
        }
        // A circle that runs into the start and the one that runs out of it are written as
        // one circle when the two together still qualify.
        let seam = match (out.last(), out.first()) {
            (Some((a0, Edge::Arc { .. })), Some((0, Edge::Arc { .. }))) if out.len() > 2 => {
                out.get(1).map(|(b1, _)| (*a0, *b1))
            }
            _ => None,
        };
        if let Some((a0, b1)) = seam {
            let mut joined = (a0..=last).map(index).collect::<Option<Vec<_>>>()?;
            for i in 1..=b1 {
                joined.push(index(i)?.checked_add(n)?);
            }
            if let Some(circle) = self.arc(&joined) {
                let from = *joined.first()?;
                let middle = *joined.get((joined.len() - 1) / 2)?;
                out.pop();
                let mut merged = vec![Edge::Arc {
                    from,
                    middle,
                    circle,
                }];
                merged.extend(out.into_iter().skip(1).map(|(_, e)| e));
                return Some(merged);
            }
        }
        Some(out.into_iter().map(|(_, e)| e).collect())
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

/// Where KiCad's chord pass starts: right after the top row of an outline; at the end of a
/// hole's top row, or right after it when that row is one vertex. Where several rows are
/// equally high we take the leftmost, except that of several one-vertex tops KiCad takes
/// the rightmost. (Measured on our CC0 boards; see docs/kicad-step-outline.md.)
fn chord_start(points: &[Coord], hole: bool) -> Option<usize> {
    let n = points.len();
    let top = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let in_row = |k: usize| points.get(k % n).is_some_and(|p| top - p.y <= SAME_ROW);
    let x = |k: usize| points.get(k).map_or(0.0, |p| p.x);
    let tops: Vec<usize> = (0..n).filter(|&k| in_row(k)).collect();
    let lone = |k: usize| !in_row(k + n - 1) && !in_row(k + 1);
    let mut end = if tops.len() > 1 && tops.iter().all(|&k| lone(k)) {
        *tops.iter().max_by(|&&i, &&j| x(i).total_cmp(&x(j)))?
    } else {
        *tops.iter().min_by(|&&i, &&j| x(i).total_cmp(&x(j)))?
    };
    let mut steps = 0;
    while in_row(end + 1) && steps < n {
        end = (end + 1) % n;
        steps += 1;
    }
    let row = (0..n).take_while(|&k| in_row(end + n - k)).count();
    Some(if hole && row >= 2 { end } else { (end + 1) % n })
}

/// A ring after KiCad's chord pass: outlines clockwise and holes counter-clockwise (Y up),
/// starting where the circle pass starts. `knockout` marks a knockout text's shape, whose
/// holes are the ink: a ring around ink starts as an outline does, a ring around a gap in
/// the ink as a hole does. `None` leaves the ring as it was.
fn chorded(ring: &LineString, hole: bool, knockout: bool) -> Option<Vec<Coord>> {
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
    if (signed_area(&points) > 0.0) != hole {
        points.reverse();
    }
    let start = chord_start(&points, hole != knockout)?;
    points.rotate_left(start);
    let kept = chords(&points)?;
    // The circle pass starts at the first kept vertex at most `CIRCLE_LEAD` raw vertices
    // before the chord pass's start.
    let lead = n.saturating_sub(CIRCLE_LEAD);
    let inner = kept.get(..kept.len().saturating_sub(1))?;
    let shift = inner.iter().position(|&k| k >= lead).unwrap_or(0);
    inner
        .iter()
        .cycle()
        .skip(shift)
        .take(inner.len())
        .map(|&k| points.get(k).copied())
        .collect()
}

/// A chorded ring (every vertex kept, starting where the circle pass starts) as KiCad's STEP
/// writer writes it, counter-clockwise. `None` when it is degenerate.
fn circled(points: &[Coord], geometry: &Geometry) -> Option<Vec<Coord>> {
    let n = points.len();
    if !(3..=MAX_RING).contains(&n) {
        return None;
    }
    let kept: Vec<usize> = (0..=n).collect();
    let ring = Ring { points };
    let edges = ring.edges(&kept)?;
    let mut out = draw(&ring, &edges, geometry)?;
    // A ring that its circles would make cross itself (a drill leaving a sliver of a stroke)
    // is written with straight edges only (the drilled "J" of our CC0 silk-clip-drill board).
    if !Polygon::new(LineString::from(out.clone()), vec![]).is_valid() {
        out = points.to_vec();
    }
    if out.len() < 3 {
        return None;
    }
    if signed_area(&out) < 0.0 {
        out.reverse();
    }
    Some(out)
}

/// One ring as KiCad's STEP writer writes it, counter-clockwise. `None` leaves the ring as it
/// was.
#[cfg(test)]
fn written(
    ring: &LineString,
    hole: bool,
    knockout: bool,
    geometry: &Geometry,
) -> Option<Vec<Coord>> {
    circled(&chorded(ring, hole, knockout)?, geometry)
}

/// A ring of a drill-cut piece in KiCad's direction, starting at the circle-pass start of the
/// ring it was cut from (`starts`). A piece without one starts as an uncut ring would, counting
/// every vertex as kept.
fn restarted(
    ring: &LineString,
    hole: bool,
    knockout: bool,
    starts: &[Coord],
) -> Option<Vec<Coord>> {
    let mut points: Vec<Coord> = ring.0.clone();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    let n = points.len();
    if n < 3 || points.iter().any(|p| !(p.x.is_finite() && p.y.is_finite())) {
        return None;
    }
    if (signed_area(&points) > 0.0) != hole {
        points.reverse();
    }
    let same =
        |a: &Coord, b: &Coord| (a.x - b.x).abs() < SAME_VERTEX && (a.y - b.y).abs() < SAME_VERTEX;
    let first = match points
        .iter()
        .position(|p| starts.iter().any(|s| same(p, s)))
    {
        Some(k) => k,
        None => (chord_start(&points, hole != knockout)? + n - CIRCLE_LEAD.min(n - 1)) % n,
    };
    points.rotate_left(first);
    Some(points)
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.min().x <= b.max().x
        && b.min().x <= a.max().x
        && a.min().y <= b.max().y
        && b.min().y <= a.max().y
}

/// The united silkscreen stroke ink, or the united knockout boxes with their ink cut out
/// (`knockout`), as KiCad's STEP writer writes it after cutting `drills` from it: the chord pass runs on the uncut ink, the drills are cut from the chorded rings,
/// and the circle pass runs on the cut rings (our CC0 one-thru-hole-pads and zone-thermal
/// boards: KiCad's cut points lie on the chords, not on the stroke sides).
pub(super) fn step_outline(
    shape: &MultiPolygon,
    knockout: bool,
    drills: &MultiPolygon,
    geometry: &Geometry,
) -> MultiPolygon {
    let finite = |r: &LineString| r.0.iter().all(|p| p.x.is_finite() && p.y.is_finite());
    if !shape
        .0
        .iter()
        .chain(drills.0.iter())
        .all(|p| finite(p.exterior()) && p.interiors().iter().all(finite))
    {
        return shape.clone();
    }
    let mut polygons = Vec::new();
    for p in &shape.0 {
        let exterior = chorded(p.exterior(), false, knockout);
        let holes: Vec<Option<Vec<Coord>>> = p
            .interiors()
            .iter()
            .map(|h| chorded(h, true, knockout))
            .collect();
        let near: Vec<Polygon> = match p.bounding_rect() {
            Some(bounds) => drills
                .0
                .iter()
                .filter(|d| d.bounding_rect().is_some_and(|b| overlaps(b, bounds)))
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        let written = |ring: Option<Vec<Coord>>, original: &LineString, hole: bool| {
            ring.and_then(|r| circled(&r, geometry))
                .map(|mut r| {
                    if hole {
                        r.reverse();
                    }
                    LineString::from(r)
                })
                .unwrap_or_else(|| original.clone())
        };
        if near.is_empty() {
            let holes = holes
                .into_iter()
                .zip(p.interiors())
                .map(|(h, original)| written(h, original, true))
                .collect();
            polygons.push(Polygon::new(written(exterior, p.exterior(), false), holes));
            continue;
        }
        let starts: Vec<Coord> = exterior
            .iter()
            .chain(holes.iter().flatten())
            .filter_map(|r| r.first().copied())
            .collect();
        let ring = |r: Option<Vec<Coord>>, original: &LineString| {
            r.map(LineString::from).unwrap_or_else(|| original.clone())
        };
        let chorded_polygon = Polygon::new(
            ring(exterior, p.exterior()),
            holes
                .into_iter()
                .zip(p.interiors())
                .map(|(h, original)| ring(h, original))
                .collect(),
        );
        let cut = MultiPolygon::new(vec![chorded_polygon]).difference(&MultiPolygon::new(near));
        for piece in cut.0 {
            let holes = piece
                .interiors()
                .iter()
                .map(|h| written(restarted(h, true, knockout, &starts), h, true))
                .collect();
            let exterior = written(
                restarted(piece.exterior(), false, knockout, &starts),
                piece.exterior(),
                false,
            );
            polygons.push(Polygon::new(exterior, holes));
        }
    }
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

    /// How many of a written ring's points lie on a circle.
    fn on_circle(points: &[Coord], cx: f64, cy: f64, r: f64) -> usize {
        points
            .iter()
            .filter(|p| ((p.x - cx).hypot(p.y - cy) - r).abs() < 1e-5)
            .count()
    }

    type Points = Vec<(f64, f64)>;

    /// One CC0 probe polygon (fixtures/kicad/silk_arc_probe.py): a chain of vertices on a
    /// circle of radius `r` about (0, r), with the given steps in degrees between them and
    /// `off` added to the radius of each, closed by two corners 1.2 mm above the circle's top.
    /// Returns the polygon and its chain.
    fn probe(r: f64, steps: &[f64], off: &[f64]) -> (Points, Points) {
        let mut angle = steps.iter().sum::<f64>() / 2.0;
        let mut chain = Vec::new();
        for k in 0..=steps.len() {
            let a = (angle - 90.0).to_radians();
            let rr = r + off.get(k).copied().unwrap_or(0.0);
            chain.push((rr * a.cos(), r + rr * a.sin()));
            angle -= steps.get(k).copied().unwrap_or(0.0);
        }
        let top = r + 1.2;
        let (first, last) = (chain[0], chain[chain.len() - 1]);
        let mut points = vec![(last.0, top), (first.0, top)];
        points.extend(chain.iter().copied());
        (points, chain)
    }

    /// Whether KiCad's writer turns the whole probe chain into one circle.
    fn one_circle(r: f64, steps: &[f64], off: &[f64]) -> bool {
        let (points, chain) = probe(r, steps, off);
        let out = written(&ring(&points), false, false, &geometry()).unwrap();
        // Only a written circle adds points on the probe circle (the moved vertex is never
        // one the written circle goes through); with three steps it can only be the whole
        // chain.
        on_circle(&out, 0.0, r, r) > chain.len()
    }

    /// Whether the written ring goes straight between `a` and `b` (either way round);
    /// `None` when `a` is not on it.
    fn follows(out: &[Coord], a: (f64, f64), b: (f64, f64)) -> Option<bool> {
        let same = |p: &Coord, q: (f64, f64)| (p.x - q.0).abs() < 1e-9 && (p.y - q.1).abs() < 1e-9;
        let i = out.iter().position(|p| same(p, a))?;
        let n = out.len();
        Some(same(&out[(i + 1) % n], b) || same(&out[(i + n - 1) % n], b))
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
        let out = written(&ring(&hook), false, false, &geometry()).unwrap();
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
        let outline = written(&hook, false, false, &geometry()).unwrap();
        let hole = written(&hook, true, true, &geometry()).unwrap();
        assert!(same(&outline, &hole), "{outline:?} {hole:?}");
    }

    #[test]
    fn corners_and_long_sides_stay_lines() {
        // A rectangle's corners are concyclic too, but turn 90 degrees.
        let square = [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)];
        let out = written(&ring(&square), false, false, &geometry()).unwrap();
        assert_eq!(out.len(), 4, "{out:?}");
        // A line's long side with one cap facet at each end: concyclic, gentle turns,
        // but the long side is far more than five times the first facet.
        let side = [
            (-0.0342, 0.0034),
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0342, 0.0034),
            (5.0, -0.35),
            (0.0, -0.35),
        ];
        let out = written(&ring(&side), false, false, &geometry()).unwrap();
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
        let out = written(&ring(&points), false, false, &geometry()).unwrap();
        assert!(!out.iter().any(|p| (p.y - 1.0029).abs() < 1e-9));
        assert!(out.iter().any(|p| (p.y + 0.0031).abs() < 1e-9));
    }

    #[test]
    fn later_vertices_lie_within_a_micron_of_the_first_three() {
        // Probe: four vertices 12 degrees apart on a 0.5 mm circle, the third moved outward.
        // KiCad wrote one circle for 0.000338 mm and lines for 0.00034 mm; the fourth vertex
        // then lies 0.001 mm off the circle through the first three.
        assert!(one_circle(
            0.5,
            &[12.0, 12.0, 12.0],
            &[0.0, 0.0, 0.0003, 0.0]
        ));
        assert!(!one_circle(
            0.5,
            &[12.0, 12.0, 12.0],
            &[0.0, 0.0, 0.0004, 0.0]
        ));
        // A short last chord moves the fourth vertex less: 0.0005 mm still is one circle.
        assert!(one_circle(
            0.5,
            &[12.0, 12.0, 6.0],
            &[0.0, 0.0, 0.0005, 0.0]
        ));
    }

    #[test]
    fn chords_stay_within_five_times_the_first() {
        // Probe: the left side of a default-font "J" on our CC0 text-strings board is one
        // circle of radius 0.7805 mm over a 0.553 mm straight stem; its first chord is the
        // 0.126 mm bottom curve, so the stem is 4.4 times it and the 0.029 mm cap facet
        // a quarter of it. Run the other way the stem is 19 times the first chord.
        assert!(one_circle(0.7805, &[9.282, 41.504, 2.151], &[]));
        assert!(!one_circle(0.7805, &[2.151, 41.504, 9.282], &[]));
        assert!(one_circle(0.8, &[4.0, 20.0, 4.0], &[]));
        assert!(!one_circle(0.8, &[4.0, 20.4, 4.0], &[]));
    }

    #[test]
    fn sharp_turns_need_short_chords() {
        // Probe: equal 40 degree steps make one circle while the chords are under 0.1 mm
        // (radius 0.146 mm) and lines from radius 0.147 mm on; 29 degree steps make a circle at
        // any radius, 30 degree steps with long chords do not, and no turn passes 46 degrees.
        assert!(one_circle(0.146, &[40.0, 40.0, 40.0], &[]));
        assert!(!one_circle(0.147, &[40.0, 40.0, 40.0], &[]));
        assert!(one_circle(2.0, &[29.0, 29.0, 29.0], &[]));
        assert!(!one_circle(0.5, &[32.0, 32.0, 32.0], &[]));
        assert!(one_circle(0.08, &[46.0, 46.0, 46.0], &[]));
        assert!(!one_circle(0.08, &[50.0, 50.0, 50.0], &[]));
    }

    #[test]
    fn a_line_follows_every_circle() {
        // Probe: steps of 4, 24, 20 and 20 degrees on a 0.8 mm circle. The 24 degree chord is
        // six times the first, so no circle starts at the first vertex; the first edge stays a
        // line and one circle runs from the second vertex to the last.
        let (points, chain) = probe(0.8, &[4.0, 24.0, 20.0, 20.0], &[]);
        let out = written(&ring(&points), false, false, &geometry()).unwrap();
        assert_eq!(follows(&out, chain[0], chain[1]), Some(true));
        assert_eq!(follows(&out, chain[1], chain[2]), Some(false));
        assert!(on_circle(&out, 0.0, 0.8, 0.8) > 8);
    }

    #[test]
    fn drills_are_cut_from_the_chorded_ink() {
        // The reference "J" of our CC0 one-thru-hole-pads board as KiCad 10 unites its strokes
        // (KiCad's own polygon, Y up), and the 0.8 mm drill of the pad under it: 24 sides
        // about (125, -115), corners at 7.5 + 15k degrees. KiCad's STEP export cuts the drill
        // where its edges cross the chord from (124.651667, -114.309726) to (124.649467,
        // -115.233331), not where they cross the stem's side at x = 124.651667.
        let j = [
            (124.618335, -114.247366),
            (124.639027, -114.268058),
            (124.650226, -114.295094),
            (124.651667, -114.309726),
            (124.651667, -115.216869),
            (124.650937, -115.224275),
            (124.651078, -115.226250),
            (124.650487, -115.228847),
            (124.650226, -115.231501),
            (124.649467, -115.233331),
            (124.647818, -115.240587),
            (124.587341, -115.422014),
            (124.581347, -115.435440),
            (124.579581, -115.437475),
            (124.578551, -115.439964),
            (124.569223, -115.451330),
            (124.448271, -115.572283),
            (124.436906, -115.581610),
            (124.434417, -115.582640),
            (124.432381, -115.584407),
            (124.418955, -115.590401),
            (124.237526, -115.650877),
            (124.230272, -115.652526),
            (124.228441, -115.653285),
            (124.225786, -115.653546),
            (124.223189, -115.654137),
            (124.221214, -115.653996),
            (124.213809, -115.654726),
            (124.092857, -115.654726),
            (124.078225, -115.653285),
            (124.051189, -115.642086),
            (124.030497, -115.621394),
            (124.019298, -115.594358),
            (124.019298, -115.565094),
            (124.030497, -115.538058),
            (124.051189, -115.517366),
            (124.078225, -115.506167),
            (124.092857, -115.504726),
            (124.201639, -115.504726),
            (124.354723, -115.453698),
            (124.450638, -115.357783),
            (124.501667, -115.204698),
            (124.501667, -114.309726),
            (124.503108, -114.295094),
            (124.514307, -114.268058),
            (124.534999, -114.247366),
            (124.562035, -114.236167),
            (124.591299, -114.236167),
        ];
        let drill: Vec<(f64, f64)> = (0..24)
            .map(|k| {
                let a = (7.5 + 15.0 * f64::from(k)).to_radians();
                (125.0 + 0.4 * a.cos(), -115.0 + 0.4 * a.sin())
            })
            .collect();
        let shape = MultiPolygon::new(vec![Polygon::new(ring(&j), vec![])]);
        let drills = MultiPolygon::new(vec![Polygon::new(ring(&drill), vec![])]);
        let out = step_outline(&shape, false, &drills, &geometry());
        let near = |x: f64, y: f64, d: f64| {
            out.0.iter().any(|p| {
                p.exterior()
                    .0
                    .iter()
                    .any(|q| (q.x - x).abs() < d && (q.y - y).abs() < d)
            })
        };
        // KiCad's STEP vertices at the cut.
        assert!(near(124.649579, -115.186209, 2e-6));
        assert!(near(124.650470, -114.812248, 2e-6));
        // Where the drill crosses the uncut side.
        assert!(!near(124.651667, -115.189805, 1e-4));
    }

    #[test]
    fn hostile_rings_are_left_alone() {
        for bad in [
            vec![(0.0, 0.0), (f64::NAN, 1.0), (1.0, 1.0), (1.0, 0.0)],
            vec![(0.0, 0.0), (1.0, 1.0)],
        ] {
            let shape = MultiPolygon::new(vec![Polygon::new(ring(&bad), vec![])]);
            let out = step_outline(&shape, false, &MultiPolygon::new(vec![]), &geometry());
            assert!(out.0.len() <= shape.0.len());
        }
    }
}
