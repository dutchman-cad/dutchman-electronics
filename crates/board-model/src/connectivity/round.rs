//! Copper shapes as a core and a radius: every point within the radius of the core is copper.
//!
//! A disc is a point with a radius, a straight track a line with one, an arc track an arc with
//! one, and a pad with rounded corners a smaller rectangle with one. Two shapes touch when their
//! cores are no farther apart than the two radii together, so round shapes need no sampled points.
//! See docs/connectivity.md.
use std::cell::Cell;
use std::f64::consts::{PI, TAU};

use geo::{Contains, Coord, Intersects, Line, Polygon};
use rstar::{Envelope, RTreeObject, SelectionFunction, AABB};

use super::holes::{copper, Unmerged};
use super::{coord, Budget, Edge, Shape, CHORD_ERROR, MAX_COORDINATE};
use crate::{Contour, Hole, PadShape, Point, Segment};

/// Shapes this close, in millimeters, touch: more than rounding loses, less than any file states.
pub(super) const TOUCH: f64 = 1e-9;

const BAD_COORDINATE: &str = "a coordinate is not finite or exceeds 10,000,000 mm";

fn between(a: Coord<f64>, b: Coord<f64>) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
/// The point of a line nearest to `p`.
fn foot(p: Coord<f64>, line: &Line<f64>) -> Coord<f64> {
    let d = line.end - line.start;
    let square = d.x * d.x + d.y * d.y;
    if square <= 0.0 {
        return line.start;
    }
    let along = ((p.x - line.start.x) * d.x + (p.y - line.start.y) * d.y) / square;
    if along >= 1.0 {
        line.end
    } else {
        line.start + d * along.max(0.0)
    }
}

/// An arc that runs counter-clockwise over `sweep` radians from `start`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arc {
    center: Coord<f64>,
    radius: f64,
    start: f64,
    sweep: f64,
}
impl Arc {
    fn at(&self, angle: f64) -> Coord<f64> {
        Coord {
            x: self.center.x + self.radius * angle.cos(),
            y: self.center.y + self.radius * angle.sin(),
        }
    }
    fn ends(&self) -> [Coord<f64>; 2] {
        [self.at(self.start), self.at(self.start + self.sweep)]
    }
    fn spans(&self, angle: f64) -> bool {
        (angle - self.start).rem_euclid(TAU) <= self.sweep
    }
    /// Whether the ray from the center through `p` meets the arc.
    fn faces(&self, p: Coord<f64>) -> bool {
        self.spans((p.y - self.center.y).atan2(p.x - self.center.x))
    }
    fn to_point(self, p: Coord<f64>) -> f64 {
        if self.faces(p) {
            return (between(p, self.center) - self.radius).abs();
        }
        let [a, b] = self.ends();
        between(p, a).min(between(p, b))
    }
    fn to_line(self, line: &Line<f64>) -> f64 {
        let d = line.end - line.start;
        let from = line.start - self.center;
        let square = d.x * d.x + d.y * d.y;
        let half = from.x * d.x + from.y * d.y;
        let root = half * half - square * (from.x * from.x + from.y * from.y - self.radius.powi(2));
        if square > 0.0 && root >= 0.0 {
            for along in [
                (-half - root.sqrt()) / square,
                (-half + root.sqrt()) / square,
            ] {
                if (0.0..=1.0).contains(&along) && self.faces(line.start + d * along) {
                    return 0.0;
                }
            }
        }
        let [a, b] = self.ends();
        [
            self.to_point(line.start),
            self.to_point(line.end),
            self.to_point(foot(self.center, line)),
            between(a, foot(a, line)),
            between(b, foot(b, line)),
        ]
        .into_iter()
        .fold(f64::INFINITY, f64::min)
    }
    fn to_arc(self, other: &Self) -> f64 {
        let mut least = f64::INFINITY;
        for p in other.ends() {
            least = least.min(self.to_point(p));
        }
        for p in self.ends() {
            least = least.min(other.to_point(p));
        }
        let apart = between(self.center, other.center);
        if apart <= 0.0 {
            return least;
        }
        // Between the ends, the nearest points of two arcs lie on the line through the centers.
        let toward = (other.center.y - self.center.y).atan2(other.center.x - self.center.x);
        for angle in [toward, toward + PI] {
            if self.spans(angle) {
                least = least.min(other.to_point(self.at(angle)));
            }
            if other.spans(angle) {
                least = least.min(self.to_point(other.at(angle)));
            }
        }
        let cos = (apart * apart + self.radius.powi(2) - other.radius.powi(2))
            / (2.0 * apart * self.radius);
        if cos.abs() <= 1.0 {
            for angle in [toward - cos.acos(), toward + cos.acos()] {
                if self.spans(angle) && other.faces(self.at(angle)) {
                    return 0.0;
                }
            }
        }
        least
    }
    fn bounds(&self) -> AABB<[f64; 2]> {
        let [a, b] = self.ends();
        let mut bounds = AABB::from_corners([a.x, a.y], [b.x, b.y]);
        for (angle, x, y) in [
            (0.0, 1.0, 0.0),
            (PI / 2.0, 0.0, 1.0),
            (PI, -1.0, 0.0),
            (-PI / 2.0, 0.0, -1.0),
        ] {
            if self.spans(angle) {
                bounds.merge(&AABB::from_point([
                    self.center.x + self.radius * x,
                    self.center.y + self.radius * y,
                ]));
            }
        }
        bounds
    }
}

/// The core of a round shape. A point is a line whose ends are the same.
#[derive(Clone, Copy, Debug)]
pub(super) enum Curve {
    Line(Line<f64>),
    Arc(Arc),
}
impl Curve {
    fn start(&self) -> Coord<f64> {
        match self {
            Self::Line(line) => line.start,
            Self::Arc(arc) => arc.at(arc.start),
        }
    }
    fn bounds(&self) -> AABB<[f64; 2]> {
        match self {
            Self::Line(line) => Edge(*line).envelope(),
            Self::Arc(arc) => arc.bounds(),
        }
    }
    fn distance(&self, other: &Self) -> f64 {
        match (self, other) {
            (Self::Line(a), Self::Line(b)) => {
                if a.intersects(b) {
                    return 0.0;
                }
                [
                    between(a.start, foot(a.start, b)),
                    between(a.end, foot(a.end, b)),
                    between(b.start, foot(b.start, a)),
                    between(b.end, foot(b.end, a)),
                ]
                .into_iter()
                .fold(f64::INFINITY, f64::min)
            }
            (Self::Line(line), Self::Arc(arc)) | (Self::Arc(arc), Self::Line(line)) => {
                arc.to_line(line)
            }
            (Self::Arc(a), Self::Arc(b)) => a.to_arc(b),
        }
    }
    /// The greatest distance from a point of this curve to `other`, a line.
    fn farthest(&self, other: &Line<f64>) -> f64 {
        let mut far = 0f64;
        let mut reach = |p: Coord<f64>| far = far.max(between(p, foot(p, other)));
        match self {
            Self::Line(line) => {
                reach(line.start);
                reach(line.end);
            }
            Self::Arc(arc) => {
                arc.ends().into_iter().for_each(&mut reach);
                // Between the ends, the farthest point lies opposite an end of the line, or
                // square to the line.
                let away = |p: Coord<f64>| (arc.center.y - p.y).atan2(arc.center.x - p.x);
                let d = other.end - other.start;
                let square = d.x.atan2(-d.y);
                for angle in [away(other.start), away(other.end), square, square + PI] {
                    if arc.spans(angle) {
                        reach(arc.at(angle));
                    }
                }
            }
        }
        far
    }
}

/// Picks the edges of an area that may be within `reach` of a curve, and counts the groups of
/// edges it opens.
struct Near<'a> {
    curve: &'a Curve,
    bounds: AABB<[f64; 2]>,
    reach: f64,
    opened: &'a Cell<usize>,
}
impl Near<'_> {
    fn meets(&self, envelope: &AABB<[f64; 2]>) -> bool {
        if !Envelope::intersects(&self.bounds, envelope) {
            return false;
        }
        // Wider than the distance test that follows, so rounding here loses no edge.
        let reach = self.reach + 1e-6;
        let ([lo_x, lo_y], [hi_x, hi_y]) = (envelope.lower(), envelope.upper());
        let (half_x, half_y) = ((hi_x - lo_x) / 2.0, (hi_y - lo_y) / 2.0);
        let (x, y) = (lo_x + half_x, lo_y + half_y);
        match self.curve {
            Curve::Line(line) => {
                let d = line.end - line.start;
                let length = d.x.hypot(d.y);
                let off = d.x * (y - line.start.y) - d.y * (x - line.start.x);
                length <= 0.0
                    || off.abs() <= reach * length + d.y.abs() * half_x + d.x.abs() * half_y
            }
            Curve::Arc(arc) => {
                let (off_x, off_y) = ((x - arc.center.x).abs(), (y - arc.center.y).abs());
                let near = (off_x - half_x).max(0.0).hypot((off_y - half_y).max(0.0));
                let far = (off_x + half_x).hypot(off_y + half_y);
                near <= arc.radius + reach && far >= arc.radius - reach
            }
        }
    }
}
impl SelectionFunction<Edge> for Near<'_> {
    fn should_unpack_parent(&self, envelope: &AABB<[f64; 2]>) -> bool {
        let meets = self.meets(envelope);
        if meets {
            self.opened.set(self.opened.get().saturating_add(1));
        }
        meets
    }
    fn should_unpack_leaf(&self, leaf: &Edge) -> bool {
        self.meets(&leaf.envelope())
    }
}

impl Shape {
    /// Whether an edge of this area is within `reach` of a curve.
    fn near(&self, curve: &Curve, reach: f64, budget: &mut Budget) -> Result<bool, &'static str> {
        budget.work(1)?;
        if reach < 0.0 {
            return Ok(false);
        }
        let opened = Cell::new(0);
        let near = Near {
            curve,
            bounds: grown(curve.bounds(), reach),
            reach,
            opened: &opened,
        };
        for edge in self.edges().locate_with_selection_function(near) {
            budget.work(opened.take().saturating_add(1))?;
            if curve.distance(&Curve::Line(edge.0)) <= reach {
                return Ok(true);
            }
        }
        budget.work(opened.take())?;
        Ok(false)
    }
    /// Whether an edge of this area is within `reach` of an edge of another.
    fn edges_near(
        &self,
        other: &Self,
        reach: f64,
        budget: &mut Budget,
    ) -> Result<bool, &'static str> {
        let (few, many) = if self.edges().size() <= other.edges().size() {
            (self, other)
        } else {
            (other, self)
        };
        for edge in few.edges().iter() {
            if many.near(&Curve::Line(edge.0), reach, budget)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// How deep a point lies in this area; outside, how far away it is, below zero.
    fn depth(&self, p: Coord<f64>, budget: &mut Budget) -> Result<f64, &'static str> {
        let mut near = f64::INFINITY;
        for edge in self.edges().iter() {
            budget.work(1)?;
            near = near.min(between(p, foot(p, &edge.0)));
        }
        Ok(if self.holds_point(p, budget)? {
            near
        } else {
            -near
        })
    }
}

fn grown(bounds: AABB<[f64; 2]>, by: f64) -> AABB<[f64; 2]> {
    let ([lo_x, lo_y], [hi_x, hi_y]) = (bounds.lower(), bounds.upper());
    AABB::from_corners([lo_x - by, lo_y - by], [hi_x + by, hi_y + by])
}

enum Core {
    Curve(Curve),
    Area(Shape),
}

/// Solid copper, or a drill: a core and the radius around it. Only an area can have holes, and
/// an area with a radius is the rectangle of a pad with rounded corners.
pub(super) struct Body {
    core: Core,
    radius: f64,
    /// How far merging its holes may have moved an edge: copper that near still touches.
    moved: f64,
    pub(super) bounds: AABB<[f64; 2]>,
}
impl Body {
    fn round(curve: Curve, radius: f64) -> Result<Self, &'static str> {
        if !radius.is_finite() || radius <= 0.0 {
            return Err("an arc has an invalid radius or angle");
        }
        let bounds = grown(curve.bounds(), radius);
        // The bounds of a curve that is not finite may hide it, so its start is asked as well.
        let start = curve.start();
        if [start.x, start.y]
            .iter()
            .chain(&bounds.lower())
            .chain(&bounds.upper())
            .any(|v| !v.is_finite() || v.abs() > MAX_COORDINATE)
        {
            return Err(BAD_COORDINATE);
        }
        Ok(Self {
            core: Core::Curve(curve),
            radius,
            moved: 0.0,
            bounds: grown(bounds, TOUCH),
        })
    }
    fn area(shape: Shape, radius: f64) -> Self {
        let bounds = grown(shape.bounds, radius + TOUCH);
        Self {
            core: Core::Area(shape),
            radius,
            moved: 0.0,
            bounds,
        }
    }
    fn disc(at: Point, radius: f64) -> Result<Self, &'static str> {
        Self::capsule(at, at, radius)
    }
    fn capsule(from: Point, to: Point, radius: f64) -> Result<Self, &'static str> {
        let finite = [from.x, from.y, to.x, to.y].iter().all(|v| v.is_finite());
        if !finite {
            return Err(BAD_COORDINATE);
        }
        Self::round(Curve::Line(Line::new(coord(from), coord(to))), radius)
    }
    /// A straight or curved track of a width.
    pub(super) fn track(segment: &Segment, width: f64) -> Result<Self, &'static str> {
        const INVALID: &str = "a track has an invalid width, coordinate, or arc";
        if !width.is_finite() || width / 2.0 <= 0.0 {
            return Err(INVALID);
        }
        let finite = |p: &Point| p.x.is_finite() && p.y.is_finite();
        match segment {
            Segment::Line { from, to } => {
                if !finite(from) || !finite(to) {
                    return Err(INVALID);
                }
                Self::capsule(*from, *to, width / 2.0)
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                if !finite(center)
                    || !radius.is_finite()
                    || *radius < 0.0
                    || !(end_deg - start_deg).is_finite()
                {
                    return Err(INVALID);
                }
                if *radius == 0.0 {
                    return Self::disc(*center, width / 2.0);
                }
                let sweep = segment.sweep_deg().ok_or(INVALID)?.abs().to_radians();
                let start = if *clockwise { end_deg } else { start_deg };
                let arc = Arc {
                    center: coord(*center),
                    radius: *radius,
                    start: start.rem_euclid(360.0).to_radians(),
                    sweep,
                };
                Self::round(Curve::Arc(arc), width / 2.0)
            }
        }
    }
    /// The land or barrel of a via.
    pub(super) fn via(at: Point, diameter: f64) -> Result<Self, &'static str> {
        Self::disc(at, diameter / 2.0)
    }
    /// The hole of a pad, as [`Hole::outline`] draws it.
    pub(super) fn drill(
        hole: &Hole,
        at: Point,
        turn: f64,
        budget: &mut Budget,
    ) -> Result<Self, &'static str> {
        match *hole {
            Hole::Round { diameter } => Self::disc(at, diameter / 2.0),
            Hole::Square { .. } => Self::contour(&hole.outline(at, turn), &[], budget),
            Hole::Slot {
                width,
                length,
                rotation_deg,
            } => {
                let half = ((length - width) / 2.0).max(0.0);
                let (sin, cos) = (turn + rotation_deg).to_radians().sin_cos();
                let end = |d: f64| Point {
                    x: at.x + d * cos,
                    y: at.y + d * sin,
                };
                Self::capsule(end(-half), end(half), width / 2.0)
            }
        }
    }
    /// The land of a pad, as [`crate::pad_mapping::outline`] draws it.
    pub(super) fn land(
        shape: PadShape,
        size: [f64; 2],
        at: Point,
        turn: f64,
        budget: &mut Budget,
    ) -> Result<Self, &'static str> {
        let [x, y] = size;
        let ratio = match shape {
            PadShape::Round | PadShape::Oval => 0.5,
            PadShape::Rectangle => 0.0,
            PadShape::RoundedRectangle { radius_ratio } => radius_ratio,
        };
        let radius = x.min(y) * ratio;
        if !(ratio > 0.0 && ratio <= 0.5 && radius > 0.0) {
            let outline = crate::pad_mapping::outline(shape, x, y, at, turn);
            return Self::contour(&outline, &[], budget);
        }
        let (sin, cos) = turn.to_radians().sin_cos();
        let place = |x: f64, y: f64| Point {
            x: at.x + x * cos - y * sin,
            y: at.y + x * sin + y * cos,
        };
        let (dx, dy) = (x / 2.0 - radius, y / 2.0 - radius);
        if ratio == 0.5 {
            return Self::capsule(place(-dx, -dy), place(dx, dy), radius);
        }
        let [a, b, c, d] = [
            place(-dx, -dy),
            place(dx, -dy),
            place(dx, dy),
            place(-dx, dy),
        ];
        let segments = [(a, b), (b, c), (c, d), (d, a)]
            .into_iter()
            .map(|(from, to)| Segment::Line { from, to })
            .collect();
        let polygon = budget.polygon(&Contour { segments }, &[])?;
        Ok(Self::area(Shape::new(polygon), radius))
    }
    /// An area with holes. A whole circle without holes stays a disc.
    pub(super) fn contour(
        contour: &Contour,
        holes: &[Contour],
        budget: &mut Budget,
    ) -> Result<Self, &'static str> {
        if let Some((center, radius)) = whole_circle(contour).filter(|_| holes.is_empty()) {
            return Self::disc(center, radius);
        }
        let polygon: Polygon<f64> = budget.polygon(contour, holes)?;
        Ok(Self::area(Shape::new(polygon), 0.0))
    }
    /// The pieces of copper of an area with holes, which may overlap.
    pub(super) fn areas(
        contour: &Contour,
        holes: &[Contour],
        budget: &mut Budget,
    ) -> Result<Vec<Self>, &'static str> {
        if holes.is_empty() {
            return Ok(vec![Self::contour(contour, holes, budget)?]);
        }
        let polygon = budget.polygon(contour, holes)?;
        match copper(&polygon, budget) {
            Ok(None) => Ok(vec![Self::area(Shape::new(polygon), 0.0)]),
            Ok(Some(merged)) => {
                if budget.point_work {
                    // The input polygon is still alive here. Charge the merged output too,
                    // before making any contact indexes or expanding the result into pieces.
                    for part in &merged.parts {
                        for ring in std::iter::once(part.exterior()).chain(part.interiors()) {
                            budget.work(ring.0.len())?;
                            budget.vertices = budget.vertices.saturating_add(ring.0.len());
                            if budget.vertices > budget.max_vertices {
                                return Err("more than 1,000,000 curve points");
                            }
                        }
                    }
                }
                Ok(merged
                    .parts
                    .into_iter()
                    .map(|part| {
                        let area = Self::area(Shape::new(part), 0.0);
                        Self {
                            moved: merged.moved,
                            bounds: grown(area.bounds, merged.moved),
                            ..area
                        }
                    })
                    .collect())
            }
            Err(Unmerged::Stopped(reason)) => Err(reason),
            Err(Unmerged::Failed) => Err("the overlapping holes of an area could not be merged"),
        }
    }

    /// Whether two bodies are no farther apart than `gap`; below zero, whether they overlap by
    /// that much.
    pub(super) fn touches(
        &self,
        other: &Self,
        gap: f64,
        budget: &mut Budget,
    ) -> Result<bool, &'static str> {
        let round = self.radius + other.radius + self.moved + other.moved;
        let reach = round + gap;
        match (&self.core, &other.core) {
            (Core::Curve(a), Core::Curve(b)) => {
                budget.work(1)?;
                Ok(a.distance(b) <= reach)
            }
            (Core::Curve(curve), Core::Area(area)) | (Core::Area(area), Core::Curve(curve)) => {
                Ok(area.near(curve, reach, budget)? || area.holds_point(curve.start(), budget)?)
            }
            // Areas without a radius state their edges, so those are compared exactly.
            (Core::Area(a), Core::Area(b)) if round <= 0.0 => a.touches(b, budget),
            (Core::Area(a), Core::Area(b)) => {
                Ok(a.edges_near(b, reach, budget)? || a.holds(b, budget)? || b.holds(a, budget)?)
            }
        }
    }

    /// Whether this body lies in `outer`, reaching out of it by no more than `slack`; below
    /// zero, whether it keeps that far from the edge. An `outer` with a radius is convex.
    pub(super) fn lies_in(
        &self,
        outer: &Self,
        slack: f64,
        budget: &mut Budget,
    ) -> Result<bool, &'static str> {
        budget.work(1)?;
        let room = outer.radius + slack - self.radius;
        match (&self.core, &outer.core) {
            (Core::Curve(curve), Core::Curve(Curve::Line(line))) => {
                Ok(curve.farthest(line) <= room)
            }
            (Core::Area(area), Core::Curve(Curve::Line(line))) => {
                for p in &area.polygon.exterior().0 {
                    budget.work(1)?;
                    if between(*p, foot(*p, line)) > room {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            // No drill and no pad is an arc, so nothing is asked to lie in one.
            (_, Core::Curve(Curve::Arc(_))) => Ok(false),
            (Core::Curve(curve), Core::Area(area)) if outer.radius <= 0.0 => {
                let clear = (self.radius - slack).max(0.0);
                Ok(!area.near(curve, clear, budget)? && area.holds_point(curve.start(), budget)?)
            }
            (Core::Area(inner), Core::Area(area)) if outer.radius <= 0.0 => {
                if self.radius > 0.0 {
                    let clear = (self.radius - slack).max(0.0);
                    return Ok(
                        !inner.edges_near(area, clear, budget)? && area.holds(inner, budget)?
                    );
                }
                if slack >= 0.0 && inner.polygon == area.polygon {
                    return Ok(true);
                }
                if !inner.edges_meet(area, budget)? {
                    return area.holds(inner, budget);
                }
                if slack < 0.0 {
                    return Ok(false);
                }
                let pairs = inner.edges().size().checked_mul(area.edges().size());
                budget.work(pairs.ok_or("contact work count overflow")?)?;
                Ok(area.polygon.contains(&inner.polygon))
            }
            (Core::Curve(Curve::Arc(_)), Core::Area(_)) => Ok(false),
            (Core::Curve(Curve::Line(line)), Core::Area(area)) => {
                Ok(area.depth(line.start, budget)? >= -room
                    && area.depth(line.end, budget)? >= -room)
            }
            (Core::Area(inner), Core::Area(area)) => {
                for p in &inner.polygon.exterior().0 {
                    if area.depth(*p, budget)? < -room {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
        }
    }
}

/// How a drill meets the land it is drilled through.
pub(super) enum Fit {
    /// The land holds the whole drill, and a ring is left.
    Ring,
    /// The drill takes the whole land.
    Gone,
    /// Neither holds the other. They may touch, and `crosses` says that a part is cut off.
    Apart { touches: bool, crosses: bool },
}
impl Fit {
    pub(super) fn of(land: &Body, drill: &Body, budget: &mut Budget) -> Result<Self, &'static str> {
        if land.lies_in(drill, TOUCH, budget)? {
            return Ok(Self::Gone);
        }
        // An outline drawn with chords may miss a true circle by their error, so a drill crosses
        // an edge only when it reaches past it by more than that.
        let slack = 2.0 * CHORD_ERROR;
        if drill.lies_in(land, slack, budget)? {
            return Ok(Self::Ring);
        }
        if land.lies_in(drill, slack, budget)? {
            return Ok(Self::Gone);
        }
        let touches = land.touches(drill, TOUCH, budget)?;
        Ok(Self::Apart {
            touches,
            crosses: touches && land.touches(drill, -slack, budget)?,
        })
    }
}

/// The center and radius of a contour whose arcs make up one whole circle.
fn whole_circle(contour: &Contour) -> Option<(Point, f64)> {
    let mut circle: Option<(Point, f64, f64)> = None;
    let mut total = 0.0;
    if contour.segments.len() > 8 {
        return None;
    }
    for segment in &contour.segments {
        let Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } = segment
        else {
            return None;
        };
        if let Some((at, r, angle)) = circle {
            let step = (start_deg - angle).rem_euclid(360.0);
            let same = (center.x - at.x).abs() <= TOUCH
                && (center.y - at.y).abs() <= TOUCH
                && (radius - r).abs() <= TOUCH
                && (step <= 1e-6 || step >= 360.0 - 1e-6);
            if !same {
                return None;
            }
        }
        circle = Some((*center, *radius, *end_deg));
        total += segment.sweep_deg()?;
    }
    let (center, radius, _) = circle?;
    ((total.abs() - 360.0).abs() <= 1e-6).then_some((center, radius))
}
