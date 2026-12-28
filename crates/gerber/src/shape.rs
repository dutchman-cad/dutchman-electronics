//! Plane geometry for the reader: areas bounded by lines and circular arcs, how an object
//! transformation moves them, and the boolean operations for where dark and clear objects meet.
//!
//! An [`Area`] keeps its arcs exact. Only where areas must be united or cut (clear polarity, a
//! negative layer, a macro with exposure off) are they flattened into polygons within [`CHORD`]
//! and handed to `geo`; what comes back is made of lines.

use std::f64::consts::PI;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[path = "joined.rs"]
mod joined;

use board_model::crossings::{CrossingBudget, Edge};
use board_model::{Contour, Point, Segment};
use geo::algorithm::bool_ops::FillRule;
use geo::{BooleanOps, Coord, LineString, MultiPolygon, Polygon};

/// The most an arc is allowed to stray from its polygon when flattened, in mm.
pub(crate) const CHORD: f64 = 0.0005;

/// The most straight pieces one flattened arc may get.
const MAX_ARC_PIECES: usize = 4096;
/// Most tessellated points entering or leaving one boolean operation.
const MAX_BOOLEAN_POINTS: usize = 2_000_000;

/// The most points (each step counted with everything drawn before it) a sequence of dark and
/// clear objects is worked out for one step after the other; a longer one is halved instead.
const MAX_SEQUENTIAL_POINTS: usize = 20_000_000;
/// The most points all steps of a halved sequence may take in.
const MAX_HALVED_POINTS: usize = 120_000_000;

/// Points closer than this (mm) are the same point.
pub(crate) const SAME: f64 = 1e-9;

/// A filled area: the outer contour less the holes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Area {
    pub outer: Contour,
    pub holes: Vec<Contour>,
}

impl Area {
    pub(crate) fn solid(outer: Contour) -> Self {
        Area {
            outer,
            holes: Vec::new(),
        }
    }

    pub(crate) fn transformed(&self, t: &Transform) -> Area {
        Area {
            outer: t.contour(&self.outer),
            holes: self.holes.iter().map(|h| t.contour(h)).collect(),
        }
    }

    pub(crate) fn bounds(&self) -> Option<Bounds> {
        contour_bounds(&self.outer)
    }

    pub(crate) fn is_finite(&self) -> bool {
        std::iter::once(&self.outer)
            .chain(&self.holes)
            .all(contour_is_finite)
    }
}

/// An axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bounds {
    pub min: Point,
    pub max: Point,
}

impl Bounds {
    fn point(p: Point) -> Self {
        Bounds { min: p, max: p }
    }

    fn add(&mut self, p: Point) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }

    pub(crate) fn join(self, other: Bounds) -> Bounds {
        let mut b = self;
        b.add(other.min);
        b.add(other.max);
        b
    }

    pub(crate) fn overlaps(&self, other: &Bounds) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
    }

    pub(crate) fn contains(&self, other: &Bounds, slack: f64) -> bool {
        other.min.x >= self.min.x - slack
            && other.min.y >= self.min.y - slack
            && other.max.x <= self.max.x + slack
            && other.max.y <= self.max.y + slack
    }
}

/// A box around a contour (an arc's whole circle, so it may be larger than the contour).
pub(crate) fn contour_bounds(c: &Contour) -> Option<Bounds> {
    let mut b: Option<Bounds> = None;
    let mut add = |p: Point| match &mut b {
        Some(b) => b.add(p),
        None => b = Some(Bounds::point(p)),
    };
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                add(from);
                add(to);
            }
            Segment::Arc { center, radius, .. } => {
                add(Point {
                    x: center.x - radius,
                    y: center.y - radius,
                });
                add(Point {
                    x: center.x + radius,
                    y: center.y + radius,
                });
            }
        }
    }
    b
}

/// The box of a contour itself: an arc counts only as far as it runs.
pub(crate) fn contour_extent(c: &Contour) -> Option<Bounds> {
    let mut points: Vec<Point> = Vec::new();
    for s in &c.segments {
        let (from, to) = ends(s);
        points.extend([from, to]);
        let Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } = *s
        else {
            continue;
        };
        let sweep = s.sweep_deg().unwrap_or(360.0);
        for quarter in [0.0, 90.0, 180.0, 270.0] {
            let ahead = if sweep >= 0.0 {
                quarter - start_deg
            } else {
                start_deg - quarter
            };
            if ahead.rem_euclid(360.0) <= sweep.abs() {
                points.push(on_circle(center, radius, quarter));
            }
        }
    }
    points.into_iter().map(Bounds::point).reduce(Bounds::join)
}

fn contour_is_finite(c: &Contour) -> bool {
    c.segments.iter().all(|s| match *s {
        Segment::Line { from, to } => finite(from) && finite(to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => finite(center) && radius.is_finite() && start_deg.is_finite() && end_deg.is_finite(),
    })
}

pub(crate) fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

pub(crate) fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

pub(crate) fn dist(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The angle of `p` seen from `center`, in degrees.
pub(crate) fn angle_deg(center: Point, p: Point) -> f64 {
    (p.y - center.y).atan2(p.x - center.x).to_degrees()
}

/// The point at `deg` on a circle.
pub(crate) fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (s, c) = deg.to_radians().sin_cos();
    pt(center.x + radius * c, center.y + radius * s)
}

/// Where a segment starts and ends.
pub(crate) fn ends(s: &Segment) -> (Point, Point) {
    match *s {
        Segment::Line { from, to } => (from, to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => (
            on_circle(center, radius, start_deg),
            on_circle(center, radius, end_deg),
        ),
    }
}

/// The same segment run the other way.
pub(crate) fn reversed(s: &Segment) -> Segment {
    match *s {
        Segment::Line { from, to } => Segment::Line { from: to, to: from },
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } => Segment::Arc {
            center,
            radius,
            start_deg: end_deg,
            end_deg: start_deg,
            clockwise: !clockwise,
        },
    }
}

fn line(from: Point, to: Point) -> Segment {
    Segment::Line { from, to }
}

pub(crate) fn arc(
    center: Point,
    radius: f64,
    start_deg: f64,
    end_deg: f64,
    clockwise: bool,
) -> Segment {
    Segment::Arc {
        center,
        radius,
        start_deg: start_deg.rem_euclid(360.0),
        end_deg: end_deg.rem_euclid(360.0),
        clockwise,
    }
}

/// A whole circle as two half circles, counter-clockwise.
pub(crate) fn circle(center: Point, radius: f64) -> Contour {
    Contour {
        segments: vec![
            arc(center, radius, 0.0, 180.0, false),
            arc(center, radius, 180.0, 0.0, false),
        ],
    }
}

/// A closed polygon through `points` (the last joined back to the first).
pub(crate) fn polygon(points: &[Point]) -> Contour {
    let mut segments = Vec::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        let q = points.get(i + 1).or(points.first()).copied().unwrap_or(p);
        if dist(p, q) > SAME {
            segments.push(line(p, q));
        }
    }
    Contour { segments }
}

/// A `w` by `h` rectangle about `center`.
pub(crate) fn rectangle(center: Point, w: f64, h: f64) -> Contour {
    let (x, y) = (w / 2.0, h / 2.0);
    polygon(&[
        pt(center.x - x, center.y - y),
        pt(center.x + x, center.y - y),
        pt(center.x + x, center.y + y),
        pt(center.x - x, center.y + y),
    ])
}

/// The area a circle of radius `r` sweeps moving straight from `a` to `b`: a circle when they
/// are the same point.
pub(crate) fn stadium(a: Point, b: Point, r: f64) -> Contour {
    let len = dist(a, b);
    if len <= SAME {
        return circle(a, r);
    }
    let along = angle_deg(a, b);
    let (nx, ny) = ((b.y - a.y) / len * r, -(b.x - a.x) / len * r);
    // Right of the direction of travel first, so the contour runs counter-clockwise.
    let (a_r, b_r) = (pt(a.x + nx, a.y + ny), pt(b.x + nx, b.y + ny));
    let (b_l, a_l) = (pt(b.x - nx, b.y - ny), pt(a.x - nx, a.y - ny));
    Contour {
        segments: vec![
            line(a_r, b_r),
            arc(b, r, along - 90.0, along + 90.0, false),
            line(b_l, a_l),
            arc(a, r, along + 90.0, along + 270.0, false),
        ],
    }
}

/// The area a circle of radius `r` sweeps along an arc of `radius` about `center`, from
/// `start_deg` through `sweep_deg` (negative is clockwise). `None` when the stroke is wider than
/// the arc's own radius allows (the caller flattens such a stroke instead).
pub(crate) fn arc_stroke(
    center: Point,
    radius: f64,
    start_deg: f64,
    sweep_deg: f64,
    r: f64,
) -> Option<Area> {
    if radius - r <= SAME {
        return None;
    }
    let (outer, inner) = (radius + r, radius - r);
    if sweep_deg.abs() >= 360.0 - 1e-9 {
        return Some(Area {
            outer: circle(center, outer),
            holes: vec![circle(center, inner)],
        });
    }
    // Run it counter-clockwise from `s` to `e`.
    let (s, e) = if sweep_deg >= 0.0 {
        (start_deg, start_deg + sweep_deg)
    } else {
        (start_deg + sweep_deg, start_deg)
    };
    let (ps, pe) = (on_circle(center, radius, s), on_circle(center, radius, e));
    Some(Area::solid(Contour {
        segments: vec![
            arc(center, outer, s, e, false),
            arc(pe, r, e, e + 180.0, false),
            arc(center, inner, e, s, true),
            arc(ps, r, s + 180.0, s + 360.0, false),
        ],
    }))
}

/// Mirroring (before rotation), rotation, scaling about the origin, then a move: the object
/// transformation of the Layer Format (4.9) followed by placing the result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Transform {
    /// Negate x (mirror left to right).
    pub mirror_x: bool,
    /// Negate y (mirror top to bottom).
    pub mirror_y: bool,
    pub rotation_deg: f64,
    pub scale: f64,
    pub offset: Point,
}

impl Default for Transform {
    fn default() -> Self {
        Transform {
            mirror_x: false,
            mirror_y: false,
            rotation_deg: 0.0,
            scale: 1.0,
            offset: Point::default(),
        }
    }
}

impl Transform {
    pub(crate) fn moved(offset: Point) -> Self {
        Transform {
            offset,
            ..Transform::default()
        }
    }

    pub(crate) fn point(&self, p: Point) -> Point {
        let x = if self.mirror_x { -p.x } else { p.x };
        let y = if self.mirror_y { -p.y } else { p.y };
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        pt(
            (x * c - y * s) * self.scale + self.offset.x,
            (x * s + y * c) * self.scale + self.offset.y,
        )
    }

    fn angle(&self, deg: f64) -> f64 {
        let deg = match (self.mirror_x, self.mirror_y) {
            (false, false) => deg,
            (true, false) => 180.0 - deg,
            (false, true) => -deg,
            (true, true) => deg + 180.0,
        };
        (deg + self.rotation_deg).rem_euclid(360.0)
    }

    /// Whether the transformation turns the plane over (one mirror), which runs arcs the other way.
    fn flips(&self) -> bool {
        self.mirror_x != self.mirror_y
    }

    pub(crate) fn segment(&self, s: &Segment) -> Segment {
        match *s {
            Segment::Line { from, to } => line(self.point(from), self.point(to)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => Segment::Arc {
                center: self.point(center),
                radius: radius * self.scale,
                start_deg: self.angle(start_deg),
                end_deg: self.angle(end_deg),
                clockwise: clockwise != self.flips(),
            },
        }
    }

    pub(crate) fn contour(&self, c: &Contour) -> Contour {
        Contour {
            segments: c.segments.iter().map(|s| self.segment(s)).collect(),
        }
    }
}

/// How many straight pieces an arc of `radius` sweeping `sweep_deg` needs to stay within [`CHORD`].
fn pieces(radius: f64, sweep_deg: f64) -> usize {
    let sweep = sweep_deg.abs().to_radians();
    if radius <= CHORD || !sweep.is_finite() || sweep <= 0.0 {
        return 1;
    }
    let step = 2.0 * (1.0 - CHORD / radius).clamp(-1.0, 1.0).acos();
    if step.is_nan() || step <= 0.0 {
        return MAX_ARC_PIECES;
    }
    let n = (sweep / step).ceil();
    let n = if n.is_finite() && n >= 1.0 {
        // A whole number of at most MAX_ARC_PIECES here, so the cast is exact.
        n.min(MAX_ARC_PIECES as f64) as usize
    } else {
        1
    };
    // A half circle or more keeps at least a square's worth of corners.
    n.max(if sweep >= PI { 4 } else { 1 })
}

/// Counts tessellation points without allocating them.
pub(crate) fn flattened_points(c: &Contour) -> usize {
    c.segments.iter().fold(0usize, |n, segment| {
        n.saturating_add(match segment {
            Segment::Line { .. } => 1,
            Segment::Arc { radius, .. } => pieces(*radius, segment.sweep_deg().unwrap_or(360.0)),
        })
    })
}

/// The points of a contour within [`CHORD`], each segment's start point and the inner points of
/// its arcs (the next segment's start closes it).
pub(crate) fn flatten(c: &Contour) -> Vec<Point> {
    let mut out = Vec::new();
    for s in &c.segments {
        match *s {
            Segment::Line { from, .. } => out.push(from),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep = s.sweep_deg().unwrap_or(0.0);
                let n = pieces(radius, sweep);
                for i in 0..n {
                    // `i` and `n` are at most MAX_ARC_PIECES.
                    let t = i as f64 / n as f64;
                    out.push(on_circle(center, radius, start_deg + sweep * t));
                }
            }
        }
    }
    out.dedup_by(|a, b| dist(*a, *b) <= SAME);
    if out.len() > 1
        && out
            .first()
            .zip(out.last())
            .is_some_and(|(a, b)| dist(*a, *b) <= SAME)
    {
        out.pop();
    }
    out
}

fn signed_area(points: &[Point]) -> f64 {
    let n = points.len();
    let mut a = 0.0;
    for (i, p) in points.iter().enumerate() {
        if let Some(q) = points.get((i + 1) % n) {
            a += p.x * q.y - q.x * p.y;
        }
    }
    a / 2.0
}

/// An area's rings flattened once for repeated point tests.
pub(crate) struct FlattenedArea {
    outer: Vec<Point>,
    holes: Vec<Vec<Point>>,
    bounds: Option<Bounds>,
}

impl FlattenedArea {
    pub(crate) fn new(area: &Area) -> Self {
        Self {
            outer: flatten(&area.outer),
            holes: area.holes.iter().map(flatten).collect(),
            bounds: area.bounds(),
        }
    }

    /// Whether `p` lies in the area or on its outer edge (within 1e-6 mm), and not strictly
    /// inside one of its holes.
    pub(crate) fn touches(&self, p: Point) -> bool {
        if self.bounds.is_some_and(|b| {
            p.x < b.min.x - 1e-6
                || p.x > b.max.x + 1e-6
                || p.y < b.min.y - 1e-6
                || p.y > b.max.y + 1e-6
        }) {
            return false;
        }
        if !(inside(&self.outer, p) || near_edge(&self.outer, p)) {
            return false;
        }
        !self
            .holes
            .iter()
            .any(|ring| inside(ring, p) && !near_edge(ring, p))
    }
}

/// The edges of a closed ring of points, the last point joined to the first.
fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

fn inside(ring: &[Point], p: Point) -> bool {
    edges(ring).fold(false, |odd, (a, b)| odd ^ crosses(a, b, p))
}

/// Whether the line from `p` to the right crosses the edge from `a` to `b`: a point is inside a
/// ring when an odd number of its edges are crossed.
pub(crate) fn crosses(a: Point, b: Point, p: Point) -> bool {
    (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
}

/// Whether two contours run along one another, whatever their directions and starts: every point
/// of each lies within `tolerance` of the other.
pub(crate) fn same_course(a: &Contour, b: &Contour, tolerance: f64) -> bool {
    let (a, b) = (flatten(a), flatten(b));
    a.iter().all(|p| near_ring(&b, *p, tolerance)) && b.iter().all(|p| near_ring(&a, *p, tolerance))
}

fn near_edge(ring: &[Point], p: Point) -> bool {
    near_ring(ring, p, 1e-6)
}

fn near_ring(ring: &[Point], p: Point, tolerance: f64) -> bool {
    edges(ring).any(|(a, b)| near_line(a, b, p, tolerance))
}

/// Whether `p` lies within `tolerance` of the line from `a` to `b`.
pub(crate) fn near_line(a: Point, b: Point, p: Point, tolerance: f64) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, pt(a.x + t * dx, a.y + t * dy)) <= tolerance
}

/// The signed area of a contour, positive when it runs counter-clockwise.
pub(crate) fn contour_area(c: &Contour) -> f64 {
    signed_area(&flatten(c))
}

fn ring(points: &[Point], counter_clockwise: bool) -> LineString<f64> {
    let mut coords: Vec<Coord<f64>> = points.iter().map(|p| Coord { x: p.x, y: p.y }).collect();
    if (signed_area(points) > 0.0) != counter_clockwise {
        coords.reverse();
    }
    if let Some(&first) = coords.first() {
        coords.push(first);
    }
    LineString::new(coords)
}

/// An area as a polygon: the outer ring counter-clockwise, the holes clockwise, as
/// [`geo::unary_union`] wants them.
fn to_polygon(a: &Area) -> Option<Polygon<f64>> {
    let outer = flatten(&a.outer);
    if outer.len() < 3 {
        return None;
    }
    let holes = a
        .holes
        .iter()
        .map(flatten)
        .filter(|h| h.len() >= 3)
        .map(|h| ring(&h, false))
        .collect();
    Some(Polygon::new(ring(&outer, true), holes))
}

fn from_ring(r: &LineString<f64>) -> Contour {
    let points: Vec<Point> = r.coords().map(|c| pt(c.x, c.y)).collect();
    polygon(&points)
}

fn from_multi(m: &MultiPolygon<f64>) -> Vec<Area> {
    m.0.iter()
        .map(|p| Area {
            outer: from_ring(p.exterior()),
            holes: p.interiors().iter().map(from_ring).collect(),
        })
        .filter(|a| !a.outer.segments.is_empty())
        .collect()
}

/// Why a boolean operation gave no result.
#[derive(Debug)]
pub(crate) struct BooleanFailed;

fn guarded<T>(f: impl FnOnce() -> T) -> Result<T, BooleanFailed> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|_| BooleanFailed)
}

fn check_areas(areas: &[&Area], limit: usize) -> Result<(), BooleanFailed> {
    let mut points = 0usize;
    for area in areas {
        for contour in std::iter::once(&area.outer).chain(&area.holes) {
            points = points.saturating_add(flattened_points(contour).saturating_add(1));
            if points > limit {
                return Err(BooleanFailed);
            }
        }
    }
    Ok(())
}

fn check_multi(area: &MultiPolygon<f64>) -> Result<(), BooleanFailed> {
    check_multi_within(area, MAX_BOOLEAN_POINTS)
}

fn check_multi_within(area: &MultiPolygon<f64>, limit: usize) -> Result<(), BooleanFailed> {
    if points_of(area) > limit {
        return Err(BooleanFailed);
    }
    Ok(())
}

fn points_of(area: &MultiPolygon<f64>) -> usize {
    area.0.iter().fold(0usize, |n, p| {
        std::iter::once(p.exterior())
            .chain(p.interiors())
            .fold(n, |n, ring| n.saturating_add(ring.0.len()))
    })
}

fn union_of(areas: &[&Area]) -> Result<MultiPolygon<f64>, BooleanFailed> {
    check_areas(areas, MAX_BOOLEAN_POINTS)?;
    let polygons: Vec<Polygon<f64>> = areas.iter().filter_map(|a| to_polygon(a)).collect();
    joined::union(polygons)
}

/// The image a sequence of dark (`true`) and clear objects makes, as areas: each dark object
/// adds, each clear one takes away from what came before it.
pub(crate) fn render(objects: &[(bool, &Area)]) -> Result<Vec<Area>, BooleanFailed> {
    render_within(objects, MAX_SEQUENTIAL_POINTS)
}

/// [`render`], halving a sequence of more than `sequential` points.
fn render_within(objects: &[(bool, &Area)], sequential: usize) -> Result<Vec<Area>, BooleanFailed> {
    let groups = groups_of(objects);
    if sequential_points(&groups) > sequential {
        let mut points_left = MAX_HALVED_POINTS;
        return Ok(from_multi(&halved(&groups, true, &mut points_left)?.added));
    }
    let mut acc = MultiPolygon::<f64>::new(Vec::new());
    let mut i = 0;
    while let Some(&(dark, _)) = objects.get(i) {
        let group: Vec<&Area> = objects
            .iter()
            .skip(i)
            .take_while(|(d, _)| *d == dark)
            .map(|(_, a)| *a)
            .collect();
        i += group.len();
        let group = union_of(&group)?;
        acc = if dark {
            if acc.0.is_empty() {
                group
            } else {
                guarded(|| acc.union(&group))?
            }
        } else if acc.0.is_empty() {
            acc
        } else {
            guarded(|| acc.difference(&group))?
        };
        check_multi(&acc)?;
    }
    Ok(from_multi(&acc))
}

/// Objects one after the other that are all dark (`true`) or all clear.
type Group<'a> = (bool, &'a [(bool, &'a Area)]);

/// The points [`render`] takes in when each group meets everything drawn before it.
fn sequential_points(groups: &[Group<'_>]) -> usize {
    let mut drawn = 0usize;
    groups.iter().fold(0usize, |all, (_, group)| {
        drawn = group
            .iter()
            .flat_map(|(_, a)| std::iter::once(&a.outer).chain(&a.holes))
            .fold(drawn, |n, c| n.saturating_add(flattened_points(c)));
        all.saturating_add(drawn)
    })
}

/// The points [`render`] takes in when it draws `objects` one after the other.
pub(crate) fn points_to_render(objects: &[(bool, &Area)]) -> usize {
    sequential_points(&groups_of(objects))
}

fn groups_of<'a>(objects: &'a [(bool, &'a Area)]) -> Vec<Group<'a>> {
    objects
        .chunk_by(|a, b| a.0 == b.0)
        .map(|g| (g.first().is_some_and(|(dark, _)| *dark), g))
        .collect()
}

/// What a run of groups does to the image before it: first it takes `removed` away, then it adds
/// `added`.
struct Effect {
    removed: MultiPolygon<f64>,
    added: MultiPolygon<f64>,
}

/// The effect of `groups`, from those of its two halves: the second half's removals cut what the
/// first one added. Each point is so taken in once per halving, not once per group. The `first`
/// groups of an image have nothing before them, so their removals are left empty.
fn halved(
    groups: &[Group<'_>],
    first: bool,
    points_left: &mut usize,
) -> Result<Effect, BooleanFailed> {
    let none = || MultiPolygon::<f64>::new(Vec::new());
    if let [(dark, group)] = groups {
        let areas: Vec<&Area> = group.iter().map(|(_, a)| *a).collect();
        return Ok(match (*dark, first) {
            (true, _) => Effect {
                removed: none(),
                added: union_of(&areas)?,
            },
            (false, false) => Effect {
                removed: union_of(&areas)?,
                added: none(),
            },
            (false, true) => Effect {
                removed: none(),
                added: none(),
            },
        });
    }
    if groups.is_empty() {
        return Ok(Effect {
            removed: none(),
            added: none(),
        });
    }
    let (before, after) = groups.split_at(groups.len() / 2);
    let before = halved(before, first, points_left)?;
    let after = halved(after, false, points_left)?;
    let kept = if before.added.0.is_empty() || after.removed.0.is_empty() {
        before.added
    } else {
        charge(&before.added, &after.removed, points_left)?;
        guarded(|| before.added.difference(&after.removed))?
    };
    Ok(Effect {
        removed: if first {
            none()
        } else {
            joined(before.removed, after.removed, points_left)?
        },
        added: joined(kept, after.added, points_left)?,
    })
}

/// The union of two results.
fn joined(
    a: MultiPolygon<f64>,
    b: MultiPolygon<f64>,
    points_left: &mut usize,
) -> Result<MultiPolygon<f64>, BooleanFailed> {
    if a.0.is_empty() {
        return Ok(b);
    }
    if b.0.is_empty() {
        return Ok(a);
    }
    charge(&a, &b, points_left)?;
    let result = guarded(|| a.union(&b))?;
    check_multi(&result)?;
    Ok(result)
}

/// Takes the points of one operation from what is left.
fn charge(
    a: &MultiPolygon<f64>,
    b: &MultiPolygon<f64>,
    points_left: &mut usize,
) -> Result<(), BooleanFailed> {
    let points = points_of(a).saturating_add(points_of(b));
    *points_left = points_left.checked_sub(points).ok_or(BooleanFailed)?;
    Ok(())
}

/// `base` less the union of `cuts`.
pub(crate) fn subtract(base: &[Area], cuts: &[&Area]) -> Result<Vec<Area>, BooleanFailed> {
    let base: Vec<&Area> = base.iter().collect();
    let base = union_of(&base)?;
    let cuts = union_of(cuts)?;
    let result = guarded(|| base.difference(&cuts))?;
    check_multi(&result)?;
    Ok(from_multi(&result))
}

/// Why a region has no areas.
#[derive(Debug)]
pub(crate) enum Unresolved {
    /// It crosses itself more often than what is left for the set allows, or has too many edges in
    /// one place.
    Crossings,
    Failed,
}

/// Takes the crossings of a contour from `left`, and says where one of them is, if it has any.
/// `None` when there are too many of them to unite the contour with anything, itself included.
pub(crate) fn crossings(left: &mut CrossingBudget, contour: &Contour) -> Option<Option<Point>> {
    let points = flatten(contour);
    let edges: Vec<Edge> = edges(&points).collect();
    // Flattened points lie as far off as `CHORD`, so what is closer than twice that is one place.
    left.find(&edges, 2.0 * CHORD)
}

/// What a contour that crosses itself fills when no lobe may get lost: every point it goes around,
/// whichever way and however often (the nonzero rule). `None` when that is one area without holes,
/// as large as the contour says: its crossings then change nothing, and it is read like any other.
pub(crate) fn every_lobe(contour: &Contour) -> Result<Option<Vec<Area>>, BooleanFailed> {
    let whole = Area::solid(contour.clone());
    check_areas(&[&whole], MAX_BOOLEAN_POINTS)?;
    let Some(polygon) = to_polygon(&whole) else {
        return Ok(None);
    };
    let length: f64 = polygon
        .exterior()
        .lines()
        .map(|l| (l.end.x - l.start.x).hypot(l.end.y - l.start.y))
        .sum();
    let nothing = MultiPolygon::<f64>::new(Vec::new());
    let filled = guarded(|| polygon.union_with_fill_rule(&nothing, FillRule::NonZero))?;
    check_multi(&filled)?;
    // Straight pieces stand for arcs, so the two areas may differ by what lies between.
    let same = matches!(filled.0.as_slice(), [one] if one.interiors().is_empty()
        && (geo::Area::unsigned_area(one) - contour_area(contour).abs()).abs() <= length * CHORD);
    Ok((!same).then(|| from_multi(&filled)))
}

/// The areas a region contour fills, and where it crosses itself if that decided them.
#[derive(Debug)]
pub(crate) struct Resolved {
    pub areas: Vec<Area>,
    pub crossed: Option<Point>,
}

/// Resolve cut-ins before the exact-area fast path can retain their doubled bridges.
/// Simple contours with circular arcs keep their arcs and original coordinates. A contour that
/// crosses itself keeps every lobe ([`every_lobe`]).
pub(crate) fn resolve_region(
    contour: &Contour,
    left: &mut CrossingBudget,
) -> Result<Resolved, Unresolved> {
    // A contour with more points is never united: the boolean operations refuse it.
    let mut crossing = None;
    if flattened_points(contour) <= MAX_BOOLEAN_POINTS {
        crossing = crossings(left, contour).ok_or(Unresolved::Crossings)?;
    }
    if let Some(at) = crossing {
        if let Some(areas) = every_lobe(contour).map_err(|_| Unresolved::Failed)? {
            return Ok(Resolved {
                areas,
                crossed: Some(at),
            });
        }
    }
    let plain = |areas| Resolved {
        areas,
        crossed: None,
    };
    let mut seen = std::collections::BTreeSet::new();
    let repeated = contour.segments.iter().any(|segment| {
        let p = ends(segment).0;
        // Treat both representations of zero as the same coordinate.
        let key = |v: f64| if v == 0.0 { 0 } else { v.to_bits() };
        !seen.insert((key(p.x), key(p.y)))
    });
    let area = Area::solid(contour.clone());
    let has_arcs = contour
        .segments
        .iter()
        .any(|s| matches!(s, Segment::Arc { .. }));
    if repeated || !has_arcs {
        render(&[(true, &area)])
            .map(plain)
            .map_err(|_| Unresolved::Failed)
    } else {
        Ok(plain(vec![area]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn the_extent_of_an_arc_is_as_far_as_it_runs() {
        // Radius 10 about the origin. Counter-clockwise from 45 to 135 degrees: up to y = 10.
        let of = |s| {
            contour_extent(&Contour { segments: vec![s] })
                .map(|b| [b.min.x, b.min.y, b.max.x, b.max.y])
        };
        let h = 50f64.sqrt();
        for (s, expected) in [
            (
                arc(pt(0.0, 0.0), 10.0, 45.0, 135.0, false),
                [-h, h, h, 10.0],
            ),
            (arc(pt(0.0, 0.0), 10.0, 135.0, 45.0, true), [-h, h, h, 10.0]),
            // The other way round it passes left, bottom, and right.
            (
                arc(pt(0.0, 0.0), 10.0, 45.0, 135.0, true),
                [-10.0, -10.0, 10.0, h],
            ),
            (
                arc(pt(0.0, 0.0), 10.0, 20.0, 70.0, false),
                [
                    10.0 * 70f64.to_radians().cos(),
                    10.0 * 20f64.to_radians().sin(),
                    10.0 * 20f64.to_radians().cos(),
                    10.0 * 70f64.to_radians().sin(),
                ],
            ),
        ] {
            let got = of(s.clone()).expect("has a box");
            assert!(
                got.iter().zip(expected).all(|(a, b)| near(*a, b)),
                "{s:?}: {got:?}"
            );
        }
    }

    #[test]
    fn boolean_output_is_checked_before_reuse() {
        let area = Area::solid(rectangle(pt(0.0, 0.0), 2.0, 2.0));
        let polygon = to_polygon(&area).unwrap();
        let result = MultiPolygon::new(vec![polygon]);
        assert!(check_multi_within(&result, 4).is_err());
        assert!(check_multi_within(&result, 5).is_ok());
    }

    #[test]
    fn boolean_tessellation_is_charged_before_allocation() {
        // One numeric radius expands one saved arc into many generated vertices.
        let area = Area::solid(Contour {
            segments: vec![arc(pt(0.0, 0.0), 1.0e12, 0.0, 0.0, false)],
        });
        assert!(check_areas(&[&area], 8).is_err());
        let oversized = Area::solid(Contour {
            segments: std::iter::repeat_n(
                area.outer.segments.clone(),
                MAX_BOOLEAN_POINTS / MAX_ARC_PIECES + 1,
            )
            .flatten()
            .collect(),
        });
        assert!(render(&[(true, &oversized)]).is_err());
        assert!(subtract(&[oversized], &[]).is_err());
    }

    #[test]
    fn cached_point_tests_match_the_original_ring_tests() {
        // Original hand-written CC0 geometry, in mm: a 10 mm square or a radius-5
        // circle, each with a centered 2 mm square hole.
        for outer in [
            rectangle(pt(0.0, 0.0), 10.0, 10.0),
            circle(pt(0.0, 0.0), 5.0),
        ] {
            let area = Area {
                outer,
                holes: vec![rectangle(pt(0.0, 0.0), 2.0, 2.0)],
            };
            let cached = FlattenedArea::new(&area);
            for p in [
                pt(5.0, 0.0),
                pt(5.0 + 0.5e-6, 0.0),
                pt(5.0 + 2e-6, 0.0),
                pt(-5.0, 0.0),
                pt(0.0, 5.0),
                pt(0.0, -5.0),
                pt(0.0, 0.0),
                pt(1.0, 0.0),
                pt(1.0 - 0.5e-6, 0.0),
                pt(3.0, 0.0),
                pt(100.0, 0.0),
            ] {
                let outer = flatten(&area.outer);
                let original = (inside(&outer, p) || near_edge(&outer, p))
                    && !area.holes.iter().any(|h| {
                        let ring = flatten(h);
                        inside(&ring, p) && !near_edge(&ring, p)
                    });
                assert_eq!(cached.touches(p), original, "{p:?}");
            }
        }
    }

    #[test]
    fn a_stadium_has_the_area_of_a_rectangle_and_a_circle() {
        let s = stadium(pt(0.0, 0.0), pt(4.0, 0.0), 1.0);
        let a = contour_area(&s);
        assert!((a - (8.0 + PI)).abs() < 1e-2, "{a}");
        let (start, _) = ends(&s.segments[0]);
        assert!(near(start.x, 0.0) && near(start.y, -1.0), "{start:?}");
    }

    #[test]
    fn an_arc_stroke_is_a_ring_piece_with_round_ends() {
        // A quarter of radius 2, 1 wide: a quarter ring of 1.5..2.5 and two half circles.
        let a = arc_stroke(pt(0.0, 0.0), 2.0, 0.0, 90.0, 0.5).expect("fits");
        let expected = PI / 4.0 * (2.5f64.powi(2) - 1.5f64.powi(2)) + PI * 0.25;
        let got = contour_area(&a.outer);
        assert!((got - expected).abs() < 1e-2, "{got} {expected}");
        // The same arc run clockwise from 90 makes the same area.
        let b = arc_stroke(pt(0.0, 0.0), 2.0, 90.0, -90.0, 0.5).expect("fits");
        assert!((contour_area(&b.outer) - expected).abs() < 1e-2);
        assert!(arc_stroke(pt(0.0, 0.0), 0.4, 0.0, 90.0, 0.5).is_none());
    }

    #[test]
    fn mirroring_runs_arcs_the_other_way() {
        let t = Transform {
            mirror_x: true,
            rotation_deg: 90.0,
            ..Transform::default()
        };
        let s = arc(pt(1.0, 0.0), 1.0, 0.0, 90.0, false);
        let m = t.segment(&s);
        let (a, b) = ends(&m);
        // (2, 0) mirrors to (-2, 0) and turns to (0, -2); (1, 1) to (-1, 1) then (-1, -1).
        assert!(near(a.x, 0.0) && near(a.y, -2.0), "{a:?}");
        assert!(near(b.x, -1.0) && near(b.y, -1.0), "{b:?}");
        assert_eq!(m.sweep_deg(), Some(-90.0));
    }

    // Original hand-written CC0 geometry: 150 dark 1 mm squares 3 mm apart, each with half of it
    // cleared right after, and then all of them on one large dark square that a clear one opened.
    #[test]
    fn a_long_dark_and_clear_sequence_is_halved_with_the_same_image() {
        let pairs: Vec<(bool, Area)> = (0..150)
            .flat_map(|i| {
                let at = pt(f64::from(i % 20) * 3.0, f64::from(i / 20) * 3.0);
                [
                    (true, Area::solid(rectangle(at, 1.0, 1.0))),
                    (
                        false,
                        Area::solid(rectangle(pt(at.x + 0.5, at.y), 1.0, 2.0)),
                    ),
                ]
            })
            .collect();
        let base = [
            (true, Area::solid(rectangle(pt(30.0, 30.0), 80.0, 80.0))),
            (false, Area::solid(rectangle(pt(30.0, 30.0), 10.0, 10.0))),
        ];
        let size = |areas: &[Area]| -> f64 {
            areas
                .iter()
                .map(|a| {
                    contour_area(&a.outer).abs()
                        - a.holes.iter().map(|h| contour_area(h).abs()).sum::<f64>()
                })
                .sum()
        };
        for on_base in [false, true] {
            let all: Vec<(bool, &Area)> = base
                .iter()
                .filter(|_| on_base)
                .chain(&pairs)
                .map(|(dark, a)| (*dark, a))
                .collect();
            let groups = groups_of(&all);
            let limit = 45_000;
            let mut left = limit;
            let halved = from_multi(&halved(&groups, true, &mut left).expect("fits").added);
            assert!(sequential_points(&groups) > 3 * limit);
            let one_by_one = render(&all).expect("renders");
            assert!((size(&halved) - size(&one_by_one)).abs() < 1e-3);
            if !on_base {
                assert!((size(&halved) - 75.0).abs() < 1e-3, "{}", size(&halved));
                assert_eq!(halved.len(), 150);
            }
            assert!(super::halved(&groups, true, &mut 1000).is_err());
            // A sequence past the limit takes the halved way, to the very same areas.
            assert_eq!(render_within(&all, 3 * limit).expect("renders"), halved);
        }
    }

    #[test]
    fn clear_objects_cut_what_came_before() {
        let big = Area::solid(rectangle(pt(0.0, 0.0), 4.0, 4.0));
        let hole = Area::solid(rectangle(pt(0.0, 0.0), 2.0, 2.0));
        let dot = Area::solid(rectangle(pt(0.0, 0.0), 1.0, 1.0));
        let image = render(&[(true, &big), (false, &hole), (true, &dot)]).expect("renders");
        let total: f64 = image
            .iter()
            .map(|a| {
                contour_area(&a.outer).abs()
                    - a.holes.iter().map(|h| contour_area(h).abs()).sum::<f64>()
            })
            .sum();
        assert!((total - 13.0).abs() < 1e-9, "{total}");
    }
}

#[cfg(test)]
#[path = "joined_tests.rs"]
mod joined_tests;
