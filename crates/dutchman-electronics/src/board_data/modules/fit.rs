//! Lays the pads of a socket or plug on the positions of its interface by a turn and a shift.
//! It never mirrors: the caller gives the pads as seen looking down onto the socket.

use std::collections::{BTreeMap, BTreeSet};

/// How far a pad may lie from its position, in mm.
pub(super) const TOLERANCE: f64 = 0.25;
/// How far it may lie before the placement is improved over all pads.
const LOOSE: f64 = 3.0 * TOLERANCE;
/// How often a placement is improved.
const ROUNDS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Fit {
    /// The position of each pad, by index.
    One(Vec<usize>),
    /// Several placements fit.
    Many,
    None,
    /// The search was stopped at its limit.
    Unfinished,
}

type Xy = [f64; 2];

fn distance([ax, ay]: Xy, [bx, by]: Xy) -> f64 {
    (ax - bx).hypot(ay - by)
}

fn middle([ax, ay]: Xy, [bx, by]: Xy) -> Xy {
    [ax.midpoint(bx), ay.midpoint(by)]
}

/// A turn, then a shift that takes `from` to `to`.
struct Placing {
    sin: f64,
    cos: f64,
    from: Xy,
    to: Xy,
}

impl Placing {
    fn new(angle: f64, from: Xy, to: Xy) -> Self {
        let (sin, cos) = angle.sin_cos();
        Placing { sin, cos, from, to }
    }

    /// The least-squares placement of points on their positions.
    fn best(pairs: &[(Xy, Xy)]) -> Self {
        let count = pairs.len().max(1) as f64;
        let mean = |pick: fn(&(Xy, Xy)) -> Xy| {
            let sum = pairs
                .iter()
                .map(pick)
                .fold([0.0; 2], |[a, b], [x, y]| [a + x, b + y]);
            sum.map(|v| v / count)
        };
        let (from, to) = (mean(|p| p.0), mean(|p| p.1));
        let (mut along, mut across) = (0.0, 0.0);
        for ([px, py], [qx, qy]) in pairs {
            let ([px, py], [qx, qy]) = ([px - from[0], py - from[1]], [qx - to[0], qy - to[1]]);
            along += px * qx + py * qy;
            across += px * qy - py * qx;
        }
        Placing::new(f64::atan2(across, along), from, to)
    }

    fn place(&self, [x, y]: Xy) -> Xy {
        let (x, y) = (x - self.from[0], y - self.from[1]);
        [
            self.to[0] + x * self.cos - y * self.sin,
            self.to[1] + x * self.sin + y * self.cos,
        ]
    }
}

/// The positions, sorted into squares with sides of [`LOOSE`].
struct Squares<'a> {
    positions: &'a [Xy],
    cells: BTreeMap<(i64, i64), Vec<usize>>,
}

fn cell([x, y]: Xy) -> (i64, i64) {
    // A cast of a float to an integer stops at the largest one.
    ((x / LOOSE).floor() as i64, (y / LOOSE).floor() as i64)
}

impl<'a> Squares<'a> {
    fn new(positions: &'a [Xy]) -> Self {
        let mut cells: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
        for (i, at) in positions.iter().enumerate() {
            cells.entry(cell(*at)).or_default().push(i);
        }
        Squares { positions, cells }
    }

    /// The nearest position within [`LOOSE`], and how far it is.
    fn nearest(&self, at: Xy, work: &mut Work) -> Option<(usize, f64)> {
        let (cx, cy) = cell(at);
        let mut best: Option<(usize, f64)> = None;
        for x in cx.saturating_sub(1)..=cx.saturating_add(1) {
            for y in cy.saturating_sub(1)..=cy.saturating_add(1) {
                work.spend(1)?;
                for &i in self.cells.get(&(x, y)).into_iter().flatten() {
                    work.spend(1)?;
                    let away = distance(at, *self.positions.get(i)?);
                    if away <= LOOSE && best.is_none_or(|(_, known)| away < known) {
                        best = Some((i, away));
                    }
                }
            }
        }
        best
    }
}

/// The steps that are left for one search.
struct Work {
    left: usize,
    out: bool,
}

impl Work {
    fn spend(&mut self, steps: usize) -> Option<()> {
        match self.left.checked_sub(steps) {
            Some(left) => {
                self.left = left;
                Some(())
            }
            None => {
                self.out = true;
                None
            }
        }
    }
}

/// The assignment near one placement, when every pad gets a position of its own in reach.
fn settle(
    pads: &[Xy],
    squares: &Squares<'_>,
    mut placing: Placing,
    work: &mut Work,
) -> Option<Vec<usize>> {
    let mut before: Vec<usize> = Vec::new();
    for _ in 0..ROUNDS {
        let mut assigned = Vec::with_capacity(pads.len());
        let mut pairs = Vec::with_capacity(pads.len());
        let mut farthest = 0.0_f64;
        for pad in pads {
            let (i, away) = squares.nearest(placing.place(*pad), work)?;
            farthest = farthest.max(away);
            assigned.push(i);
            pairs.push((*pad, *squares.positions.get(i)?));
        }
        // The distances are those of the best placement only once the assignment is settled.
        if assigned == before {
            let own: BTreeSet<usize> = assigned.iter().copied().collect();
            return (farthest <= TOLERANCE && own.len() == pads.len()).then_some(assigned);
        }
        placing = Placing::best(&pairs);
        before = assigned;
    }
    None
}

/// The pad that lies farthest from a point.
fn farthest(pads: &[Xy], from: Xy) -> Option<(usize, Xy)> {
    let pads = pads.iter().copied().enumerate();
    pads.max_by(|(_, a), (_, b)| distance(*a, from).total_cmp(&distance(*b, from)))
}

/// Finds how the pads lie on the positions. `anchors` are pads with the position each must have,
/// both by index. `budget` is what is left of the steps for the whole board.
pub(super) fn fit(
    pads: &[Xy],
    positions: &[Xy],
    anchors: &[(usize, usize)],
    budget: &mut usize,
) -> Fit {
    if pads.is_empty() || pads.len() > positions.len() {
        return Fit::None;
    }
    let (n, m) = (pads.len(), positions.len());
    let own = n
        .saturating_add(8)
        .saturating_mul(m.saturating_add(8))
        .saturating_mul(64)
        .saturating_add(m.saturating_mul(m));
    let mut work = Work {
        left: own.min(*budget),
        out: false,
    };
    let start = work.left;
    let found = search(pads, positions, anchors, &mut work);
    *budget = budget.saturating_sub(start.saturating_sub(work.left));
    if work.out && found != Fit::Many {
        return Fit::Unfinished;
    }
    found
}

fn search(pads: &[Xy], positions: &[Xy], anchors: &[(usize, usize)], work: &mut Work) -> Fit {
    let squares = Squares::new(positions);
    let held = |assigned: &[usize]| {
        let mut anchors = anchors.iter();
        anchors.all(|(pad, position)| assigned.get(*pad) == Some(position))
    };
    // Two pads far apart settle the turn. The anchor's pad is one of them.
    let anchor = anchors.first().copied();
    let first = match anchor {
        Some((pad, _)) => pads.get(pad).copied(),
        None => pads.first().and_then(|p| farthest(pads, *p)).map(|p| p.1),
    };
    let Some(first) = first else {
        return Fit::None;
    };
    let Some((_, second)) = farthest(pads, first) else {
        return Fit::None;
    };
    let apart = distance(first, second);
    let mut found: Option<Vec<usize>> = None;
    for (i, &p) in positions.iter().enumerate() {
        if anchor.is_some_and(|(_, wanted)| wanted != i) {
            continue;
        }
        for (j, &q) in positions.iter().enumerate() {
            if work.spend(1).is_none() {
                return found.map_or(Fit::None, Fit::One);
            }
            let placing = if pads.len() == 1 {
                // One pad has no turn.
                if i != j {
                    continue;
                }
                Placing::new(0.0, first, p)
            } else {
                if i == j || (distance(p, q) - apart).abs() > 2.0 * TOLERANCE + 1e-9 {
                    continue;
                }
                let turn = |[ax, ay]: Xy, [bx, by]: Xy| f64::atan2(by - ay, bx - ax);
                Placing::new(
                    turn(p, q) - turn(first, second),
                    middle(first, second),
                    middle(p, q),
                )
            };
            let Some(assigned) = settle(pads, &squares, placing, work) else {
                continue;
            };
            if !held(&assigned) {
                continue;
            }
            match &found {
                Some(known) if *known != assigned => return Fit::Many,
                _ => found = Some(assigned),
            }
        }
    }
    found.map_or(Fit::None, Fit::One)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    /// Two rows of `n`, 2.54 mm apart in the row and 12.7 mm between the rows.
    fn rows(n: usize) -> Vec<Xy> {
        (0..2 * n)
            .map(|i| [(i / n) as f64 * 12.7, -((i % n) as f64) * 2.54])
            .collect()
    }

    fn turned(points: &[Xy], degrees: f64) -> Vec<Xy> {
        let placing = Placing::new(degrees.to_radians(), [0.0; 2], [103.1, -57.9]);
        points.iter().map(|p| placing.place(*p)).collect()
    }

    fn run(pads: &[Xy], positions: &[Xy], anchors: &[(usize, usize)]) -> Fit {
        fit(pads, positions, anchors, &mut 10_000_000)
    }

    #[test]
    fn an_anchor_settles_a_grid_at_any_angle() {
        let positions = rows(8);
        let all: Vec<usize> = (0..16).collect();
        for degrees in [0.0, 17.3, 90.0, 180.0, 211.0, 270.0] {
            let pads = turned(&positions, degrees);
            assert_eq!(run(&pads, &positions, &[]), Fit::Many);
            assert_eq!(run(&pads, &positions, &[(0, 0)]), Fit::One(all.clone()));
            let other: Vec<usize> = (0..16).rev().collect();
            assert_eq!(run(&pads, &positions, &[(0, 15)]), Fit::One(other));
            assert_eq!(run(&pads, &positions, &[(0, 3)]), Fit::None);
            assert_eq!(run(&pads, &positions, &[(0, 0), (1, 2)]), Fit::None);
        }
    }

    #[test]
    fn a_shape_without_symmetry_needs_no_anchor_and_is_never_mirrored() {
        let mut positions = rows(8);
        positions.pop();
        let pads = turned(&positions, 33.0);
        assert_eq!(run(&pads, &positions, &[]), Fit::One((0..15).collect()));
        let mirrored: Vec<Xy> = pads.iter().map(|[x, y]| [-x, *y]).collect();
        assert_eq!(run(&mirrored, &positions, &[]), Fit::None);
    }

    #[test]
    fn fewer_pads_than_positions_can_shift_until_an_anchor_holds_them() {
        let positions = rows(8);
        let pads = turned(&positions[..6], 5.0);
        assert_eq!(run(&pads, &positions, &[]), Fit::Many);
        assert_eq!(
            run(&pads, &positions, &[(0, 2)]),
            Fit::One((2..8).collect())
        );
        // An anchor in the middle of a row leaves the turn open.
        assert_eq!(
            run(&turned(&positions[2..5], 5.0), &positions, &[(1, 3)]),
            Fit::Many
        );
        assert_eq!(run(&pads[..1], &positions, &[]), Fit::Many);
        assert_eq!(run(&pads[..1], &positions, &[(0, 9)]), Fit::One(vec![9]));
        assert_eq!(run(&pads[..1], &positions[..1], &[]), Fit::One(vec![0]));
    }

    #[test]
    fn a_pad_may_be_a_quarter_millimeter_off_after_the_best_placement() {
        let positions = rows(8);
        let mut pads = positions.clone();
        // Pads that leave their places in turn leave the best placement where it was.
        for (i, pad) in pads.iter_mut().enumerate() {
            pad[1] += if i % 2 == 0 { 0.2 } else { -0.2 };
        }
        assert_eq!(
            run(&pads, &positions, &[(0, 0)]),
            Fit::One((0..16).collect())
        );
        for (i, pad) in pads.iter_mut().enumerate() {
            pad[1] += if i % 2 == 0 { 0.1 } else { -0.1 };
        }
        assert_eq!(run(&pads, &positions, &[(0, 0)]), Fit::None);
    }

    #[test]
    fn two_pads_never_share_a_position() {
        let positions = rows(2);
        let pads = [[0.0, 0.0], [0.0, -2.54], [0.0, -2.6], [12.7, 0.0]];
        assert_eq!(run(&pads, &positions, &[]), Fit::None);
        assert_eq!(run(&[[1.0, 1.0]; 2], &positions, &[]), Fit::None);
        assert_eq!(run(&rows(3), &positions, &[]), Fit::None);
    }

    #[test]
    fn a_large_grid_stays_within_its_steps() {
        let grid: Vec<Xy> = (0..1000)
            .map(|i| [(i % 40) as f64 * 0.4, (i / 40) as f64 * 0.4])
            .collect();
        let pads = turned(&grid, 45.0);
        let mut budget = usize::MAX;
        assert_eq!(fit(&pads, &grid, &[], &mut budget), Fit::Many);
        assert_eq!(
            fit(&pads, &grid, &[(0, 0)], &mut budget),
            Fit::One((0..1000).collect())
        );
        assert!(usize::MAX - budget < 100_000_000);
        assert_eq!(fit(&pads, &grid, &[], &mut 5000), Fit::Unfinished);
    }
}
