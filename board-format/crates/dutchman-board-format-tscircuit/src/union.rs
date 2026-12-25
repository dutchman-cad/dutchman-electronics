//! The edge of several contours drawn over each other, for the outlines a polygon pad has.
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use dutchman_board_model::{Bounds, BoxIndex, Point};
use std::collections::{BTreeMap, BTreeSet};

/// Millimeters: corners this close are one corner. Far less than the sagitta of our chords.
const SNAP: f64 = 1e-6;
/// Millimeters: how far beside an edge we look whether there is copper.
const BESIDE: f64 = 1e-5;
/// [`SNAP`] and [`BESIDE`] for a second try when the edge does not close: many short chords of
/// nearly the same circle, as the round ends of a stroked curve have, leave slivers thinner than
/// the first pair can tell apart.
const FINE: (f64, f64) = (1e-8, 1e-7);
/// [`SNAP`] and [`BESIDE`] for the last try, on edges that are cut until none crosses another.
const CUT: (f64, f64) = (SNAP, 1e-8);
/// How often the last try cuts the edges. Moving a cut to its corner can make a new crossing, but
/// hardly ever more than once.
const ROUNDS: usize = 8;
/// A pad with more edges than this is not joined into one outline.
const MOST_EDGES: usize = 20_000;

#[derive(Clone, Copy)]
struct Edge {
    a: Point,
    b: Point,
    contour: usize,
}

impl Edge {
    fn bounds(&self) -> Bounds {
        Bounds::around([self.a, self.b])
    }

    fn at(&self, t: f64) -> Point {
        Point::new(
            self.a.x + (self.b.x - self.a.x) * t,
            self.a.y + (self.b.y - self.a.y) * t,
        )
    }

    /// Where the other edge meets this one, as fractions of its length without its own ends.
    fn meetings(&self, other: &Edge, snap: f64) -> Vec<f64> {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let (ox, oy) = (other.b.x - other.a.x, other.b.y - other.a.y);
        let length = dx * dx + dy * dy;
        let mut found = Vec::new();
        for p in [other.a, other.b] {
            let t = ((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / length;
            if t > 0.0 && t < 1.0 && self.at(t).distance(p) <= snap {
                found.push(t);
            }
        }
        let across = dx * oy - dy * ox;
        if across != 0.0 {
            let (px, py) = (other.a.x - self.a.x, other.a.y - self.a.y);
            let t = (px * oy - py * ox) / across;
            let u = (px * dy - py * dx) / across;
            if t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 {
                found.push(t);
            }
        }
        found
    }
}

/// Corners by number, so that equal places have equal numbers.
#[derive(Default)]
struct Corners {
    snap: f64,
    points: Vec<Point>,
    cells: BTreeMap<(i64, i64), usize>,
}

impl Corners {
    fn number(&mut self, p: Point) -> usize {
        let snap = self.snap;
        let cell = |v: f64| (v / snap).round() as i64;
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

/// One step of a drawing: the inside of the first contour, without the insides of the others, is
/// added to the copper or taken away from it.
pub(super) struct Step {
    pub(super) adds: bool,
    pub(super) contours: Vec<Vec<Point>>,
}

/// Whether there is copper at a point after all steps.
fn covered(
    p: Point,
    edges: &[Edge],
    index: &BoxIndex,
    steps: &[Step],
    work: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    let mut inside = vec![false; steps.iter().map(|s| s.contours.len()).sum()];
    // The edges that a ray to the right of the point may cross.
    let mut ray = Bounds {
        left: p.x,
        bottom: p.y,
        right: f64::INFINITY,
        top: p.y,
    };
    index.visit(&mut ray, work, &mut |i, _, _| {
        if let Some(Edge { a, b, contour }) = edges.get(i) {
            let crosses =
                (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
            if let Some(side) = inside.get_mut(*contour).filter(|_| crosses) {
                *side = !*side;
            }
        }
        Ok(())
    })?;
    let mut inside = inside.into_iter();
    let mut copper = false;
    for step in steps {
        let outer = inside.next().unwrap_or(false);
        let holes = step.contours.len().saturating_sub(1);
        let mut gap = false;
        for hole in inside.by_ref().take(holes) {
            gap = gap || hole;
        }
        if outer && !gap {
            copper = step.adds;
        }
    }
    Ok(copper)
}

/// The edge of the copper after all steps: outer contours counterclockwise, and the gaps they
/// leave clockwise. Each step has at least one contour. `None` when the edge does not close.
pub(super) fn loops(
    steps: &[Step],
    work: &mut WorkMeter,
) -> Result<Option<Vec<Vec<Point>>>, BudgetExceeded> {
    for sizes in [(SNAP, BESIDE), FINE] {
        if let Some(found) = loops_at(&edges(steps, sizes.0), steps, sizes, work)? {
            return Ok(Some(found));
        }
    }
    match cut_apart(edges(steps, 0.0), CUT.0, work)? {
        Some(edges) => loops_at(&edges, steps, CUT, work),
        None => Ok(None),
    }
}

/// The edges of all contours that are longer than `least`.
fn edges(steps: &[Step], least: f64) -> Vec<Edge> {
    let mut edges = Vec::new();
    let contours = steps.iter().flat_map(|step| &step.contours);
    for (contour, points) in contours.enumerate() {
        let ends = points.iter().cycle().skip(1);
        for (a, b) in points.iter().zip(ends) {
            if a.distance(*b) > least {
                edges.push(Edge {
                    a: *a,
                    b: *b,
                    contour,
                });
            }
        }
    }
    edges
}

/// The same edges between corners, cut where they meet, until none crosses another. A cut moves to
/// its corner, and that can make two edges cross that did not cross before: circles that are
/// nearly the same have chords that cross at almost no angle. `None` when they do not come apart.
fn cut_apart(
    mut edges: Vec<Edge>,
    snap: f64,
    work: &mut WorkMeter,
) -> Result<Option<Vec<Edge>>, BudgetExceeded> {
    let mut corners = Corners {
        snap,
        ..Corners::default()
    };
    for edge in &mut edges {
        let (a, b) = (corners.number(edge.a), corners.number(edge.b));
        (edge.a, edge.b) = (corners.place(a), corners.place(b));
    }
    edges.retain(|e| e.a != e.b);
    for _ in 0..ROUNDS {
        if edges.len() > MOST_EDGES {
            return Ok(None);
        }
        work.spend(edges.len() as u64)?;
        let index = BoxIndex::new(edges.iter().map(Edge::bounds));
        let mut pieces = Vec::with_capacity(edges.len());
        let mut whole = true;
        for (i, edge) in edges.iter().enumerate() {
            let mut cuts = Vec::new();
            for j in index.near(&edge.bounds().grown(snap), work)? {
                if let Some(other) = edges.get(j).filter(|_| j != i) {
                    cuts.extend(edge.meetings(other, snap));
                }
            }
            cuts.sort_by(f64::total_cmp);
            let mut a = edge.a;
            for t in cuts {
                let number = corners.number(edge.at(t));
                let b = corners.place(number);
                if b != a && b != edge.b {
                    pieces.push(Edge { a, b, ..*edge });
                    a = b;
                    whole = false;
                }
            }
            if a != edge.b {
                pieces.push(Edge { a, ..*edge });
            }
        }
        edges = pieces;
        if whole {
            return Ok(Some(edges));
        }
    }
    Ok(None)
}

fn loops_at(
    edges: &[Edge],
    steps: &[Step],
    (snap, beside_by): (f64, f64),
    work: &mut WorkMeter,
) -> Result<Option<Vec<Vec<Point>>>, BudgetExceeded> {
    if edges.len() > MOST_EDGES {
        return Ok(None);
    }
    work.spend(edges.len() as u64)?;
    let index = BoxIndex::new(edges.iter().map(Edge::bounds));
    let mut corners = Corners {
        snap,
        ..Corners::default()
    };
    let mut kept: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (i, edge) in edges.iter().enumerate() {
        let mut cuts = vec![0.0, 1.0];
        for j in index.near(&edge.bounds().grown(snap), work)? {
            if let Some(other) = edges.get(j).filter(|_| j != i) {
                cuts.extend(edge.meetings(other, snap));
            }
        }
        cuts.sort_by(f64::total_cmp);
        let numbers: Vec<usize> = cuts.iter().map(|t| corners.number(edge.at(*t))).collect();
        for (from, to) in numbers.iter().zip(numbers.iter().skip(1)) {
            let (a, b) = (corners.place(*from), corners.place(*to));
            let length = a.distance(b);
            if from == to || length == 0.0 {
                continue;
            }
            // A point beside the middle of the piece, to its left or to its right.
            let away = beside_by.min(length / 4.0) / length;
            let beside = |way: f64| {
                Point::new(
                    (a.x + b.x) / 2.0 - (b.y - a.y) * away * way,
                    (a.y + b.y) / 2.0 + (b.x - a.x) * away * way,
                )
            };
            let left = covered(beside(1.0), edges, &index, steps, work)?;
            let right = covered(beside(-1.0), edges, &index, steps, work)?;
            // Copper lies to the left of every piece we keep.
            if left && !right {
                kept.insert((*from, *to));
            } else if right && !left {
                kept.insert((*to, *from));
            }
        }
    }
    Ok(chain(kept, &corners))
}

/// The pieces joined end to end, each in one loop.
fn chain(kept: BTreeSet<(usize, usize)>, corners: &Corners) -> Option<Vec<Vec<Point>>> {
    let mut next: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (from, to) in kept {
        next.entry(from).or_default().push(to);
    }
    let mut loops = Vec::new();
    while let Some(start) = next.keys().next().copied() {
        let mut numbers = vec![start];
        let (mut before, mut at) = (None, start);
        loop {
            let ways = next.get_mut(&at)?;
            // Where loops touch, the way farthest to the left stays on this one.
            let turn = |to: usize| {
                let (Some(before), here) = (before, corners.place(at)) else {
                    return 0.0;
                };
                let (from, to) = (corners.place(before), corners.place(to));
                let (ax, ay) = (here.x - from.x, here.y - from.y);
                let (bx, by) = (to.x - here.x, to.y - here.y);
                (ax * by - ay * bx).atan2(ax * bx + ay * by)
            };
            let to = ways
                .iter()
                .copied()
                .max_by(|a, b| turn(*a).total_cmp(&turn(*b)))?;
            ways.retain(|way| *way != to);
            if ways.is_empty() {
                next.remove(&at);
            }
            if to == start {
                break;
            }
            numbers.push(to);
            before = Some(at);
            at = to;
        }
        loops.push(numbers.into_iter().map(|n| corners.place(n)).collect());
    }
    Some(loops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dutchman_board_core::Budget;
    use dutchman_board_model::signed_area;

    fn square(x: f64, y: f64, side: f64) -> Vec<Point> {
        vec![
            Point::new(x, y),
            Point::new(x + side, y),
            Point::new(x + side, y + side),
            Point::new(x, y + side),
        ]
    }

    /// The areas of the loops, smallest first; a gap has a negative area.
    fn areas(contours: &[Vec<Point>]) -> Vec<f64> {
        let step = |points: &Vec<Point>| Step {
            adds: true,
            contours: vec![points.clone()],
        };
        drawn(&contours.iter().map(step).collect::<Vec<_>>())
    }

    fn drawn(steps: &[Step]) -> Vec<f64> {
        let mut work = WorkMeter::new(&Budget::default());
        let found = loops(steps, &mut work);
        assert!(matches!(found, Ok(Some(_))), "no loops");
        let found = found.ok().flatten().unwrap_or_default();
        let mut areas: Vec<f64> = found.iter().map(|l| signed_area(l)).collect();
        areas.sort_by(f64::total_cmp);
        areas
    }

    fn same(found: &[f64], expected: &[f64]) {
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for (a, b) in found.iter().zip(expected) {
            assert!((a - b).abs() < 1e-4, "{found:?} != {expected:?}");
        }
    }

    #[test]
    fn overlapping_squares_have_one_edge() {
        same(
            &areas(&[square(0.0, 0.0, 2.0), square(1.0, 1.0, 2.0)]),
            &[7.0],
        );
        // Side by side, with a shared side of 2.
        same(
            &areas(&[square(0.0, 0.0, 2.0), square(2.0, 0.0, 2.0)]),
            &[8.0],
        );
        // One inside the other, and the same one twice.
        same(
            &areas(&[square(0.0, 0.0, 3.0), square(1.0, 1.0, 1.0)]),
            &[9.0],
        );
        same(
            &areas(&[square(0.0, 0.0, 3.0), square(0.0, 0.0, 3.0)]),
            &[9.0],
        );
    }

    #[test]
    fn squares_apart_stay_apart_and_a_ring_keeps_its_gap() {
        same(
            &areas(&[square(0.0, 0.0, 1.0), square(5.0, 0.0, 2.0)]),
            &[1.0, 4.0],
        );
        // Two U shapes around a gap of 1 by 2, 3 by 4 outside. One runs clockwise.
        let left = [
            (0.0, 0.0),
            (1.5, 0.0),
            (1.5, 1.0),
            (1.0, 1.0),
            (1.0, 3.0),
            (1.5, 3.0),
            (1.5, 4.0),
            (0.0, 4.0),
        ];
        let left: Vec<Point> = left.iter().map(|(x, y)| Point::new(*x, *y)).collect();
        let right = left.iter().map(|p| Point::new(3.0 - p.x, p.y)).collect();
        same(&areas(&[left, right]), &[-2.0, 12.0]);
    }

    /// Circles that are almost the same, as KiCad's rounded coordinates leave them where a circle
    /// lies on the round end of a stroke. Their chords cross again and again at almost no angle.
    #[test]
    fn circles_that_are_nearly_the_same_have_one_edge() {
        let circle = |x: f64, y: f64, turn: f64| -> Vec<Point> {
            let at = |k: u32| (turn + 5.0 * f64::from(k)).to_radians().sin_cos();
            let on = |(sin, cos): (f64, f64)| Point::new(x + 0.1 * cos, y + 0.1 * sin);
            (0..72).map(|k| on(at(k))).collect()
        };
        for shift in [1e-7, 3e-7, 1e-6, 2e-6, 3e-6, 5e-6, 1e-5] {
            for turn in [0.0, 1e-4, 1e-3, 0.01, 0.1, 0.5] {
                let mut circles = vec![circle(0.0, 0.0, 0.0), circle(shift, 0.0, turn)];
                same(&areas(&circles), &[0.031376]);
                circles.push(circle(0.0, shift, -turn));
                same(&areas(&circles), &[0.031376]);
            }
        }
    }

    #[test]
    fn steps_run_in_their_order() {
        let step = |adds: bool, contours: Vec<Vec<Point>>| Step { adds, contours };
        let whole = || step(true, vec![square(0.0, 0.0, 4.0)]);
        let middle = || square(1.0, 1.0, 2.0);
        same(
            &drawn(&[whole(), step(false, vec![middle()])]),
            &[-4.0, 16.0],
        );
        // Copper that comes back after it was taken away.
        same(
            &drawn(&[
                whole(),
                step(false, vec![middle()]),
                step(true, vec![middle()]),
            ]),
            &[16.0],
        );
        // What is taken away has a hole of its own, so an island stays.
        same(
            &drawn(&[whole(), step(false, vec![middle(), square(1.5, 1.5, 1.0)])]),
            &[-4.0, 1.0, 16.0],
        );
        // A bite out of one side, up to the side itself.
        same(
            &drawn(&[whole(), step(false, vec![square(2.0, 1.0, 2.0)])]),
            &[12.0],
        );
        // Nothing is left.
        same(
            &drawn(&[whole(), step(false, vec![square(-1.0, -1.0, 6.0)])]),
            &[],
        );
    }
}
