//! Steps in a board outline that nobody drew: a design program can leave a line of a micrometer
//! that goes out and back, or that runs a little way along the next line. The outline then crosses
//! itself, though its shape is plain to see.
//!
//! A curve that was drawn as many tiny lines looks like a long row of such steps. So every change
//! is measured against the contour as it came: no point of it ends up more than [`LONGEST`] from
//! the contour that we return, and the other way round.
use dutchman_board_model::{Curve, CurveUse, Point};

/// The longest step that is taken for such a slip, in mm. No tool cuts a board that finely. It is
/// also as far as anything of the contour may move, however many steps are taken out.
pub(super) const LONGEST: f64 = 0.01;
/// How far apart two points may be that are one, in mm: the tolerance of the document.
const SAME: f64 = 0.001;
/// The most original points that may gather where two curves meet. A real slip is a few curves.
const MOST: usize = 64;
/// How often we go over a contour. Taking a step out can show another one.
const PASSES: usize = 3;

/// One curve of the contour and what became of it.
struct Item {
    curve: CurveUse,
    /// Where the curve ran from and to before we changed anything.
    came_from: Point,
    came_to: Point,
    /// Original points of the curves that were taken out after this one.
    passed: Vec<Point>,
    before: usize,
    after: usize,
    gone: bool,
}

/// The contour while we take steps out of it.
struct Ring {
    items: Vec<Item>,
    left: usize,
}

/// Whether the whole curve is a slip, and not only its ends close to each other.
fn is_step(u: &CurveUse) -> bool {
    let length = match &u.curve {
        Curve::Line { start, end } => start.distance(*end),
        Curve::Arc { radius, sweep, .. } => radius.abs() * sweep.to_radians().abs(),
        _ => return false,
    };
    u.interval.is_none() && length <= LONGEST
}

/// The way the contour runs where the curve ends (with `at_end`) or starts.
fn heading(u: &CurveUse, at_end: bool) -> Option<(f64, f64)> {
    let points = u.sample(32);
    let (a, b) = if at_end {
        let n = points.len();
        (
            points.get(n.checked_sub(2)?)?,
            points.get(n.checked_sub(1)?)?,
        )
    } else {
        (points.first()?, points.get(1)?)
    };
    Some((b.x - a.x, b.y - a.y))
}

/// The line with its start (with `first`) or end at `to`. `None` when the curve is no plain line,
/// or too short to be moved.
fn moved(u: &CurveUse, first: bool, to: Point) -> Option<CurveUse> {
    let first = first != u.reversed;
    let mut u = u.clone();
    match &mut u.curve {
        Curve::Line { start, end }
            if u.interval.is_none() && start.distance(*end) > 2.0 * LONGEST =>
        {
            *(if first { start } else { end }) = to;
            Some(u)
        }
        _ => None,
    }
}

impl Ring {
    fn new(contour: &[CurveUse]) -> Option<Ring> {
        let n = contour.len();
        let mut items = Vec::with_capacity(n);
        for (i, u) in contour.iter().enumerate() {
            let (came_from, came_to) = u.endpoints()?;
            items.push(Item {
                curve: u.clone(),
                came_from,
                came_to,
                passed: Vec::new(),
                before: i.checked_sub(1).unwrap_or(n.saturating_sub(1)),
                after: i.saturating_add(1) % n,
                gone: false,
            });
        }
        Some(Ring { items, left: n })
    }

    /// The original points that would gather where `p` then meets `q`, when the curves of `out`,
    /// which lie between them, are taken out. `None` when they are too many.
    fn gathered(&self, p: usize, out: &[usize], q: usize) -> Option<Vec<Point>> {
        let p = self.items.get(p)?;
        let mut points = vec![p.came_to];
        points.extend_from_slice(&p.passed);
        for &k in out {
            let k = self.items.get(k)?;
            if points.len().saturating_add(k.passed.len()) > MOST {
                return None;
            }
            // An arc bulges between its ends. A line does not.
            points.push(k.came_from);
            points.extend(k.curve.sample(2).get(1).copied());
            points.push(k.came_to);
            points.extend_from_slice(&k.passed);
        }
        points.push(self.items.get(q)?.came_from);
        (points.len() <= MOST).then_some(points)
    }

    /// Takes out the curves of `out`, which lie between `p` and `q`, when `p` can then end at
    /// `end` and `q` start at `start` and nothing has moved too far.
    fn fits(&self, p: usize, out: &[usize], q: usize, end: Point, start: Point) -> Option<()> {
        let points = self.gathered(p, out, q)?;
        let near = |v: &Point| v.distance(end) <= LONGEST && v.distance(start) <= LONGEST;
        (end.distance(start) <= SAME && points.iter().all(near)).then_some(())
    }

    fn take(&mut self, p: usize, out: &[usize], q: usize) {
        let mut passed = Vec::new();
        for &k in out {
            if let Some(k) = self.items.get_mut(k) {
                k.gone = true;
                passed.push(k.came_from);
                passed.extend(k.curve.sample(2).get(1).copied());
                passed.push(k.came_to);
                passed.append(&mut k.passed);
                self.left = self.left.saturating_sub(1);
            }
        }
        if let Some(p) = self.items.get_mut(p) {
            p.passed.append(&mut passed);
            p.after = q;
        }
        if let Some(q) = self.items.get_mut(q) {
            q.before = p;
        }
    }

    /// Two steps in a row that end where they began go together: no other curve has to move.
    fn back_and_forth(&mut self, i: usize) -> bool {
        let Some(a) = self.items.get(i).filter(|a| !a.gone && is_step(&a.curve)) else {
            return false;
        };
        let (p, j) = (a.before, a.after);
        let Some(b) = self.items.get(j).filter(|b| is_step(&b.curve)) else {
            return false;
        };
        let q = b.after;
        let back = a
            .curve
            .endpoints()
            .zip(b.curve.endpoints())
            .is_some_and(|((start, _), (_, end))| start.distance(end) <= SAME / 10.0);
        let end = self.items.get(p).and_then(|p| p.curve.endpoints());
        let start = self.items.get(q).and_then(|q| q.curve.endpoints());
        let (Some((_, end)), Some((start, _))) = (end, start) else {
            return false;
        };
        if !back || self.left <= 3 || self.fits(p, &[i, j], q, end, start).is_none() {
            return false;
        }
        self.take(p, &[i, j], q);
        true
    }

    /// A single step goes when a line beside it can take over its other end. Without `any`, only
    /// a step that turns back against a curve beside it is taken.
    fn single(&mut self, i: usize, any: bool) -> bool {
        let Some(item) = self.items.get(i).filter(|a| !a.gone && is_step(&a.curve)) else {
            return false;
        };
        let (p, q) = (item.before, item.after);
        let (Some((from, to)), Some(before), Some(after)) =
            (item.curve.endpoints(), self.items.get(p), self.items.get(q))
        else {
            return false;
        };
        let way = (to.x - from.x, to.y - from.y);
        let against =
            |other: Option<(f64, f64)>| other.is_some_and(|(x, y)| x * way.0 + y * way.1 < 0.0);
        let turns_back =
            against(heading(&before.curve, true)) || against(heading(&after.curve, false));
        let (Some((_, end)), Some((start, _))) =
            (before.curve.endpoints(), after.curve.endpoints())
        else {
            return false;
        };
        if self.left <= 3 || !(any || turns_back) {
            return false;
        }
        // The curve after the step starts where the step started, or the one before it ends
        // where the step ended.
        let later = moved(&after.curve, true, from)
            .filter(|_| self.fits(p, &[i], q, end, from).is_some())
            .map(|curve| (q, curve));
        let change = later.or_else(|| {
            moved(&before.curve, false, to)
                .filter(|_| self.fits(p, &[i], q, to, start).is_some())
                .map(|curve| (p, curve))
        });
        let Some((at, curve)) = change else {
            return false;
        };
        if let Some(item) = self.items.get_mut(at) {
            item.curve = curve;
        }
        self.take(p, &[i], q);
        true
    }
}

/// The contour without its steps, or `None` when it has none that can be taken out. The other
/// curves stay as they are, except that a line's end moves. Nothing of the contour moves by more
/// than [`LONGEST`]. With `any`, steps that do not turn back are taken too.
pub(super) fn without(contour: &[CurveUse], any: bool) -> Option<Vec<CurveUse>> {
    let mut ring = Ring::new(contour)?;
    // Pairs first, because no other curve has to move for them.
    for _ in 0..PASSES {
        let before = ring.left;
        for i in 0..contour.len() {
            ring.back_and_forth(i);
        }
        if ring.left == before {
            break;
        }
    }
    for _ in 0..PASSES {
        let before = ring.left;
        for i in 0..contour.len() {
            ring.single(i, any);
        }
        if ring.left == before {
            break;
        }
    }
    let left = ring.left;
    let out = ring.items.into_iter().filter(|item| !item.gone);
    (left < contour.len()).then(|| out.map(|item| item.curve).collect())
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
