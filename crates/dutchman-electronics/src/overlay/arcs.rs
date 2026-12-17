//! We retain source circles while flattening, then recover their surviving edges.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use geo::{LineString, Polygon, Validation};
use rstar::{RTree, RTreeObject, AABB};
use serde_json::{json, Value};

use super::{Point, CHORD};

/// Exact arc data stays native until the polygon coordinate JSON is built.
#[derive(Clone, Copy)]
pub(super) struct RimArc {
    from: usize,
    to: usize,
    center: [f64; 2],
    radius: f64,
    ccw: bool,
}
impl RimArc {
    pub(super) fn value(self) -> Value {
        // Centers and radii come from sin/cos, hypot and circle fits, whose last bit can differ
        // between platform math libraries; a 1 nm grid writes the same bytes everywhere.
        let nm = |v: f64| (v * 1e9).round() / 1e9;
        json!({"from": self.from, "to": self.to, "center": [nm(self.center[0]), nm(self.center[1])],
            "radius": nm(self.radius), "ccw": self.ccw})
    }
}
/// Most rims have exactly one arc. Keep that descriptor inline, with no
/// temporary per-hole allocation before its final JSON array is emitted.
#[derive(Clone, Default)]
pub(super) enum RimArcs {
    #[default]
    None,
    One(RimArc),
    Many(Vec<RimArc>),
}
impl RimArcs {
    pub(super) fn is_empty(&self) -> bool {
        matches!(self, Self::None)
    }
    pub(super) fn values(self) -> Vec<Value> {
        match self {
            Self::None => Vec::new(),
            Self::One(arc) => vec![arc.value()],
            Self::Many(arcs) => arcs.into_iter().map(RimArc::value).collect(),
        }
    }
}
impl From<Vec<RimArc>> for RimArcs {
    fn from(arcs: Vec<RimArc>) -> Self {
        match arcs.as_slice() {
            [] => Self::None,
            [arc] => Self::One(*arc),
            _ => Self::Many(arcs),
        }
    }
}
const MAX_CIRCLES: usize = 2_000_000;
const MAX_CANDIDATES: usize = 64;
const MAX_SNAP_RING: usize = 4096;
/// How closely, in mm, a ring point on the 1 um grid must lie on a circle or its tangent.
const TANGENT_TOLERANCE: f64 = 2e-6;

#[derive(Clone, Copy)]
struct Circle {
    center: [f64; 2],
    radius: f64,
    reach: f64,
    fitted: bool,
    text: bool,
}
impl RTreeObject for Circle {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        let [x, y] = self.center;
        let r = self.radius + CHORD + super::MASK_COAT;
        AABB::from_corners([x - r, y - r], [x + r, y + r])
    }
}

#[derive(Default)]
struct Capture {
    circles: Vec<Circle>,
    seen: HashSet<[u64; 6]>,
    over: bool,
    boolean_only: bool,
    pending: Vec<Run>,
    contours: HashMap<[i64; 4], Vec<Template>>,
    patterns: HashMap<[u64; 5], Arc<Vec<[f64; 2]>>>,
}
thread_local! {
    // We capture only the raw geometry on the caller's thread. Boolean workers never
    // register inferred circles. A scope restores the previous state even on failure.
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}
pub(super) struct Scope(Option<Capture>);
impl Scope {
    pub(super) fn new() -> Self {
        Self(CAPTURE.with(|slot| slot.replace(Some(Capture::default()))))
    }
    pub(super) fn finish(self) -> (Sources, bool) {
        let capture = CAPTURE.with(|slot| slot.take()).unwrap_or_default();
        let over = capture.over;
        (
            Sources(
                RTree::bulk_load(capture.circles),
                capture.contours,
                1e-6,
                false,
            ),
            over,
        )
    }

    /// Transfer ink circles and their edge ownership back from a side worker.
    pub(super) fn finish_worker(self) -> WorkerCircles {
        let capture = CAPTURE.with(|slot| slot.take()).unwrap_or_default();
        WorkerCircles(capture.circles, capture.over, capture.contours)
    }
}

pub(super) struct WorkerCircles(Vec<Circle>, bool, HashMap<[i64; 4], Vec<Template>>);
impl WorkerCircles {
    pub(super) fn merge(self) {
        for circle in self.0 {
            insert_circle(circle);
        }
        CAPTURE.with(|slot| {
            if let Some(capture) = slot.borrow_mut().as_mut() {
                for (bounds, templates) in self.2 {
                    if !capture.contours.contains_key(&bounds)
                        && capture.contours.len() >= MAX_CIRCLES
                    {
                        capture.over = true;
                        continue;
                    }
                    let entry = capture.contours.entry(bounds).or_default();
                    for template in templates {
                        if entry.len() < MAX_CANDIDATES {
                            entry.push(template);
                        } else {
                            capture.over = true;
                        }
                    }
                }
            }
        });
        if self.1 {
            CAPTURE.with(|slot| {
                if let Some(capture) = slot.borrow_mut().as_mut() {
                    capture.over = true;
                }
            });
        }
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        CAPTURE.with(|slot| {
            slot.replace(self.0.take());
        });
    }
}
/// Text strokes become glyph unions, so retain candidates rather than dead
/// primitive contour copies. The source circles remain exact and available.
pub(super) struct BooleanContours(bool);
impl BooleanContours {
    pub(super) fn new() -> Self {
        Self(CAPTURE.with(|slot| {
            slot.borrow_mut()
                .as_mut()
                .is_some_and(|c| std::mem::replace(&mut c.boolean_only, true))
        }))
    }
}
impl Drop for BooleanContours {
    fn drop(&mut self) {
        CAPTURE.with(|slot| {
            if let Some(c) = slot.borrow_mut().as_mut() {
                c.boolean_only = self.0;
            }
        });
    }
}
pub(super) fn record(center: Point, radius: f64) {
    record_reach(center, radius, radius);
}

pub(super) fn record_reach(center: Point, radius: f64, reach: f64) {
    capture_circle(center, radius, reach, false);
}
fn capture_circle(center: Point, radius: f64, reach: f64, fitted: bool) {
    if !radius.is_finite() || radius <= 0.0 || !super::finite(center) {
        return;
    }
    let text = CAPTURE.with(|slot| slot.borrow().as_ref().is_some_and(|c| c.boolean_only));
    insert_circle(Circle {
        center: [center.x, center.y],
        radius,
        reach,
        fitted,
        text,
    });
}

fn insert_circle(circle: Circle) {
    CAPTURE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(c) = slot.as_mut() else { return };
        let key = [
            circle.center[0].to_bits(),
            circle.center[1].to_bits(),
            circle.radius.to_bits(),
            circle.reach.to_bits(),
            u64::from(circle.fitted),
            u64::from(circle.text),
        ];
        if c.circles.len() >= MAX_CIRCLES {
            c.over = true;
        } else if c.seen.insert(key) {
            c.circles.push(circle);
        }
    });
}

/// KiCad's STEP exporter recovers circular runs from saved fill vertices. Only
/// inspect copper regions, never ink or arbitrary output rings. Four consecutive
/// vertices, consistent turning, and 0.00001 mm radial agreement are required.
/// Work is linear in the input size, with at most 256 vertices per trial.
pub(super) fn filled_contour(contour: &board_model::Contour) {
    use geo::Simplify;
    if contour.segments.len() > MAX_CIRCLES {
        CAPTURE.with(|slot| {
            if let Some(capture) = slot.borrow_mut().as_mut() {
                capture.over = true;
            }
        });
        return;
    }
    let mut points = Vec::new();
    for segment in &contour.segments {
        let board_model::Segment::Line { from, .. } = segment else {
            return;
        };
        if !super::finite(*from) {
            return;
        }
        points.push((from.x, from.y));
    }
    if points.len() < 4 {
        return;
    }
    // Saved fills contain tiny collinear bridge remnants. Remove only deviations
    // below the file's micrometer coordinate rounding before testing circles.
    if let Some(&first) = points.first() {
        points.push(first);
    }
    // Bound the simplifier's worst-case work as well as circle trials. Chunk
    // endpoints are retained; a boundary can only leave extra source vertices.
    let mut reduced = Vec::new();
    for chunk in points.chunks(256) {
        let line = LineString::from(chunk.to_vec()).simplify(2e-6);
        reduced.extend(line.coords().map(|p| [p.x, p.y]));
    }
    let mut points = reduced;
    if points.first() == points.last() {
        points.pop();
    }
    let n = points.len();
    if n < 4 {
        return;
    }
    let point = |i: usize| points.get(i % n).copied();
    let mut i = 0;
    while i < n {
        let (Some(a), Some(b), Some(d)) = (point(i), point(i + 1), point(i + 3)) else {
            break;
        };
        let u = [b[0] - a[0], b[1] - a[1]];
        let v = [d[0] - a[0], d[1] - a[1]];
        let det = 2.0 * (u[0] * v[1] - u[1] * v[0]);
        if det.abs() < 1e-12 {
            i += 1;
            continue;
        }
        let uu = u[0] * u[0] + u[1] * u[1];
        let vv = v[0] * v[0] + v[1] * v[1];
        let center = [
            a[0] + (uu * v[1] - vv * u[1]) / det,
            a[1] + (u[0] * vv - v[0] * uu) / det,
        ];
        let radius = (a[0] - center[0]).hypot(a[1] - center[1]);
        let circle = Circle {
            center,
            radius,
            reach: radius,
            fitted: true,
            text: false,
        };
        let mut count = 1;
        let mut direction = 0.0_f64;
        for k in 1..n.min(256) {
            let (Some(prev), Some(p)) = (point(i + k - 1), point(i + k)) else {
                break;
            };
            let turn = circle.turn(prev, p);
            if circle.error(p) > 1e-5
                || turn.abs() < 1e-4
                || turn.abs() > std::f64::consts::FRAC_PI_3
                || (direction != 0.0 && direction.signum() != turn.signum())
            {
                break;
            }
            direction = turn;
            count += 1;
        }
        if count >= 4 {
            capture_circle(
                Point {
                    x: center[0],
                    y: center[1],
                },
                radius,
                radius,
                true,
            );
            i += count - 1;
        } else {
            i += 1;
        }
    }
}

#[derive(Clone)]
struct Run {
    whole: bool,
    first: [f64; 2],
    last: [f64; 2],
    circle: Circle,
    ccw: bool,
}
struct Template {
    points: Arc<Vec<[f64; 2]>>,
    offset: [f64; 2],
    labels: Labels,
}
impl Template {
    fn point(&self, i: usize) -> Option<[f64; 2]> {
        self.points
            .get(i)
            .map(|p| [p[0] + self.offset[0], p[1] + self.offset[1]])
    }
}
enum Labels {
    Plain,
    Whole(Circle, bool),
    Edges(Vec<Option<(Circle, bool)>>),
}
impl Labels {
    fn get(&self, i: usize) -> Option<(Circle, bool)> {
        match self {
            Self::Plain => None,
            Self::Whole(c, ccw) => Some((*c, *ccw)),
            Self::Edges(edges) => edges.get(i).copied().flatten(),
        }
    }
}
fn bounds(points: &[[f64; 2]]) -> [i64; 4] {
    bounds_iter(points.iter().copied())
}
fn bounds_iter(points: impl Iterator<Item = [f64; 2]>) -> [i64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in points {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b.map(|v| (v * 1000.0).round() as i64)
}
fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1.1e-6 && (a[1] - b[1]).abs() <= 1.1e-6
}
/// Record provenance before a generated arc is flattened into its enclosing polygon.
pub(super) fn run(center: Point, radius: f64, sweep: f64, points: &[geo::Coord]) {
    // A point placed between arc runs owns no edge of the enclosing contour.
    if sweep == 0.0 {
        return;
    }
    CAPTURE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(c) = slot.as_mut() else { return };
        if c.boolean_only {
            return;
        }
        if c.pending.len() >= MAX_SNAP_RING {
            c.over = true;
            return;
        }
        if let (Some(a), Some(b)) = (points.first(), points.last()) {
            c.pending.push(Run {
                whole: sweep.abs() >= 360.0 - 1e-9,
                first: [a.x, a.y],
                last: [b.x, b.y],
                circle: Circle {
                    center: [center.x, center.y],
                    radius,
                    reach: radius,
                    fitted: false,
                    text: false,
                },
                ccw: sweep > 0.0,
            });
        }
    });
}
/// Keep the source contour topology, including which edges came from each exact arc.
pub(super) fn contour(points: &[geo::Coord]) {
    capture_contour(points, false);
}

/// The ink writer knows every edge, including straight edges of complex rings.
pub(super) fn written_contour(points: &[geo::Coord]) {
    capture_contour(points, true);
}

fn capture_contour(points: &[geo::Coord], written: bool) {
    CAPTURE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(c) = slot.as_mut() else { return };
        if c.boolean_only {
            return;
        }
        let mut runs = std::mem::take(&mut c.pending);
        let plain = runs.is_empty() && (written || points.len() <= 4);
        if runs.is_empty() && !plain {
            return;
        }
        if c.contours.len() >= MAX_CIRCLES {
            c.over = true;
            return;
        }
        let n = points.len();
        // Repeated full circles reuse their pattern without allocating a temporary
        // point vector for every via, drill, or mask opening.
        let whole = runs
            .first()
            .filter(|r| runs.len() == 1 && r.whole)
            .map(|r| (r.circle, r.ccw));
        if let Some((circle, ccw)) = whole {
            let offset = circle.center;
            let first = points.first().map(|p| [p.x, p.y]).unwrap_or(offset);
            let pattern_key = [
                circle.radius.to_bits(),
                n as u64,
                ((first[0] - offset[0]) * 1e6).round().to_bits(),
                ((first[1] - offset[1]) * 1e6).round().to_bits(),
                u64::from(ccw),
            ];
            let shared = Arc::clone(c.patterns.entry(pattern_key).or_insert_with(|| {
                Arc::new(
                    points
                        .iter()
                        .map(|p| [p.x - offset[0], p.y - offset[1]])
                        .collect(),
                )
            }));
            let entry = c
                .contours
                .entry(bounds_iter(points.iter().map(|p| [p.x, p.y])))
                .or_default();
            if !entry
                .iter()
                .any(|t| t.offset == offset && Arc::ptr_eq(&t.points, &shared))
            {
                if entry.len() < MAX_CANDIDATES {
                    entry.push(Template {
                        points: shared,
                        offset,
                        labels: Labels::Whole(circle, ccw),
                    });
                } else {
                    c.over = true;
                }
            }
            runs.clear();
            c.pending = runs;
            return;
        }
        let points: Vec<_> = points.iter().map(|p| [p.x, p.y]).collect();
        let mut labels = if whole.is_some() || plain {
            Vec::new()
        } else {
            vec![None; n]
        };
        for run in runs.iter().filter(|_| whole.is_none()) {
            let (Some(a), Some(b)) = (
                points.iter().position(|&p| close(p, run.first)),
                points.iter().position(|&p| close(p, run.last)),
            ) else {
                continue;
            };
            let count = if a == b { n } else { (b + n - a) % n };
            for k in 0..count {
                if let Some(label) = labels.get_mut((a + k) % n) {
                    *label = Some((run.circle, run.ccw));
                }
            }
        }
        runs.clear();
        c.pending = runs;
        if plain || labels.iter().any(Option::is_some) {
            let entry = c.contours.entry(bounds(&points)).or_default();
            if !entry
                .iter()
                .any(|t| t.offset == [0.0; 2] && *t.points == points)
            {
                if entry.len() < MAX_CANDIDATES {
                    entry.push(Template {
                        points: Arc::new(points),
                        offset: [0.0; 2],
                        labels: if plain {
                            Labels::Plain
                        } else {
                            Labels::Edges(labels)
                        },
                    });
                } else {
                    c.over = true;
                }
            }
        }
    });
}
pub(super) struct Sources(RTree<Circle>, HashMap<[i64; 4], Vec<Template>>, f64, bool);
#[cfg(test)]
thread_local! { static RECOGNIZED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

impl Circle {
    fn error(self, p: [f64; 2]) -> f64 {
        ((p[0] - self.center[0]).hypot(p[1] - self.center[1]) - self.radius).abs()
    }
    fn within_chord(self, p: [f64; 2]) -> bool {
        let dx = p[0] - self.center[0];
        let dy = p[1] - self.center[1];
        let distance2 = dx * dx + dy * dy;
        let lower = (self.radius - CHORD).max(0.0).powi(2);
        let upper = (self.radius + CHORD).powi(2);
        // The squared comparison avoids two hypots per edge of every full rim.
        // Keep the robust distance calculation for unusually large coordinates.
        if !distance2.is_finite() || !upper.is_finite() {
            self.error(p) <= CHORD
        } else {
            distance2 >= lower && distance2 <= upper
        }
    }
    fn turn(self, a: [f64; 2], b: [f64; 2]) -> f64 {
        let a = [a[0] - self.center[0], a[1] - self.center[1]];
        let b = [b[0] - self.center[0], b[1] - self.center[1]];
        (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
    }
    fn edge(self, a: [f64; 2], b: [f64; 2], source_tolerance: f64) -> Option<(f64, bool)> {
        let radial = |p: [f64; 2]| (p[0] - self.center[0]).hypot(p[1] - self.center[1]);
        let tolerance = if self.fitted {
            1e-5
        } else if self.text {
            1e-6
        } else {
            source_tolerance
        };
        let fits = |r: f64| (r - self.radius).abs().min((r - self.reach).abs()) <= tolerance;
        let ra = radial(a);
        let rb = radial(b);
        // Most nearby circles do not own this edge. Reject them before
        // calculating angles or testing the chord midpoint.
        if !fits(ra) || !fits(rb) {
            return None;
        }
        let error = (ra - self.radius).abs().max((rb - self.radius).abs());
        if error > CHORD {
            return None;
        }
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        if self.error(middle) > CHORD {
            return None;
        }
        let turn = self.turn(a, b);
        (turn.abs() >= 1e-9 && turn.abs() < std::f64::consts::PI).then_some((error, turn > 0.0))
    }

    fn snap(self, p: &mut [f64; 2]) {
        if self.error(*p) <= 1e-6 {
            return;
        }
        let dx = p[0] - self.center[0];
        let dy = p[1] - self.center[1];
        let d = dx.hypot(dy);
        if d > 0.0 {
            *p = [
                self.center[0] + dx * self.radius / d,
                self.center[1] + dy * self.radius / d,
            ];
        }
    }
    fn key(self) -> [u64; 3] {
        [
            self.center[0].to_bits(),
            self.center[1].to_bits(),
            self.radius.to_bits(),
        ]
    }
}

#[cfg(test)]
pub(super) fn take_recognition_count() -> usize {
    RECOGNIZED.with(|n| n.replace(0))
}
#[cfg(test)]
pub(super) fn add_recognition_count(count: usize) {
    RECOGNIZED.with(|n| n.set(n.get() + count));
}
impl Sources {
    // Fine capsule unions insert intersections inside a known source circle.
    // Recover only that source circle within the selected chord budget plus
    // coordinate rounding; fitted fill circles keep their stricter test.
    pub(super) fn allow_fine_union_vertices(&mut self) {
        self.2 = super::KICAD_CHORD + 1e-6;
    }
    /// Keeps the points where straight edges touch circumscribed arcs (see
    /// [`Self::restore_tangent_points`]).
    pub(super) fn keep_tangent_points(&mut self) {
        self.3 = true;
    }
    /// A circumscribed arc starts and ends on the true circle, collinear with the straight edge
    /// that continues it, so boolean cuts and thinning drop that point. Rim annotation would then
    /// move the arc's first corner radially onto the circle, pulling the whole straight edge
    /// inward. We put the tangent point back on any edge that leaves such a corner along the
    /// circle's tangent, which does not change the polygon's shape.
    pub(super) fn restore_tangent_points(&self, ring: &mut Vec<[f64; 2]>) {
        if !self.3 || ring.len() < 3 {
            return;
        }
        // The tangent point of the circle whose circumscribed corner is `corner`, on the edge
        // from `corner` to `other`.
        let tangent = |corner: [f64; 2], other: [f64; 2]| -> Option<[f64; 2]> {
            let radial = |c: &Circle, p: [f64; 2]| (p[0] - c.center[0]).hypot(p[1] - c.center[1]);
            self.0
                .locate_in_envelope_intersecting(&AABB::from_point(corner))
                .take(MAX_CANDIDATES)
                .filter(|c| !c.fitted && c.reach > c.radius)
                .find_map(|c| {
                    if (radial(c, corner) - c.reach).abs() > TANGENT_TOLERANCE
                        || (radial(c, other) - c.radius).abs() <= TANGENT_TOLERANCE
                        || (radial(c, other) - c.reach).abs() <= TANGENT_TOLERANCE
                    {
                        return None;
                    }
                    let d = [other[0] - corner[0], other[1] - corner[1]];
                    let length2 = d[0] * d[0] + d[1] * d[1];
                    if length2.is_nan() || length2 <= 0.0 {
                        return None;
                    }
                    let t = ((c.center[0] - corner[0]) * d[0] + (c.center[1] - corner[1]) * d[1])
                        / length2;
                    if !(t > 0.0 && t < 1.0) {
                        return None;
                    }
                    let foot = [corner[0] + t * d[0], corner[1] + t * d[1]];
                    if (radial(c, foot) - c.radius).abs() > TANGENT_TOLERANCE {
                        return None;
                    }
                    // On the 1 um grid of the other ring points, within 1 nm of the circle's
                    // own tangent point.
                    let scale = c.radius / radial(c, foot);
                    let on_grid =
                        |center: f64, v: f64| ((center + (v - center) * scale) * 1e6).round() / 1e6;
                    Some([on_grid(c.center[0], foot[0]), on_grid(c.center[1], foot[1])])
                })
        };
        let mut out = Vec::new();
        for (i, (&a, &b)) in ring.iter().zip(ring.iter().cycle().skip(1)).enumerate() {
            let first = tangent(a, b);
            let last = tangent(b, a);
            if (first.is_some() || last.is_some()) && out.is_empty() {
                out.reserve(ring.len().saturating_add(8));
                out.extend_from_slice(ring.get(..i).unwrap_or_default());
            }
            if out.is_empty() && first.is_none() && last.is_none() {
                continue;
            }
            out.push(a);
            for p in [first, last].into_iter().flatten() {
                if !close(p, a) && !close(p, b) && out.last().is_none_or(|&q| !close(p, q)) {
                    out.push(p);
                }
            }
        }
        if !out.is_empty() {
            *ring = out;
        }
    }
    // The coat's exact offsets share a source circle. Expand them only when a
    // changed contour needs candidates, rather than tripling capture and index work.
    fn candidates(&self, point: [f64; 2], filled: bool) -> impl Iterator<Item = Circle> + '_ {
        self.0
            .locate_in_envelope_intersecting(&AABB::from_point(point))
            .filter(move |c| filled || !c.fitted)
            .flat_map(|&c| {
                [
                    Some(c),
                    (!c.fitted && c.reach == c.radius && c.radius > super::MASK_COAT).then_some(
                        Circle {
                            radius: c.radius - super::MASK_COAT,
                            reach: c.radius - super::MASK_COAT,
                            ..c
                        },
                    ),
                    (!c.fitted && c.reach == c.radius).then_some(Circle {
                        radius: c.radius + super::MASK_COAT,
                        reach: c.radius + super::MASK_COAT,
                        ..c
                    }),
                ]
                .into_iter()
                .flatten()
            })
            .take(MAX_CANDIDATES)
    }
    /// We label edges locally, so a circle cut by another shape becomes separate runs.
    /// Candidate visits per edge, source count, and snapping validation are bounded.
    #[cfg(test)]
    pub(super) fn rim(&self, ring: &mut Vec<[f64; 2]>) -> RimArcs {
        self.rim_with_fills(ring, false)
    }
    pub(super) fn rim_with_fills(&self, ring: &mut Vec<[f64; 2]>, filled: bool) -> RimArcs {
        if let Some(arcs) = self.direct(ring) {
            return arcs;
        }
        #[cfg(test)]
        RECOGNIZED.with(|n| n.set(n.get() + 1));
        let n = ring.len();
        if n < 3 {
            return RimArcs::None;
        }
        // Boolean intersections can place additional vertices on chords, and a coat
        // can leave tiny bevels. We recognize a whole surviving rim before edge labels.
        if let Some(&first) = ring.first() {
            let candidates = || self.candidates(first, filled);
            let residual = |c: Circle| {
                let radial = (first[0] - c.center[0]).hypot(first[1] - c.center[1]);
                (radial - c.radius).abs().min((radial - c.reach).abs())
            };
            let fits = |c: &Circle| {
                ring.iter()
                    .zip(ring.iter().cycle().skip(1))
                    .take(n)
                    .all(|(&a, &b)| {
                        let midpoint = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                        c.within_chord(a) && c.within_chord(midpoint)
                    })
            };
            let closest = candidates()
                .map(|c| (residual(c), c))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, c)| c);
            let whole = match closest {
                Some(c) if fits(&c) => Some(c),
                Some(_) => {
                    // A full drill rim normally fits the closest circle. Only
                    // initialize and sort the bounded buffer for other rings.
                    let empty = Circle {
                        center: [0.0; 2],
                        radius: 0.0,
                        reach: 0.0,
                        fitted: false,
                        text: false,
                    };
                    let mut storage = [(0.0, empty); MAX_CANDIDATES];
                    let mut count = 0;
                    for (slot, c) in storage.iter_mut().zip(candidates()) {
                        *slot = (residual(c), c);
                        count += 1;
                    }
                    let candidates = storage.get_mut(..count).unwrap_or_default();
                    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
                    candidates.iter().map(|&(_, c)| c).find(fits)
                }
                None => None,
            };
            if let Some(c) = whole {
                // Count signed crossings of a ray from the center. A valid rim
                // winds once; this avoids an atan2 for every tessellated edge.
                let winding: i64 = ring
                    .iter()
                    .zip(ring.iter().cycle().skip(1))
                    .take(n)
                    .map(|(a, b)| {
                        let cross = (b[0] - a[0]) * (c.center[1] - a[1])
                            - (c.center[0] - a[0]) * (b[1] - a[1]);
                        if a[1] <= c.center[1] && b[1] > c.center[1] && cross > 0.0 {
                            1
                        } else if a[1] > c.center[1] && b[1] <= c.center[1] && cross < 0.0 {
                            -1
                        } else {
                            0
                        }
                    })
                    .sum();
                let ccw = winding > 0;
                let from = if c.error(first) <= 1e-6 {
                    0
                } else {
                    ring.iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| c.error(**a).total_cmp(&c.error(**b)))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                let mut snapped = ring.get(from).copied().unwrap_or(first);
                c.snap(&mut snapped);
                let unchanged = ring.get(from) == Some(&snapped);
                // Whole rims normally already have a true-circle endpoint. Avoid
                // cloning every such hole just to discover no vertex has moved.
                let candidate = if !unchanged && n <= MAX_SNAP_RING {
                    let mut candidate = ring.clone();
                    if let Some(p) = candidate.get_mut(from) {
                        *p = snapped;
                    }
                    Polygon::new(
                        LineString::from(
                            candidate.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>(),
                        ),
                        vec![],
                    )
                    .is_valid()
                    .then_some(candidate)
                } else {
                    None
                };
                if winding.abs() == 1 && (unchanged || candidate.is_some()) {
                    if let Some(candidate) = candidate {
                        *ring = candidate;
                    }
                    return RimArcs::One(RimArc {
                        from,
                        to: from,
                        center: c.center,
                        radius: c.radius,
                        ccw,
                    });
                }
            }
        }
        let mut edges = Vec::with_capacity(n);
        let mut previous: Option<Circle> = None;
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)).take(n) {
            if let Some((c, (_, ccw))) = previous.and_then(|c| c.edge(a, b, self.2).map(|e| (c, e)))
            {
                edges.push(Some((c, ccw)));
                continue;
            }
            let mut best: Option<(f64, Circle, bool)> = None;
            for c in self.candidates(a, filled) {
                let Some((error, ccw)) = c.edge(a, b, self.2) else {
                    continue;
                };
                if best.as_ref().is_none_or(|v| error < v.0) {
                    best = Some((error, c, ccw));
                }
            }
            previous = best.map(|(_, c, _)| c);
            edges.push(best.map(|(_, c, ccw)| (c, ccw)));
        }
        Self::annotate(ring, edges)
    }

    #[cfg(test)]
    pub(super) fn ring(&self, ring: &mut Vec<[f64; 2]>) -> Vec<Value> {
        self.rim(ring).values()
    }
    // A surviving source contour may be rotated, reversed, rounded, or thinned.
    // Match an ordered subsequence of its actual vertices, never fit a circle.
    fn direct(&self, ring: &mut Vec<[f64; 2]>) -> Option<RimArcs> {
        if ring.len() < 3 {
            return None;
        }
        for template in self.1.get(&bounds(ring))? {
            let m = template.points.len();
            let Some(first) = ring.first() else { continue };
            let Some(start) =
                (0..m).position(|i| template.point(i).is_some_and(|p| close(p, *first)))
            else {
                continue;
            };
            // A full source circle already supplies its winding. Prefer the
            // corresponding traversal before checking the retained source vertices.
            let preferred_reverse = match (&template.labels, ring.get(1)) {
                (Labels::Whole(c, ccw), Some(second)) => {
                    let cross = (first[0] - c.center[0]) * (second[1] - c.center[1])
                        - (first[1] - c.center[1]) * (second[0] - c.center[0]);
                    (cross > 0.0) != *ccw
                }
                _ => false,
            };
            for reverse in [preferred_reverse, !preferred_reverse] {
                let index = |k: usize| {
                    if reverse {
                        (start + m - k % m) % m
                    } else {
                        (start + k) % m
                    }
                };
                if ring.len() == m && !matches!(template.labels, Labels::Edges(..)) {
                    let agrees = |(p, q): (&[f64; 2], &[f64; 2])| {
                        close(*p, [q[0] + template.offset[0], q[1] + template.offset[1]])
                    };
                    let prefix = template.points.get(..start).unwrap_or_default();
                    let suffix = template.points.get(start..).unwrap_or_default();
                    let unchanged = if reverse {
                        // Start at the same source vertex, then walk backward.
                        let source = template
                            .points
                            .get(..=start)
                            .unwrap_or_default()
                            .iter()
                            .rev()
                            .chain(
                                template
                                    .points
                                    .get(start + 1..)
                                    .unwrap_or_default()
                                    .iter()
                                    .rev(),
                            );
                        ring.iter().zip(source).all(agrees)
                    } else {
                        ring.iter().zip(suffix.iter().chain(prefix)).all(agrees)
                    };
                    if unchanged {
                        match template.labels {
                            Labels::Plain => return Some(RimArcs::None),
                            Labels::Whole(c, ccw) if c.error(*first) <= 1e-6 => {
                                return Some(RimArcs::One(RimArc {
                                    from: 0,
                                    to: 0,
                                    center: c.center,
                                    radius: c.radius,
                                    ccw: ccw != reverse,
                                }))
                            }
                            _ => {}
                        }
                    }
                }
                let whole = !matches!(template.labels, Labels::Edges(..));
                let mut positions = if whole { Vec::new() } else { vec![0] };
                let mut matched = 1;
                let mut k = 1;
                let mut previous = 0;
                let mut previous_point = *first;
                let skipped_fit = |a: usize, b: usize, from: [f64; 2], to: [f64; 2]| {
                    let dx = to[0] - from[0];
                    let dy = to[1] - from[1];
                    let length = dx * dx + dy * dy;
                    (a + 1..b).all(|j| {
                        let Some(p) = template.point(index(j)) else {
                            return false;
                        };
                        let t = if length > 0.0 {
                            (((p[0] - from[0]) * dx + (p[1] - from[1]) * dy) / length)
                                .clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let ex = p[0] - (from[0] + t * dx);
                        let ey = p[1] - (from[1] + t * dy);
                        ex * ex + ey * ey <= (super::thin::THIN + 2e-6).powi(2)
                    })
                };
                for &p in ring.iter().skip(1) {
                    while k < m && !template.point(index(k)).is_some_and(|q| close(p, q)) {
                        k += 1;
                    }
                    if k == m || !skipped_fit(previous, k, previous_point, p) {
                        break;
                    }
                    previous = k;
                    previous_point = p;
                    if !whole {
                        positions.push(k);
                    }
                    matched += 1;
                    k += 1;
                }
                if matched != ring.len() || !skipped_fit(previous, m, previous_point, *first) {
                    continue;
                }
                if matches!(template.labels, Labels::Plain) {
                    return Some(RimArcs::None);
                }
                if let Labels::Whole(c, ccw) = template.labels {
                    let ccw = ccw != reverse;
                    if c.error(*first) <= 1e-6 {
                        return Some(RimArcs::One(RimArc {
                            from: 0,
                            to: 0,
                            center: c.center,
                            radius: c.radius,
                            ccw,
                        }));
                    }
                    return Some(Self::annotate(ring, vec![Some((c, ccw)); ring.len()]));
                }
                positions.push(m);
                let mut labels = Vec::with_capacity(ring.len());
                for pair in positions.windows(2) {
                    let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                        continue;
                    };
                    let label_at = |k| template.labels.get(index(if reverse { k + 1 } else { k }));
                    let label = label_at(a);
                    let uniform = (a..b).all(|k| match (label, label_at(k)) {
                        (Some((c, _)), Some((d, _))) => c.key() == d.key(),
                        (None, None) => true,
                        _ => false,
                    });
                    labels.push(if uniform {
                        label.map(|(c, ccw)| (c, ccw != reverse))
                    } else {
                        None
                    });
                }
                return Some(Self::annotate(ring, labels));
            }
        }
        None
    }

    fn annotate(ring: &mut Vec<[f64; 2]>, edges: Vec<Option<(Circle, bool)>>) -> RimArcs {
        let n = ring.len();
        let equal = |a: &Option<(Circle, bool)>, b: &Option<(Circle, bool)>| match (a, b) {
            (Some((a, da)), Some((b, db))) => a.key() == b.key() && da == db,
            (None, None) => true,
            _ => false,
        };
        let start = (0..n)
            .find(|&i| {
                !equal(
                    edges.get(i).unwrap_or(&None),
                    edges.get((i + n - 1) % n).unwrap_or(&None),
                )
            })
            .unwrap_or(0);
        let mut out = Vec::new();
        let mut endpoints: Vec<Option<Circle>> = vec![None; n];
        let mut used = 0;
        while used < n {
            let mut from = (start + used) % n;
            let label = edges.get(from).copied().flatten();
            let mut count = 1;
            while used + count < n
                && equal(
                    edges.get(from).unwrap_or(&None),
                    edges.get((from + count) % n).unwrap_or(&None),
                )
            {
                count += 1;
            }
            used += count;
            let Some((c, ccw)) = label else { continue };
            if count < 2 {
                continue;
            }
            if count == n && ring.get(from).is_some_and(|&p| c.error(p) > 1e-6) {
                // We start a full circle at an existing true-circle vertex when possible.
                from = ring
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| c.error(**a).total_cmp(&c.error(**b)))
                    .map(|(i, _)| i)
                    .unwrap_or(from);
            }
            let to = (from + count) % n;
            let (Some(&a), Some(&b)) = (ring.get(from), ring.get(to)) else {
                continue;
            };
            if c.error(a) > CHORD || c.error(b) > CHORD {
                continue;
            }
            let (mut snapped_a, mut snapped_b) = (a, b);
            c.snap(&mut snapped_a);
            c.snap(&mut snapped_b);
            if [(from, snapped_a), (to, snapped_b)].iter().any(|(i, p)| {
                endpoints
                    .get(*i)
                    .copied()
                    .flatten()
                    .is_some_and(|previous| previous.error(*p) > 1e-6)
            }) {
                continue;
            }
            if snapped_a != a || snapped_b != b {
                if n > MAX_SNAP_RING {
                    continue;
                }
                let mut candidate = ring.clone();
                if let Some(p) = candidate.get_mut(from) {
                    *p = snapped_a;
                }
                if let Some(p) = candidate.get_mut(to) {
                    *p = snapped_b;
                }
                let p = Polygon::new(
                    LineString::from(candidate.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>()),
                    vec![],
                );
                if !p.is_valid() {
                    continue;
                }
                *ring = candidate;
            }
            for i in [from, to] {
                if let Some(slot) = endpoints.get_mut(i) {
                    *slot = Some(c);
                }
            }
            out.push(RimArc {
                from,
                to,
                center: c.center,
                radius: c.radius,
                ccw,
            });
        }
        out.into()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
pub(super) mod tests {
    use super::*;
    pub(in crate::overlay) fn check_snaps(
        original: &(Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>),
        outer: &[[f64; 2]],
        holes: &[Vec<[f64; 2]>],
        outer_arcs: &[Value],
        holes_arcs: &[Vec<Value>],
    ) {
        use geo::Area;
        let line =
            |r: &[[f64; 2]]| LineString::from(r.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>());
        let polygon = |outer: &[[f64; 2]], holes: &[Vec<[f64; 2]>]| {
            Polygon::new(line(outer), holes.iter().map(|h| line(h)).collect())
        };
        assert_eq!(original.1.len(), holes.len());
        assert_eq!(holes.len(), holes_arcs.len());
        let before = polygon(&original.0, &original.1);
        let after = polygon(outer, holes);
        let mut snap_bound = 0.0;
        let mut changed = false;
        for ((old, new), arcs) in std::iter::once((original.0.as_slice(), outer))
            .chain(
                original
                    .1
                    .iter()
                    .zip(holes)
                    .map(|(a, b)| (a.as_slice(), b.as_slice())),
            )
            .zip(std::iter::once(outer_arcs).chain(holes_arcs.iter().map(Vec::as_slice)))
        {
            assert_eq!(old.len(), new.len());
            if arcs.is_empty() {
                assert_eq!(old, new);
            }
            for (a, b) in old.iter().zip(new) {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) <= CHORD);
                changed |= a != b;
            }
            // Moving v by d changes signed shoelace area by
            // cross(previous - next, d) / 2. Triangle inequality bounds it
            // by |d| (|previous-v| + |next-v|) / 2. Move vertices in order
            // so adjacent moved endpoints are included without a missing d*d term.
            let mut current = old.to_vec();
            for i in 0..old.len() {
                let d = (current[i][0] - new[i][0]).hypot(current[i][1] - new[i][1]);
                if d == 0.0 {
                    continue;
                }
                let previous = current[(i + old.len() - 1) % old.len()];
                let next = current[(i + 1) % old.len()];
                let adjacent = (previous[0] - current[i][0]).hypot(previous[1] - current[i][1])
                    + (next[0] - current[i][0]).hypot(next[1] - current[i][1]);
                snap_bound += d * adjacent / 2.0;
                current[i] = new[i];
            }
        }
        if changed {
            assert!(
                after.is_valid(),
                "snapping invalidated an area: {:?}",
                after.validation_errors()
            );
            assert!((after.unsigned_area() - before.unsigned_area()).abs() <= snap_bound + 1e-9);
        }
    }
    fn sources() -> Sources {
        Sources(
            RTree::bulk_load(vec![Circle {
                center: [0.0, 0.0],
                radius: 2.0,
                reach: 2.0,
                fitted: false,
                text: false,
            }]),
            HashMap::new(),
            1e-6,
            false,
        )
    }
    fn points(start: f64, sweep: f64, count: usize) -> Vec<[f64; 2]> {
        (0..count)
            .map(|i| {
                let a = (start + sweep * i as f64 / (count - 1) as f64).to_radians();
                [2.0 * a.cos(), 2.0 * a.sin()]
            })
            .collect()
    }
    fn check(ring: &[[f64; 2]], arcs: &[Value]) {
        let n = ring.len();
        let mut occupied = vec![false; n];
        for a in arcs {
            let from = a["from"].as_u64().unwrap() as usize;
            let to = a["to"].as_u64().unwrap() as usize;
            let c = Circle {
                center: [
                    a["center"][0].as_f64().unwrap(),
                    a["center"][1].as_f64().unwrap(),
                ],
                radius: a["radius"].as_f64().unwrap(),
                reach: 2.0,
                fitted: false,
                text: false,
            };
            assert!(c.error(ring[from]) <= 1e-6);
            assert!(c.error(ring[to]) <= 1e-6);
            let count = if from == to { n } else { (to + n - from) % n };
            assert!(count >= 2);
            for k in 0..count {
                let i = (from + k) % n;
                assert!(!occupied[i]);
                occupied[i] = true;
                assert!(c.error(ring[i]) <= CHORD);
                assert_eq!(
                    c.turn(ring[i], ring[(i + 1) % n]) > 0.0,
                    a["ccw"].as_bool().unwrap()
                );
            }
        }
        assert!(Polygon::new(
            LineString::from(ring.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>()),
            vec![]
        )
        .is_valid());
    }
    #[test]
    fn worker_transfers_exact_stroke_caps_and_budget_overflow() {
        let scope = Scope::new();
        let (polygon, circles) = std::thread::spawn(|| {
            let worker = Scope::new();
            let polygon = super::super::silk::stroke(
                &super::super::Geometry::for_format(true, false),
                Point { x: 10.0, y: -10.0 },
                Point { x: 15.0, y: -10.0 },
                0.2,
            )
            .unwrap();
            (polygon, worker.finish_worker())
        })
        .join()
        .unwrap();
        circles.merge();
        WorkerCircles(Vec::new(), true, HashMap::new()).merge();
        let (sources, over) = scope.finish();
        assert!(over);
        let mut ring: Vec<_> = polygon.exterior().coords().map(|p| [p.x, p.y]).collect();
        ring.pop();
        let arcs = sources.ring(&mut ring);
        // A 0.2 mm stroke has two 0.1 mm cap circles, centered at its ends.
        assert_eq!(arcs.len(), 2);
        for x in [10.0, 15.0] {
            assert!(arcs
                .iter()
                .any(|a| a["center"] == json!([x, -10.0]) && a["radius"] == 0.1));
        }
        check(&ring, &arcs);
    }

    #[test]
    fn shared_source_patterns_keep_opposite_model_arc_directions() {
        use board_model::{Contour, Segment};
        let scope = Scope::new();
        let polygons: Vec<_> = [(10.0, false), (-10.0, true)]
            .into_iter()
            .map(|(x, clockwise)| {
                super::super::contour(&Contour {
                    segments: vec![Segment::Arc {
                        center: Point { x, y: 5.0 },
                        radius: 2.0,
                        start_deg: 0.0,
                        end_deg: 0.0,
                        clockwise,
                    }],
                })
                .unwrap()
            })
            .collect();
        let (sources, _) = scope.finish();
        for polygon in polygons {
            let mut ring: Vec<_> = polygon.exterior().coords().map(|p| [p.x, p.y]).collect();
            ring.pop();
            RECOGNIZED.with(|n| n.set(0));
            let arcs = sources.ring(&mut ring);
            assert_eq!(RECOGNIZED.with(|n| n.get()), 0);
            assert_eq!(arcs.len(), 1);
            check(&ring, &arcs);
        }
    }
    #[test]
    fn boolean_only_scope_keeps_exact_candidates_and_restores_direct_capture() {
        let scope = Scope::new();
        let boolean_circle = {
            let _boolean = BooleanContours::new();
            super::super::circle(Point { x: 0.0, y: 0.0 }, 2.0).unwrap()
        };
        let direct_circle = super::super::circle(Point { x: 10.0, y: 0.0 }, 2.0).unwrap();
        let (sources, _) = scope.finish();
        for (polygon, recognized) in [(boolean_circle, 1), (direct_circle, 0)] {
            let mut ring: Vec<_> = polygon.exterior().coords().map(|p| [p.x, p.y]).collect();
            ring.pop();
            RECOGNIZED.with(|n| n.set(0));
            let arcs = sources.ring(&mut ring);
            assert_eq!(RECOGNIZED.with(|n| n.get()), recognized);
            assert_eq!(arcs.len(), 1);
            assert_eq!(arcs[0]["radius"], 2.0);
            check(&ring, &arcs);
        }
    }
    #[test]
    fn thinning_keeps_source_provenance_but_a_boolean_cut_uses_candidates() {
        use geo::BooleanOps;
        let scope = Scope::new();
        let circle = super::super::circle(Point { x: 0.0, y: 0.0 }, 0.15).unwrap();
        let (sources, _) = scope.finish();
        let (thin, _) = super::super::thin::thin(
            &geo::MultiPolygon::new(vec![circle.clone()]),
            super::super::thin::THIN,
        );
        let mut thinned: Vec<_> = thin.0[0].exterior().coords().map(|p| [p.x, p.y]).collect();
        thinned.pop();
        assert!(thinned.len() < circle.exterior().0.len() - 1);
        thinned.rotate_left(3);
        RECOGNIZED.with(|n| n.set(0));
        let arcs = sources.ring(&mut thinned);
        assert_eq!(RECOGNIZED.with(|n| n.get()), 0);
        assert_eq!(arcs.len(), 1);
        check(&thinned, &arcs);
        let clip = Polygon::new(
            LineString::from(vec![
                (0.0, -3.0),
                (3.0, -3.0),
                (3.0, 3.0),
                (0.0, 3.0),
                (0.0, -3.0),
            ]),
            vec![],
        );
        let cut = circle.difference(&clip);
        let mut ring: Vec<_> = cut.0[0].exterior().coords().map(|p| [p.x, p.y]).collect();
        ring.pop();
        let arcs = sources.ring(&mut ring);
        assert_eq!(RECOGNIZED.with(|n| n.get()), 1);
        assert_eq!(arcs.len(), 1);
        assert_eq!(arcs[0]["center"], json!([0.0, 0.0]));
        assert_eq!(arcs[0]["radius"], 0.15);
        check(&ring, &arcs);
    }
    #[test]
    fn a_via_exports_both_exact_rims_without_recognition() {
        use board_model::{Board, Contour, CopperItem, Layer, LayerKind, Segment, Side};
        let corners = [
            Point { x: 0.0, y: 0.0 },
            Point { x: 20.0, y: 0.0 },
            Point { x: 20.0, y: 20.0 },
            Point { x: 0.0, y: 20.0 },
        ];
        let mut board = Board {
            copper: vec![CopperItem::Via {
                protection: Default::default(),
                net: None,
                at: Point { x: 10.0, y: 10.0 },
                diameter: 0.7,
                drill: 0.3,
                tented: [Some(false); 2],
                mask_expansion: [None; 2],
                layers: None,
            }],
            layers: [Side::Top, Side::Bottom]
                .into_iter()
                .map(|side| Layer {
                    name: format!("{side:?}"),
                    kind: LayerKind::Copper,
                    side: Some(side),
                    position: None,
                    purpose: None,
                    pair: None,
                    counts: None,
                })
                .collect(),
            ..Board::default()
        };
        board.outline.outer = Contour {
            segments: corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(&from, &to)| Segment::Line { from, to })
                .collect(),
        };
        RECOGNIZED.with(|n| n.set(0));
        let (overlays, _) =
            super::super::overlays(&board, &[], 1.6, "Board", super::super::Copper::Outer);
        assert_eq!(RECOGNIZED.with(|n| n.get()), 0);
        let mut radii = Vec::new();
        for overlay in overlays {
            for area in overlay["areas"].as_array().unwrap() {
                let arcs = area["outer_arcs"].as_array().into_iter().flatten().chain(
                    area["holes_arcs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .flat_map(|h| h.as_array().into_iter().flatten()),
                );
                for arc in arcs {
                    assert!((arc["center"][0].as_f64().unwrap() - 10.0).abs() < 1e-9);
                    assert!((arc["center"][1].as_f64().unwrap() - 10.0).abs() < 1e-9);
                    radii.push(arc["radius"].as_f64().unwrap());
                }
            }
        }
        for radius in [0.35, 0.15] {
            assert!(radii.iter().any(|r| (r - radius).abs() < 1e-9));
        }
    }
    #[test]
    fn source_rims_bypass_recognition_with_exact_centers_and_radii() {
        use super::super::{Geometry, PadShape, CHORD};
        use board_model::Hole;
        // These are the geometry constructors used for via annuli/drills, pads,
        // and independent drills. Exercise export rounding, both windings and thinning.
        let at = Point {
            x: 10.123456,
            y: 20.654321,
        };
        for kind in 0..4 {
            let scope = Scope::new();
            let geometry = Geometry {
                chord: CHORD,
                min_sides: super::super::MIN_CIRCLE_SIDES,
                pad_sides: super::super::MIN_CIRCLE_SIDES,
            };
            let polygon = match kind {
                0 => geometry.circle(at, 0.5),
                1 => geometry.pad(at, PadShape::Round, 1.0, 1.0, 0.0),
                2 => geometry.pad(at, PadShape::Oval, 3.0, 1.0, 0.0),
                _ => geometry.hole_polygon(at, 0.0, Hole::Round { diameter: 1.0 }),
            }
            .unwrap();
            let (sources, _) = scope.finish();
            for reverse in [false, true] {
                let mut ring: Vec<_> = polygon
                    .exterior()
                    .coords()
                    .map(|p| [(p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6])
                    .collect();
                ring.pop();
                if reverse {
                    ring.reverse();
                }
                ring.rotate_left(5);
                RECOGNIZED.with(|n| n.set(0));
                let arcs = sources.ring(&mut ring);
                assert_eq!(RECOGNIZED.with(|n| n.get()), 0, "kind {kind}");
                assert_eq!(arcs.len(), if kind == 2 { 2 } else { 1 });
                for arc in &arcs {
                    assert!((arc["radius"].as_f64().unwrap() - 0.5).abs() < 1e-9);
                    let x = arc["center"][0].as_f64().unwrap();
                    let y = arc["center"][1].as_f64().unwrap();
                    assert!((y - at.y).abs() < 1e-9);
                    assert!(
                        (x - at.x).abs() < 1e-9
                            || (kind == 2 && ((x - at.x).abs() - 1.0).abs() < 1e-9)
                    );
                }
                check(&ring, &arcs);
            }
        }
    }
    #[test]
    fn squared_chord_check_keeps_the_band_and_large_coordinate_fallback() {
        for radius in [0.15, 2.0, 1e200] {
            let c = Circle {
                center: [0.0; 2],
                radius,
                reach: radius,
                fitted: false,
                text: false,
            };
            assert!(c.within_chord([radius, 0.0]));
            assert!(!c.within_chord([radius * 2.0, 0.0]));
        }
        let c = Circle {
            center: [0.0; 2],
            radius: 2.0,
            reach: 2.0,
            fitted: false,
            text: false,
        };
        for offset in [-0.02001_f64, -0.01999, 0.01999, 0.02001] {
            assert_eq!(c.within_chord([2.0 + offset, 0.0]), offset.abs() < CHORD);
        }
    }
    #[test]
    fn whole_circle_and_reverse_winding() {
        for reverse in [false, true] {
            let mut ring = points(0.0, 360.0 * 31.0 / 32.0, 32);
            if reverse {
                ring.reverse();
            }
            let original = ring.clone();
            let arcs = sources().ring(&mut ring);
            assert_eq!(arcs.len(), 1);
            assert_eq!(arcs[0]["from"], arcs[0]["to"]);
            assert_eq!(ring, original);
            check(&ring, &arcs);
        }
    }
    #[test]
    fn partial_circle_meets_lines_and_wraps() {
        let mut ring = points(0.0, 180.0, 17);
        ring.extend([[-2.0, -3.0], [2.0, -3.0]]);
        for _ in 0..ring.len() {
            let arcs = sources().ring(&mut ring);
            assert_eq!(arcs.len(), 1);
            assert_ne!(arcs[0]["from"], arcs[0]["to"]);
            check(&ring, &arcs);
            ring.rotate_left(1);
        }
    }
    #[test]
    fn two_arcs_on_a_capsule() {
        let mut ring = points(-90.0, 180.0, 17);
        let mut other = points(90.0, 180.0, 17);
        for p in &mut other {
            p[0] -= 5.0;
        }
        ring.extend(other);
        let sources = Sources(
            RTree::bulk_load(vec![
                Circle {
                    center: [0.0, 0.0],
                    radius: 2.0,
                    reach: 2.0,
                    fitted: false,
                    text: false,
                },
                Circle {
                    center: [-5.0, 0.0],
                    radius: 2.0,
                    reach: 2.0,
                    fitted: false,
                    text: false,
                },
            ]),
            HashMap::new(),
            1e-6,
            false,
        );
        let arcs = sources.ring(&mut ring);
        assert_eq!(arcs.len(), 2);
        check(&ring, &arcs);
    }
    #[test]
    fn cut_circle_only_annotates_surviving_part() {
        use geo::BooleanOps;
        let circle = Polygon::new(
            LineString::from(
                points(0.0, 360.0 * 31.0 / 32.0, 32)
                    .iter()
                    .map(|p| (p[0], p[1]))
                    .collect::<Vec<_>>(),
            ),
            vec![],
        );
        let clip = Polygon::new(
            LineString::from(vec![(0.0, -3.0), (3.0, -3.0), (3.0, 3.0), (0.0, 3.0)]),
            vec![],
        );
        let result = circle.difference(&clip);
        let mut ring: Vec<_> = result.0[0]
            .exterior()
            .coords()
            .map(|p| [p.x, p.y])
            .collect();
        ring.pop();
        let arcs = sources().ring(&mut ring);
        assert_eq!(arcs.len(), 1);
        assert_ne!(arcs[0]["from"], arcs[0]["to"]);
        check(&ring, &arcs);
    }
    #[test]
    fn fewer_than_three_vertices_is_not_an_arc() {
        assert!(sources().ring(&mut vec![[2.0, 0.0], [0.0, 2.0]]).is_empty());
        let mut triangle = vec![[2.0, 0.0], [0.0, 2.0], [0.0, 0.0]];
        assert!(sources().ring(&mut triangle).is_empty());
    }
    #[test]
    fn circumscribed_points_snap_and_stay_valid() {
        let mut ring = points(0.0, 360.0 * 31.0 / 32.0, 32);
        for p in &mut ring {
            p[0] *= 1.005;
            p[1] *= 1.005;
        }
        let old = ring.clone();
        let sources = Sources(
            RTree::bulk_load(vec![Circle {
                center: [0.0, 0.0],
                radius: 2.0,
                reach: 2.01,
                fitted: false,
                text: false,
            }]),
            HashMap::new(),
            1e-6,
            false,
        );
        let arcs = sources.ring(&mut ring);
        assert_eq!(arcs.len(), 1);
        for (a, b) in old.iter().zip(&ring) {
            assert!((a[0] - b[0]).hypot(a[1] - b[1]) <= CHORD);
        }
        check(&ring, &arcs);
    }
    #[test]
    fn snapping_across_a_narrow_notch_keeps_the_polygon() {
        let mut ring = points(90.0, 180.0, 33);
        for p in &mut ring {
            p[0] *= 1.005;
            p[1] *= 1.005;
        }
        ring.extend([
            [3.0, -2.01],
            [3.0, 2.005],
            [-0.001, 2.005],
            [-0.001, 2.006],
            [3.0, 2.006],
            [3.0, 2.01],
        ]);
        let polygon = |r: &[[f64; 2]]| {
            Polygon::new(
                LineString::from(r.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>()),
                vec![],
            )
        };
        assert!(polygon(&ring).is_valid());
        let original = ring.clone();
        let mut unsafe_snap = ring.clone();
        unsafe_snap[0] = [0.0, 2.0];
        assert!(!polygon(&unsafe_snap).is_valid());
        let sources = Sources(
            RTree::bulk_load(vec![Circle {
                center: [0.0, 0.0],
                radius: 2.0,
                reach: 2.01,
                fitted: false,
                text: false,
            }]),
            HashMap::new(),
            1e-6,
            false,
        );
        let arcs = sources.ring(&mut ring);
        assert!(arcs.is_empty());
        assert_eq!(ring, original);
        check(&ring, &arcs);
    }
    #[test]
    fn scope_restores_capture_on_drop() {
        let outer = Scope::new();
        record(Point { x: 1.0, y: 2.0 }, 3.0);
        {
            let _inner = Scope::new();
            record(Point { x: 5.0, y: 6.0 }, 7.0);
        }
        let (sources, over) = outer.finish();
        assert!(!over);
        assert_eq!(sources.0.size(), 1);
    }
}

#[cfg(all(test, feature = "kicad"))]
#[allow(clippy::unwrap_used)]
mod compatibility_tests {
    use super::*;
    #[test]
    fn ignoring_annotations_preserves_existing_fixture_rings_byte_for_byte() {
        use board_model::InputFormat;
        let data = include_bytes!("../../../kicad-pcb/tests/boards/via-tenting-spans.kicad_pcb");
        let board = kicad_pcb::KiCad.read(data).unwrap().board;
        let scope = Scope::new();
        let shape = super::super::mask_outline(
            &board,
            false,
            &super::super::Geometry::for_format(false, false),
        )
        .0
        .unwrap();
        let (sources, _) = scope.finish();
        let legacy = super::super::areas(&shape);
        let mut annotated = super::super::areas_with_arcs(&shape, Some(&sources));
        for area in &mut annotated {
            let area = area.as_object_mut().unwrap();
            area.remove("outer_arcs");
            area.remove("holes_arcs");
        }
        assert_eq!(
            serde_json::to_vec(&legacy).unwrap(),
            serde_json::to_vec(&annotated).unwrap()
        );
    }
}

#[cfg(test)]
mod fill_tests {
    use super::*;
    use board_model::{Contour, Segment};
    #[test]
    fn four_corners_and_a_perturbed_curve_are_not_recovered_circles() {
        for points in [
            vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]],
            vec![[2.0, 0.0], [1.9, 0.5], [1.8, 1.0], [1.3, 1.5]],
        ] {
            let scope = Scope::new();
            let contour = Contour {
                segments: points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(a, b)| Segment::Line {
                        from: Point { x: a[0], y: a[1] },
                        to: Point { x: b[0], y: b[1] },
                    })
                    .collect(),
            };
            filled_contour(&contour);
            let (sources, over) = scope.finish();
            assert!(!over);
            assert_eq!(sources.0.size(), 0);
        }
    }
    #[test]
    fn recovered_fill_candidates_are_excluded_from_ink() {
        let scope = Scope::new();
        capture_circle(Point::default(), 2.0, 2.0, true);
        let (sources, _) = scope.finish();
        let mut ring: Vec<_> = (0..32)
            .map(|i| {
                let a = f64::from(i) * std::f64::consts::TAU / 32.0;
                [2.0 * a.cos(), 2.0 * a.sin()]
            })
            .collect();
        assert!(sources.rim(&mut ring).is_empty());
        assert!(!sources.rim_with_fills(&mut ring, true).is_empty());
    }
}
