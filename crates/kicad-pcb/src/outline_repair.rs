//! Conservative evidence for closing loose edges. These are geometry choices, not format facts.

use board_model::{Contour, Point, Segment};

use crate::geom::{bounds, contour_bounds, dist, ends};
use crate::outline::Chains;

pub(crate) const LIMIT_NOTE: &str = "Edge.Cuts gap repair reached its limit of 20000000 pad, contour, and edge checks; we kept the ordinary outline and omitted the open pieces";
const MAX_WORK: usize = 20_000_000;
const EPS: f64 = 1e-7;

struct Work(usize);

impl Work {
    fn take(&mut self) -> Result<(), ()> {
        self.0 = self.0.checked_sub(1).ok_or(())?;
        Ok(())
    }
}

/// All proposed contours must be safe; otherwise we keep the ordinary result in full.
pub(crate) fn accept(
    closed: &[(Contour, Vec<f64>)],
    loose: &Chains,
    pads: &[Point],
) -> Result<bool, ()> {
    accept_with(closed, loose, pads, &mut Work(MAX_WORK))
}

fn accept_with(
    closed: &[(Contour, Vec<f64>)],
    loose: &Chains,
    pads: &[Point],
    work: &mut Work,
) -> Result<bool, ()> {
    if loose.contours.is_empty() {
        return Ok(false);
    }
    for (i, (candidate, _)) in loose.contours.iter().enumerate() {
        work.take()?;
        // An existing board edge wins before we do the more expensive crossing checks.
        if !pads.is_empty() && !gains_pads(candidate, closed, pads, work)? {
            return Ok(false);
        }
        if !simple(candidate, work)? {
            return Ok(false);
        }
        for (other, _) in closed
            .iter()
            .chain(loose.contours.iter().skip(i.saturating_add(1)))
        {
            if touches(candidate, other, work)? {
                return Ok(false);
            }
        }
        for (edge, _) in &loose.open {
            for segment in &candidate.segments {
                work.take()?;
                if intersects(segment, edge, false) {
                    return Ok(false);
                }
            }
        }
        if pads.is_empty() {
            // With no pads as evidence, every closed contour must be inside the new edge.
            // The crossing check above makes one point of each connected contour sufficient.
            for (other, _) in closed {
                work.take()?;
                let Some(first) = other.segments.first() else {
                    return Ok(false);
                };
                if !contains(candidate, ends(first).0, work)? {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

/// Only contours whose boxes overlap this board compete for its pads. Pads of a separate,
/// closed board cannot stop a repair here, and cannot make a surrounding stray edge win.
fn gains_pads(
    candidate: &Contour,
    closed: &[(Contour, Vec<f64>)],
    pads: &[Point],
    work: &mut Work,
) -> Result<bool, ()> {
    let candidate_bounds = checked_bounds(candidate, work)?;
    let mut relevant = Vec::new();
    for (c, _) in closed {
        work.take()?;
        if boxes_overlap(candidate_bounds, checked_bounds(c, work)?) {
            relevant.push((c, 0_usize));
        }
    }
    let (mut local, mut gained) = (0_usize, 0_usize);
    for p in pads {
        work.take()?;
        let inside = contains(candidate, *p, work)?;
        gained = gained.saturating_add(usize::from(inside));
        let mut here = inside;
        for (c, count) in &mut relevant {
            work.take()?;
            let held = contains(c, *p, work)?;
            *count = count.saturating_add(usize::from(held));
            here |= held;
        }
        local = local.saturating_add(usize::from(here));
    }
    let before = relevant.iter().map(|(_, n)| *n).max().unwrap_or(0);
    // A small part means at most 10%. Ambiguous distributions keep today's result, including
    // a closed edge holding all or nearly all (90% or more) of this board's pad centers.
    Ok(gained > before && before <= local / 10)
}

type Bounds = Option<(f64, f64, f64, f64)>;

fn checked_bounds(c: &Contour, work: &mut Work) -> Result<Bounds, ()> {
    for _ in &c.segments {
        work.take()?;
    }
    Ok(contour_bounds(c))
}

fn boxes_overlap(a: Bounds, b: Bounds) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            a.0 <= b.2 + EPS && a.2 + EPS >= b.0 && a.1 <= b.3 + EPS && a.3 + EPS >= b.1
        }
        _ => false,
    }
}

fn simple(c: &Contour, work: &mut Work) -> Result<bool, ()> {
    if c.segments.is_empty() {
        return Ok(false);
    }
    for (i, a) in c.segments.iter().enumerate() {
        work.take()?;
        let next = c.segments.get(i.saturating_add(1)).or(c.segments.first());
        if next.is_none_or(|b| dist(ends(a).1, ends(b).0) > 0.001) {
            return Ok(false);
        }
        for (j, b) in c.segments.iter().enumerate().skip(i.saturating_add(1)) {
            work.take()?;
            let adjacent =
                j == i.saturating_add(1) || (i == 0 && j.saturating_add(1) == c.segments.len());
            if intersects(a, b, adjacent) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn touches(a: &Contour, b: &Contour, work: &mut Work) -> Result<bool, ()> {
    work.take()?;
    if !boxes_overlap(checked_bounds(a, work)?, checked_bounds(b, work)?) {
        return Ok(false);
    }
    for x in &a.segments {
        for y in &b.segments {
            work.take()?;
            if intersects(x, y, false) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Exact ray crossings for lines and circular arcs, split at the arc's Y extrema so that
/// the usual half-open endpoint rule also handles a ray through a vertex or a tangent.
fn contains(c: &Contour, p: Point, work: &mut Work) -> Result<bool, ()> {
    let mut odd = false;
    for s in &c.segments {
        work.take()?;
        match *s {
            Segment::Line { from: a, to: b } => {
                if on_line(a, b, p) {
                    return Ok(true);
                }
                if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
                {
                    odd = !odd;
                }
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                if (dist(center, p) - radius).abs() <= EPS && on_arc(s, p) {
                    return Ok(true);
                }
                let sweep = s.sweep_deg().unwrap_or(0.0);
                let direction = sweep.signum();
                let mut cuts = vec![0.0, sweep.abs()];
                for angle in [90.0, 270.0] {
                    let t = ((angle - start_deg) * direction).rem_euclid(360.0);
                    if t > 0.0 && t < sweep.abs() {
                        cuts.push(t);
                    }
                }
                cuts.sort_by(f64::total_cmp);
                for pair in cuts.windows(2) {
                    let [a, b] = pair else { continue };
                    let angle = |t: f64| (start_deg + t * direction).to_radians();
                    let ya = center.y + radius * angle(*a).sin();
                    let yb = center.y + radius * angle(*b).sin();
                    if (ya > p.y) != (yb > p.y) {
                        let dy = p.y - center.y;
                        let dx = (radius * radius - dy * dy).max(0.0).sqrt();
                        let x = center.x + dx.copysign(angle((a + b) / 2.0).cos());
                        if p.x < x {
                            odd = !odd;
                        }
                    }
                }
            }
        }
    }
    Ok(odd)
}

fn on_arc(s: &Segment, p: Point) -> bool {
    let Segment::Arc {
        center, start_deg, ..
    } = *s
    else {
        return false;
    };
    let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
    let sweep = s.sweep_deg().unwrap_or(0.0);
    let along = ((angle - start_deg) * sweep.signum()).rem_euclid(360.0);
    along <= sweep.abs() + EPS || along >= 360.0 - EPS
}

fn cross(a: Point, b: Point) -> f64 {
    a.x * b.y - a.y * b.x
}
fn sub(a: Point, b: Point) -> Point {
    Point {
        x: a.x - b.x,
        y: a.y - b.y,
    }
}
fn dot(a: Point, b: Point) -> f64 {
    a.x * b.x + a.y * b.y
}
fn add_scaled(a: Point, b: Point, t: f64) -> Point {
    Point {
        x: a.x + b.x * t,
        y: a.y + b.y * t,
    }
}

fn on_line(a: Point, b: Point, p: Point) -> bool {
    let d = sub(b, a);
    let length = dist(a, b);
    if length <= EPS {
        return dist(a, p) <= EPS;
    }
    cross(d, sub(p, a)).abs() <= EPS * length
        && dot(sub(p, a), d) >= -EPS * length
        && dot(sub(p, b), d) <= EPS * length
}

fn shared_end(a: &Segment, b: &Segment, p: Point) -> bool {
    let (a0, a1) = ends(a);
    let (b0, b1) = ends(b);
    (dist(p, a0) <= EPS || dist(p, a1) <= EPS) && (dist(p, b0) <= EPS || dist(p, b1) <= EPS)
}

/// Adjacent pieces may share an endpoint, but may never cross or overlap elsewhere.
fn intersects(a: &Segment, b: &Segment, adjacent: bool) -> bool {
    if !boxes_overlap(Some(bounds(a)), Some(bounds(b))) {
        return false;
    }
    let hit = |p| !adjacent || !shared_end(a, b, p);
    match (a, b) {
        (Segment::Line { from: a0, to: a1 }, Segment::Line { from: b0, to: b1 }) => {
            let (d, e, offset) = (sub(*a1, *a0), sub(*b1, *b0), sub(*b0, *a0));
            let det = cross(d, e);
            if det.abs() > EPS * dist(*a0, *a1).max(dist(*b0, *b1)) {
                let (t, u) = (cross(offset, e) / det, cross(offset, d) / det);
                (-EPS..=1.0 + EPS).contains(&t)
                    && (-EPS..=1.0 + EPS).contains(&u)
                    && hit(add_scaled(*a0, d, t))
            } else {
                [*a0, *a1]
                    .into_iter()
                    .any(|p| on_line(*b0, *b1, p) && hit(p))
                    || [*b0, *b1]
                        .into_iter()
                        .any(|p| on_line(*a0, *a1, p) && hit(p))
                    || (on_line(*a0, *a1, add_scaled(*b0, e, 0.5)) && hit(add_scaled(*b0, e, 0.5)))
            }
        }
        (Segment::Line { from, to }, Segment::Arc { center, radius, .. })
        | (Segment::Arc { center, radius, .. }, Segment::Line { from, to }) => {
            let arc = if matches!(a, Segment::Arc { .. }) {
                a
            } else {
                b
            };
            let d = sub(*to, *from);
            let length2 = dot(d, d);
            if length2 <= EPS * EPS {
                return (dist(*from, *center) - radius).abs() <= EPS
                    && on_arc(arc, *from)
                    && hit(*from);
            }
            let t = dot(sub(*center, *from), d) / length2;
            let foot = add_scaled(*from, d, t);
            let h2 = radius * radius - dot(sub(foot, *center), sub(foot, *center));
            if h2 < -EPS {
                return false;
            }
            let dt = (h2.max(0.0) / length2).sqrt();
            [t - dt, t + dt].into_iter().any(|u| {
                let p = add_scaled(*from, d, u);
                (-EPS..=1.0 + EPS).contains(&u) && on_arc(arc, p) && hit(p)
            })
        }
        (
            Segment::Arc {
                center: ca,
                radius: ra,
                ..
            },
            Segment::Arc {
                center: cb,
                radius: rb,
                ..
            },
        ) => {
            let d = dist(*ca, *cb);
            if d <= EPS {
                if (ra - rb).abs() > EPS {
                    return false;
                }
                // Coincident circles: probe ends and midpoints to catch shared arc lengths.
                return [a, b].into_iter().any(|s| {
                    let (first, last) = ends(s);
                    let Segment::Arc { start_deg, .. } = s else {
                        return false;
                    };
                    let mid = (start_deg + s.sweep_deg().unwrap_or(0.0) / 2.0).to_radians();
                    let middle = Point {
                        x: ca.x + ra * mid.cos(),
                        y: ca.y + ra * mid.sin(),
                    };
                    [first, last, middle]
                        .into_iter()
                        .any(|p| on_arc(a, p) && on_arc(b, p) && hit(p))
                });
            }
            if d > ra + rb + EPS || d < (ra - rb).abs() - EPS {
                return false;
            }
            let x = (ra * ra - rb * rb + d * d) / (2.0 * d);
            let h = (ra * ra - x * x).max(0.0).sqrt();
            let unit = Point {
                x: (cb.x - ca.x) / d,
                y: (cb.y - ca.y) / d,
            };
            let foot = add_scaled(*ca, unit, x);
            [-h, h].into_iter().any(|y| {
                let p = Point {
                    x: foot.x - unit.y * y,
                    y: foot.y + unit.x * y,
                };
                on_arc(a, p) && on_arc(b, p) && hit(p)
            })
        }
    }
}

#[cfg(test)]
#[path = "outline_repair_tests.rs"]
mod tests;
