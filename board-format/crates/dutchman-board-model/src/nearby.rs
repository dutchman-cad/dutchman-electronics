//! Finding what lies near a place without comparing everything with everything.
//!
//! A large board has regions with thousands of holes, so a test of each contour against each
//! other one grows with the square of their number. [`BoxIndex`] sorts boxes into a tree and
//! looks only at the ones around a place. Every box it looks at is spent on the caller's
//! [`WorkMeter`], so crowded or hostile input ends in a refusal, not in unbounded time.

use dutchman_board_core::{BudgetExceeded, WorkMeter};

use crate::geometry::{crosses_ray, segments_cross, Point};

/// The most boxes in one leaf of the tree.
const LEAF: usize = 8;

/// An upright box in millimeters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}

impl Bounds {
    /// A box around nothing; it touches no other box.
    pub const EMPTY: Bounds = Bounds {
        left: f64::INFINITY,
        bottom: f64::INFINITY,
        right: f64::NEG_INFINITY,
        top: f64::NEG_INFINITY,
    };

    /// The smallest box around the points.
    pub fn around(points: impl IntoIterator<Item = Point>) -> Bounds {
        points.into_iter().fold(Bounds::EMPTY, |b, p| {
            b.with(&Bounds {
                left: p.x,
                bottom: p.y,
                right: p.x,
                top: p.y,
            })
        })
    }

    /// The smallest box around both boxes.
    pub fn with(self, other: &Bounds) -> Bounds {
        Bounds {
            left: self.left.min(other.left),
            bottom: self.bottom.min(other.bottom),
            right: self.right.max(other.right),
            top: self.top.max(other.top),
        }
    }

    /// The box moved outward by `by` on every side.
    pub fn grown(self, by: f64) -> Bounds {
        Bounds {
            left: self.left - by,
            bottom: self.bottom - by,
            right: self.right + by,
            top: self.top + by,
        }
    }

    /// Whether the boxes share a point.
    pub fn touches(&self, other: &Bounds) -> bool {
        self.left <= other.right
            && other.left <= self.right
            && self.bottom <= other.top
            && other.bottom <= self.top
    }
}

/// A tree of boxes. A box is named by its position in the list the tree was built from.
#[derive(Debug, Clone)]
pub struct BoxIndex {
    around: Bounds,
    /// The boxes of a leaf; empty in a branch.
    boxes: Vec<(usize, Bounds)>,
    /// The two halves of a branch, the one that reaches farther to the right first.
    halves: Vec<BoxIndex>,
}

impl BoxIndex {
    pub fn new(boxes: impl IntoIterator<Item = Bounds>) -> BoxIndex {
        BoxIndex::build(boxes.into_iter().enumerate().collect())
    }

    /// Halves the list until few boxes are left, so the depth is the logarithm of their number.
    fn build(mut boxes: Vec<(usize, Bounds)>) -> BoxIndex {
        let around = boxes.iter().fold(Bounds::EMPTY, |a, (_, b)| a.with(b));
        if boxes.len() <= LEAF {
            return BoxIndex {
                around,
                boxes,
                halves: Vec::new(),
            };
        }
        let wide = around.right - around.left >= around.top - around.bottom;
        let middle = |b: &Bounds| {
            if wide {
                b.left + b.right
            } else {
                b.bottom + b.top
            }
        };
        let half = boxes.len() / 2;
        boxes.select_nth_unstable_by(half, |a, b| middle(&a.1).total_cmp(&middle(&b.1)));
        let rest = boxes.split_off(half);
        let mut halves = vec![BoxIndex::build(boxes), BoxIndex::build(rest)];
        halves.sort_by(|a, b| b.around.right.total_cmp(&a.around.right));
        BoxIndex {
            around,
            boxes: Vec::new(),
            halves,
        }
    }

    /// Calls `found` with each box that touches `place`, the right part of the tree first. A
    /// call may shrink `place`, which leaves out boxes that are not needed any more.
    pub fn visit<F>(
        &self,
        place: &mut Bounds,
        meter: &mut WorkMeter,
        found: &mut F,
    ) -> Result<(), BudgetExceeded>
    where
        F: FnMut(usize, &mut Bounds, &mut WorkMeter) -> Result<(), BudgetExceeded>,
    {
        meter.spend(1)?;
        if !self.around.touches(place) {
            return Ok(());
        }
        meter.spend(self.boxes.len() as u64)?;
        for (i, b) in &self.boxes {
            if b.touches(place) {
                found(*i, place, meter)?;
            }
        }
        for half in &self.halves {
            half.visit(place, meter, found)?;
        }
        Ok(())
    }

    /// The boxes that touch `place`, in no particular order.
    pub fn near(
        &self,
        place: &Bounds,
        meter: &mut WorkMeter,
    ) -> Result<Vec<usize>, BudgetExceeded> {
        let mut all = Vec::new();
        let mut place = *place;
        self.visit(&mut place, meter, &mut |i, _, _| {
            all.push(i);
            Ok(())
        })?;
        Ok(all)
    }
}

/// Millimeters: contours this close to each other touch.
const TOUCH: f64 = 1e-6;

/// Whether a hole of `contours[1..]` reaches farther than `tolerance` past the outline
/// `contours[0]`, or lies wholly on it, so that the two cannot be drawn one by one. Each hole is
/// looked at in its corners and the middles of its edges; two edges that cross between those are
/// for a test of crossings, such as [`contours_meet`].
pub fn holes_leave_outline(
    contours: &[Vec<Point>],
    tolerance: f64,
    meter: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    let Some((outline, holes)) = contours.split_first().filter(|(_, h)| !h.is_empty()) else {
        return Ok(false);
    };
    meter.spend(outline.len() as u64)?;
    let around = Inside::new(outline);
    for hole in holes {
        let mut off_outline = false;
        for (a, b) in hole.iter().zip(hole.iter().cycle().skip(1)) {
            let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            for p in [*a, middle] {
                if around.meets(p, p, tolerance, meter)? {
                    continue;
                }
                if !around.holds(p, meter)? {
                    return Ok(true);
                }
                off_outline = true;
            }
        }
        if !off_outline && !hole.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How far `p` is from the segment `a` to `b`.
fn away(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let square = dx * dx + dy * dy;
    let t = if square > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Point::new(a.x + t * dx, a.y + t * dy).distance(p)
}

/// A closed polygon that is asked about many points.
pub(crate) struct Inside<'a> {
    points: &'a [Point],
    edges: BoxIndex,
}

impl<'a> Inside<'a> {
    pub(crate) fn new(points: &'a [Point]) -> Inside<'a> {
        let ends = points.iter().cycle().skip(1);
        let boxes = points
            .iter()
            .zip(ends)
            .map(|(a, b)| Bounds::around([*a, *b]));
        Inside {
            points,
            edges: BoxIndex::new(boxes),
        }
    }

    /// The same answer as [`crate::point_in_polygon`], from the edges at the height of `p` only.
    pub(crate) fn holds(&self, p: Point, meter: &mut WorkMeter) -> Result<bool, BudgetExceeded> {
        let mut place = Bounds {
            left: f64::NEG_INFINITY,
            bottom: p.y,
            right: f64::INFINITY,
            top: p.y,
        };
        let mut inside = false;
        self.edges.visit(&mut place, meter, &mut |i, _, _| {
            let next = self.points.get(i + 1).or_else(|| self.points.first());
            if let (Some(a), Some(b)) = (self.points.get(i), next) {
                inside ^= crosses_ray(p, *a, *b);
            }
            Ok(())
        })?;
        Ok(inside)
    }

    /// Whether the segment `a` to `b` crosses an edge or comes within `tolerance` of one.
    fn meets(
        &self,
        a: Point,
        b: Point,
        tolerance: f64,
        meter: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        let mut place = Bounds::around([a, b]).grown(tolerance);
        let mut met = false;
        self.edges.visit(&mut place, meter, &mut |i, place, _| {
            let next = self.points.get(i + 1).or_else(|| self.points.first());
            if let (Some(c), Some(d)) = (self.points.get(i), next) {
                if segments_cross(a, b, *c, *d)
                    || away(a, *c, *d) <= tolerance
                    || away(b, *c, *d) <= tolerance
                    || away(*c, a, b) <= tolerance
                    || away(*d, a, b) <= tolerance
                {
                    met = true;
                    // One is enough, so no more boxes are wanted.
                    *place = Bounds::EMPTY;
                }
            }
            Ok(())
        })?;
        Ok(met)
    }

    /// Whether some of the closed contour `hole` lies inside the polygon or on it. The answer
    /// does not depend on the point the contour starts at.
    pub(crate) fn reached_by(
        &self,
        hole: &[Point],
        meter: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        // A contour that meets no edge lies wholly on one side, so one point tells which.
        if let Some(first) = hole.first() {
            if self.holds(*first, meter)? {
                return Ok(true);
            }
        }
        for (a, b) in hole.iter().zip(hole.iter().cycle().skip(1)) {
            if self.meets(*a, *b, TOUCH, meter)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Whether two edges of different contours meet, as `meet` decides for two edge numbers.
///
/// `edges` holds the contour and the box of each edge; the edges of one contour follow each
/// other. Only edges whose boxes touch are asked about, each pair once and in no fixed order.
pub fn contours_meet(
    edges: &[(usize, Bounds)],
    meter: &mut WorkMeter,
    mut meet: impl FnMut(usize, usize) -> bool,
) -> Result<bool, BudgetExceeded> {
    struct Contour<'e> {
        first: usize,
        edges: &'e [(usize, Bounds)],
        around: Bounds,
    }
    let mut contours = Vec::new();
    let mut first = 0;
    for edges in edges.chunk_by(|a, b| a.0 == b.0) {
        contours.push(Contour {
            first,
            edges,
            around: edges.iter().fold(Bounds::EMPTY, |a, (_, b)| a.with(b)),
        });
        first += edges.len();
    }
    // A small contour looks for the edges of larger ones around it, never the other way round:
    // the box of the outer contour holds every hole.
    let size = |b: &Bounds| (b.right - b.left) * (b.top - b.bottom);
    contours.sort_by(|a, b| size(&b.around).total_cmp(&size(&a.around)));
    // The place of each edge's contour in that order.
    let mut rank = vec![0; edges.len()];
    for (place, contour) in contours.iter().enumerate() {
        for slot in rank
            .iter_mut()
            .skip(contour.first)
            .take(contour.edges.len())
        {
            *slot = place;
        }
    }
    let index = BoxIndex::new(edges.iter().map(|(_, b)| *b));
    for (place, contour) in contours.iter().enumerate().skip(1) {
        for other in index.near(&contour.around, meter)? {
            if rank.get(other).is_none_or(|r| *r >= place) {
                continue;
            }
            let Some((_, around)) = edges.get(other) else {
                continue;
            };
            for (own, (_, b)) in contour.edges.iter().enumerate() {
                meter.spend(1)?;
                if around.touches(b) && meet(other, contour.first + own) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
