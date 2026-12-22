//! The area of a region whose contours touch, overlap, or lie in one another, as separate pieces
//! with holes that are apart.
//!
//! Contours are polygons here; a caller turns arcs into chords first. Only contours that meet
//! are redrawn, so the others come back as they are. For those that meet, we cut every edge
//! where another one crosses or touches it, take each cut part once, ask on which of its sides
//! there is material, keep the parts with material on one side only, and join them into loops.
//! A part that two contours share is one part with two owners, so edges that lie on one another
//! need no special case. Corners closer than [`SNAP`] are one corner.

use crate::geometry::{signed_area, FillRule, Point};
use crate::nearby::{Bounds, BoxIndex};
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use std::collections::BTreeMap;

/// Millimeters: corners this close are one corner.
const SNAP: f64 = 1e-6;
/// The most edges we join. A plane with 5,000 round holes has a quarter of this.
const MOST_EDGES: usize = 1_000_000;
/// Square millimeters: a smaller loop is rounding, not material.
const SPECK: f64 = 1e-10;

/// For each contour a ray crosses: whether the count is odd, and the winding number.
type Around = BTreeMap<usize, (bool, i64)>;

/// A contour of the result.
#[derive(Debug, Clone, PartialEq)]
pub enum MergedRing {
    /// The input contour with this number, which meets no other one and stays as it is.
    Input(usize),
    /// A new polygon.
    Traced(Vec<Point>),
}

/// One connected piece of material: its outer contour and the holes in it.
#[derive(Debug, Clone, PartialEq)]
pub struct MergedPiece {
    pub outer: MergedRing,
    pub holes: Vec<MergedRing>,
}

/// The pieces of the material of a region. `contours[0]` is the outer contour, the others are its
/// holes. Without a fill rule, material is inside the outer contour and inside no hole. With one,
/// all contours count by that rule.
///
/// Traced outer contours run counterclockwise and traced holes clockwise. A hole contour may
/// pass a corner twice, where two holes or a hole and the edge touch. `None` when a number is not
/// finite, there is too much to join, or the parts do not close into loops.
pub fn merge_contours(
    contours: &[Vec<Point>],
    rule: Option<FillRule>,
    meter: &mut WorkMeter,
) -> Result<Option<Vec<MergedPiece>>, BudgetExceeded> {
    let total = contours.iter().map(Vec::len).fold(0, usize::saturating_add);
    let finite = contours
        .iter()
        .flatten()
        .all(|p| p.x.is_finite() && p.y.is_finite());
    if total > MOST_EDGES || !finite || contours.first().is_none_or(|c| c.len() < 3) {
        return Ok(None);
    }
    meter.spend(total as u64)?;
    let mut edges = Vec::with_capacity(total);
    for (contour, points) in contours.iter().enumerate() {
        let ends = points.iter().cycle().skip(1);
        edges.extend(points.iter().zip(ends).map(|(a, b)| Edge {
            a: *a,
            b: *b,
            contour,
        }));
    }
    let index = BoxIndex::new(edges.iter().map(Edge::bounds));
    let groups = groups(&edges, &index, contours.len(), rule, meter)?;
    let mut outers: Vec<MergedRing> = Vec::new();
    let mut holes: Vec<(MergedRing, Point)> = Vec::new();
    for group in &groups {
        let Some(&first) = group.first() else {
            continue;
        };
        let Some(start) = contours.get(first).and_then(|c| c.first()) else {
            continue;
        };
        // A group away from the outer contour that lies in another hole, or outside of the
        // region, has no material to take away.
        if rule.is_none() && first != 0 {
            let around = cast(&edges, &index, *start, false, meter)?;
            let inside =
                |c: &usize| group.binary_search(c).is_err() && around.get(c).is_some_and(|s| s.0);
            if !inside(&0) || around.keys().any(|c| *c != 0 && inside(c)) {
                continue;
            }
        }
        if group.len() == 1 && rule.is_none() {
            if first == 0 {
                outers.push(MergedRing::Input(0));
            } else if let Some(probe) = contours.get(first).and_then(|c| middle(c)) {
                holes.push((MergedRing::Input(first), probe));
            }
            continue;
        }
        let Some(loops) = trace(&edges, &index, group, rule, meter)? else {
            return Ok(None);
        };
        for points in loops {
            let area = signed_area_near(&points);
            if area > SPECK {
                outers.push(MergedRing::Traced(points));
            } else if area < -SPECK {
                if let Some(probe) = middle(&points) {
                    holes.push((MergedRing::Traced(points), probe));
                }
            }
        }
    }
    assemble(contours, outers, holes, meter)
}

#[derive(Debug, Clone, Copy)]
struct Edge {
    a: Point,
    b: Point,
    contour: usize,
}

impl Edge {
    fn bounds(&self) -> Bounds {
        Bounds::around([self.a, self.b])
    }

    /// How far `p` is from the edge.
    fn away(&self, p: Point) -> f64 {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let square = dx * dx + dy * dy;
        let t = if square > 0.0 {
            (((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / square).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Point::new(self.a.x + t * dx, self.a.y + t * dy).distance(p)
    }

    /// The fractions of both edges where the two cross between their ends.
    fn crossing(&self, other: &Edge) -> Option<f64> {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let (ox, oy) = (other.b.x - other.a.x, other.b.y - other.a.y);
        let across = dx * oy - dy * ox;
        if across == 0.0 {
            return None;
        }
        let (px, py) = (other.a.x - self.a.x, other.a.y - self.a.y);
        let t = (px * oy - py * ox) / across;
        let u = (px * dy - py * dx) / across;
        (t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0).then_some(t)
    }

    fn touches(&self, other: &Edge) -> bool {
        self.away(other.a) <= SNAP
            || self.away(other.b) <= SNAP
            || other.away(self.a) <= SNAP
            || other.away(self.b) <= SNAP
            || self.crossing(other).is_some()
    }

    /// Adds the fractions of this edge, between its ends, where the other one meets it.
    fn cuts(&self, other: &Edge, cuts: &mut Vec<f64>) {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let square = dx * dx + dy * dy;
        for p in [other.a, other.b] {
            let t = ((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / square;
            let on = Point::new(self.a.x + t * dx, self.a.y + t * dy);
            if t > 0.0 && t < 1.0 && on.distance(p) <= SNAP {
                cuts.push(t);
            }
        }
        cuts.extend(self.crossing(other));
    }
}

fn root(parent: &mut [usize], mut at: usize) -> usize {
    while let Some(&up) = parent.get(at) {
        if up == at {
            break;
        }
        let over = parent.get(up).copied().unwrap_or(up);
        if let Some(slot) = parent.get_mut(at) {
            *slot = over;
        }
        at = over;
    }
    at
}

/// The contours that meet, directly or through others, as sorted lists. With a fill rule all
/// contours are one group, because one that lies in another one counts too.
fn groups(
    edges: &[Edge],
    index: &BoxIndex,
    count: usize,
    rule: Option<FillRule>,
    meter: &mut WorkMeter,
) -> Result<Vec<Vec<usize>>, BudgetExceeded> {
    if rule.is_some() {
        return Ok(vec![(0..count).collect()]);
    }
    let mut parent: Vec<usize> = (0..count).collect();
    for (i, edge) in edges.iter().enumerate() {
        let mut place = edge.bounds().grown(SNAP);
        index.visit(&mut place, meter, &mut |j, _, _| {
            let Some(other) = edges.get(j).filter(|o| j > i && o.contour != edge.contour) else {
                return Ok(());
            };
            let (a, b) = (
                root(&mut parent, edge.contour),
                root(&mut parent, other.contour),
            );
            if a != b && edge.touches(other) {
                if let Some(slot) = parent.get_mut(a.max(b)) {
                    *slot = a.min(b);
                }
            }
            Ok(())
        })?;
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for contour in 0..count {
        let of = root(&mut parent, contour);
        groups.entry(of).or_default().push(contour);
    }
    Ok(groups.into_values().collect())
}

/// What surrounds `p`, from a ray to the right, or with `up` upward.
fn cast(
    edges: &[Edge],
    index: &BoxIndex,
    p: Point,
    up: bool,
    meter: &mut WorkMeter,
) -> Result<Around, BudgetExceeded> {
    let mut found = Around::new();
    let mut ray = ray(p, up);
    index.visit(&mut ray, meter, &mut |i, _, _| {
        if let Some(edge) = edges.get(i) {
            if let Some(sign) = crosses(p, edge.a, edge.b, up) {
                let state = found.entry(edge.contour).or_default();
                state.0 = !state.0;
                state.1 += sign;
            }
        }
        Ok(())
    })?;
    Ok(found)
}

fn ray(p: Point, up: bool) -> Bounds {
    Bounds {
        left: p.x,
        bottom: p.y,
        right: if up { p.x } else { f64::INFINITY },
        top: if up { f64::INFINITY } else { p.y },
    }
}

/// Whether the edge from `a` to `b` crosses the ray from `p`, and which way: `1` when it goes
/// counterclockwise around `p`.
fn crosses(p: Point, a: Point, b: Point, up: bool) -> Option<i64> {
    let hit = if up {
        (a.x > p.x) != (b.x > p.x) && p.y < (b.y - a.y) * (p.x - a.x) / (b.x - a.x) + a.y
    } else {
        (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
    };
    let forward = if up { b.x < a.x } else { b.y > a.y };
    hit.then_some(if forward { 1 } else { -1 })
}

/// Corners by number, so that equal places have equal numbers.
#[derive(Default)]
struct Corners {
    points: Vec<Point>,
    cells: BTreeMap<(i64, i64), usize>,
}

impl Corners {
    fn number(&mut self, p: Point) -> usize {
        let cell = |v: f64| (v / SNAP).round() as i64;
        let (x, y) = (cell(p.x), cell(p.y));
        for dx in -1..=1_i64 {
            for dy in -1..=1_i64 {
                let near = (x.saturating_add(dx), y.saturating_add(dy));
                if let Some(i) = self.cells.get(&near) {
                    return *i;
                }
            }
        }
        let new = self.points.len();
        self.points.push(p);
        self.cells.insert((x, y), new);
        new
    }

    fn place(&self, number: usize) -> Point {
        self.points.get(number).copied().unwrap_or_default()
    }
}

/// A cut part of the edges, from its lower corner number to its higher one, and the contours that
/// run along it, each with `1` or `-1` for its direction.
struct Part {
    from: usize,
    to: usize,
    owners: Vec<(usize, i64)>,
}

/// Whether there is material, given what surrounds a place.
fn material(around: &Around, outer: bool, rule: Option<FillRule>) -> bool {
    match rule {
        None => {
            (!outer || around.get(&0).is_some_and(|s| s.0))
                && !around.iter().any(|(c, s)| *c != 0 && s.0)
        }
        Some(FillRule::EvenOdd) => around.values().filter(|s| s.0).count() % 2 == 1,
        Some(FillRule::NonZero) => around.values().map(|s| s.1).sum::<i64>() != 0,
    }
}

/// The loops around the material of one group of contours, with the material on their left.
/// `None` when they do not close.
fn trace(
    edges: &[Edge],
    index: &BoxIndex,
    group: &[usize],
    rule: Option<FillRule>,
    meter: &mut WorkMeter,
) -> Result<Option<Vec<Vec<Point>>>, BudgetExceeded> {
    let member = |c: usize| group.binary_search(&c).is_ok();
    let mut corners = Corners::default();
    let mut owned: BTreeMap<(usize, usize), Vec<(usize, i64)>> = BTreeMap::new();
    for (i, edge) in edges.iter().enumerate() {
        if !member(edge.contour) || edge.a.distance(edge.b) <= SNAP {
            continue;
        }
        let mut cuts = vec![0.0, 1.0];
        let mut place = edge.bounds().grown(SNAP);
        index.visit(&mut place, meter, &mut |j, _, _| {
            if let Some(other) = edges.get(j).filter(|o| j != i && member(o.contour)) {
                edge.cuts(other, &mut cuts);
            }
            Ok(())
        })?;
        meter.spend(cuts.len() as u64)?;
        cuts.sort_by(f64::total_cmp);
        let numbers: Vec<usize> = cuts
            .iter()
            .map(|t| {
                corners.number(Point::new(
                    edge.a.x + (edge.b.x - edge.a.x) * t,
                    edge.a.y + (edge.b.y - edge.a.y) * t,
                ))
            })
            .collect();
        for (&from, &to) in numbers.iter().zip(numbers.iter().skip(1)) {
            if from != to {
                let direction = if from < to { 1 } else { -1 };
                owned
                    .entry((from.min(to), from.max(to)))
                    .or_default()
                    .push((edge.contour, direction));
            }
        }
    }
    let parts: Vec<Part> = owned
        .into_iter()
        .map(|((from, to), owners)| Part { from, to, owners })
        .collect();
    let kept = sides(&parts, &corners, group, rule, meter)?;
    join(&kept, &corners, meter)
}

/// The parts with material on one side only, each directed so that it is on the left.
fn sides(
    parts: &[Part],
    corners: &Corners,
    group: &[usize],
    rule: Option<FillRule>,
    meter: &mut WorkMeter,
) -> Result<Vec<(usize, usize)>, BudgetExceeded> {
    let ends = |part: &Part| (corners.place(part.from), corners.place(part.to));
    let index = BoxIndex::new(parts.iter().map(|p| {
        let (a, b) = ends(p);
        Bounds::around([a, b])
    }));
    let mut at: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, part) in parts.iter().enumerate() {
        at.entry(part.from).or_default().push(i);
        at.entry(part.to).or_default().push(i);
    }
    let outer = group.first() == Some(&0);
    // Whether there is material left and right of each part.
    let mut known: Vec<Option<(bool, bool)>> = vec![None; parts.len()];
    for (i, part) in parts.iter().enumerate() {
        if known.get(i).copied().flatten().is_some() {
            continue;
        }
        let (a, b) = ends(part);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        // The ray runs across the part, not along it.
        let up = dx.abs() > dy.abs();
        let p = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let mut around = Around::new();
        let mut place = ray(p, up);
        index.visit(&mut place, meter, &mut |j, _, meter| {
            let Some(other) = parts.get(j).filter(|_| j != i) else {
                return Ok(());
            };
            let (c, d) = ends(other);
            if let Some(sign) = crosses(p, c, d, up) {
                meter.spend(other.owners.len() as u64)?;
                for &(contour, direction) in &other.owners {
                    let state = around.entry(contour).or_default();
                    state.0 = !state.0;
                    state.1 += sign * direction;
                }
            }
            Ok(())
        })?;
        // That is the side the ray runs to. The other one has this part around it too.
        let ahead = material(&around, outer, rule);
        let sign = if (up && dx < 0.0) || (!up && dy > 0.0) {
            1
        } else {
            -1
        };
        for &(contour, direction) in &part.owners {
            let state = around.entry(contour).or_default();
            state.0 = !state.0;
            state.1 += sign * direction;
        }
        let behind = material(&around, outer, rule);
        let left_is_ahead = if up { dx > 0.0 } else { dy < 0.0 };
        let found = if left_is_ahead {
            (ahead, behind)
        } else {
            (behind, ahead)
        };
        // Where only two parts meet, both have the same material on their sides, so one ray
        // serves a whole run of them.
        let mut run = vec![(i, found)];
        while let Some((j, (left, right))) = run.pop() {
            let Some(slot) = known.get_mut(j).filter(|s| s.is_none()) else {
                continue;
            };
            *slot = Some((left, right));
            let Some(one) = parts.get(j) else {
                continue;
            };
            meter.spend(1)?;
            for corner in [one.from, one.to] {
                let Some(&[first, second]) = at.get(&corner).map(Vec::as_slice) else {
                    continue;
                };
                let next = if first == j { second } else { first };
                if let Some(two) = parts.get(next) {
                    let same = (one.to == corner) != (two.to == corner);
                    run.push((next, if same { (left, right) } else { (right, left) }));
                }
            }
        }
    }
    Ok(parts
        .iter()
        .zip(known)
        .filter_map(|(part, sides)| match sides? {
            (true, false) => Some((part.from, part.to)),
            (false, true) => Some((part.to, part.from)),
            _ => None,
        })
        .collect())
}

/// The directed parts joined end to end. At a corner we go on along the first part clockwise from
/// the one we came on. That walks around one piece of material, so holes that touch in a point
/// become one hole, and pieces that touch in a point stay apart.
fn join(
    kept: &[(usize, usize)],
    corners: &Corners,
    meter: &mut WorkMeter,
) -> Result<Option<Vec<Vec<Point>>>, BudgetExceeded> {
    let mut leaving: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &(from, _)) in kept.iter().enumerate() {
        leaving.entry(from).or_default().push(i);
    }
    let angle = |from: usize, to: usize| {
        let (a, b) = (corners.place(from), corners.place(to));
        (b.y - a.y).atan2(b.x - a.x)
    };
    let mut used = vec![false; kept.len()];
    let mut loops = Vec::new();
    for start in 0..kept.len() {
        if used.get(start) != Some(&false) {
            continue;
        }
        let mut points = Vec::new();
        let mut current = start;
        loop {
            let (Some(slot), Some(&(from, to))) = (used.get_mut(current), kept.get(current)) else {
                return Ok(None);
            };
            if *slot {
                return Ok(None);
            }
            *slot = true;
            points.push(corners.place(from));
            let back = angle(to, from);
            let ways = leaving.get(&to).map_or(&[][..], Vec::as_slice);
            meter.spend(ways.len() as u64 + 1)?;
            let turn = |way: &usize| {
                let end = kept.get(*way).map_or(to, |e| e.1);
                (angle(to, end) - back).rem_euclid(std::f64::consts::TAU)
            };
            let Some(next) = ways
                .iter()
                .copied()
                .max_by(|a, b| turn(a).total_cmp(&turn(b)))
            else {
                return Ok(None);
            };
            if next == start {
                break;
            }
            current = next;
        }
        loops.push(points);
    }
    Ok(Some(loops))
}

/// The signed area, from the first corner so that large coordinates lose no digits.
fn signed_area_near(points: &[Point]) -> f64 {
    let origin = points.first().copied().unwrap_or_default();
    let moved: Vec<Point> = points
        .iter()
        .map(|p| Point::new(p.x - origin.x, p.y - origin.y))
        .collect();
    signed_area(&moved)
}

/// The middle of the first edge of a contour.
fn middle(points: &[Point]) -> Option<Point> {
    let (a, b) = (points.first()?, points.get(1)?);
    Some(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
}

/// Gives each hole to the smallest outer contour around it.
fn assemble(
    contours: &[Vec<Point>],
    outers: Vec<MergedRing>,
    holes: Vec<(MergedRing, Point)>,
    meter: &mut WorkMeter,
) -> Result<Option<Vec<MergedPiece>>, BudgetExceeded> {
    let mut edges = Vec::new();
    let mut areas = Vec::with_capacity(outers.len());
    for (i, ring) in outers.iter().enumerate() {
        let points = match ring {
            MergedRing::Input(c) => contours.get(*c).map_or(&[][..], Vec::as_slice),
            MergedRing::Traced(points) => points,
        };
        let ends = points.iter().cycle().skip(1);
        edges.extend(points.iter().zip(ends).map(|(a, b)| Edge {
            a: *a,
            b: *b,
            contour: i,
        }));
        areas.push(signed_area_near(points).abs());
    }
    let index = BoxIndex::new(edges.iter().map(Edge::bounds));
    let mut pieces: Vec<MergedPiece> = outers
        .into_iter()
        .map(|outer| MergedPiece {
            outer,
            holes: Vec::new(),
        })
        .collect();
    let area = |i: &usize| areas.get(*i).copied().unwrap_or(f64::INFINITY);
    for (ring, probe) in holes {
        let owner = if pieces.len() == 1 {
            Some(0)
        } else {
            cast(&edges, &index, probe, false, meter)?
                .into_iter()
                .filter(|(_, state)| state.0)
                .map(|(i, _)| i)
                .min_by(|a, b| area(a).total_cmp(&area(b)))
        };
        let Some(piece) = owner.and_then(|i| pieces.get_mut(i)) else {
            return Ok(None);
        };
        piece.holes.push(ring);
    }
    Ok(Some(pieces))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dutchman_board_core::Budget;

    fn square(x: f64, y: f64, side: f64) -> Vec<Point> {
        vec![
            Point::new(x, y),
            Point::new(x + side, y),
            Point::new(x + side, y + side),
            Point::new(x, y + side),
        ]
    }

    fn hole(x: f64, y: f64, side: f64) -> Vec<Point> {
        let mut points = square(x, y, side);
        points.reverse();
        points
    }

    /// The area of each piece, smallest first, and the number of holes of all pieces.
    fn pieces(contours: &[Vec<Point>], rule: Option<FillRule>) -> (Vec<f64>, usize) {
        let mut meter = WorkMeter::new(&Budget::default());
        let found = merge_contours(contours, rule, &mut meter);
        assert!(matches!(found, Ok(Some(_))), "{found:?}");
        let found = found.ok().flatten().unwrap_or_default();
        let area = |ring: &MergedRing| match ring {
            MergedRing::Input(i) => contours.get(*i).map_or(0.0, |c| signed_area(c)),
            MergedRing::Traced(points) => signed_area(points),
        };
        let mut areas: Vec<f64> = found
            .iter()
            .map(|p| area(&p.outer) - p.holes.iter().map(|h| area(h).abs()).sum::<f64>())
            .collect();
        areas.sort_by(f64::total_cmp);
        (areas, found.iter().map(|p| p.holes.len()).sum())
    }

    #[track_caller]
    fn check(contours: &[Vec<Point>], areas: &[f64], holes: usize) {
        let found = pieces(contours, None);
        assert_eq!(found.0.len(), areas.len(), "{found:?}");
        for (a, b) in found.0.iter().zip(areas) {
            assert!((a - b).abs() < 1e-6, "{found:?}");
        }
        assert_eq!(found.1, holes, "{found:?}");
    }

    #[test]
    fn holes_that_overlap_touch_or_repeat_are_one() {
        let plate = square(0.0, 0.0, 10.0);
        // Overlapping by 1 by 1; a shared side; a shared corner; the same one twice.
        check(
            &[plate.clone(), hole(2.0, 2.0, 2.0), hole(3.0, 3.0, 2.0)],
            &[93.0],
            1,
        );
        check(
            &[plate.clone(), hole(2.0, 2.0, 2.0), hole(4.0, 2.0, 2.0)],
            &[92.0],
            1,
        );
        check(
            &[plate.clone(), hole(2.0, 2.0, 2.0), hole(4.0, 4.0, 2.0)],
            &[92.0],
            1,
        );
        check(
            &[plate.clone(), hole(2.0, 2.0, 2.0), hole(2.0, 2.0, 2.0)],
            &[96.0],
            1,
        );
        // One in the other, and one outside.
        check(
            &[plate.clone(), hole(2.0, 2.0, 4.0), hole(3.0, 3.0, 1.0)],
            &[84.0],
            1,
        );
        check(&[plate, hole(20.0, 2.0, 4.0)], &[100.0], 0);
    }

    #[test]
    fn a_hole_on_or_over_the_edge_becomes_part_of_it() {
        let plate = square(0.0, 0.0, 10.0);
        check(&[plate.clone(), hole(0.0, 2.0, 2.0)], &[96.0], 0);
        check(&[plate.clone(), hole(-1.0, 2.0, 2.0)], &[98.0], 0);
        // A diamond that touches the lower side in a point.
        let diamond = [(5.0, 0.0), (4.0, 1.0), (5.0, 2.0), (6.0, 1.0)];
        let diamond = diamond.map(|(x, y)| Point::new(x, y)).to_vec();
        check(&[plate, diamond], &[98.0], 0);
    }

    #[test]
    fn holes_that_cut_the_area_leave_each_piece() {
        let plate = square(0.0, 0.0, 10.0);
        let chain: Vec<Vec<Point>> = std::iter::once(plate)
            .chain((0..6).map(|i| hole(4.0, f64::from(i) * 1.8, 2.0)))
            .collect();
        check(&chain, &[40.0, 40.0], 0);
    }

    #[test]
    fn copper_that_holes_enclose_is_a_piece() {
        // Four holes of 1 by 4 and 4 by 1 around 2 by 2 of copper, and a hole in that copper.
        let side = |x0: f64, y0: f64, x1: f64, y1: f64| {
            [(x0, y0), (x0, y1), (x1, y1), (x1, y0)]
                .map(|(x, y)| Point::new(x, y))
                .to_vec()
        };
        let contours = [
            square(0.0, 0.0, 10.0),
            side(3.0, 3.0, 4.0, 7.0),
            side(6.0, 3.0, 7.0, 7.0),
            side(3.0, 3.0, 7.0, 4.0),
            side(3.0, 6.0, 7.0, 7.0),
            hole(4.5, 4.5, 1.0),
        ];
        check(&contours, &[3.0, 84.0], 2);
    }

    #[test]
    fn a_fill_rule_keeps_the_island_of_a_hole_in_a_hole() {
        let contours = [
            square(0.0, 0.0, 10.0),
            hole(2.0, 2.0, 6.0),
            hole(4.0, 4.0, 2.0),
        ];
        assert_eq!(
            pieces(&contours, Some(FillRule::EvenOdd)),
            (vec![4.0, 64.0], 1)
        );
        // Both holes run clockwise, so the winding number inside the inner one is -1.
        assert_eq!(
            pieces(&contours, Some(FillRule::NonZero)),
            (vec![4.0, 64.0], 1)
        );
    }

    #[test]
    fn numbers_that_are_not_finite_are_refused() {
        let mut meter = WorkMeter::new(&Budget::default());
        let mut bad = hole(2.0, 2.0, 2.0);
        bad.push(Point::new(f64::NAN, 1.0));
        let found = merge_contours(&[square(0.0, 0.0, 10.0), bad], None, &mut meter);
        assert_eq!(found, Ok(None));
    }
}
