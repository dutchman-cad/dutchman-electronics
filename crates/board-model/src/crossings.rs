//! A limit for work that grows with the crossings of an outline, not with its length.
//!
//! An outline of 2,000 edges can cross itself half a million times, and uniting or widening it
//! then makes that many corners. [`CrossingBudget::allows`] counts the crossings first. It looks
//! at the edges in squares and quarters a square only where many edges or crossings lie, so an
//! ordinary outline costs little more than one walk along it.

use crate::Point;

/// A straight edge, from its start to its end.
pub type Edge = (Point, Point);

/// The most crossings in the outlines of one board. An outline that a program saves has almost
/// none. The polygon engine gets very slow with a few hundred thousand of them (measured with the
/// zone fills of `kicad-pcb`, whose limit is the same).
const MAX_CROSSINGS: usize = 50_000;
/// The most work for edges that crowd together, over all outlines of a board. The time that the
/// engine takes to widen one crowded place grows with the third power of its edges (measured with
/// the zone fills of `kicad-pcb`, whose limit is the same).
const MAX_CROWD: u64 = 200_000_000;
/// The most edges, or crossings, in one square that are no crowd.
const CROWD: usize = 50;
/// The most steps for one board beyond [`STEPS_PER_EDGE`]. A step looks at one edge in one square,
/// or at one pair of edges.
const MAX_STEPS: u64 = 100_000_000;
/// The steps that each edge of an outline brings with it. They bound the work by the size of the
/// file; an ordinary outline needs no more.
const STEPS_PER_EDGE: u64 = 64;
/// How often a square is quartered at most. After this many times one of any size that a board
/// file can state is smaller than a rounding error.
const MAX_DEPTH: u32 = 64;

/// What is left for the crossings of one board's outlines.
#[derive(Clone, Copy, Debug)]
pub struct CrossingBudget {
    crossings: usize,
    crowd: u64,
    steps: u64,
}

impl Default for CrossingBudget {
    fn default() -> Self {
        CrossingBudget {
            crossings: MAX_CROSSINGS,
            crowd: MAX_CROWD,
            steps: MAX_STEPS,
        }
    }
}

impl CrossingBudget {
    /// A budget for `crossings` crossings in all, and with the usual limits for the rest.
    pub fn of(crossings: usize) -> Self {
        CrossingBudget {
            crossings,
            ..CrossingBudget::default()
        }
    }

    /// The crossings that are left.
    pub fn crossings(&self) -> usize {
        self.crossings
    }

    /// Takes the crossings of these edges, which are the contours of one area. `reach` is the
    /// size, in the units of the edges, of a place in which edges get in each other's way: twice
    /// the distance the area is widened by, or the size of a rounding error when it is only
    /// united.
    ///
    /// False when the edges need more than is left, or have a coordinate that is no number. The
    /// area must then not be handed to the polygon engine. It takes nothing but the steps, so the
    /// next area has the same chance.
    pub fn allows(&mut self, edges: &[Edge], reach: f64) -> bool {
        self.find(edges, reach).is_some()
    }

    /// Like [`CrossingBudget::allows`], and says where one of the crossings is, if there is any.
    /// `None` where `allows` is false.
    pub fn find(&mut self, edges: &[Edge], reach: f64) -> Option<Option<Point>> {
        let own = (edges.len() as u64).saturating_mul(STEPS_PER_EDGE);
        let mut look = Look {
            edges,
            reach,
            first: None,
            left: CrossingBudget {
                steps: self.steps.saturating_add(own),
                ..*self
            },
        };
        let fits = look.all().is_some();
        // The steps that an outline brings with it are not kept for the next one.
        let steps = self.steps.min(look.left.steps);
        if fits {
            *self = look.left;
        }
        self.steps = steps;
        fits.then_some(look.first)
    }
}

/// A square, from its lower left corner. The left and lower sides belong to it, and the others to
/// its neighbors.
#[derive(Clone, Copy)]
struct Square {
    x: f64,
    y: f64,
    size: f64,
}

impl Square {
    fn quarters(&self) -> [Square; 4] {
        let size = self.size / 2.0;
        [(0.0, 0.0), (size, 0.0), (0.0, size), (size, size)].map(|(x, y)| Square {
            x: self.x + x,
            y: self.y + y,
            size,
        })
    }

    fn holds(&self, p: Point) -> bool {
        (self.x..self.x + self.size).contains(&p.x) && (self.y..self.y + self.size).contains(&p.y)
    }

    /// Whether an edge touches the square, or passes so close by that rounding hides which.
    fn touches(&self, (a, b): Edge) -> bool {
        let half = self.size / 2.0;
        let (x, y) = (self.x + half, self.y + half);
        // A little more than half the size, so that no edge falls between two squares.
        let half = half * (1.0 + 1e-9);
        if a.x.min(b.x) > x + half
            || a.x.max(b.x) < x - half
            || a.y.min(b.y) > y + half
            || a.y.max(b.y) < y - half
        {
            return false;
        }
        // The square is on both sides of the line through the edge.
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let off = dx * (y - a.y) - dy * (x - a.x);
        off.abs() <= (dx.abs() + dy.abs()) * half
    }
}

/// Where two edges cross at a point inside both.
fn crossing((a, b): Edge, (c, d): Edge) -> Option<Point> {
    let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (from, to) = (side(a, b, c), side(a, b, d));
    let apart = |p: f64, q: f64| (p < 0.0 && q > 0.0) || (p > 0.0 && q < 0.0);
    if !apart(from, to) || !apart(side(c, d, a), side(c, d, b)) {
        return None;
    }
    let t = from / (from - to);
    Some(Point {
        x: c.x + (d.x - c.x) * t,
        y: c.y + (d.y - c.y) * t,
    })
}

/// One count of the crossings of some edges, and what is left for it.
struct Look<'a> {
    edges: &'a [Edge],
    reach: f64,
    /// The first crossing that was counted.
    first: Option<Point>,
    left: CrossingBudget,
}

impl Look<'_> {
    /// Takes `count` steps, or `None` when fewer are left.
    fn steps(&mut self, count: usize) -> Option<()> {
        self.left.steps = self.left.steps.checked_sub(count as u64)?;
        Some(())
    }

    /// Takes all crossings of the edges, or `None` when that is more than is left.
    fn all(&mut self) -> Option<()> {
        let Some(&(first, _)) = self.edges.first() else {
            return Some(());
        };
        let (mut low, mut high) = (first, first);
        for p in self.edges.iter().flat_map(|&(a, b)| [a, b]) {
            if !p.x.is_finite() || !p.y.is_finite() {
                return None;
            }
            low = Point {
                x: low.x.min(p.x),
                y: low.y.min(p.y),
            };
            high = Point {
                x: high.x.max(p.x),
                y: high.y.max(p.y),
            };
        }
        let whole = Square {
            x: low.x,
            y: low.y,
            size: (high.x - low.x).max(high.y - low.y),
        };
        if !whole.size.is_finite() {
            return None;
        }
        // The squares still to look at, with the edges in them, and how often each was quartered.
        let every: Vec<u32> = (0..u32::try_from(self.edges.len()).ok()?).collect();
        let mut open = vec![(whole, every, 0u32)];
        while let Some((square, here, depth)) = open.pop() {
            let least = square.size <= self.reach || depth >= MAX_DEPTH;
            if (least || here.len() <= CROWD) && self.look_at(&square, &here, least)? {
                continue;
            }
            for quarter in square.quarters() {
                self.steps(here.len())?;
                let inside: Vec<u32> = here
                    .iter()
                    .copied()
                    .filter(|&i| self.edge(i).is_some_and(|e| quarter.touches(e)))
                    .collect();
                if inside.len() > 1 {
                    open.push((quarter, inside, depth.saturating_add(1)));
                }
            }
        }
        Some(())
    }

    fn edge(&self, i: u32) -> Option<Edge> {
        self.edges.get(usize::try_from(i).ok()?).copied()
    }

    /// Takes the crossings in one square. False when they crowd there and the square is not yet
    /// the `least` size: then nothing but steps was taken, and its quarters are looked at.
    fn look_at(&mut self, square: &Square, here: &[u32], least: bool) -> Option<bool> {
        if least {
            // Too many edges for the engine are too many to compare here, too.
            self.left.crowd.checked_sub(crowded(here.len()))?;
        }
        let mut found = 0usize;
        let mut one = None;
        for (k, &i) in here.iter().enumerate() {
            let rest = here.get(k.saturating_add(1)..).unwrap_or_default();
            self.steps(rest.len())?;
            let Some(edge) = self.edge(i) else {
                continue;
            };
            let crossed = rest.iter().filter_map(|&j| {
                let other = self.edge(j);
                let at = other.and_then(|other| crossing(edge, other));
                at.filter(|&p| square.holds(p))
            });
            for at in crossed {
                one.get_or_insert(at);
                found = found.saturating_add(1);
            }
        }
        if found > CROWD && !least {
            return Some(false);
        }
        self.left.crossings = self.left.crossings.checked_sub(found)?;
        self.first = self.first.or(one);
        if least {
            // Each crossing cuts two edges, so it adds two pieces to the place.
            let pieces = here.len().saturating_add(found.saturating_mul(2));
            self.left.crowd = self.left.crowd.checked_sub(crowded(pieces))?;
        }
        Some(true)
    }
}

/// What so many edges in one place cost.
fn crowded(edges: usize) -> u64 {
    let edges = if edges > CROWD { edges as u64 } else { 0 };
    edges.saturating_mul(edges).saturating_mul(edges)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    /// The edges of a closed outline.
    fn closed(points: &[Point]) -> Vec<Edge> {
        let next = points.iter().cycle().skip(1);
        points.iter().copied().zip(next.copied()).collect()
    }

    /// A star of `n` points (an odd number), drawn without lifting the pen: each edge crosses all
    /// others but its two neighbors.
    fn star(n: u32, radius: f64) -> Vec<Edge> {
        let points: Vec<Point> = (0..n)
            .map(|i| {
                let turns = f64::from(i * (n / 2) % n) / f64::from(n);
                let (sin, cos) = (turns * std::f64::consts::TAU).sin_cos();
                p(radius * cos, radius * sin)
            })
            .collect();
        closed(&points)
    }

    /// `n` lines each way, `step` apart, that all cross.
    fn lattice(n: u32, step: f64) -> Vec<Edge> {
        let end = f64::from(n) * step;
        (0..n)
            .map(|i| (f64::from(i) + 0.5) * step)
            .flat_map(|v| [(p(0.0, v), p(end, v)), (p(v, 0.0), p(v, end))])
            .collect()
    }

    fn taken(edges: &[Edge], reach: f64) -> Option<usize> {
        let mut left = CrossingBudget::default();
        let fits = left.allows(edges, reach);
        fits.then(|| MAX_CROSSINGS - left.crossings())
    }

    #[test]
    fn each_crossing_is_counted_once() {
        assert_eq!(taken(&[], 0.1), Some(0));
        let square = [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)];
        assert_eq!(taken(&closed(&square), 0.1), Some(0));
        let eight = [p(0.0, 0.0), p(4.0, 4.0), p(4.0, 0.0), p(0.0, 4.0)];
        assert_eq!(taken(&closed(&eight), 0.1), Some(1));
        assert_eq!(taken(&star(7, 10.0), 0.1), Some(7 * 4 / 2));
        // Enough lines for squares inside squares.
        assert_eq!(taken(&lattice(90, 1.0), 0.1), Some(90 * 90));
        assert_eq!(taken(&lattice(200, 1.0), 0.1), Some(200 * 200));
    }

    #[test]
    fn a_crossing_is_found_where_it_is() {
        let eight = [p(0.0, 0.0), p(4.0, 4.0), p(4.0, 0.0), p(0.0, 4.0)];
        let mut left = CrossingBudget::default();
        assert_eq!(left.find(&closed(&eight), 0.1), Some(Some(p(2.0, 2.0))));
        let square = [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)];
        assert_eq!(left.find(&closed(&square), 0.1), Some(None));
        assert_eq!(CrossingBudget::of(0).find(&closed(&eight), 0.1), None);
    }

    #[test]
    fn an_outline_past_the_limit_takes_no_crossings_from_the_next() {
        let mut left = CrossingBudget::of(20);
        assert!(!left.allows(&star(9, 10.0), 0.01));
        assert_eq!(left.crossings(), 20);
        assert!(left.allows(&star(7, 10.0), 0.01));
        assert_eq!(left.crossings(), 6);
        assert!(!left.allows(&star(7, 10.0), 0.01));
    }

    #[test]
    fn many_crossings_are_refused_after_little_work() {
        let mut left = CrossingBudget::default();
        assert!(!left.allows(&lattice(20_000, 0.01), 0.001));
        assert!(left.crossings() == MAX_CROSSINGS);
        assert!(!left.allows(&star(2_001, 100.0), 0.001));
        assert!(left.steps > 0);
    }

    #[test]
    fn edges_that_crowd_in_one_place_are_refused() {
        // Spokes that all start at one point cross nowhere.
        let spokes = |n: u32| -> Vec<Edge> {
            (0..n)
                .map(|i| {
                    let (sin, cos) = f64::from(i).to_radians().sin_cos();
                    (p(0.0, 0.0), p(10.0 * cos, 10.0 * sin))
                })
                .collect()
        };
        assert_eq!(taken(&spokes(200), 0.1), Some(0));
        assert_eq!(taken(&spokes(2_000), 0.1), None);
    }

    #[test]
    fn a_long_outline_that_does_not_cross_is_allowed() {
        // A comb of 4,000 teeth.
        let teeth = (0..4_000u32).flat_map(|i| {
            let x = f64::from(i) * 0.01;
            [p(x, 0.0), p(x + 0.004, 5.0), p(x + 0.008, 0.0)]
        });
        let mut points: Vec<Point> = teeth.collect();
        points.push(p(40.0, -1.0));
        points.push(p(0.0, -1.0));
        let mut left = CrossingBudget::default();
        assert!(left.allows(&closed(&points), 0.001));
        assert_eq!(left.crossings(), MAX_CROSSINGS);
    }

    #[test]
    fn what_is_no_number_is_refused() {
        let edge = (p(0.0, 0.0), p(f64::NAN, 1.0));
        assert_eq!(taken(&[edge], 0.1), None);
        let far = (p(-f64::MAX, 0.0), p(f64::MAX, 1.0));
        assert_eq!(taken(&[far], 0.1), None);
        // All edges on one point: a square of no size.
        let dot = (p(1.0, 1.0), p(1.0, 1.0));
        assert_eq!(taken(&[dot; 30], 0.0), Some(0));
    }
}
