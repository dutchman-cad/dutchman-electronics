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
/// The circle pass starts at most this many kept vertices before the end of the kept ring's top
/// row.
const CIRCLE_LEAD: usize = 2;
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

/// How far the ring turns at `v`, coming from `u` and going on to `w`, in degrees (unsigned).
fn turn_deg(u: Coord, v: Coord, w: Coord) -> f64 {
    let turn = ((w.y - v.y).atan2(w.x - v.x) - (v.y - u.y).atan2(v.x - u.x) + PI)
        .rem_euclid(2.0 * PI)
        - PI;
    turn.abs().to_degrees()
}

/// Whether no circle can run through kept vertex `k` (its neighbors wrap round the ring): the
/// ring goes straight there, turns too sharply, or one of its two chords is more than
/// `MAX_RATIO` times the other.
fn corner(points: &[Coord], k: usize) -> bool {
    let m = points.len();
    let at = |i: usize| i.checked_rem(m).and_then(|i| points.get(i)).copied();
    let (Some(u), Some(v), Some(w)) = (at(k + m - 1), at(k), at(k + 1)) else {
        return true;
    };
    let (a, b) = (length(u, v), length(v, w));
    let cross = (v.x - u.x) * (w.y - v.y) - (v.y - u.y) * (w.x - v.x);
    let turn = turn_deg(u, v, w);
    cross == 0.0
        || b > MAX_RATIO * a
        || a > MAX_RATIO * b
        || turn > MAX_TURN_DEG
        || (turn >= SHARP_TURN_DEG && a.max(b) >= LONG_CHORD)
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
                let turn = turn_deg(*u, *v, *w);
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
        let fitted = circle(p0, middle, *points.last()?)?;
        // Our controlled circular wedges retain arcs only from ten degrees upward.
        let sweep: f64 = points
            .windows(2)
            .filter_map(|pair| {
                let [a, b] = pair else { return None };
                let (ax, ay) = (a.x - fitted.x, a.y - fitted.y);
                let (bx, by) = (b.x - fitted.x, b.y - fitted.y);
                Some((ax * by - ay * bx).atan2(ax * bx + ay * by))
            })
            .sum();
        (sweep.abs() >= 10.0_f64.to_radians()).then_some(fitted)
    }

    /// KiCad's written edges for the kept vertices, in order, closing the ring. A circle is
    /// grown as far as it qualifies; the edge after a circle is always a line. A circle that
    /// reaches the end of the ring may run on over the lines the ring began with, but not past
    /// the kept position `seam` (where the chord pass started) when it is known.
    fn edges(&self, kept: &[usize], seam: Option<usize>, outline_font: bool) -> Option<Vec<Edge>> {
        self.edges_with_merge(kept, seam, outline_font, true)
    }

    fn edges_with_merge(
        &self,
        kept: &[usize],
        seam: Option<usize>,
        outline_font: bool,
        merge: bool,
    ) -> Option<Vec<Edge>> {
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
            let over = first_arc.unwrap_or(0);
            // Closed TrueType curves retain a straight edge before the first arc and
            // before the chord seam. Stroke text keeps its measured inclusive stops.
            let limit = last
                + if outline_font {
                    seam.map_or(over.saturating_sub(1), |s| {
                        over.saturating_sub(1).min(s.saturating_sub(1))
                    })
                } else {
                    seam.map_or(over, |s| over.min(s))
                };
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
                // Mask circles merge at a top tangent, but keep an oblique
                // seam as two edges (our turned half-disk opening).
                if !merge && self.at(0).is_none_or(|p| (p.x - circle.x).abs() > ALONG) {
                    return Some(out.into_iter().map(|(_, edge)| edge).collect());
                }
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
    let mut runs = Vec::new();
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
                // Keep the writer's edge ownership instead of recovering it from
                // nearby circles after the polygon has been flattened.
                runs.push((center, c.r, sweep.to_degrees(), [p, to]));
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
    // Register only a complete ring: an early failure must not leave pending runs.
    for (center, radius, sweep, ends) in runs {
        arcs::run(center, radius, sweep, &ends);
    }
    arcs::written_contour(&out);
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

/// Raw curved pad mask facets measured in KiCad 10.0.8 on our CC0 half-disk pads.
/// Arc facets use 0.001 mm chord error with a half-error radial correction;
/// the round anchor uses the ordinary half-step pad polygon.
pub(super) fn mask_contour(contour: &board_model::Contour) -> Option<Polygon> {
    use board_model::Segment;
    if let [Segment::Arc { center, radius, .. }] = contour.segments.as_slice() {
        let shape = super::silk::drill(*center, *radius)?;
        let points = shape
            .exterior()
            .coords()
            .map(|p| Coord {
                x: (p.x * 1e6).round() / 1e6,
                y: (p.y * 1e6).round() / 1e6,
            })
            .collect();
        return super::polygon(points);
    }
    let mut points = Vec::new();
    for segment in &contour.segments {
        match *segment {
            Segment::Line { from, .. } => points.push(super::coord(from)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                if !radius.is_finite() || radius <= 0.0 {
                    return None;
                }
                let mut sweep = segment.sweep_deg()?;
                let mut start_deg = start_deg;
                if sweep > 0.0 {
                    start_deg += sweep;
                    sweep = -sweep;
                }
                let step = if radius > 0.001 {
                    2.0 * (1.0 - 0.001 / radius).acos()
                } else {
                    PI / 4.0
                };
                let count = (sweep.abs().to_radians() / step).floor().clamp(1.0, 4096.0) as usize;
                let delta = sweep.to_radians() / count as f64;
                let reach = ((radius / (delta / 2.0).cos() - 0.0005) * 1e6).trunc() / 1e6;
                let rotation = (start_deg - 90.0).to_radians();
                let at = |angle: f64, r: f64| {
                    let local = angle - rotation;
                    let x = (r * local.cos() * 1e6).trunc() / 1e6;
                    let y = (r * local.sin() * 1e6).trunc() / 1e6;
                    Coord {
                        x: center.x + x * rotation.cos() - y * rotation.sin(),
                        y: center.y + x * rotation.sin() + y * rotation.cos(),
                    }
                };
                points.push(at(start_deg.to_radians(), radius));
                for k in 0..count {
                    points.push(at(start_deg.to_radians() + (k as f64 + 0.5) * delta, reach));
                }
                points.push(at(start_deg.to_radians() + sweep.to_radians(), radius));
            }
        }
    }
    for p in &mut points {
        p.x = (p.x * 1e6).round() / 1e6;
        p.y = (p.y * 1e6).round() / 1e6;
    }
    super::polygon(points)
}

/// Fit the united custom pad before it is subtracted from the mask face.
pub(super) fn mask_opening(shape: &MultiPolygon, geometry: &Geometry) -> MultiPolygon {
    let written = |ring: &LineString, hole: bool| {
        let prepare = || {
            let mut points = ring.0.clone();
            if points.first() == points.last() {
                points.pop();
            }
            let n = points.len();
            if !(MIN_VERTICES..=MAX_RING).contains(&n) {
                return None;
            }
            if (signed_area(&points) > 0.0) != hole {
                points.reverse();
            }
            let after = chord_start(&points, false)?;
            points.rotate_left((after + n - 1) % n);
            let kept = chords(&points)?;
            let kept = kept.get(..kept.len().checked_sub(1)?)?;
            let points = kept
                .iter()
                .map(|&k| points.get(k).copied())
                .collect::<Option<Vec<_>>>()?;
            let ring = Ring { points: &points };
            let edges = ring.edges_with_merge(
                &(0..=points.len()).collect::<Vec<_>>(),
                Some(0),
                false,
                false,
            )?;
            let out = draw(&ring, &edges, geometry)?;
            Polygon::new(LineString::from(out.clone()), vec![])
                .is_valid()
                .then_some(out)
        };
        let mut points = prepare().unwrap_or_else(|| ring.0.clone());
        if (signed_area(&points) > 0.0) != hole {
            points.reverse();
        }
        LineString::from(points)
    };
    MultiPolygon::new(
        shape
            .0
            .iter()
            .map(|p| {
                Polygon::new(
                    written(p.exterior(), true),
                    p.interiors().iter().map(|h| written(h, false)).collect(),
                )
            })
            .collect(),
    )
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

/// Where KiCad's circle pass starts in a ring of kept vertices: `CIRCLE_LEAD` kept vertices
/// before the end of the ring's top row (the row `chord_start` picks), or, when no circle can
/// run through one of the vertices after that one up to the row's end, at the last such
/// vertex. (Measured on our CC0 boards; see docs/kicad-step-outline.md.)
fn circle_start(kept: &[Coord]) -> usize {
    let m = kept.len();
    if m < 3 {
        return 0;
    }
    let Some(end) = chord_start(kept, false).map(|after| (after + m - 1) % m) else {
        return 0;
    };
    let mut start = (end + m - CIRCLE_LEAD) % m;
    for back in (0..CIRCLE_LEAD).rev() {
        let k = (end + m - back) % m;
        if corner(kept, k) {
            start = k;
        }
    }
    start
}

/// A ring after KiCad's chord pass, starting where the circle pass starts, and the position in
/// it of the vertex where the chord pass started (`None` when unknown).
struct Chorded {
    points: Vec<Coord>,
    seam: Option<usize>,
}

/// A ring of kept vertices that begins where the chord pass started, turned to begin where the
/// circle pass starts.
fn from_seam(mut points: Vec<Coord>) -> Chorded {
    let m = points.len();
    let start = circle_start(&points);
    points.rotate_left(start);
    let seam = m.checked_sub(start).and_then(|s| s.checked_rem(m));
    Chorded { points, seam }
}

/// A ring after KiCad's chord pass: outlines clockwise and holes counter-clockwise (Y up),
/// starting where the circle pass starts. `knockout` marks a knockout text's shape, whose
/// holes are the ink: a ring around ink starts as an outline does, a ring around a gap in
/// the ink as a hole does. `None` leaves the ring as it was.
fn chorded(ring: &LineString, hole: bool, knockout: bool) -> Option<Chorded> {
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
    let inner = kept.get(..kept.len().saturating_sub(1))?;
    let ring = inner
        .iter()
        .map(|&k| points.get(k).copied())
        .collect::<Option<Vec<_>>>()?;
    Some(from_seam(ring))
}

/// A chorded ring (every vertex kept, starting where the circle pass starts) as KiCad's STEP
/// writer writes it, counter-clockwise. `seam` is where the chord pass started in it, when
/// known. `None` when it is degenerate.
fn circled(
    points: &[Coord],
    seam: Option<usize>,
    geometry: &Geometry,
    outline_font: bool,
) -> Option<Vec<Coord>> {
    let n = points.len();
    if !(3..=MAX_RING).contains(&n) {
        return None;
    }
    let kept: Vec<usize> = (0..=n).collect();
    let ring = Ring { points };
    let edges = ring.edges(&kept, seam, outline_font)?;
    let mut out = draw(&ring, &edges, geometry)?;
    // A ring that its circles would make cross itself (a drill leaving a sliver of a stroke)
    // is written with straight edges only (the drilled "J" of our CC0 silk-clip-drill board).
    if !Polygon::new(LineString::from(out.clone()), vec![]).is_valid() {
        out = points.to_vec();
        arcs::written_contour(&out);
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
    let c = chorded(ring, hole, knockout)?;
    circled(&c.points, c.seam, geometry, false)
}

/// A ring of a drill-cut piece in KiCad's direction, starting at the circle-pass start of the
/// ring it was cut from (`starts`), with that ring's chord-pass start (`seams`) when the piece
/// kept it. A piece without a circle-pass start starts as an uncut ring would, counting every
/// vertex as kept.
fn restarted(
    ring: &LineString,
    hole: bool,
    knockout: bool,
    starts: &[Coord],
    seams: &[Coord],
) -> Option<Chorded> {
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
    match points
        .iter()
        .position(|p| starts.iter().any(|s| same(p, s)))
    {
        Some(first) => {
            points.rotate_left(first);
            let seam = points.iter().position(|p| seams.iter().any(|s| same(p, s)));
            Some(Chorded { points, seam })
        }
        None => {
            let start = chord_start(&points, hole != knockout)?;
            points.rotate_left(start);
            Some(from_seam(points))
        }
    }
}

/// Mask text is chorded as ink, then cut from the coat. The circle pass runs
/// around the resulting hole, opposite to the original ink boundary.
pub(super) fn mask_text_outline(
    shape: &MultiPolygon,
    knockout: bool,
    geometry: &Geometry,
) -> MultiPolygon {
    let ring = |original: &LineString, hole: bool| {
        chorded(original, hole, knockout)
            .and_then(|mut r| {
                if let Some(seam) = r.seam {
                    r.points.rotate_left(seam);
                }
                r.points.get_mut(1..)?.reverse();
                let r = from_seam(r.points);
                circled(&r.points, r.seam, geometry, false)
            })
            .map(|mut points| {
                if hole {
                    points.reverse();
                }
                LineString::from(points)
            })
            .unwrap_or_else(|| original.clone())
    };
    MultiPolygon::new(
        shape
            .0
            .iter()
            .map(|p| {
                Polygon::new(
                    ring(p.exterior(), false),
                    p.interiors().iter().map(|h| ring(h, true)).collect(),
                )
            })
            .collect(),
    )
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
    prepare(shape, knockout, drills, geometry, false)
}

/// TrueType uses the same thresholds and start, with exclusive stops over the seam.
pub(super) fn font_outline(
    shape: &MultiPolygon,
    knockout: bool,
    drills: &MultiPolygon,
    geometry: &Geometry,
) -> MultiPolygon {
    prepare(shape, knockout, drills, geometry, true)
}

/// Counter bridges leave a vertex where the leftward ray from a counter's leftmost
/// point meets another boundary. We retain that triangulation seam before chording:
/// it can replace a nearby curve sample even though the bridge itself cancels out.
fn counter_seams(polygon: &Polygon) -> Polygon {
    let rings: Vec<_> = std::iter::once(polygon.exterior())
        .chain(polygon.interiors())
        .collect();
    let count = rings
        .iter()
        .try_fold(0usize, |n, r| n.checked_add(r.0.len()));
    if count.is_none_or(|n| n > MAX_RING) || polygon.interiors().len() > MAX_RUN {
        return polygon.clone();
    }
    let mut seams = Vec::new();
    for (hole, ring) in rings.iter().enumerate().skip(1) {
        let Some(left) = ring
            .0
            .iter()
            .min_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)))
        else {
            continue;
        };
        let mut nearest: Option<(usize, usize, Coord)> = None;
        for (target, boundary) in rings.iter().enumerate() {
            if target == hole {
                continue;
            }
            for (edge, pair) in boundary.0.windows(2).enumerate() {
                let (Some(a), Some(b)) = (pair.first(), pair.last()) else {
                    continue;
                };
                if (a.y > left.y) == (b.y > left.y) {
                    continue;
                }
                let x = a.x + (left.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if x < left.x && nearest.is_none_or(|(_, _, q)| x > q.x) {
                    nearest = Some((target, edge, Coord { x, y: left.y }));
                }
            }
        }
        if let Some(seam) = nearest {
            seams.push(seam);
        }
    }
    let mut split = rings.iter().enumerate().map(|(target, ring)| {
        let mut points = Vec::new();
        for (edge, pair) in ring.0.windows(2).enumerate() {
            let (Some(a), Some(b)) = (pair.first(), pair.last()) else {
                continue;
            };
            points.push(*a);
            let mut cuts: Vec<_> = seams
                .iter()
                .filter(|(r, e, q)| {
                    *r == target && *e == edge && length(*q, *a) > 1e-9 && length(*q, *b) > 1e-9
                })
                .map(|(_, _, q)| *q)
                .collect();
            cuts.sort_by(|p, q| length(*a, *p).total_cmp(&length(*a, *q)));
            cuts.dedup();
            points.extend(cuts);
        }
        points.extend(ring.0.last().copied());
        LineString::from(points)
    });
    let Some(exterior) = split.next() else {
        return polygon.clone();
    };
    Polygon::new(exterior, split.collect())
}

fn prepare(
    shape: &MultiPolygon,
    knockout: bool,
    drills: &MultiPolygon,
    geometry: &Geometry,
    outline_font: bool,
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
    for original in &shape.0 {
        let seamed = outline_font.then(|| counter_seams(original));
        let p = seamed.as_ref().unwrap_or(original);
        let exterior = chorded(p.exterior(), false, knockout);
        let holes: Vec<Option<Chorded>> = p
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
        let written = |ring: Option<Chorded>, original: &LineString, hole: bool| {
            ring.and_then(|r| circled(&r.points, r.seam, geometry, outline_font))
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
            .filter_map(|r| r.points.first().copied())
            .collect();
        let seams: Vec<Coord> = exterior
            .iter()
            .chain(holes.iter().flatten())
            .filter_map(|r| r.seam.and_then(|s| r.points.get(s)).copied())
            .collect();
        let ring = |r: Option<Chorded>, original: &LineString| {
            r.map(|r| LineString::from(r.points))
                .unwrap_or_else(|| original.clone())
        };
        let chorded_polygon = Polygon::new(
            ring(exterior, p.exterior()),
            holes
                .into_iter()
                .zip(p.interiors())
                .map(|(h, original)| ring(h, original))
                .collect(),
        );
        #[cfg(test)]
        super::trace_silk("chorded_before_cut", &MultiPolygon::new(vec![chorded_polygon.clone()]));
        let cut = MultiPolygon::new(vec![chorded_polygon]).difference(&MultiPolygon::new(near));
        #[cfg(test)]
        super::trace_silk("chorded_cut_before_circle_fit", &cut);
        for piece in cut.0 {
            let holes = piece
                .interiors()
                .iter()
                .map(|h| written(restarted(h, true, knockout, &starts, &seams), h, true))
                .collect();
            let exterior = written(
                restarted(piece.exterior(), false, knockout, &starts, &seams),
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

    /// The two ends of a written circle.
    type Ends = ((f64, f64), (f64, f64));

    /// Kept rings of our CC0 silk-start boards as KiCad 10 unites and chords them (KiCad's own
    /// polygon, Y up), each beginning where the chord pass started, and the ends of the circles
    /// KiCad's STEP export writes for them.
    const UPRIGHT_N: [(f64, f64); 34] = [
        (134.586060, -116.714593),
        (134.712650, -116.776521),
        (134.733748, -116.802230),
        (134.787844, -116.916377),
        (134.787844, -117.469451),
        (134.776645, -117.496487),
        (134.755953, -117.517179),
        (134.728917, -117.528378),
        (134.699653, -117.528378),
        (134.672617, -117.517179),
        (134.651925, -117.496487),
        (134.639285, -117.454819),
        (134.639285, -116.948714),
        (134.610764, -116.891672),
        (134.553723, -116.863152),
        (134.446276, -116.863152),
        (134.377760, -116.897410),
        (134.360714, -116.914456),
        (134.359273, -117.469451),
        (134.348074, -117.496487),
        (134.327382, -117.517179),
        (134.300346, -117.528378),
        (134.271082, -117.528378),
        (134.244046, -117.517179),
        (134.223354, -117.496487),
        (134.210714, -117.454819),
        (134.212155, -116.773520),
        (134.223354, -116.746484),
        (134.244046, -116.725792),
        (134.271082, -116.714593),
        (134.300346, -116.714593),
        (134.327382, -116.725792),
        (134.346783, -116.745193),
        (134.413939, -116.714593),
    ];
    const UPRIGHT_N_CIRCLES: [Ends; 4] = [
        ((134.346783, -116.745193), (134.244046, -116.725792)),
        ((134.210714, -117.454819), (134.359273, -117.469451)),
        ((134.639285, -117.454819), (134.755953, -117.517179)),
        ((134.776645, -117.496487), (134.733748, -116.802230)),
    ];
    const UPRIGHT_8: [(f64, f64); 26] = [
        (131.109870, -102.381260),
        (131.237759, -102.444686),
        (131.301212, -102.510216),
        (131.359273, -102.630663),
        (131.358051, -102.712724),
        (131.295846, -102.835435),
        (131.248923, -102.883390),
        (131.305177, -102.945087),
        (131.359273, -103.059234),
        (131.358051, -103.284152),
        (131.295846, -103.406863),
        (131.230316, -103.470317),
        (131.109870, -103.528378),
        (130.884952, -103.527156),
        (130.762239, -103.464950),
        (130.698786, -103.399417),
        (130.640727, -103.278974),
        (130.641949, -103.054057),
        (130.704153, -102.931344),
        (130.751077, -102.883390),
        (130.694823, -102.821693),
        (130.640727, -102.707546),
        (130.641949, -102.625486),
        (130.704153, -102.502773),
        (130.769683, -102.439320),
        (130.890130, -102.381260),
    ];
    const UPRIGHT_8_CIRCLES: [Ends; 4] = [
        ((131.237759, -102.444686), (130.769683, -102.439320)),
        ((130.704153, -102.931344), (130.698786, -103.399417)),
        ((130.762239, -103.464950), (131.230316, -103.470317)),
        ((131.295846, -103.406863), (131.305177, -102.945087)),
    ];
    const TURNED_N: [(f64, f64); 34] = [
        (134.969451, -116.712155),
        (134.996487, -116.723354),
        (135.017179, -116.744046),
        (135.028378, -116.771082),
        (135.028378, -116.800346),
        (135.017179, -116.827382),
        (134.996487, -116.848074),
        (134.954819, -116.860714),
        (134.448714, -116.860714),
        (134.391672, -116.889234),
        (134.363152, -116.946276),
        (134.363152, -117.053723),
        (134.397410, -117.122239),
        (134.414456, -117.139285),
        (134.969451, -117.140726),
        (134.996487, -117.151925),
        (135.017179, -117.172617),
        (135.028378, -117.199653),
        (135.028378, -117.228917),
        (135.017179, -117.255953),
        (134.996487, -117.276645),
        (134.954819, -117.289285),
        (134.273520, -117.287844),
        (134.246484, -117.276645),
        (134.225792, -117.255953),
        (134.214593, -117.228917),
        (134.214593, -117.199653),
        (134.225792, -117.172617),
        (134.245193, -117.153215),
        (134.214593, -117.086060),
        (134.215815, -116.908762),
        (134.276521, -116.787349),
        (134.302230, -116.766251),
        (134.416377, -116.712155),
    ];
    const TURNED_N_CIRCLES: [Ends; 3] = [
        ((134.245193, -117.153215), (134.273520, -117.287844)),
        ((134.954819, -117.289285), (134.969451, -117.140726)),
        ((134.954819, -116.860714), (134.969451, -116.712155)),
    ];

    /// The ends of the circles our writer makes for a kept ring that begins where the chord pass
    /// started, with the circle pass started at kept position `start` (`None`: where KiCad starts
    /// it).
    fn circles_of(kept: &[(f64, f64)], start: Option<usize>) -> Vec<Ends> {
        circles_of_profile(kept, start, false)
    }

    fn circles_of_profile(
        kept: &[(f64, f64)],
        start: Option<usize>,
        outline_font: bool,
    ) -> Vec<Ends> {
        let points: Vec<Coord> = kept.iter().map(|&(x, y)| Coord { x, y }).collect();
        let chorded = match start {
            None => from_seam(points),
            Some(s) => {
                let mut points = points;
                points.rotate_left(s);
                let seam = Some((kept.len() - s) % kept.len());
                Chorded { points, seam }
            }
        };
        let ring = Ring {
            points: &chorded.points,
        };
        let all: Vec<usize> = (0..=chorded.points.len()).collect();
        let edges = ring.edges(&all, chorded.seam, outline_font).unwrap();
        let first = |e: &Edge| match e {
            Edge::Line(k) | Edge::Arc { from: k, .. } => ring.at(*k).unwrap(),
        };
        (0..edges.len())
            .filter_map(|i| match edges[i] {
                Edge::Arc { from, .. } => {
                    let (a, b) = (ring.at(from).unwrap(), first(&edges[(i + 1) % edges.len()]));
                    Some(((a.x, a.y), (b.x, b.y)))
                }
                Edge::Line(_) => None,
            })
            .collect()
    }

    /// Whether two lists of circles have the same ends, either way round.
    fn same_circles(ours: &[Ends], kicad: &[Ends]) -> bool {
        let near =
            |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).abs() < 1e-6 && (p.1 - q.1).abs() < 1e-6;
        ours.len() == kicad.len()
            && kicad.iter().all(|&(a, b)| {
                ours.iter()
                    .any(|&(c, d)| (near(a, c) && near(b, d)) || (near(a, d) && near(b, c)))
            })
    }

    #[test]
    fn written_straight_edges_do_not_inherit_a_nearby_circle() {
        let scope = arcs::Scope::new();
        let center = Point { x: 0.0, y: 0.0 };
        arcs::record(center, 2.0);
        // A 32-sided polygon with all vertices on a candidate circle still
        // consists of lines when the writer explicitly chose those edges.
        let points: Vec<_> = (0..32)
            .map(|i| {
                let angle = (f64::from(i) * 360.0 / 32.0).to_radians();
                Coord {
                    x: 2.0 * angle.cos(),
                    y: 2.0 * angle.sin(),
                }
            })
            .collect();
        let edges: Vec<_> = (0..32).map(Edge::Line).collect();
        let out = draw(&Ring { points: &points }, &edges, &geometry()).unwrap();
        assert_eq!(out, points);
        let (sources, over) = scope.finish();
        assert!(!over);
        let mut ring: Vec<_> = out.iter().map(|p| [p.x, p.y]).collect();
        let original = ring.clone();
        assert!(sources.ring(&mut ring).is_empty());
        assert_eq!(ring, original);
    }

    #[test]
    fn written_ink_keeps_edge_ownership_on_both_threads() {
        // These kept glyph rings and circle ends are measured on our CC0
        // silk-start boards above. Transferring ownership must leave every
        // fallback coordinate unchanged and use the writer's three/four arcs.
        for (kept, expected) in [
            (UPRIGHT_N.as_slice(), UPRIGHT_N_CIRCLES.as_slice()),
            (UPRIGHT_8.as_slice(), UPRIGHT_8_CIRCLES.as_slice()),
            (TURNED_N.as_slice(), TURNED_N_CIRCLES.as_slice()),
        ] {
            for worker in [false, true] {
                let scope = arcs::Scope::new();
                let draw = || {
                    let c = from_seam(kept.iter().map(|&(x, y)| Coord { x, y }).collect());
                    circled(&c.points, c.seam, &geometry(), false).unwrap()
                };
                let points = if worker {
                    let (points, capture) = std::thread::scope(|threads| {
                        threads
                            .spawn(|| {
                                let scope = arcs::Scope::new();
                                (draw(), scope.finish_worker())
                            })
                            .join()
                            .unwrap()
                    });
                    capture.merge();
                    points
                } else {
                    draw()
                };
                let (sources, over) = scope.finish();
                assert!(!over);
                let mut ring: Vec<_> = points.iter().map(|p| [p.x, p.y]).collect();
                let original = ring.clone();
                arcs::take_recognition_count();
                let annotations = sources.ring(&mut ring);
                assert_eq!(arcs::take_recognition_count(), 0, "must use edge ownership");
                assert_eq!(ring, original);
                let ends: Vec<Ends> = annotations
                    .iter()
                    .map(|a| {
                        let from = a["from"].as_u64().unwrap() as usize;
                        let to = a["to"].as_u64().unwrap() as usize;
                        ((ring[from][0], ring[from][1]), (ring[to][0], ring[to][1]))
                    })
                    .collect();
                assert!(same_circles(&ends, expected), "{ends:?} {expected:?}");
            }
        }
    }

    #[test]
    fn the_circle_pass_starts_two_kept_vertices_before_the_top_row_ends() {
        // The upright "n" of our CC0 silk-start-upright board: its kept top rows are the round
        // cap of the left stem and the two ends of the arch's flat top; KiCad takes the
        // leftmost and starts two kept vertices before its end, so the cap's circle begins one
        // vertex before the cap's top pair.
        let m = UPRIGHT_N.len();
        let start = circle_start(&UPRIGHT_N.map(|(x, y)| Coord { x, y }));
        assert_eq!(start, m - 6);
        assert!(same_circles(
            &circles_of(&UPRIGHT_N, None),
            &UPRIGHT_N_CIRCLES
        ));
        // Started where the chord pass started, the circles differ.
        assert!(!same_circles(
            &circles_of(&UPRIGHT_N, Some(0)),
            &UPRIGHT_N_CIRCLES
        ));
        // The upright "8": one top row at the chord pass's start; the circle over the top runs
        // from two kept vertices before the row's end.
        let m = UPRIGHT_8.len();
        assert_eq!(circle_start(&UPRIGHT_8.map(|(x, y)| Coord { x, y })), m - 2);
        assert!(same_circles(
            &circles_of(&UPRIGHT_8, None),
            &UPRIGHT_8_CIRCLES
        ));
    }

    #[test]
    fn the_circle_pass_starts_at_a_corner_at_the_top_row_end() {
        // The "n" turned a quarter turn on our CC0 silk-start-turned board: the kept top row
        // ends where the chord pass started, at the corner between the long side of the right
        // stroke and its round end. KiCad starts the circle pass at that corner, so the end is
        // one circle (radius 0.075 mm about (134.954819, -116.785714)); started two kept
        // vertices earlier, a circle would run through the corner instead.
        assert_eq!(circle_start(&TURNED_N.map(|(x, y)| Coord { x, y })), 0);
        assert!(same_circles(
            &circles_of(&TURNED_N, None),
            &TURNED_N_CIRCLES
        ));
        let m = TURNED_N.len();
        assert!(!same_circles(
            &circles_of(&TURNED_N, Some(m - 2)),
            &TURNED_N_CIRCLES
        ));
    }

    // KiCad 10.0.8 tool output from our CC0 boards; capture and selection are documented in
    // docs/kicad-copper-outline.md. These are raw copper polygons, not font strokes we drew.
    fn copper_rings() -> std::collections::BTreeMap<String, Points> {
        serde_json::from_str(include_str!("../../tests/data/kicad-copper-outlines.json")).unwrap()
    }

    #[test]
    fn copper_text_u_uses_the_measured_silkscreen_circle_rule() {
        let raw = copper_rings();
        let input = &raw["k10-text-vars-u"];
        assert_eq!(input.len(), 61);
        let c = chorded(&ring(input), false, false).unwrap();
        assert_eq!(c.points.len(), 36);
        let r = Ring { points: &c.points };
        let edges = r
            .edges(&(0..=c.points.len()).collect::<Vec<_>>(), c.seam, false)
            .unwrap();
        // The broad lower circle in KiCad's STEP: measured center, radius, and both ends.
        assert!(edges.iter().enumerate().any(|(i, edge)| {
            let Edge::Arc { from, circle, .. } = edge else {
                return false;
            };
            let next = match &edges[(i + 1) % edges.len()] {
                Edge::Line(k) | Edge::Arc { from: k, .. } => *k,
            };
            let (a, b) = (r.at(*from).unwrap(), r.at(next).unwrap());
            (circle.x - 109.31028158511).abs() < 1e-5
                && (circle.y + 159.3664622548).abs() < 1e-5
                && (circle.r - 0.433995762377).abs() < 1e-5
                && length(
                    a,
                    Coord {
                        x: 109.545231,
                        y: -159.731361,
                    },
                ) < 1e-6
                && length(
                    b,
                    Coord {
                        x: 109.158285,
                        y: -159.772971,
                    },
                ) < 1e-6
        }));
    }

    #[test]
    fn copper_ring_refits_cannot_come_from_the_silkscreen_writer() {
        let raw = copper_rings();
        for name in ["pad-arcs-u1", "pad-arcs-u2"] {
            let input = &raw[name];
            assert_eq!(input.len(), 41);
            let c = chorded(&ring(input), false, false).unwrap();
            assert_eq!(c.points.len(), 40);
            let r = Ring { points: &c.points };
            // Test every possible cyclic run, including runs over a seam. This rules out a
            // different circle-pass start as the explanation for the smaller STEP circles.
            let mut candidates = 0;
            for start in 0..c.points.len() {
                for count in MIN_VERTICES..=c.points.len() + 1 {
                    let run: Vec<usize> = (start..start + count).collect();
                    if let Some(circle) = r.arc(&run) {
                        candidates += 1;
                        assert!((circle.r - 1.35).abs() < 0.0001);
                    }
                }
            }
            assert_eq!(candidates, 1480);
        }
        let input = &raw["pad-arcs-u1"];
        let seam = Coord {
            x: 116.654162,
            y: -107.896584,
        };
        let c = chorded(&ring(input), false, false).unwrap();
        assert!(!c.points.iter().any(|&p| length(p, seam) < 1e-7));
        // KiCad retains this seam as one end of its long circle. Its circle also passes
        // through raw vertices 30 and 34; the chord pass removed vertex 29 (the seam).
        let coord = |i: usize| Coord {
            x: input[i].0,
            y: input[i].1,
        };
        let measured = circle(coord(29), coord(30), coord(34)).unwrap();
        assert!((measured.x - 117.74731066139).abs() < 1e-5);
        assert!((measured.y + 107.895332).abs() < 1e-5);
        assert!((measured.r - 1.093149378358).abs() < 1e-5);
    }

    #[test]
    fn measured_decimal_dot_rings_keep_the_step_circles() {
        let samples: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/kicad-dot-outlines.json")).unwrap();
        assert_eq!(samples.as_array().unwrap().len(), 6);
        for sample in samples.as_array().unwrap() {
            let raw: Vec<(f64, f64)> = serde_json::from_value(sample["raw"].clone()).unwrap();
            let c = chorded(&ring(&raw), false, false).unwrap();
            let mut points: Vec<(f64, f64)> = c.points.iter().map(|p| (p.x, p.y)).collect();
            points.rotate_left(c.seam.unwrap());
            let actual = circles_of(&points, None);
            let expected: Vec<Ends> = sample["edges"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e.get("radius").is_some())
                .map(|e| {
                    let a: (f64, f64) = serde_json::from_value(e["a"].clone()).unwrap();
                    let b: (f64, f64) = serde_json::from_value(e["b"].clone()).unwrap();
                    (a, b)
                })
                .collect();
            assert!(
                same_circles(&actual, &expected),
                "at {}: {actual:?} != {expected:?}",
                sample["at"]
            );
        }
    }

    #[test]
    fn truetype_circles_leave_a_line_before_the_first_arc_and_chord_seam() {
        // Kept counter vertices of the CC0 embedded-font-probe bold o at 1 mm.
        // KiCad's STEP has arcs 23 -> 2 and 8 -> 14. The inclusive stroke
        // stop also fits 20 -> 23, leaving two arcs adjacent across the seam.
        let points = [
            (150.376347, -235.800660),
            (150.339432, -235.821147),
            (150.308051, -235.856660),
            (150.286529, -235.900629),
            (150.272326, -235.957932),
            (150.267079, -236.032027),
            (150.272326, -236.106122),
            (150.286529, -236.163424),
            (150.308051, -236.207393),
            (150.339432, -236.242907),
            (150.376347, -236.263393),
            (150.420769, -236.270408),
            (150.465671, -236.263366),
            (150.502792, -236.242854),
            (150.534159, -236.207393),
            (150.555715, -236.163420),
            (150.569937, -236.106117),
            (150.575191, -236.032027),
            (150.569937, -235.957937),
            (150.555715, -235.900634),
            (150.534159, -235.856660),
            (150.502792, -235.821199),
            (150.465671, -235.800687),
            (150.420769, -235.793646),
        ];
        let expected = [(points[23], points[2]), (points[8], points[14])];
        assert!(same_circles(
            &circles_of_profile(&points, None, true),
            &expected
        ));
        assert!(!same_circles(&circles_of(&points, None), &expected));

        // At 1.333333 mm the reference stops the last arc at 23, immediately
        // before the chord seam (0). Inclusive stops instead extend it to 0.
        let larger = points.map(|(x, y)| ((x - 150.0) * 1.333333, (y + 236.0) * 1.333333));
        let expected = [(larger[11], larger[14]), (larger[20], larger[23])];
        assert!(same_circles(
            &circles_of_profile(&larger, None, true),
            &expected
        ));
        assert!(!same_circles(&circles_of(&larger, None), &expected));
    }

    #[test]
    fn text_counter_bridge_seam_precedes_the_chord_pass() {
        // Left edge of the CC0 5 mm italic o, and its counter's leftmost point.
        // The measured effective polygon splits the outgoing edge at the counter's
        // height. Chording then keeps the split instead of the nearby curve sample.
        let a = (150.78262162962832, -377.0774984803587);
        let sample = (150.7814285547396, -376.6707728432859);
        let b = (150.85576587578507, -376.1601360781577);
        let y = -376.6536894499798;
        let exterior = ring(&[a, sample, b, (154.0, b.1), (154.0, a.1)]);
        let counter = ring(&[(151.43756858195982, y), (152.0, y + 0.1), (152.0, y - 0.1)]);
        let polygon = Polygon::new(exterior, vec![counter]);
        let split = counter_seams(&polygon);
        let seam = split.exterior().0.iter().find(|p| p.y == y).unwrap();
        assert!(seam.x > sample.0 && seam.x < b.0);
        let points = [
            Coord { x: a.0, y: a.1 },
            Coord {
                x: sample.0,
                y: sample.1,
            },
            *seam,
            Coord { x: b.0, y: b.1 },
        ];
        assert!(chord_distance(points[1], points[0], points[2]) < CHORD);
        assert!(chord_distance(points[2], points[0], points[3]) >= CHORD);
        assert_eq!(split.interiors(), polygon.interiors());
        assert_eq!(counter_seams(&split), split);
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

#[cfg(test)]
mod minimum_sweep_tests {
    use super::*;

    #[test]
    fn ten_degrees_separates_lines_from_a_circular_edge() {
        // Six exact points on a 10 mm circle; only their swept angle changes.
        for (sweep, expected) in [(9.999_f64, false), (10.001, true)] {
            let points: Vec<_> = (0..6)
                .map(|i| {
                    let angle = (sweep * f64::from(i) / 5.0).to_radians();
                    Coord {
                        x: 10.0 * angle.cos(),
                        y: 10.0 * angle.sin(),
                    }
                })
                .collect();
            let ring = Ring { points: &points };
            assert_eq!(ring.arc(&(0..6).collect::<Vec<_>>()).is_some(), expected);
        }
    }
}
