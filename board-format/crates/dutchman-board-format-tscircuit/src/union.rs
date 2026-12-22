//! The edge of several contours drawn over each other, for the one outline a polygon pad has.
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use dutchman_board_model::{Bounds, BoxIndex, Point};
use std::collections::{BTreeMap, BTreeSet};

/// Millimeters: corners this close are one corner. Far less than the sagitta of our chords.
const SNAP: f64 = 1e-6;
/// Millimeters: how far beside an edge we look whether there is copper.
const BESIDE: f64 = 1e-5;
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
    fn meetings(&self, other: &Edge) -> Vec<f64> {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let (ox, oy) = (other.b.x - other.a.x, other.b.y - other.a.y);
        let length = dx * dx + dy * dy;
        let mut found = Vec::new();
        for p in [other.a, other.b] {
            let t = ((p.x - self.a.x) * dx + (p.y - self.a.y) * dy) / length;
            if t > 0.0 && t < 1.0 && self.at(t).distance(p) <= SNAP {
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

/// Whether any contour holds a point.
fn covered(
    p: Point,
    edges: &[Edge],
    index: &BoxIndex,
    contours: usize,
    work: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    let mut inside = vec![false; contours];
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
    Ok(inside.contains(&true))
}

/// The edge of the area that the contours cover together: outer contours counterclockwise, and
/// the gaps they leave clockwise. `None` when the edge does not close.
pub(super) fn loops(
    contours: &[Vec<Point>],
    work: &mut WorkMeter,
) -> Result<Option<Vec<Vec<Point>>>, BudgetExceeded> {
    let mut edges = Vec::new();
    for (contour, points) in contours.iter().enumerate() {
        let ends = points.iter().cycle().skip(1);
        for (a, b) in points.iter().zip(ends) {
            if a.distance(*b) > SNAP {
                edges.push(Edge {
                    a: *a,
                    b: *b,
                    contour,
                });
            }
        }
    }
    if edges.len() > MOST_EDGES {
        return Ok(None);
    }
    work.spend(edges.len() as u64)?;
    let index = BoxIndex::new(edges.iter().map(Edge::bounds));
    let mut corners = Corners::default();
    let mut kept: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (i, edge) in edges.iter().enumerate() {
        let mut cuts = vec![0.0, 1.0];
        for j in index.near(&edge.bounds().grown(SNAP), work)? {
            if let Some(other) = edges.get(j).filter(|_| j != i) {
                cuts.extend(edge.meetings(other));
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
            let away = BESIDE.min(length / 4.0) / length;
            let beside = |way: f64| {
                Point::new(
                    (a.x + b.x) / 2.0 - (b.y - a.y) * away * way,
                    (a.y + b.y) / 2.0 + (b.x - a.x) * away * way,
                )
            };
            let left = covered(beside(1.0), &edges, &index, contours.len(), work)?;
            let right = covered(beside(-1.0), &edges, &index, contours.len(), work)?;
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
        let mut work = WorkMeter::new(&Budget::default());
        let found = loops(contours, &mut work).unwrap().unwrap();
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
}
