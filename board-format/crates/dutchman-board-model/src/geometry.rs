//! Exact curves, paths, and regions. Units are millimeters and degrees, Y up, counterclockwise.

use dutchman_board_core::{Budget, BudgetExceeded, WorkMeter};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A point in millimeters. Absolute value of each coordinate is at most 100,000.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    pub fn distance(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

fn zero(v: &f64) -> bool {
    *v == 0.0
}

/// A curve with its exact mathematical carrier.
///
/// Every curve has a parameter domain. Lines, arcs, ellipses, and Béziers use `t` in `[0, 1]`
/// from start to end. A circle or ellipse uses `t` in `[0, 1]` for one full turn from its
/// local +X axis. A spline uses its knot domain `[knots[degree], knots[n]]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Curve {
    /// A straight segment.
    Line {
        start: Point,
        end: Point,
    },
    /// A full circle. Equal endpoints alone never imply one: a full circle is explicit.
    Circle {
        center: Point,
        /// Radius in millimeters; positive.
        radius: f64,
    },
    /// A circular arc. `sweep` is signed, nonzero, within [-360, 360] degrees.
    Arc {
        center: Point,
        radius: f64,
        /// Degrees counterclockwise from +X.
        start_angle: f64,
        /// Degrees; positive is counterclockwise.
        sweep: f64,
    },
    /// A full ellipse. `rotation` turns the x semi-axis counterclockwise, in degrees.
    Ellipse {
        center: Point,
        rx: f64,
        ry: f64,
        #[serde(default, skip_serializing_if = "zero")]
        rotation: f64,
    },
    /// An elliptical arc, parameterized by the ellipse parameter angle in degrees.
    EllipticalArc {
        center: Point,
        rx: f64,
        ry: f64,
        #[serde(default, skip_serializing_if = "zero")]
        rotation: f64,
        start_angle: f64,
        sweep: f64,
    },
    QuadraticBezier {
        p0: Point,
        p1: Point,
        p2: Point,
    },
    CubicBezier {
        p0: Point,
        p1: Point,
        p2: Point,
        p3: Point,
    },
    /// A (rational) B-spline. `weights` are absent for a non-rational spline. The knot vector
    /// has `control_points.len() + degree + 1` nondecreasing entries. `interval` is the
    /// parameter interval used; absent means the whole knot domain.
    Spline {
        degree: u32,
        control_points: Vec<Point>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weights: Option<Vec<f64>>,
        knots: Vec<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        interval: Option<[f64; 2]>,
    },
}

/// The highest spline degree accepted. Evaluation costs the square of the degree, so the bound
/// keeps one evaluation cheap however many control points a hostile document carries.
pub const MAX_SPLINE_DEGREE: usize = 32;

fn at(values: &[f64], i: usize) -> f64 {
    values.get(i).copied().unwrap_or(0.0)
}

fn rotate(p: (f64, f64), degrees: f64) -> (f64, f64) {
    let (s, c) = degrees.to_radians().sin_cos();
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

impl Curve {
    /// The parameter domain. `None` for a spline that cannot be evaluated.
    pub fn domain(&self) -> Option<(f64, f64)> {
        match self {
            Curve::Spline {
                degree,
                control_points,
                knots,
                ..
            } => {
                let p = *degree as usize;
                let n = control_points.len();
                if p == 0
                    || p > MAX_SPLINE_DEGREE
                    || n <= p
                    || knots.len() != n.checked_add(p)?.checked_add(1)?
                {
                    return None;
                }
                Some((*knots.get(p)?, *knots.get(n)?))
            }
            _ => Some((0.0, 1.0)),
        }
    }

    /// The point at parameter `t` (see the type's description). `None` for an invalid spline.
    pub fn point_at(&self, t: f64) -> Option<Point> {
        match self {
            Curve::Line { start, end } => Some(Point::new(
                start.x + (end.x - start.x) * t,
                start.y + (end.y - start.y) * t,
            )),
            Curve::Circle { center, radius } => {
                let (s, c) = (360.0 * t).to_radians().sin_cos();
                Some(Point::new(center.x + radius * c, center.y + radius * s))
            }
            Curve::Arc {
                center,
                radius,
                start_angle,
                sweep,
            } => {
                let (s, c) = (start_angle + sweep * t).to_radians().sin_cos();
                Some(Point::new(center.x + radius * c, center.y + radius * s))
            }
            Curve::Ellipse {
                center,
                rx,
                ry,
                rotation,
            } => Some(ellipse_point(*center, *rx, *ry, *rotation, 360.0 * t)),
            Curve::EllipticalArc {
                center,
                rx,
                ry,
                rotation,
                start_angle,
                sweep,
            } => Some(ellipse_point(
                *center,
                *rx,
                *ry,
                *rotation,
                start_angle + sweep * t,
            )),
            Curve::QuadraticBezier { p0, p1, p2 } => {
                let u = 1.0 - t;
                let (a, b, c) = (u * u, 2.0 * u * t, t * t);
                Some(Point::new(
                    a * p0.x + b * p1.x + c * p2.x,
                    a * p0.y + b * p1.y + c * p2.y,
                ))
            }
            Curve::CubicBezier { p0, p1, p2, p3 } => {
                let u = 1.0 - t;
                let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                Some(Point::new(
                    a * p0.x + b * p1.x + c * p2.x + d * p3.x,
                    a * p0.y + b * p1.y + c * p2.y + d * p3.y,
                ))
            }
            Curve::Spline {
                degree,
                control_points,
                weights,
                knots,
                ..
            } => spline_point(
                *degree as usize,
                control_points,
                weights.as_deref(),
                knots,
                t,
            ),
        }
    }

    /// Whether the curve closes on itself with no endpoints (a full circle or ellipse).
    pub fn is_full(&self) -> bool {
        matches!(self, Curve::Circle { .. } | Curve::Ellipse { .. })
    }
}

fn ellipse_point(center: Point, rx: f64, ry: f64, rotation: f64, angle: f64) -> Point {
    let (s, c) = angle.to_radians().sin_cos();
    let (x, y) = rotate((rx * c, ry * s), rotation);
    Point::new(center.x + x, center.y + y)
}

/// De Boor evaluation in homogeneous coordinates. Returns `None` for malformed input.
fn spline_point(
    p: usize,
    points: &[Point],
    weights: Option<&[f64]>,
    knots: &[f64],
    t: f64,
) -> Option<Point> {
    let n = points.len();
    if p == 0
        || p > MAX_SPLINE_DEGREE
        || n <= p
        || knots.len() != n.checked_add(p)?.checked_add(1)?
    {
        return None;
    }
    if let Some(w) = weights {
        if w.len() != n {
            return None;
        }
    }
    let lo = *knots.get(p)?;
    let hi = *knots.get(n)?;
    // `clamp` panics on a NaN bound; `min` and `max` do not.
    let t = t.max(lo.min(hi)).min(hi.max(lo));
    // Knot span k with knots[k] <= t < knots[k + 1], clamped to the valid range.
    let mut k = p;
    while k < n.saturating_sub(1) && at(knots, k + 1) <= t {
        k += 1;
    }
    let mut d: Vec<[f64; 3]> = Vec::with_capacity(p + 1);
    for j in 0..=p {
        let idx = (j + k).checked_sub(p)?;
        let pt = points.get(idx)?;
        let w = weights.map_or(1.0, |w| at(w, idx));
        d.push([pt.x * w, pt.y * w, w]);
    }
    for r in 1..=p {
        for j in (r..=p).rev() {
            let left = at(knots, (j + k).saturating_sub(p));
            let right = at(knots, (j + 1 + k).saturating_sub(r));
            let span = right - left;
            let alpha = if span.abs() < f64::MIN_POSITIVE {
                0.0
            } else {
                (t - left) / span
            };
            let prev = *d.get(j - 1)?;
            let cur = *d.get(j)?;
            let blended = [
                (1.0 - alpha) * prev[0] + alpha * cur[0],
                (1.0 - alpha) * prev[1] + alpha * cur[1],
                (1.0 - alpha) * prev[2] + alpha * cur[2],
            ];
            *d.get_mut(j)? = blended;
        }
    }
    let last = *d.get(p)?;
    if last[2].abs() < f64::MIN_POSITIVE {
        return None;
    }
    Some(Point::new(last[0] / last[2], last[1] / last[2]))
}

/// One use of a curve within a path: direction and trimmed parameter interval.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CurveUse {
    pub curve: Curve,
    /// Traverse from the end of the interval to its start.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reversed: bool,
    /// Trimmed parameter interval `[t0, t1]` with `t0 < t1`, within the curve domain. Absent
    /// means the whole curve (for a spline, its whole knot domain).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<[f64; 2]>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl CurveUse {
    pub fn new(curve: Curve) -> CurveUse {
        CurveUse {
            curve,
            reversed: false,
            interval: None,
        }
    }

    /// The trimmed interval in curve order.
    pub fn effective_interval(&self) -> Option<(f64, f64)> {
        match self.interval {
            Some([a, b]) => Some((a, b)),
            None => self.curve.domain(),
        }
    }

    /// Start and end of the traversal, after trimming and direction.
    pub fn endpoints(&self) -> Option<(Point, Point)> {
        let (a, b) = self.effective_interval()?;
        let (s, e) = if self.reversed { (b, a) } else { (a, b) };
        Some((self.curve.point_at(s)?, self.curve.point_at(e)?))
    }

    /// `segments + 1` points along the traversal (bounded by the caller).
    pub fn sample(&self, segments: usize) -> Vec<Point> {
        let Some((a, b)) = self.effective_interval() else {
            return Vec::new();
        };
        let (a, b) = if self.reversed { (b, a) } else { (a, b) };
        let n = if matches!(self.curve, Curve::Line { .. }) {
            1
        } else {
            segments.max(1)
        };
        (0..=n)
            .filter_map(|i| self.curve.point_at(a + (b - a) * (i as f64 / n as f64)))
            .collect()
    }
}

/// An ordered list of curve uses. A closed contour has continuous endpoints.
pub type Path = Vec<CurveUse>;

/// How a self-intersecting contour is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FillRule {
    EvenOdd,
    NonZero,
}

/// A material region: an outer contour (counterclockwise) with hole contours (clockwise), in
/// the local XY frame of the owner. Islands are separate regions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub outer: Path,
    #[serde(default)]
    pub holes: Vec<Path>,
    /// Required when a contour crosses itself; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_rule: Option<FillRule>,
}

impl Region {
    /// A rectangle `[x0, x1] x [y0, y1]`, counterclockwise.
    pub fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
        let l = |a: (f64, f64), b: (f64, f64)| {
            CurveUse::new(Curve::Line {
                start: Point::new(a.0, a.1),
                end: Point::new(b.0, b.1),
            })
        };
        Region {
            outer: vec![
                l((x0, y0), (x1, y0)),
                l((x1, y0), (x1, y1)),
                l((x1, y1), (x0, y1)),
                l((x0, y1), (x0, y0)),
            ],
            holes: Vec::new(),
            fill_rule: None,
        }
    }
}

/// Points sampled along a path, joined end to end.
pub fn sample_path(path: &[CurveUse], segments: usize) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for use_ in path {
        let pts = use_.sample(segments);
        let skip = usize::from(!out.is_empty());
        out.extend(pts.into_iter().skip(skip));
    }
    out
}

/// Signed area of a polygon (positive when counterclockwise).
pub fn signed_area(points: &[Point]) -> f64 {
    let mut sum = 0.0;
    for (i, a) in points.iter().enumerate() {
        let b = points.get((i + 1) % points.len().max(1)).unwrap_or(a);
        sum += a.x * b.y - b.x * a.y;
    }
    sum / 2.0
}

/// Whether the edge from `a` to `b` crosses the ray that runs to the right from `p`.
pub(crate) fn crosses_ray(p: Point, a: Point, b: Point) -> bool {
    (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
}

/// Even-odd point-in-polygon test.
pub fn point_in_polygon(p: Point, poly: &[Point]) -> bool {
    let mut inside = false;
    for (i, a) in poly.iter().enumerate() {
        let b = poly.get((i + 1) % poly.len().max(1)).unwrap_or(a);
        inside ^= crosses_ray(p, *a, *b);
    }
    inside
}

fn cross(o: Point, a: Point, b: Point) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

/// Whether two segments properly cross (touching at shared endpoints does not count).
pub(crate) fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Whether a closed polygon crosses itself. This call has no work limit; validation has one.
pub fn polygon_self_intersects(points: &[Point]) -> bool {
    let mut meter = WorkMeter::new(&Budget {
        max_work_units: u64::MAX,
        ..Budget::default()
    });
    crosses_itself(points, &mut meter).unwrap_or(true)
}

/// Where the segments `a` to `b` and `c` to `d`, which cross, meet.
fn meeting_point(a: Point, b: Point, c: Point, d: Point) -> Point {
    let (before, after) = (cross(c, d, a), cross(c, d, b));
    let t = before / (before - after);
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// Whether the closed contour of these sampled points crosses itself.
///
/// The samples end where the last curve ends, which is the first point again. Rounding or a gap
/// within `tolerance` can move that repeated point a little, and the short edge between the two
/// then seems to cross its neighbors. So a crossing counts only when it is there without the
/// repeated point too.
pub(crate) fn contour_crosses_itself(
    points: &[Point],
    tolerance: f64,
    meter: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    if !crosses_itself(points, meter)? {
        return Ok(false);
    }
    match (points.first(), points.split_last()) {
        (Some(first), Some((last, open))) if first.distance(*last) <= tolerance => {
            crosses_itself(open, meter)
        }
        _ => Ok(true),
    }
}

fn crosses_itself(points: &[Point], meter: &mut WorkMeter) -> Result<bool, BudgetExceeded> {
    Ok(crossing_place(points, meter)?.is_some())
}

/// A place where a closed polygon crosses itself. Edges are compared in order of their left ends,
/// so only edges that share a range of X are compared, and each comparison is metered.
pub fn crossing_place(
    points: &[Point],
    meter: &mut WorkMeter,
) -> Result<Option<Point>, BudgetExceeded> {
    struct Edge {
        number: usize,
        a: Point,
        b: Point,
    }
    impl Edge {
        fn left(&self) -> f64 {
            self.a.x.min(self.b.x)
        }
    }
    let n = points.len();
    meter.spend(n as u64)?;
    let ends = points.iter().cycle().skip(1);
    let mut edges: Vec<Edge> = points
        .iter()
        .zip(ends)
        .enumerate()
        .map(|(number, (a, b))| Edge {
            number,
            a: *a,
            b: *b,
        })
        .collect();
    edges.sort_by(|a, b| a.left().total_cmp(&b.left()));
    for (i, one) in edges.iter().enumerate() {
        let right = one.a.x.max(one.b.x);
        for other in edges.iter().skip(i + 1) {
            if other.left() > right {
                break;
            }
            meter.spend(1)?;
            // Neighbors share a corner, and so do the last edge and the first.
            let apart = one.number.abs_diff(other.number);
            if apart > 1 && apart + 1 < n && segments_cross(one.a, one.b, other.a, other.b) {
                return Ok(Some(meeting_point(one.a, one.b, other.a, other.b)));
            }
        }
    }
    Ok(None)
}
