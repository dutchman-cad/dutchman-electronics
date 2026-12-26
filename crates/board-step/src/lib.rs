//! Writes a board's substrate as an exact STEP solid (ISO 10303-21, AP214).
//!
//! The solid is the board outline extruded from z = 0 to z = thickness, with every cutout and
//! every drilled hole (through-hole pads and vias) cut through. Straight edges become planar side
//! faces and arcs become cylindrical faces, so the solid is exact, not tessellated. A pad's slot
//! (two half circles and two lines) or square hole is cut with its own outline. We merge
//! overlapping shaped holes with exact line and arc walls when they form one simple opening.
//!
//! This crate knows the neutral board model and nothing about any input format. It never
//! panics: bad geometry is an error or a [`Note`] saying what was left out.

use std::f64::consts::PI;
use std::fmt::Write as _;

use rstar::{
    primitives::{GeomWithData, Rectangle},
    RTree, AABB,
};

use board_model::{Board, Contour, CopperItem, Hole, Note, Point, Segment, Severity, Side};

/// Two points closer than this (mm) are the same point.
pub const TOLERANCE: f64 = 1e-6;
/// The thickness used when the board file does not say, in mm (a common FR-4 board).
pub const DEFAULT_THICKNESS: f64 = 1.6;
/// The largest coordinate, radius or height (mm) the writer accepts: beyond it, lengths overflow
/// when squared and the file would hold numbers that are not finite.
const MAX_COORDINATE: f64 = 1e12;
/// The most segments one contour may have.
const MAX_SEGMENTS: usize = 200_000;
/// Most bytes in a STEP product name or description, before escaping.
pub const MAX_STEP_TEXT_BYTES: usize = 4096;
/// Most cutouts or islands accepted by an extrusion or board profile.
const MAX_OPENINGS: usize = 4096;
/// Most input copper and layer items scanned for one substrate, including unusable items.
const MAX_BOARD_ITEMS: usize = 2_000_000;
/// The most drilled holes a board may have.
const MAX_HOLES: usize = 200_000;
/// The most tubes [`tubes`] writes into one file.
pub const MAX_TUBES: usize = MAX_HOLES;
/// Arc sampling step for inside/outside tests, in radians.
const SAMPLE_STEP: f64 = PI / 36.0;

/// Why no solid could be written.
#[derive(Clone, Debug, PartialEq)]
pub enum StepError {
    /// The outer outline is missing, not closed, or has unusable numbers.
    Outline(String),
    /// Too much geometry to write safely.
    TooLarge(String),
    /// A size that cannot make a solid (a tube whose inner radius is not inside its outer one).
    Size(String),
}

impl std::fmt::Display for StepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Outline(why) => write!(f, "cannot make the board solid: {why}"),
            Self::TooLarge(why) => write!(f, "the board is too large to write: {why}"),
            Self::Size(why) => write!(f, "cannot make the solid: {why}"),
        }
    }
}

impl std::error::Error for StepError {}

/// A written board solid.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardStep {
    /// The STEP file's text.
    pub text: String,
    /// Anything left out or assumed.
    pub notes: Vec<Note>,
    /// What the solid is made of, for checks.
    pub stats: Stats,
    /// The solid's height in mm: for the board, its thickness (top face at z = thickness, bottom
    /// at z = 0); for a prism, `z1 - z0`.
    pub thickness: f64,
    /// The drilled holes actually cut into the board solid on their own (the board only; empty
    /// for a prism or tubes), so a plating can follow what was cut.
    pub holes: Vec<CutHole>,
    /// Overlapping drilled holes cut as one opening each, so a plating can follow the union.
    pub merged: Vec<MergedHole>,
    /// Round through drills cut into the board edge.
    pub edge_holes: Vec<EdgeHole>,
}

impl BoardStep {
    /// How many plated drilled holes the board solid was cut for, the ones cut as part of a
    /// merged opening and the ones inside another hole (cut with it) included.
    pub fn plated_holes_cut(&self) -> usize {
        let single = self
            .holes
            .iter()
            .map(|h| h.plated_count)
            .fold(0usize, usize::saturating_add);
        let merged = self
            .merged
            .iter()
            .map(|m| m.plated_count)
            .fold(0usize, usize::saturating_add);
        single
            .saturating_add(merged)
            .saturating_add(self.edge_holes.iter().filter(|h| h.plated).count())
    }
}

/// A circular edge opening and the outline used to clip its lining.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeHole {
    pub at: Point,
    pub radius: f64,
    pub plated: bool,
    pub clip: Contour,
}

/// A drilled hole that was cut through the board solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutHole {
    pub at: Point,
    /// The drill radius, in mm.
    pub radius: f64,
    /// Lined with copper: every via, and every pad whose drill is marked plated.
    pub plated: bool,
    /// Number of original plated drills represented by this opening.
    pub plated_count: usize,
    /// For a blind or buried via, the heights `(low, high)` in mm the hole covers (the board's
    /// bottom face is at 0, its top at the thickness), so the plating can follow it. `None` when
    /// the hole runs through the whole board.
    pub span: Option<(f64, f64)>,
    /// How many other holes lie wholly inside this one, so were cut with it.
    pub also: usize,
    /// A square or slot hole's shape, centered on `at` and turned as it lies on the board (its
    /// turn includes its pad's); `radius` is then half its bounding diameter. `None` for a round
    /// hole.
    pub shape: Option<Hole>,
}

/// Overlapping drilled holes over one layer span cut as one opening: the union
/// of their outlines, made of exact lines and arcs.
#[derive(Clone, Debug, PartialEq)]
pub struct MergedHole {
    /// Exact outline for a merged opening containing shaped holes.
    pub outline: Option<Contour>,
    /// Material islands inside the opening, with exact boundary arcs.
    pub islands: Vec<Contour>,
    /// The circles (bounding circles for shaped members), in mm: a hole wholly inside
    /// another is not listed, it is counted in `also`.
    pub circles: Vec<(Point, f64)>,
    pub plated: bool,
    /// Number of original plated drills represented by this opening.
    pub plated_count: usize,
    /// As [`CutHole::span`].
    pub span: Option<(f64, f64)>,
    /// How many holes lie wholly inside one of the `circles`.
    pub also: usize,
}

/// Counts of the solid's topology.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub vertices: usize,
    pub edges: usize,
    pub faces: usize,
    /// Inner loops on the top face: cutouts plus holes.
    pub openings: usize,
}

// ---------------------------------------------------------------------------------------------
// Plane geometry
// ---------------------------------------------------------------------------------------------

/// One edge of a contour in the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge2 {
    start: Point,
    end: Point,
    kind: Kind2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind2 {
    Line,
    /// A circular arc around `center`, counter-clockwise when `ccw`.
    Arc {
        center: Point,
        radius: f64,
        ccw: bool,
    },
}

fn finite(p: Point) -> bool {
    p.x.abs() <= MAX_COORDINATE && p.y.abs() <= MAX_COORDINATE
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The point of the circle nearest to `p`; `p` itself when it is the center.
fn project_on_circle(center: Point, radius: f64, p: Point) -> Point {
    let d = distance(center, p);
    if d == 0.0 {
        return p;
    }
    Point {
        x: center.x + radius * ((p.x - center.x) / d),
        y: center.y + radius * ((p.y - center.y) / d),
    }
}

/// Where two circles cross, the crossing nearest `near`, when it is within a hair of it.
fn circle_crossing_near(c0: Point, r0: f64, c1: Point, r1: f64, near: Point) -> Option<Point> {
    let d = distance(c0, c1);
    if d == 0.0 {
        return None;
    }
    let a = (r0 * r0 - r1 * r1 + d * d) / (2.0 * d);
    let h2 = r0 * r0 - a * a;
    if h2 < 0.0 {
        return None;
    }
    let h = h2.sqrt();
    let (ux, uy) = ((c1.x - c0.x) / d, (c1.y - c0.y) / d);
    let (mx, my) = (c0.x + a * ux, c0.y + a * uy);
    let one = Point {
        x: mx - h * uy,
        y: my + h * ux,
    };
    let two = Point {
        x: mx + h * uy,
        y: my - h * ux,
    };
    let best = if distance(one, near) <= distance(two, near) {
        one
    } else {
        two
    };
    (distance(best, near) < 1e-3).then_some(best)
}

fn on_circle(center: Point, radius: f64, angle: f64) -> Point {
    Point {
        x: center.x + radius * angle.cos(),
        y: center.y + radius * angle.sin(),
    }
}

/// The angle an arc sweeps from `start` to `end`, in (0, 2π], in its own direction.
fn sweep(edge: &Edge2) -> f64 {
    let Kind2::Arc { center, ccw, .. } = edge.kind else {
        return 0.0;
    };
    let a0 = (edge.start.y - center.y).atan2(edge.start.x - center.x);
    let a1 = (edge.end.y - center.y).atan2(edge.end.x - center.x);
    let raw = if ccw { a1 - a0 } else { a0 - a1 };
    let s = raw.rem_euclid(2.0 * PI);
    if s < 1e-12 {
        2.0 * PI
    } else {
        s
    }
}

/// Points along an edge, including the start and excluding the end.
fn samples(edge: &Edge2, out: &mut Vec<Point>) {
    out.push(edge.start);
    if let Kind2::Arc {
        center,
        radius,
        ccw,
    } = edge.kind
    {
        let total = sweep(edge);
        let a0 = (edge.start.y - center.y).atan2(edge.start.x - center.x);
        let steps = (total / SAMPLE_STEP).ceil().clamp(1.0, 72.0) as usize;
        let sign = if ccw { 1.0 } else { -1.0 };
        for k in 1..steps {
            let a = a0 + sign * total * (k as f64) / (steps as f64);
            out.push(on_circle(center, radius, a));
        }
    }
}

fn polygon(edges: &[Edge2]) -> Vec<Point> {
    let mut points = Vec::new();
    for e in edges {
        samples(e, &mut points);
    }
    points
}

/// The most outline points a prism's self-crossing check looks at.
const MAX_PRISM_POINTS: usize = 4096;

/// True when segments `a0 a1` and `b0 b1` cross or touch.
fn segments_meet(a0: Point, a1: Point, b0: Point, b1: Point) -> bool {
    // Two pieces of one straight line (an edge on both sides of a notch) lie on no side of each
    // other, so the test below can't tell them apart; the gap between them can.
    let gap = |p0: f64, p1: f64, q0: f64, q1: f64| {
        p0.max(p1) + TOLERANCE < q0.min(q1) || q0.max(q1) + TOLERANCE < p0.min(p1)
    };
    if gap(a0.x, a1.x, b0.x, b1.x) || gap(a0.y, a1.y, b0.y, b1.y) {
        return false;
    }
    let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (side(b0, b1, a0), side(b0, b1, a1));
    let (d3, d4) = (side(a0, a1, b0), side(a0, a1, b1));
    let apart =
        |u: f64, v: f64| (u > TOLERANCE && v > TOLERANCE) || (u < -TOLERANCE && v < -TOLERANCE);
    !apart(d1, d2) && !apart(d3, d4)
}

/// True when a closed polygon's edges meet only where neighbors share a corner.
fn simple(points: &[Point]) -> bool {
    let n = points.len();
    let edge = |i: usize| {
        let a = points.get(i).copied();
        let b = points.get((i + 1) % n).copied();
        a.zip(b)
    };
    for i in 0..n {
        let Some((a0, a1)) = edge(i) else {
            return false;
        };
        // Skip the edge itself and its two neighbors, which share a corner with it.
        for j in i.saturating_add(2)..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            let Some((b0, b1)) = edge(j) else {
                return false;
            };
            if segments_meet(a0, a1, b0, b1) {
                return false;
            }
        }
    }
    true
}

/// Twice the signed area of a polygon; positive when counter-clockwise.
fn signed_area2(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum()
}

/// True when `p` is inside the polygon (even-odd rule).
fn inside(points: &[Point], p: Point) -> bool {
    let next = points.iter().cycle().skip(1);
    let mut crossings = 0usize;
    for (a, b) in points.iter().zip(next) {
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if x > p.x {
                crossings = crossings.saturating_add(1);
            }
        }
    }
    crossings % 2 == 1
}

/// The shortest distance from `p` to an edge.
fn distance_to_edge(edge: &Edge2, p: Point) -> f64 {
    match edge.kind {
        Kind2::Line => {
            let (dx, dy) = (edge.end.x - edge.start.x, edge.end.y - edge.start.y);
            let len2 = dx * dx + dy * dy;
            if len2 <= 0.0 {
                return distance(edge.start, p);
            }
            let along = (p.x - edge.start.x) * dx + (p.y - edge.start.y) * dy;
            let t = (along / len2).clamp(0.0, 1.0);
            distance(
                Point {
                    x: edge.start.x + t * dx,
                    y: edge.start.y + t * dy,
                },
                p,
            )
        }
        Kind2::Arc { center, radius, .. } => {
            let along = Edge2 {
                start: edge.start,
                end: on_circle(center, radius, (p.y - center.y).atan2(p.x - center.x)),
                kind: edge.kind,
            };
            let ends = distance(edge.start, p).min(distance(edge.end, p));
            if sweep(&along) <= sweep(edge) {
                (distance(center, p) - radius).abs().min(ends)
            } else {
                ends
            }
        }
    }
}

fn reverse(edges: &mut [Edge2]) {
    edges.reverse();
    for e in edges.iter_mut() {
        std::mem::swap(&mut e.start, &mut e.end);
        if let Kind2::Arc { ccw, .. } = &mut e.kind {
            *ccw = !*ccw;
        }
    }
}

/// Turns a board contour into plane edges: arcs longer than a half circle are split, every
/// edge starts where the previous one ended. Fails when the contour is not closed.
fn contour_edges(contour: &Contour) -> Result<Vec<Edge2>, String> {
    if contour.segments.len() > MAX_SEGMENTS {
        return Err(format!("more than {MAX_SEGMENTS} segments"));
    }
    let mut edges = Vec::new();
    for segment in &contour.segments {
        match *segment {
            Segment::Line { from, to } => {
                if !finite(from) || !finite(to) {
                    return Err("a line has a coordinate that is not a number".into());
                }
                if distance(from, to) > TOLERANCE {
                    edges.push(Edge2 {
                        start: from,
                        end: to,
                        kind: Kind2::Line,
                    });
                }
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                if !finite(center) || !(radius > TOLERANCE && radius <= MAX_COORDINATE) {
                    return Err("an arc has an unusable center or radius".into());
                }
                if !start_deg.is_finite() || !end_deg.is_finite() {
                    return Err("an arc has an unusable angle".into());
                }
                let a0 = start_deg.to_radians();
                // Signed: negative when the arc runs clockwise.
                let total = segment.sweep_deg().unwrap_or(360.0).to_radians();
                // Pieces of at most half a circle, so every side face has four edges.
                // A turned slot's end is a half circle that rounding can leave a hair longer: it
                // stays one piece.
                let pieces = (total.abs() / PI - 1e-9).ceil().max(1.0) as usize;
                for k in 0..pieces {
                    let from = a0 + total * (k as f64) / (pieces as f64);
                    let to = a0 + total * ((k + 1) as f64) / (pieces as f64);
                    edges.push(Edge2 {
                        start: on_circle(center, radius, from),
                        end: on_circle(center, radius, to),
                        kind: Kind2::Arc {
                            center,
                            radius,
                            ccw: !clockwise,
                        },
                    });
                }
            }
        }
    }
    if edges.len() < 2 {
        return Err("fewer than two edges".into());
    }
    // Each edge must start where the previous one ends; snap the tiny gaps. A vertex next to an
    // arc is put exactly on that arc's circle, so a coordinate that is a step off its circle
    // (Altium works in 1e-4 mil, 2.54e-6 mm) does not leave an arc end point off its circle.
    let count = edges.len();
    for i in 0..count {
        let prev_index = (i + count - 1) % count;
        let Some(prev) = edges.get(prev_index).copied() else {
            continue;
        };
        let Some(edge) = edges.get(i).copied() else {
            continue;
        };
        let gap = distance(prev.end, edge.start);
        if gap > 1e-3 {
            return Err(format!(
                "not closed: a gap of {gap:.4} mm near ({:.3}, {:.3})",
                edge.start.x, edge.start.y
            ));
        }
        let joint = match (prev.kind, edge.kind) {
            (Kind2::Line, Kind2::Line) => prev.end,
            // Two arcs: a point on both circles when they cross near the joint.
            (
                Kind2::Arc {
                    center: c0,
                    radius: r0,
                    ..
                },
                Kind2::Arc {
                    center: c1,
                    radius: r1,
                    ..
                },
            ) => {
                if c0 == c1 && r0 == r1 {
                    prev.end
                } else {
                    circle_crossing_near(c0, r0, c1, r1, prev.end).unwrap_or(prev.end)
                }
            }
            (Kind2::Arc { .. }, Kind2::Line) => prev.end,
            (Kind2::Line, Kind2::Arc { center, radius, .. }) => {
                project_on_circle(center, radius, prev.end)
            }
        };
        if let Some(p) = edges.get_mut(prev_index) {
            p.end = joint;
        }
        if let Some(e) = edges.get_mut(i) {
            e.start = joint;
        }
    }
    Ok(edges)
}

/// A circle as two half arcs.
fn circle_edges(center: Point, radius: f64) -> Vec<Edge2> {
    let a = Point {
        x: center.x + radius,
        y: center.y,
    };
    let b = Point {
        x: center.x - radius,
        y: center.y,
    };
    let kind = Kind2::Arc {
        center,
        radius,
        ccw: true,
    };
    vec![
        Edge2 {
            start: a,
            end: b,
            kind,
        },
        Edge2 {
            start: b,
            end: a,
            kind,
        },
    ]
}

/// The bounding box of a polygon: (min, max).
fn bounds(points: &[Point]) -> (Point, Point) {
    let mut lo = Point {
        x: f64::INFINITY,
        y: f64::INFINITY,
    };
    let mut hi = Point {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
    };
    for p in points {
        lo.x = lo.x.min(p.x);
        lo.y = lo.y.min(p.y);
        hi.x = hi.x.max(p.x);
        hi.y = hi.y.max(p.y);
    }
    (lo, hi)
}

/// A drilled hole: center and radius (for a square or slot hole, half its bounding diameter).
#[derive(Clone, Copy, Debug)]
struct Drill {
    at: Point,
    radius: f64,
    /// A square or slot hole, turned as on the board; `None` for a round one.
    shape: Option<Hole>,
    plated: bool,
    /// The heights the hole covers when it is blind or buried; `None` runs through.
    span: Option<(f64, f64)>,
    /// A via with a layer span the board cannot place: drilled through instead.
    unplaced: bool,
}

/// The heights `(low, high)` a via's layer span covers, when it stops short of a face of the board.
/// `None` for a via that runs through, or whose layers the board cannot place (the caller counts
/// those). A span that reaches an outer copper layer reaches that face of the board.
fn via_span(
    board: &Board,
    layers: (usize, usize),
    thickness: f64,
) -> Result<Option<(f64, f64)>, ()> {
    let (Some(a), Some(b)) = (board.layers.get(layers.0), board.layers.get(layers.1)) else {
        return Err(());
    };
    if layers.0 == layers.1 {
        return Err(());
    }
    let (Some(pa), Some(pb)) = (a.position, b.position) else {
        return Err(());
    };
    // The upper layer first.
    let ((top, ptop), (bottom, pbottom)) = if pa.depth <= pb.depth {
        ((a, pa), (b, pb))
    } else {
        ((b, pb), (a, pa))
    };
    let high = if top.side == Some(Side::Top) {
        thickness
    } else {
        thickness - ptop.depth
    };
    let low = if bottom.side == Some(Side::Bottom) {
        0.0
    } else {
        thickness - (pbottom.depth + pbottom.thickness)
    };
    let (high, low) = (high.min(thickness), low.max(0.0));
    if !(low.is_finite() && high.is_finite()) || high - low <= TOLERANCE {
        return Err(());
    }
    if low <= TOLERANCE && high >= thickness - TOLERANCE {
        return Ok(None);
    }
    Ok(Some((low, high)))
}

/// Every drilled hole on the board, from through-hole pads and vias.
fn drills(board: &Board, thickness: f64, notes: &mut Vec<Note>) -> Result<Vec<Drill>, StepError> {
    let mut out = Vec::new();
    let mut unusable = 0usize;
    for item in &board.copper {
        let mut span = None;
        let mut unplaced = false;
        let found = match *item {
            CopperItem::Via {
                at, drill, layers, ..
            } => {
                if let Some(l) = layers {
                    match via_span(board, l, thickness) {
                        Ok(s) => span = s,
                        Err(()) => unplaced = true,
                    }
                }
                Some((at, Hole::Round { diameter: drill }, true))
            }
            CopperItem::Pad {
                at,
                hole: Some(hole),
                rotation_deg,
                plated,
                ..
            } => Some((at, hole.turned(rotation_deg), plated)),
            CopperItem::PolygonPad {
                at,
                hole: Some(hole),
                plated,
                ..
            } => Some((at, hole, plated)),
            _ => None,
        };
        let Some((at, hole, plated)) = found else {
            continue;
        };
        let width = hole.width();
        let shape = (!hole.is_round()).then_some(hole);
        let usable = finite(at)
            && width.is_finite()
            && width > 2.0 * TOLERANCE
            && hole.bounding_diameter().is_finite()
            && hole.rotation_deg().is_finite()
            && shape.is_none_or(|h| contour_edges(&h.outline(at, 0.0)).is_ok());
        if !usable {
            unusable = unusable.saturating_add(1);
            continue;
        }
        let diameter = hole.bounding_diameter();
        if out.len() >= MAX_HOLES {
            return Err(StepError::TooLarge(format!("more than {MAX_HOLES} holes")));
        }
        out.push(Drill {
            at,
            radius: diameter / 2.0,
            shape,
            plated,
            span,
            unplaced,
        });
    }
    if unusable > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{unusable} drilled hole(s) with an unusable size were not cut"),
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Square and slot holes
// ---------------------------------------------------------------------------------------------

/// The longest step (mm) between the points [`dense`] puts along a straight edge.
const DENSE_STEP: f64 = 0.02;
/// The most points [`dense`] puts along one straight edge.
const MAX_DENSE_PER_LINE: usize = 1000;

/// A hole's wall as plane edges, counter-clockwise: its own outline for a square or slot, a
/// circle for a round hole.
fn hole_edges(hole: Drill) -> Vec<Edge2> {
    match hole.shape {
        Some(shape) => contour_edges(&shape.outline(hole.at, 0.0))
            .unwrap_or_else(|_| circle_edges(hole.at, hole.radius)),
        None => circle_edges(hole.at, hole.radius),
    }
}

/// Points along edges, arcs as [`polygon`] samples them and lines every [`DENSE_STEP`] at most,
/// so a distance to the edges is known between them too.
fn dense(edges: &[Edge2]) -> Vec<Point> {
    let mut out = Vec::new();
    for e in edges {
        match e.kind {
            Kind2::Arc { .. } => samples(e, &mut out),
            Kind2::Line => {
                let steps = (distance(e.start, e.end) / DENSE_STEP)
                    .ceil()
                    .clamp(1.0, MAX_DENSE_PER_LINE as f64) as usize;
                for k in 0..steps {
                    let t = k as f64 / steps as f64;
                    out.push(Point {
                        x: e.start.x + t * (e.end.x - e.start.x),
                        y: e.start.y + t * (e.end.y - e.start.y),
                    });
                }
            }
        }
    }
    out
}

/// True when a square or slot hole lies on the given side of a closed outline (`edges`, sampled
/// as `points`) without touching it: inside it when `within`, else outside it.
fn shape_clear(hole: Drill, edges: &[Edge2], points: &[Point], within: bool) -> bool {
    let wall = hole_edges(hole);
    let along = dense(&wall);
    let own = polygon(&wall);
    along.iter().all(|p| {
        inside(points, *p) == within && edges.iter().all(|e| distance_to_edge(e, *p) > TOLERANCE)
    }) && !points.iter().any(|p| inside(&own, *p))
}

// ---------------------------------------------------------------------------------------------
// Overlapping holes
// ---------------------------------------------------------------------------------------------

/// The most holes cut as one merged opening.
const MAX_MERGED_HOLES: usize = 64;
/// The most edges one merged opening's outline may have.
const MAX_UNION_EDGES: usize = 512;
/// The shortest arc (mm) a merged opening's outline may have: shorter ones are slivers where two
/// circles barely cross, and the plating's rounded corners would run into each other.
const MIN_UNION_ARC: f64 = 0.1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Relation {
    Clear,
    /// Touching at a single point: separate these loops before writing the substrate.
    Touching,
    Overlapping,
}

/// How two holes meet. We test shaped holes with exact line and arc intersections.
fn relation(a: Drill, b: Drill) -> Relation {
    if a.shape.is_some() || b.shape.is_some() {
        return if union::meets(a, b) {
            if union::overlaps(a, b) {
                Relation::Overlapping
            } else {
                Relation::Touching
            }
        } else {
            Relation::Clear
        };
    }
    let d = distance(a.at, b.at);
    let sum = a.radius + b.radius;
    if d > sum + 1e-9 {
        Relation::Clear
    } else if (d - sum).abs() <= 1e-9 {
        Relation::Touching
    } else {
        Relation::Overlapping
    }
}

/// True when two holes can share an opening over the same heights.
/// A mixed-plating opening is lined once, with an explicit policy warning.
fn same_kind(a: Drill, b: Drill) -> bool {
    match (a.span, b.span) {
        (None, None) => true,
        (Some((l0, h0)), Some((l1, h1))) => {
            (l0 - l1).abs() <= TOLERANCE && (h0 - h1).abs() <= TOLERANCE
        }
        _ => false,
    }
}

/// True when `outer` holds `inner` wholly (up to 0.001 mm); of two equal circles, the first.
fn contains(outer: (usize, Drill), inner: (usize, Drill)) -> bool {
    let (i, o) = outer;
    let (j, n) = inner;
    o.shape.is_none()
        && n.shape.is_none()
        && distance(o.at, n.at) + n.radius <= o.radius + 1e-3
        && (o.radius > n.radius + TOLERANCE || i < j)
}

/// A hole, or overlapping holes of one kind, as it is cut.
enum Cut {
    Single {
        hole: Drill,
        /// Holes wholly inside it.
        also: usize,
        plated_count: usize,
        unplaced: usize,
    },
    Merged {
        members: Vec<Drill>,
        /// The union's outline, counter-clockwise.
        outline: Vec<Edge2>,
        islands: Vec<Vec<Edge2>>,
        also: usize,
        plated_count: usize,
        unplaced: usize,
    },
}

impl Cut {
    fn count(&self) -> usize {
        match self {
            Self::Single { also, .. } => also.saturating_add(1),
            Self::Merged { members, also, .. } => members.len().saturating_add(*also),
        }
    }

    fn unplaced(&self) -> usize {
        match self {
            Self::Single { unplaced, .. } | Self::Merged { unplaced, .. } => *unplaced,
        }
    }
}

/// Groups holes that overlap over finite area or a shared edge (overlapping ones are of one
/// kind) and gives each group's opening. A group too large or too tangled for one outline is
/// cut as far as it goes without overlap, and the rest is said to be left out.
fn merge_overlapping(kept: Vec<Drill>, notes: &mut Vec<Note>) -> Vec<Cut> {
    let n = kept.len();
    // Union-find over the holes that overlap; `kept` is sorted by its left edge.
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while let Some(&p) = parent.get(i) {
            if p == i {
                break;
            }
            let up = parent.get(p).copied().unwrap_or(p);
            if let Some(slot) = parent.get_mut(i) {
                *slot = up;
            }
            i = up;
        }
        i
    }
    let mut index: RTree<DrillEntry> = RTree::new();
    for (i, a) in kept.iter().enumerate() {
        for entry in index.locate_in_envelope_intersecting(&drill_box(*a)) {
            let j = entry.data;
            if let Some(b) = kept.get(j) {
                if relation(*a, *b) == Relation::Overlapping {
                    let (ra, rb) = (root(&mut parent, i), root(&mut parent, j));
                    if let Some(slot) = parent.get_mut(rb.max(ra)) {
                        *slot = rb.min(ra);
                    }
                }
            }
        }
        index.insert(GeomWithData::new(Rectangle::from_aabb(drill_box(*a)), i));
    }
    let mut groups: Vec<Vec<Drill>> = Vec::new();
    let mut slot_of: Vec<Option<usize>> = vec![None; n];
    for (i, hole) in kept.iter().enumerate() {
        let r = root(&mut parent, i);
        let index = match slot_of.get(r).copied().flatten() {
            Some(g) => g,
            None => {
                groups.push(Vec::new());
                let g = groups.len().saturating_sub(1);
                if let Some(slot) = slot_of.get_mut(r) {
                    *slot = Some(g);
                }
                g
            }
        };
        if let Some(group) = groups.get_mut(index) {
            group.push(*hole);
        }
    }
    let mut out = Vec::new();
    let (mut merged_holes, mut merged_openings, mut left_out) = (0usize, 0usize, 0usize);
    let mut mixed_plating = 0usize;
    for group in groups {
        let [only] = group.as_slice() else {
            let total = group.len();
            let plated_count = group.iter().filter(|h| h.plated).count();
            let mixes_plating = plated_count > 0 && plated_count < total;
            let unplaced = group.iter().filter(|h| h.unplaced).count();
            if total > MAX_MERGED_HOLES {
                keep_clear(group, &mut out, &mut left_out);
                continue;
            }
            // Holes wholly inside another add nothing to the outline.
            let indexed: Vec<(usize, Drill)> = group.iter().copied().enumerate().collect();
            let mut rest: Vec<Drill> = Vec::new();
            let mut also = 0usize;
            for &candidate in &indexed {
                if indexed
                    .iter()
                    .any(|&other| other.0 != candidate.0 && contains(other, candidate))
                {
                    also = also.saturating_add(1);
                } else {
                    rest.push(candidate.1);
                }
            }
            let circles: Vec<(Point, f64)> = rest.iter().map(|h| (h.at, h.radius)).collect();
            if let [hole] = rest.as_slice() {
                mixed_plating = mixed_plating.saturating_add(usize::from(mixes_plating));
                merged_holes = merged_holes.saturating_add(total);
                merged_openings = merged_openings.saturating_add(1);
                out.push(Cut::Single {
                    hole: Drill {
                        plated: plated_count > 0,
                        ..*hole
                    },
                    also,
                    plated_count,
                    unplaced,
                });
                continue;
            }
            let boundaries = if rest.iter().any(|h| h.shape.is_some()) {
                union::boundaries(&rest)
            } else {
                union_outline(&circles)
                    .map(|p| vec![p.into_iter().map(|(e, _)| e).collect()])
                    .or_else(|| union::boundaries(&rest))
            };
            let boundaries = boundaries.and_then(|mut loops| {
                let positive: Vec<_> = loops
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| signed_area2(&polygon(e)) > TOLERANCE)
                    .map(|(i, _)| i)
                    .collect();
                let [index] = positive.as_slice() else {
                    return None;
                };
                let outer = loops.remove(*index);
                Some((outer, loops))
            });
            match boundaries {
                Some((pieces, islands)) => {
                    mixed_plating = mixed_plating.saturating_add(usize::from(mixes_plating));
                    merged_holes = merged_holes.saturating_add(total);
                    merged_openings = merged_openings.saturating_add(1);
                    out.push(Cut::Merged {
                        members: rest,
                        outline: pieces,
                        islands,
                        also,
                        plated_count,
                        unplaced,
                    });
                }
                None => {
                    keep_clear(group, &mut out, &mut left_out);
                }
            }
            continue;
        };
        out.push(Cut::Single {
            hole: *only,
            also: 0,
            plated_count: usize::from(only.plated),
            unplaced: usize::from(only.unplaced),
        });
    }
    if merged_openings > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{merged_holes} overlapping drilled hole(s) were cut as {merged_openings} merged opening(s)"
            ),
        });
    }
    if mixed_plating > 0 {
        notes.push(Note { severity: Severity::Warning,
            message: format!("{mixed_plating} merged opening(s) contain plated and unplated drills; we line the entire opening's boundary once") });
    }
    if left_out > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{left_out} drilled hole(s) in groups of overlapping holes that are too large \
                 (more than {MAX_MERGED_HOLES} holes), too tangled or too thin to make one \
                 opening were not cut"
            ),
        });
    }
    out
}

/// Keeps at most one bounded set of disjoint holes; every other drill is counted as lost.
fn keep_clear(group: Vec<Drill>, out: &mut Vec<Cut>, left_out: &mut usize) {
    let mut clear: Vec<Drill> = Vec::new();
    for hole in group {
        if clear.len() < MAX_MERGED_HOLES
            && clear.iter().all(|k| relation(*k, hole) == Relation::Clear)
        {
            clear.push(hole);
        } else {
            *left_out = left_out.saturating_add(1);
        }
    }
    out.extend(clear.into_iter().map(|hole| Cut::Single {
        hole,
        also: 0,
        plated_count: usize::from(hole.plated),
        unplaced: usize::from(hole.unplaced),
    }));
}

/// One arc of a union outline, counter-clockwise on its circle.
struct UnionArc {
    circle: usize,
    start: Point,
    end: Point,
    from: f64,
    sweep: f64,
}

/// The outline of the union of overlapping circles (center, radius), counter-clockwise, as exact
/// arcs each with the index of its circle (arcs longer than a half circle are split in two).
/// `None` when it is not one simple loop: too many circles or edges, a circle crossing another
/// at a hair, three circles through one point, or material left standing inside the union.
fn union_outline(circles: &[(Point, f64)]) -> Option<Vec<(Edge2, usize)>> {
    if circles.len() < 2 || circles.len() > MAX_MERGED_HOLES {
        return None;
    }
    // Where each circle is crossed by the others: (angle, point), the same point for both.
    let mut crossings: Vec<Vec<(f64, Point)>> = vec![Vec::new(); circles.len()];
    for (i, &(ci, ri)) in circles.iter().enumerate() {
        for (j, &(cj, rj)) in circles.iter().enumerate().skip(i.saturating_add(1)) {
            let d = distance(ci, cj);
            if !(d > (ri - rj).abs() && d < ri + rj) {
                continue;
            }
            let along = (ri * ri - rj * rj + d * d) / (2.0 * d);
            let h2 = ri * ri - along * along;
            if h2 <= 0.0 {
                return None;
            }
            let h = h2.sqrt();
            // Two crossings closer than a short arc leave a neck no lining can follow.
            if 2.0 * h < MIN_UNION_ARC {
                return None;
            }
            let (ux, uy) = ((cj.x - ci.x) / d, (cj.y - ci.y) / d);
            let (mx, my) = (ci.x + along * ux, ci.y + along * uy);
            for p in [
                Point {
                    x: mx - h * uy,
                    y: my + h * ux,
                },
                Point {
                    x: mx + h * uy,
                    y: my - h * ux,
                },
            ] {
                // A third circle at the same crossing makes an ambiguous junction.
                if crossings
                    .get(i)?
                    .iter()
                    .chain(crossings.get(j)?.iter())
                    .any(|(_, old)| distance(*old, p) < 1e-7)
                {
                    return None;
                }
                let on_i = (p.y - ci.y).atan2(p.x - ci.x);
                let on_j = (p.y - cj.y).atan2(p.x - cj.x);
                crossings.get_mut(i)?.push((on_i, p));
                crossings.get_mut(j)?.push((on_j, p));
            }
        }
    }
    // The pieces of each circle between its crossings that no other circle covers.
    let mut arcs: Vec<UnionArc> = Vec::new();
    for (i, &(c, r)) in circles.iter().enumerate() {
        let list = crossings.get_mut(i)?;
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        if list.len() < 2 {
            return None;
        }
        for (k, &(from, start)) in list.iter().enumerate() {
            let (next, end) = *list.get((k + 1) % list.len())?;
            let sweep = (next - from).rem_euclid(2.0 * PI);
            if sweep < 1e-9 {
                continue;
            }
            let mid = on_circle(c, r, from + sweep / 2.0);
            let covered = circles
                .iter()
                .enumerate()
                .any(|(j, &(cj, rj))| j != i && distance(mid, cj) < rj);
            if covered {
                continue;
            }
            if r * sweep < MIN_UNION_ARC {
                return None;
            }
            arcs.push(UnionArc {
                circle: i,
                start,
                end,
                from,
                sweep,
            });
            if arcs.len() > MAX_UNION_EDGES / 2 {
                return None;
            }
        }
    }
    // Chain them head to tail: exactly one arc starts where another ends.
    let mut order = vec![0usize];
    let mut used = vec![false; arcs.len()];
    *used.first_mut()? = true;
    loop {
        let current = *order.last()?;
        let here = arcs.get(current)?;
        let mut next = arcs
            .iter()
            .enumerate()
            .filter(|(j, a)| *j != current && distance(a.start, here.end) < 1e-7);
        let (j, _) = next.next()?;
        if next.next().is_some() {
            return None;
        }
        if j == 0 {
            break;
        }
        if *used.get(j)? {
            return None;
        }
        *used.get_mut(j)? = true;
        order.push(j);
    }
    if order.len() != arcs.len() {
        return None;
    }
    let mut edges = Vec::new();
    for &index in &order {
        let arc = arcs.get(index)?;
        let &(center, radius) = circles.get(arc.circle)?;
        let kind = Kind2::Arc {
            center,
            radius,
            ccw: true,
        };
        if arc.sweep > PI {
            let mid = on_circle(center, radius, arc.from + arc.sweep / 2.0);
            for (start, end) in [(arc.start, mid), (mid, arc.end)] {
                edges.push((Edge2 { start, end, kind }, arc.circle));
            }
        } else {
            edges.push((
                Edge2 {
                    start: arc.start,
                    end: arc.end,
                    kind,
                },
                arc.circle,
            ));
        }
    }
    if edges.len() > MAX_UNION_EDGES {
        return None;
    }
    let plain: Vec<Edge2> = edges.iter().map(|(e, _)| *e).collect();
    (signed_area2(&polygon(&plain)) > 0.0).then_some(edges)
}

/// The inner wall of a lining `wall` mm thick along a union outline: each arc moves in to the
/// radius `wall` less on its own circle, and where two circles meet (the wall bends in towards
/// the opening) the offset turns round the crossing in an arc of radius `wall`. Counter-clockwise
/// like `outline`. `None` when a circle is too small to line, or an arc too short for the bends.
fn inset_outline(
    outline: &[(Edge2, usize)],
    circles: &[(Point, f64)],
    wall: f64,
) -> Option<Vec<Edge2>> {
    let shrunk = |point: Point, circle: usize| -> Option<Point> {
        let &(center, radius) = circles.get(circle)?;
        let inner = radius - wall;
        (inner > TOLERANCE).then_some(())?;
        Some(Point {
            x: center.x + inner * ((point.x - center.x) / radius),
            y: center.y + inner * ((point.y - center.y) / radius),
        })
    };
    let mut out = Vec::new();
    for (k, &(edge, circle)) in outline.iter().enumerate() {
        let &(center, radius) = circles.get(circle)?;
        let start = shrunk(edge.start, circle)?;
        let end = shrunk(edge.end, circle)?;
        // Long union arcs have already been split in half for STEP side faces.
        // Each half needs only half of the full arc's bend allowance.
        if radius * sweep(&edge) < 2.0 * wall {
            return None;
        }
        out.push(Edge2 {
            start,
            end,
            kind: Kind2::Arc {
                center,
                radius: radius - wall,
                ccw: true,
            },
        });
        let &(following, next_circle) = outline.get((k + 1) % outline.len())?;
        if next_circle != circle {
            // The bend turns the other way round the crossing, clockwise.
            out.push(Edge2 {
                start: end,
                end: shrunk(following.start, next_circle)?,
                kind: Kind2::Arc {
                    center: edge.end,
                    radius: wall,
                    ccw: false,
                },
            });
        }
    }
    Some(out)
}

/// True when a hole stays clear of one cutout (outside it and not touching its edge).
fn clear_of_opening(hole: Drill, poly: &(Vec<Point>, (Point, Point)), edges: &[Edge2]) -> bool {
    let (points, (lo, hi)) = poly;
    let far = hole.at.x + hole.radius < lo.x - TOLERANCE
        || hole.at.x - hole.radius > hi.x + TOLERANCE
        || hole.at.y + hole.radius < lo.y - TOLERANCE
        || hole.at.y - hole.radius > hi.y + TOLERANCE;
    let clear_round = !inside(points, hole.at)
        && edges
            .iter()
            .all(|e| distance_to_edge(e, hole.at) > hole.radius + TOLERANCE);
    far || clear_round || (hole.shape.is_some() && shape_clear(hole, edges, points, false))
}

/// The board's closed outer contour and the openings that can be cut cleanly.
struct Profile {
    outer: Vec<Edge2>,
    openings: Vec<Vec<Edge2>>,
    /// Blind holes, open on one face of the board.
    pockets: Vec<Pocket>,
    holes: Vec<CutHole>,
    merged: Vec<MergedHole>,
    edge_holes: Vec<EdgeHole>,
    islands: Vec<Vec<Edge2>>,
}

/// A blind hole: a round pocket open on the top or bottom face. `edges` run clockwise.
struct Pocket {
    edges: Vec<Edge2>,
    islands: Vec<Vec<Edge2>>,
    /// Its lowest and highest height.
    z: (f64, f64),
    /// Open on the top face (otherwise the bottom face).
    from_top: bool,
}

// Bound exact comparisons independently of the merged-opening complexity limit.
// Even 5,000 mutually intersecting boxes cannot reach this per-hole limit.
const MAX_HOLE_NEIGHBORS: usize = 8192;

/// A drill's box in the spatial index, with its place in the kept list. The index stores
/// rectangles: an `AABB` is only the envelope it is searched by.
type DrillEntry = GeomWithData<Rectangle<[f64; 2]>, usize>;

fn drill_box(hole: Drill) -> AABB<[f64; 2]> {
    let radius = hole.radius + TOLERANCE;
    AABB::from_corners(
        [hole.at.x - radius, hole.at.y - radius],
        [hole.at.x + radius, hole.at.y + radius],
    )
}

fn profile(board: &Board, thickness: f64, notes: &mut Vec<Note>) -> Result<Profile, StepError> {
    // The spatial query bounds this slice to intersecting drill boxes.
    profile_with_filter(board, thickness, notes, |hole, neighbors| {
        let mut touching = false;
        let mut mixed = false;
        for &other in neighbors {
            match relation(other, hole) {
                Relation::Clear => {}
                Relation::Touching => touching = true,
                Relation::Overlapping => mixed |= !same_kind(other, hole),
            }
        }
        (touching, mixed)
    })
}

fn profile_with_filter(
    board: &Board,
    thickness: f64,
    notes: &mut Vec<Note>,
    mut meets_kept: impl FnMut(Drill, &[Drill]) -> (bool, bool),
) -> Result<Profile, StepError> {
    if board.outline.cutouts.len() > MAX_OPENINGS {
        return Err(StepError::TooLarge(format!(
            "more than {MAX_OPENINGS} profile openings"
        )));
    }
    if board.outline.outer.segments.is_empty() {
        return Err(StepError::Outline("the board has no outline".into()));
    }
    let mut outer = contour_edges(&board.outline.outer).map_err(StepError::Outline)?;
    let mut outer_poly = polygon(&outer);
    if signed_area2(&outer_poly).abs() < TOLERANCE {
        return Err(StepError::Outline("the outline encloses no area".into()));
    }
    if signed_area2(&outer_poly) < 0.0 {
        reverse(&mut outer);
    }

    // Cutouts first, as the file gives them.
    let mut openings: Vec<Vec<Edge2>> = Vec::new();
    let mut opening_polys: Vec<(Vec<Point>, (Point, Point))> = Vec::new();
    let mut outside: Vec<usize> = Vec::new();
    for (index, cutout) in board.outline.cutouts.iter().enumerate() {
        let mut edges = match contour_edges(cutout) {
            Ok(edges) => edges,
            Err(why) => {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!("cutout {} was not cut: {why}", index.saturating_add(1)),
                });
                continue;
            }
        };
        let poly = polygon(&edges);
        let inside_outer = notch::internal(&outer, &edges);
        if !inside_outer {
            if let Some(notched) = notch::subtract(&outer, &edges) {
                if notched == outer {
                    outside.push(index.saturating_add(1));
                } else {
                    notes.push(Note {
                        severity: Severity::Info,
                        message: format!(
                            "cutout {} was subtracted from the board edge as an exact notch",
                            index.saturating_add(1)
                        ),
                    });
                }
                outer = notched;
                outer_poly = polygon(&outer);
                continue;
            }
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "cutout {} touches or crosses the board edge and was not cut",
                    index.saturating_add(1)
                ),
            });
            continue;
        }
        if signed_area2(&poly) > 0.0 {
            reverse(&mut edges);
        }
        let b = bounds(&poly);
        opening_polys.push((poly, b));
        openings.push(edges);
    }
    match outside.as_slice() {
        [] => {}
        [index] => notes.push(Note {
            severity: Severity::Dropped,
            message: format!("cutout {index} lies outside the board and was not cut"),
        }),
        several => notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{} cutouts lie outside the board and were not cut",
                several.len()
            ),
        }),
    }

    // Then drilled holes, skipping any that would touch the edge or a cutout. Holes that overlap
    // are cut as one opening. Point contacts retain separate exact loops; overlaps of
    // different kinds are reported as dropped.
    let mut holes = drills(board, thickness, notes)?;
    holes.sort_by(|a, b| (a.at.x - a.radius).total_cmp(&(b.at.x - b.radius)));
    let mut index: RTree<DrillEntry> = RTree::new();
    let mut kept: Vec<Drill> = Vec::new();
    let (mut in_cutout, mut touching, mut mixed) = (0usize, 0usize, 0usize);
    // Holes beside the board, and the box around them.
    let mut beside: Option<(usize, Point, Point)> = None;
    let mut crowded = 0usize;
    let mut edge_holes = Vec::new();
    for mut hole in holes {
        let mut candidates: Vec<usize> = index
            .locate_in_envelope_intersecting(&drill_box(hole))
            .take(MAX_HOLE_NEIGHBORS.saturating_add(1))
            .map(|entry: &DrillEntry| entry.data)
            .collect();
        candidates.sort_unstable();
        let neighbors: Vec<Drill> = candidates
            .iter()
            .filter_map(|&i| kept.get(i).copied())
            .collect();
        let clear_of_edge = (inside(&outer_poly, hole.at)
            && outer
                .iter()
                .all(|o| distance_to_edge(o, hole.at) > hole.radius + TOLERANCE))
            || (hole.shape.is_some() && shape_clear(hole, &outer, &outer_poly, true));
        if !clear_of_edge {
            let far = !inside(&outer_poly, hole.at)
                && outer
                    .iter()
                    .all(|o| distance_to_edge(o, hole.at) > hole.radius + TOLERANCE);
            if far {
                let (count, low, high) = beside.unwrap_or((0, hole.at, hole.at));
                beside = Some((
                    count.saturating_add(1),
                    Point {
                        x: low.x.min(hole.at.x),
                        y: low.y.min(hole.at.y),
                    },
                    Point {
                        x: high.x.max(hole.at.x),
                        y: high.y.max(hole.at.y),
                    },
                ));
                continue;
            }
            let clear = opening_polys
                .iter()
                .zip(&openings)
                .all(|(poly, edges)| clear_of_opening(hole, poly, edges))
                && neighbors.len() <= MAX_HOLE_NEIGHBORS
                && neighbors
                    .iter()
                    .all(|h| relation(*h, hole) == Relation::Clear);
            if clear && hole.shape.is_none() && hole.span.is_none() && !hole.unplaced {
                if let Some(notched) = notch::subtract(&outer, &hole_edges(hole)).filter(|edges| {
                    edges.iter().any(|e| {
                        matches!(e.kind, Kind2::Arc { center, radius, ccw: false }
                            if center == hole.at && radius == hole.radius)
                    })
                }) {
                    edge_holes.push(EdgeHole {
                        at: hole.at,
                        radius: hole.radius,
                        plated: hole.plated,
                        clip: union::contour(&outer),
                    });
                    outer = notched;
                    outer_poly = polygon(&outer);
                    continue;
                }
            }
            let reason = if hole.shape.is_some() {
                "square and slotted edge drills are not supported"
            } else if hole.span.is_some() || hole.unplaced {
                "partial-depth or unplaced-span edge drills are not supported"
            } else if !clear {
                "the edge drill interacts with a cutout or another drill, or exceeds the neighboring-hole limit"
            } else {
                "the round edge drill does not form an isolated two-crossing notch (tangent and curved-wall cases are not supported)"
            };
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "the drilled hole at ({}, {}) was not cut: {reason}",
                    hole.at.x, hole.at.y
                ),
            });
            continue;
        }
        let clear_of_cutouts = opening_polys
            .iter()
            .zip(&openings)
            .all(|(poly, edges)| clear_of_opening(hole, poly, edges));
        if !clear_of_cutouts {
            in_cutout = in_cutout.saturating_add(1);
            continue;
        }
        if neighbors.len() > MAX_HOLE_NEIGHBORS {
            crowded = crowded.saturating_add(1);
            continue;
        }
        let (meets_edge_on, meets_other_kind) = meets_kept(hole, &neighbors);
        if meets_edge_on {
            touching = touching.saturating_add(1);
            // Leave a finite web instead of a singular cap with intersecting inner loops.
            // Shrink only the later drill, preserving its center and rotation. Bound the
            // correction for very small holes, and retain the corrected dimensions for plating.
            let width = hole.shape.map_or(2.0 * hole.radius, |h| h.width());
            let inset = 0.0001_f64.min(width / 4.0);
            hole.shape = hole.shape.map(|shape| match shape {
                Hole::Square { side, rotation_deg } => Hole::Square {
                    side: side - 2.0 * inset,
                    rotation_deg,
                },
                Hole::Slot {
                    width,
                    length,
                    rotation_deg,
                } => Hole::Slot {
                    width: width - 2.0 * inset,
                    length: length - 2.0 * inset,
                    rotation_deg,
                },
                Hole::Round { diameter } => Hole::Round {
                    diameter: diameter - 2.0 * inset,
                },
            });
            hole.radius = hole
                .shape
                .map_or(hole.radius - inset, |h| h.bounding_diameter() / 2.0);
        }
        if meets_other_kind {
            mixed = mixed.saturating_add(1);
            continue;
        }
        index.insert(GeomWithData::new(
            Rectangle::from_aabb(drill_box(hole)),
            kept.len(),
        ));
        kept.push(hole);
    }
    if let Some((count, low, high)) = beside {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{count} drilled hole(s) lie wholly outside the board, between ({}, {}) and \
                 ({}, {}), and were not cut",
                low.x, low.y, high.x, high.y
            ),
        });
    }
    for (count, why) in [
        (
            crowded,
            "exceed the bounded neighboring-hole comparison limit",
        ),
        (in_cutout, "touch or fall inside a cutout"),
        (mixed, "overlap a hole with a different layer span"),
    ] {
        if count > 0 {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!("{count} drilled hole(s) {why} and were not cut"),
            });
        }
    }
    if touching > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!("{touching} drilled hole(s) meet another at a point; we inset the later hole wall by up to 0.0001 mm to keep separate manifold boundaries"),
        });
    }
    let cuts = merge_overlapping(kept, notes);
    let unplaced = cuts
        .iter()
        .map(Cut::unplaced)
        .fold(0usize, usize::saturating_add);
    if unplaced > 0 {
        notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "{unplaced} blind or buried via(s) have layers the board cannot place in its \
                 stack; they are drilled through the whole board"
            ),
        });
    }
    let mut cut = Vec::new();
    let mut merged = Vec::new();
    let mut material_islands = Vec::new();
    let mut pockets = Vec::new();
    let mut buried = 0usize;
    for item in cuts {
        let count = item.count();
        let (mut edges, kind, islands) = match item {
            Cut::Single {
                hole,
                also,
                plated_count,
                ..
            } => {
                cut.push(CutHole {
                    at: hole.at,
                    radius: hole.radius,
                    plated: hole.plated,
                    plated_count,
                    span: hole.span,
                    also,
                    shape: hole.shape,
                });
                (hole_edges(hole), hole, vec![])
            }
            Cut::Merged {
                members,
                outline,
                islands,
                also,
                plated_count,
                ..
            } => {
                let Some(first) = members.first().copied() else {
                    continue;
                };
                let circles: Vec<_> = members.iter().map(|h| (h.at, h.radius)).collect();
                let exact = members.iter().any(|h| h.shape.is_some())
                    || !islands.is_empty()
                    || union_outline(&circles).is_none();
                merged.push(MergedHole {
                    outline: exact.then(|| union::contour(&outline)),
                    islands: islands.iter().map(|e| union::contour(e)).collect(),
                    circles,
                    plated: plated_count > 0,
                    plated_count,
                    span: first.span,
                    also,
                });
                (outline, first, islands)
            }
        };
        match kind.span {
            None => {
                material_islands.extend(islands);
                reverse(&mut edges);
                openings.push(edges);
            }
            Some((low, high)) if high >= thickness - TOLERANCE => {
                reverse(&mut edges);
                pockets.push(Pocket {
                    edges,
                    islands,
                    z: (low, thickness),
                    from_top: true,
                });
            }
            Some((low, high)) if low <= TOLERANCE => {
                reverse(&mut edges);
                pockets.push(Pocket {
                    edges,
                    islands,
                    z: (0.0, high),
                    from_top: false,
                });
            }
            // A buried hole is invisible from outside: the body stays solid there. Its plating
            // (a separate part) still follows the span.
            Some(_) => buried = buried.saturating_add(count),
        }
    }
    if buried > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{buried} buried via(s) not drilled into the board body; they lie fully inside it"
            ),
        });
    }
    Ok(Profile {
        outer,
        openings,
        pockets,
        holes: cut,
        edge_holes,
        merged,
        islands: material_islands,
    })
}

// ---------------------------------------------------------------------------------------------
// STEP text
// ---------------------------------------------------------------------------------------------

/// A STEP real: always with a decimal point, never "-0.".
fn real(v: f64) -> String {
    let v = if v.abs() < 1e-12 { 0.0 } else { v };
    let mut s = format!("{v:.9}");
    while s.ends_with('0') {
        s.pop();
    }
    s
}

fn check_text(value: &str) -> Result<(), StepError> {
    if value.len() > MAX_STEP_TEXT_BYTES {
        return Err(StepError::TooLarge(format!(
            "STEP text exceeds {MAX_STEP_TEXT_BYTES} bytes"
        )));
    }
    Ok(())
}

/// A STEP string: printable ASCII, doubled quotes and backslashes, and Unicode escapes.
fn text(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => {
                // Part 21 extended strings carry Unicode scalar values as hexadecimal.
                if u32::from(c) <= 0xFFFF {
                    let _ = write!(out, "\\X2\\{:04X}\\X0\\", u32::from(c));
                } else {
                    let _ = write!(out, "\\X4\\{:08X}\\X0\\", u32::from(c));
                }
            }
        }
    }
    out.push('\'');
    out
}

/// Collects numbered entities.
#[derive(Default)]
struct Writer {
    lines: Vec<String>,
    /// The sketch axes are turned into the model's by a cyclic permutation (a proper
    /// rotation): 0 none, 1 gives (z, x, y) from (x, y, z), 2 gives (y, z, x).
    turn: u8,
    /// The color of every solid of the file; `None` writes no style.
    color: Option<[u8; 3]>,
}

impl Writer {
    fn add(&mut self, entity: String) -> usize {
        self.lines.push(entity);
        self.lines.len()
    }

    /// A vector of the sketch frame, in the model's.
    fn turned(&self, [a, b, c]: [f64; 3]) -> [f64; 3] {
        match self.turn {
            0 => [a, b, c],
            1 => [c, a, b],
            _ => [b, c, a],
        }
    }

    fn point(&mut self, x: f64, y: f64, z: f64) -> usize {
        let [x, y, z] = self.turned([x, y, z]);
        self.add(format!(
            "CARTESIAN_POINT('',({},{},{}))",
            real(x),
            real(y),
            real(z)
        ))
    }

    fn direction(&mut self, x: f64, y: f64, z: f64) -> usize {
        let [x, y, z] = self.turned([x, y, z]);
        self.add(format!(
            "DIRECTION('',({},{},{}))",
            real(x),
            real(y),
            real(z)
        ))
    }

    fn placement(&mut self, origin: [f64; 3], axis: [f64; 3], reference: [f64; 3]) -> usize {
        let [x, y, z] = origin;
        let p = self.point(x, y, z);
        let [ax, ay, az] = axis;
        let a = self.direction(ax, ay, az);
        let [rx, ry, rz] = reference;
        let r = self.direction(rx, ry, rz);
        self.add(format!("AXIS2_PLACEMENT_3D('',#{p},#{a},#{r})"))
    }

    fn line(&mut self, from: [f64; 3], to: [f64; 3]) -> usize {
        let [x0, y0, z0] = from;
        let [x1, y1, z1] = to;
        let (dx, dy, dz) = (x1 - x0, y1 - y0, z1 - z0);
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        let p = self.point(x0, y0, z0);
        let d = self.direction(dx / len, dy / len, dz / len);
        let v = self.add(format!("VECTOR('',#{d},{})", real(len)));
        self.add(format!("LINE('',#{p},#{v})"))
    }

    fn circle(&mut self, center: Point, z: f64, radius: f64) -> usize {
        let a = self.placement([center.x, center.y, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        self.add(format!("CIRCLE('',#{a},{})", real(radius)))
    }
}

/// An edge in the solid, used once in each direction by the faces around it.
#[derive(Clone, Copy)]
struct Edge3 {
    id: usize,
}

/// One contour's edges at the bottom and the top, and the vertical edges at its corners.
struct Ring {
    edges: Vec<Edge2>,
    bottom: Vec<Edge3>,
    top: Vec<Edge3>,
    up: Vec<Edge3>,
}

fn oriented(w: &mut Writer, edge: Edge3, forward: bool) -> usize {
    let sense = if forward { ".T." } else { ".F." };
    w.add(format!("ORIENTED_EDGE('',*,*,#{},{sense})", edge.id))
}

fn edge_loop(w: &mut Writer, edges: &[(Edge3, bool)]) -> usize {
    let ids: Vec<String> = edges
        .iter()
        .map(|(e, forward)| format!("#{}", oriented(w, *e, *forward)))
        .collect();
    w.add(format!("EDGE_LOOP('',({}))", ids.join(",")))
}

fn ring(w: &mut Writer, edges: Vec<Edge2>, (z0, z1): (f64, f64), stats: &mut Stats) -> Ring {
    let mut vb = Vec::new();
    let mut vt = Vec::new();
    for e in &edges {
        let pb = w.point(e.start.x, e.start.y, z0);
        vb.push(w.add(format!("VERTEX_POINT('',#{pb})")));
        let pt = w.point(e.start.x, e.start.y, z1);
        vt.push(w.add(format!("VERTEX_POINT('',#{pt})")));
    }
    stats.vertices = stats.vertices.saturating_add(vb.len().saturating_mul(2));
    let count = edges.len();
    let mut bottom = Vec::new();
    let mut top = Vec::new();
    let mut up = Vec::new();
    for (i, e) in edges.iter().enumerate() {
        let next = (i + 1) % count;
        let (Some(&b0), Some(&b1), Some(&t0), Some(&t1)) =
            (vb.get(i), vb.get(next), vt.get(i), vt.get(next))
        else {
            continue;
        };
        for (z, v0, v1, list) in [(z0, b0, b1, &mut bottom), (z1, t0, t1, &mut top)] {
            let (curve, sense) = match e.kind {
                Kind2::Line => (
                    w.line([e.start.x, e.start.y, z], [e.end.x, e.end.y, z]),
                    ".T.",
                ),
                Kind2::Arc {
                    center,
                    radius,
                    ccw,
                } => (w.circle(center, z, radius), if ccw { ".T." } else { ".F." }),
            };
            let id = w.add(format!("EDGE_CURVE('',#{v0},#{v1},#{curve},{sense})"));
            list.push(Edge3 { id });
        }
        let vertical = w.line([e.start.x, e.start.y, z0], [e.start.x, e.start.y, z1]);
        let id = w.add(format!("EDGE_CURVE('',#{b0},#{t0},#{vertical},.T.)"));
        up.push(Edge3 { id });
    }
    stats.edges = stats.edges.saturating_add(count.saturating_mul(3));
    Ring {
        edges,
        bottom,
        top,
        up,
    }
}

/// The side faces of one ring. Material is on the left of every edge (outer counter-clockwise,
/// openings clockwise), so each face's outward normal is to the right.
fn side_faces(w: &mut Writer, ring: &Ring, z0: f64, faces: &mut Vec<usize>) {
    let count = ring.edges.len();
    for (i, e) in ring.edges.iter().enumerate() {
        let next = (i + 1) % count;
        let (Some(&b), Some(&t), Some(&u0), Some(&u1)) = (
            ring.bottom.get(i),
            ring.top.get(i),
            ring.up.get(i),
            ring.up.get(next),
        ) else {
            continue;
        };
        let lp = edge_loop(w, &[(b, true), (u1, true), (t, false), (u0, false)]);
        let bound = w.add(format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        let (surface, sense) = match e.kind {
            Kind2::Line => {
                let (dx, dy) = (e.end.x - e.start.x, e.end.y - e.start.y);
                let len = dx.hypot(dy);
                let (tx, ty) = (dx / len, dy / len);
                let a = w.placement([e.start.x, e.start.y, z0], [ty, -tx, 0.0], [tx, ty, 0.0]);
                (w.add(format!("PLANE('',#{a})")), ".T.")
            }
            Kind2::Arc {
                center,
                radius,
                ccw,
            } => {
                let a = w.placement([center.x, center.y, z0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
                let s = w.add(format!("CYLINDRICAL_SURFACE('',#{a},{})", real(radius)));
                (s, if ccw { ".T." } else { ".F." })
            }
        };
        faces.push(w.add(format!("ADVANCED_FACE('',(#{bound}),#{surface},{sense})")));
    }
}

/// Adds one body to `w`: `outer` (counter-clockwise) with `openings` (clockwise) cut through
/// it, extruded from `z0` up to `z1`. Returns the id of its `MANIFOLD_SOLID_BREP`.
fn body(
    w: &mut Writer,
    outer: Vec<Edge2>,
    openings: Vec<Vec<Edge2>>,
    pockets: Vec<Pocket>,
    (z0, z1): (f64, f64),
    name: &str,
    stats: &mut Stats,
) -> usize {
    let mut rings = vec![ring(w, outer, (z0, z1), stats)];
    for opening in openings {
        rings.push(ring(w, opening, (z0, z1), stats));
    }
    let mut faces = Vec::new();
    for r in &rings {
        side_faces(w, r, z0, &mut faces);
    }
    // Top face, normal +Z: every ring's top edges forward.
    let mut top_bounds = Vec::new();
    // Bottom face, normal -Z: every ring's bottom edges backwards.
    let mut bottom_bounds = Vec::new();
    for (k, r) in rings.iter().enumerate() {
        let kind = if k == 0 {
            "FACE_OUTER_BOUND"
        } else {
            "FACE_BOUND"
        };
        let forward: Vec<(Edge3, bool)> = r.top.iter().map(|e| (*e, true)).collect();
        let lt = edge_loop(w, &forward);
        top_bounds.push(w.add(format!("{kind}('',#{lt},.T.)")));
        let backward: Vec<(Edge3, bool)> = r.bottom.iter().rev().map(|e| (*e, false)).collect();
        let lb = edge_loop(w, &backward);
        bottom_bounds.push(w.add(format!("{kind}('',#{lb},.T.)")));
    }
    let ids = |v: &[usize]| {
        v.iter()
            .map(|i| format!("#{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    // Blind holes: the pocket's walls, its end inside the board, and its rim in the board's face.
    for pocket in pockets {
        let (p0, p1) = pocket.z;
        let r = ring(w, pocket.edges, (p0, p1), stats);
        side_faces(w, &r, p0, &mut faces);
        let forward: Vec<(Edge3, bool)> = r.top.iter().map(|e| (*e, true)).collect();
        let backward: Vec<(Edge3, bool)> = r.bottom.iter().rev().map(|e| (*e, false)).collect();
        // The ring runs clockwise. Open at the top: the floor faces up, so its loop is the
        // bottom edges backwards, and the rim is the top edges forwards (an inner loop of the top
        // face). Open at the bottom: the ceiling faces down (the top edges forwards), and the rim
        // is the bottom edges backwards.
        let (end_z, normal, end_loop, rim_loop) = if pocket.from_top {
            (p0, 1.0, &backward, &forward)
        } else {
            (p1, -1.0, &forward, &backward)
        };
        let end = edge_loop(w, end_loop);
        let bound = w.add(format!("FACE_OUTER_BOUND('',#{end},.T.)"));
        let plane = w.placement([0.0, 0.0, end_z], [0.0, 0.0, normal], [1.0, 0.0, 0.0]);
        let surface = w.add(format!("PLANE('',#{plane})"));
        let mut end_bounds = vec![bound];
        for mut island in pocket.islands {
            // Material is on the left of an island wall, opposite the pocket wall.
            reverse(&mut island);
            let island = ring(w, island, (p0, p1), stats);
            side_faces(w, &island, p0, &mut faces);
            let upper: Vec<_> = island.top.iter().map(|e| (*e, true)).collect();
            let lower: Vec<_> = island.bottom.iter().rev().map(|e| (*e, false)).collect();
            let (floor, cap, cap_z, cap_normal) = if pocket.from_top {
                (&lower, &upper, p1, 1.0)
            } else {
                (&upper, &lower, p0, -1.0)
            };
            let floor = edge_loop(w, floor);
            end_bounds.push(w.add(format!("FACE_BOUND('',#{floor},.T.)")));
            let cap = edge_loop(w, cap);
            let cap = w.add(format!("FACE_OUTER_BOUND('',#{cap},.T.)"));
            let frame = w.placement([0.0, 0.0, cap_z], [0.0, 0.0, cap_normal], [1.0, 0.0, 0.0]);
            let cap_surface = w.add(format!("PLANE('',#{frame})"));
            faces.push(w.add(format!("ADVANCED_FACE('',(#{cap}),#{cap_surface},.T.)")));
        }
        faces.push(w.add(format!(
            "ADVANCED_FACE('',({}),#{surface},.T.)",
            ids(&end_bounds)
        )));
        let rim = edge_loop(w, rim_loop);
        let rim_bound = w.add(format!("FACE_BOUND('',#{rim},.T.)"));
        if pocket.from_top {
            top_bounds.push(rim_bound);
            stats.openings = stats.openings.saturating_add(1);
        } else {
            bottom_bounds.push(rim_bound);
        }
    }
    let top_plane = w.placement([0.0, 0.0, z1], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let top_surface = w.add(format!("PLANE('',#{top_plane})"));
    faces.push(w.add(format!(
        "ADVANCED_FACE('',({}),#{top_surface},.T.)",
        ids(&top_bounds)
    )));
    let bottom_plane = w.placement([0.0, 0.0, z0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
    let bottom_surface = w.add(format!("PLANE('',#{bottom_plane})"));
    faces.push(w.add(format!(
        "ADVANCED_FACE('',({}),#{bottom_surface},.T.)",
        ids(&bottom_bounds)
    )));
    stats.faces = stats.faces.saturating_add(faces.len());

    let shell = w.add(format!("CLOSED_SHELL('',({}))", ids(&faces)));
    w.add(format!("MANIFOLD_SOLID_BREP({},#{shell})", text(name)))
}

/// The ids as a STEP list: `#1,#2`.
fn id_list(ids: &[usize]) -> String {
    ids.iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Wraps the bodies `breps` already added to `w` into a whole STEP file.
fn finish(mut w: Writer, breps: &[usize], name: &str, description: &str) -> String {
    let origin = w.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let length = w.add("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )".into());
    let angle = w.add("( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )".into());
    let solid_angle = w.add("( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )".into());
    let uncertainty = w.add(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-06),#{length},\
         'distance_accuracy_value','confusion accuracy')"
    ));
    let context = w.add(format!(
        "( GEOMETRIC_REPRESENTATION_CONTEXT(3) \
         GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{uncertainty})) \
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid_angle})) \
         REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY') )"
    ));
    let shape = w.add(format!(
        "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#{origin},{}),#{context})",
        id_list(breps)
    ));
    if let Some(color) = w.color {
        style(&mut w, breps, context, color);
    }
    let app = w.add("APPLICATION_CONTEXT('automotive design')".into());
    w.add(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"
    ));
    let product_context = w.add(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let product = w.add(format!(
        "PRODUCT({0},{0},'',(#{product_context}))",
        text(name)
    ));
    w.add(format!(
        "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"
    ));
    let formation = w.add(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
    let definition_context = w.add(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let definition = w.add(format!(
        "PRODUCT_DEFINITION('design','',#{formation},#{definition_context})"
    ));
    let definition_shape = w.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
    w.add(format!(
        "SHAPE_DEFINITION_REPRESENTATION(#{definition_shape},#{shape})"
    ));

    let mut out = String::new();
    out.push_str("ISO-10303-21;\nHEADER;\n");
    let _ = writeln!(out, "FILE_DESCRIPTION(({}),'2;1');", text(description));
    // A fixed time stamp: the same board always gives the same file.
    let _ = writeln!(
        out,
        "FILE_NAME({},'2000-01-01T00:00:00',(''),(''),'dutchman-electronics','dutchman-electronics','');",
        text(name)
    );
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n");
    for (i, line) in w.lines.iter().enumerate() {
        let _ = writeln!(out, "#{}={line};", i.saturating_add(1));
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}

/// Gives each solid its color, as ISO 10303-214 styles an item.
fn style(w: &mut Writer, breps: &[usize], context: usize, color: [u8; 3]) {
    let [r, g, b] = color.map(|c| real(f64::from(c) / 255.0));
    let color = w.add(format!("COLOUR_RGB('',{r},{g},{b})"));
    let fill_color = w.add(format!("FILL_AREA_STYLE_COLOUR('',#{color})"));
    let fill = w.add(format!("FILL_AREA_STYLE('',(#{fill_color}))"));
    let area = w.add(format!("SURFACE_STYLE_FILL_AREA(#{fill})"));
    let side = w.add(format!("SURFACE_SIDE_STYLE('',(#{area}))"));
    let usage = w.add(format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
    let assignment = w.add(format!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"));
    let styled: Vec<usize> = breps
        .iter()
        .map(|brep| w.add(format!("STYLED_ITEM('color',(#{assignment}),#{brep})")))
        .collect();
    w.add(format!(
        "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),#{context})",
        id_list(&styled)
    ));
}

/// Writes one solid as a whole STEP file: `outer` with `openings` cut through it, from `z0` to
/// `z1`.
fn solid(
    outer: Vec<Edge2>,
    openings: Vec<Vec<Edge2>>,
    pockets: Vec<Pocket>,
    z: (f64, f64),
    name: &str,
    description: &str,
    stats: &mut Stats,
) -> String {
    let mut w = Writer::default();
    let brep = body(&mut w, outer, openings, pockets, z, name, stats);
    finish(w, &[brep], name, description)
}

/// Writes the board substrate as a STEP file. `name` becomes the product name.
pub fn write(board: &Board, name: &str) -> Result<BoardStep, StepError> {
    write_within(board, name, MAX_BOARD_ITEMS)
}

fn write_within(board: &Board, name: &str, item_limit: usize) -> Result<BoardStep, StepError> {
    check_text(name)?;
    if board.copper.len().saturating_add(board.layers.len()) > item_limit {
        return Err(StepError::TooLarge(format!(
            "more than {item_limit} input board items"
        )));
    }
    let mut notes = Vec::new();
    let thickness = match board.stack.as_ref().map(|s| s.body_top).or(board.thickness) {
        Some(t) if t.is_finite() && t > TOLERANCE && t <= MAX_COORDINATE => t,
        Some(_) => {
            return Err(StepError::Outline(
                "the board thickness is not usable".into(),
            ))
        }
        None => {
            notes.push(Note {
                severity: Severity::Warning,
                message: format!(
                    "the board file gives no thickness; the solid uses {DEFAULT_THICKNESS} mm"
                ),
            });
            DEFAULT_THICKNESS
        }
    };
    if !board.more_outlines.is_empty() {
        return several(board, thickness, notes, name);
    }
    let profile = profile(board, thickness, &mut notes)?;
    let mut stats = Stats {
        openings: profile.openings.len(),
        ..Stats::default()
    };

    let text = if profile.islands.is_empty() {
        solid(
            profile.outer,
            profile.openings,
            profile.pockets,
            (0.0, thickness),
            name,
            "Board substrate",
            &mut stats,
        )
    } else {
        let mut w = Writer::default();
        let mut breps = vec![body(
            &mut w,
            profile.outer,
            profile.openings,
            profile.pockets,
            (0.0, thickness),
            name,
            &mut stats,
        )];
        for mut island in profile.islands {
            reverse(&mut island);
            breps.push(body(
                &mut w,
                island,
                vec![],
                vec![],
                (0.0, thickness),
                name,
                &mut stats,
            ));
        }
        finish(w, &breps, name, "Board substrate")
    };
    Ok(BoardStep {
        text,
        notes,
        stats,
        thickness,
        holes: profile.holes,
        merged: profile.merged,
        edge_holes: profile.edge_holes,
    })
}

/// The lowest and highest corner of the box around an outline, or `None` for one that cannot be
/// drawn.
fn box_of(outline: &board_model::Outline) -> Option<(Point, Point)> {
    let points = polygon(&contour_edges(&outline.outer).ok()?);
    let mut low = Point {
        x: f64::INFINITY,
        y: f64::INFINITY,
    };
    let mut high = Point {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
    };
    for q in points {
        low = Point {
            x: low.x.min(q.x),
            y: low.y.min(q.y),
        };
        high = Point {
            x: high.x.max(q.x),
            y: high.y.max(q.y),
        };
    }
    Some((low, high))
}

/// How far a point lies outside a box (0 inside it).
fn off_box(corners: &Option<(Point, Point)>, p: Point) -> f64 {
    let Some((low, high)) = corners else {
        return f64::INFINITY;
    };
    let dx = (low.x - p.x).max(p.x - high.x).max(0.0);
    let dy = (low.y - p.y).max(p.y - high.y).max(0.0);
    dx.hypot(dy)
}

/// A file with more than one board: a solid for each, with the cutouts and drilled holes that
/// lie on it. A hole belongs to the board whose box is nearest to its center.
fn several(
    board: &Board,
    thickness: f64,
    mut notes: Vec<Note>,
    name: &str,
) -> Result<BoardStep, StepError> {
    let outlines: Vec<&board_model::Outline> = board.outlines().collect();
    let mut parts: Vec<Board> = outlines
        .iter()
        .map(|outline| Board {
            outline: (*outline).clone(),
            layers: board.layers.clone(),
            ..Board::default()
        })
        .collect();
    let boxes: Vec<Option<(Point, Point)>> = outlines.iter().map(|o| box_of(o)).collect();
    for item in &board.copper {
        let at = match item {
            CopperItem::Via { at, .. }
            | CopperItem::Pad {
                at, hole: Some(_), ..
            }
            | CopperItem::PolygonPad {
                at, hole: Some(_), ..
            } => *at,
            _ => continue,
        };
        let nearest = boxes
            .iter()
            .enumerate()
            .min_by(|a, b| off_box(a.1, at).total_cmp(&off_box(b.1, at)))
            .map_or(0, |(i, _)| i);
        if let Some(part) = parts.get_mut(nearest) {
            part.copper.push(item.clone());
        }
    }
    let mut stats = Stats::default();
    let mut w = Writer::default();
    let mut breps = Vec::new();
    let (mut holes, mut merged, mut edge_holes) = (Vec::new(), Vec::new(), Vec::new());
    for (i, part) in parts.iter().enumerate() {
        let number = i.saturating_add(1);
        let mut own = Vec::new();
        let profile = match profile(part, thickness, &mut own) {
            Ok(profile) => profile,
            Err(why) if i > 0 => {
                notes.push(Note {
                    severity: Severity::Dropped,
                    message: format!("board {number} of the file has no solid: {why}"),
                });
                continue;
            }
            Err(why) => return Err(why),
        };
        notes.extend(own.into_iter().map(|n| Note {
            message: if i == 0 {
                n.message
            } else {
                format!("board {number} of the file: {}", n.message)
            },
            ..n
        }));
        let solid_name = if i == 0 {
            name.to_string()
        } else {
            format!("{name} {number}")
        };
        stats.openings = stats.openings.saturating_add(profile.openings.len());
        breps.push(body(
            &mut w,
            profile.outer,
            profile.openings,
            profile.pockets,
            (0.0, thickness),
            &solid_name,
            &mut stats,
        ));
        for mut island in profile.islands {
            reverse(&mut island);
            breps.push(body(
                &mut w,
                island,
                vec![],
                vec![],
                (0.0, thickness),
                &solid_name,
                &mut stats,
            ));
        }
        holes.extend(profile.holes);
        merged.extend(profile.merged);
        edge_holes.extend(profile.edge_holes);
    }
    Ok(BoardStep {
        text: finish(w, &breps, name, "Board substrate"),
        notes,
        stats,
        thickness,
        holes,
        merged,
        edge_holes,
    })
}

/// Writes a prism as a STEP file: the closed `outline` (in the XY plane, either winding)
/// extruded from `z0` up to `z1`. Used for components' extruded 3D bodies. `name` becomes the
/// product name.
pub fn prism(outline: &Contour, z0: f64, z1: f64, name: &str) -> Result<BoardStep, StepError> {
    colored_prism(outline, z0, z1, name, None)
}

/// [`prism`] with a color (red, green, blue) on the solid; `None` gives the same file as
/// [`prism`].
pub fn colored_prism(
    outline: &Contour,
    z0: f64,
    z1: f64,
    name: &str,
    color: Option<[u8; 3]>,
) -> Result<BoardStep, StepError> {
    check_text(name)?;
    if !(z0.abs() <= MAX_COORDINATE && z1.abs() <= MAX_COORDINATE && z1 - z0 > TOLERANCE) {
        return Err(StepError::Outline(format!(
            "a prism needs its top above its bottom (from {z0} to {z1})"
        )));
    }
    if outline.segments.is_empty() {
        return Err(StepError::Outline("the prism has no outline".into()));
    }
    let mut outer = contour_edges(outline).map_err(StepError::Outline)?;
    let points = polygon(&outer);
    if points.len() > MAX_PRISM_POINTS {
        return Err(StepError::TooLarge(format!(
            "an extruded outline of more than {MAX_PRISM_POINTS} points"
        )));
    }
    if !simple(&points) {
        return Err(StepError::Outline("the outline crosses itself".into()));
    }
    let area = signed_area2(&points);
    if area.abs() < TOLERANCE {
        return Err(StepError::Outline("the outline encloses no area".into()));
    }
    if area < 0.0 {
        reverse(&mut outer);
    }
    let mut stats = Stats::default();
    let mut w = Writer {
        color,
        ..Writer::default()
    };
    let brep = body(
        &mut w,
        outer,
        Vec::new(),
        Vec::new(),
        (z0, z1),
        name,
        &mut stats,
    );
    let text = finish(w, &[brep], name, "Extruded body");
    Ok(BoardStep {
        text,
        notes: Vec::new(),
        stats,
        thickness: z1 - z0,
        holes: Vec::new(),
        merged: Vec::new(),
        edge_holes: Vec::new(),
    })
}

/// One plated hole's lining: a tube round `at` (in the XY plane) with the given radii.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tube {
    pub at: Point,
    /// The drill radius, in mm: the tube's outside, where the copper meets the substrate.
    pub outer_radius: f64,
    /// The radius left open in the middle, in mm, below `outer_radius`.
    /// Zero makes a solid cylinder; otherwise it must exceed the geometry tolerance.
    pub inner_radius: f64,
    /// The heights `(low, high)` the tube covers, for a blind or buried hole; `None` for the
    /// whole `z0` to `z1` range given to [`tubes`].
    pub span: Option<(f64, f64)>,
    /// The lining of a square or slot hole: its outside is this hole's outline about `at`
    /// (turned as on the board), its inside the same outline moved in by `outer_radius -
    /// inner_radius`, arcs kept exact. `None` for a round hole.
    pub shape: Option<Hole>,
}

/// The lining of one merged opening: a tube following the union of overlapping circles.
#[derive(Clone, Debug, PartialEq)]
pub struct UnionTube {
    /// Exact outside of a shaped union, when present.
    pub outline: Option<Contour>,
    /// Material islands inside the opening, with exact boundary arcs.
    pub islands: Vec<Contour>,
    /// The circles (center, radius) whose union is the opening, as in [`MergedHole::circles`];
    /// the tube's outside is the union's outline.
    pub circles: Vec<(Point, f64)>,
    /// How thick the lining is, in mm, measured in from the wall.
    pub wall: f64,
    /// As [`Tube::span`].
    pub span: Option<(f64, f64)>,
}

/// A tube's outside and inside walls, both counter-clockwise: two circles for a round hole, the
/// outline of a square or slot and the same moved in by the lining's thickness for one of those.
fn tube_walls(t: &Tube) -> Result<(Vec<Edge2>, Vec<Edge2>), StepError> {
    if t.inner_radius == 0.0 {
        return Ok((circle_edges(t.at, t.outer_radius), Vec::new()));
    }
    let Some(shape) = t.shape else {
        return Ok((
            circle_edges(t.at, t.outer_radius),
            circle_edges(t.at, t.inner_radius),
        ));
    };
    let bore = shape
        .inset(t.outer_radius - t.inner_radius)
        .filter(|b| b.width() > 2.0 * TOLERANCE);
    let edges = |h: Hole| contour_edges(&h.outline(t.at, 0.0));
    match bore.map(|b| (edges(shape), edges(b))) {
        Some((Ok(outer), Ok(inner))) => Ok((outer, inner)),
        _ => Err(StepError::Size(format!(
            "the lining of the {} at ({}, {}) does not fit inside it",
            if matches!(shape, Hole::Slot { .. }) {
                "slot"
            } else {
                "square hole"
            },
            t.at.x,
            t.at.y
        ))),
    }
}

/// Writes tubes as one STEP file with one closed `MANIFOLD_SOLID_BREP` for each, all running from
/// `z0` up to `z1`. Each is a ring (a circle with a circle cut out of it) extruded, so its sides
/// are exact cylinders. An error when no tube is given, more than [`MAX_TUBES`], or a tube's
/// position or radii are unusable (not numbers, an inner radius of 0 or less, or one that is
/// not smaller than the outer radius). `name` becomes the product name.
pub fn tubes(list: &[Tube], z0: f64, z1: f64, name: &str) -> Result<BoardStep, StepError> {
    tubes_and_unions(list, &[], z0, z1, name)
}

/// As [`tubes`], with a tube for each of `unions` too: its outside is the outline of the union of
/// its circles (exact arcs), its inside that moved in by `wall`. An error also when a union is
/// not one simple loop (see [`MAX_MERGED_HOLES`]-bounded circles), or its lining does not fit.
pub fn tubes_and_unions(
    list: &[Tube],
    unions: &[UnionTube],
    z0: f64,
    z1: f64,
    name: &str,
) -> Result<BoardStep, StepError> {
    tubes_unions_and_edges(list, unions, &[], 0.025, z0, z1, name)
}

/// Writes ordinary tubes and the partial linings of circular edge openings.
/// Unsupported partial linings are reported individually without losing other tubes.
pub fn tubes_unions_and_edges(
    list: &[Tube],
    unions: &[UnionTube],
    edges: &[EdgeHole],
    wall: f64,
    z0: f64,
    z1: f64,
    name: &str,
) -> Result<BoardStep, StepError> {
    check_text(name)?;
    if !(z0.abs() <= MAX_COORDINATE && z1.abs() <= MAX_COORDINATE && z1 - z0 > TOLERANCE) {
        return Err(StepError::Size(format!(
            "tubes need their top above their bottom (from {z0} to {z1})"
        )));
    }
    if list.is_empty() && unions.is_empty() && edges.is_empty() {
        return Err(StepError::Size("no tubes were given".into()));
    }
    if list
        .len()
        .saturating_add(unions.len())
        .saturating_add(edges.len())
        > MAX_TUBES
    {
        return Err(StepError::TooLarge(format!("more than {MAX_TUBES} tubes")));
    }
    let bodies = unions
        .iter()
        .fold(list.len().saturating_add(edges.len()), |n, u| {
            n.saturating_add(u.islands.len()).saturating_add(1)
        });
    if bodies > MAX_TUBES {
        return Err(StepError::TooLarge(format!(
            "more than {MAX_TUBES} boundary linings"
        )));
    }
    let mut w = Writer::default();
    let mut stats = Stats::default();
    let mut breps = Vec::new();
    for t in list {
        let usable = finite(t.at)
            && t.outer_radius.is_finite()
            && (t.inner_radius != 0.0 || t.shape.is_none())
            && t.inner_radius.is_finite()
            && (t.inner_radius == 0.0 || t.inner_radius > TOLERANCE)
            && t.inner_radius < t.outer_radius - TOLERANCE
            && (t.at.x + t.outer_radius).is_finite()
            && (t.at.x - t.outer_radius).is_finite()
            && (t.at.y + t.outer_radius).is_finite()
            && (t.at.y - t.outer_radius).is_finite();
        if !usable {
            return Err(StepError::Size(format!(
                "a tube at ({}, {}) has radii {} and {}; the inner radius must be zero or above the tolerance and \
                 below the outer radius",
                t.at.x, t.at.y, t.inner_radius, t.outer_radius
            )));
        }
        if let Some((lo, hi)) = t.span {
            if !(lo.abs() <= MAX_COORDINATE && hi.abs() <= MAX_COORDINATE && hi - lo > TOLERANCE) {
                return Err(StepError::Size(format!(
                    "a tube at ({}, {}) spans {lo} to {hi}; its top must be above its bottom",
                    t.at.x, t.at.y
                )));
            }
        }
        let (outer, mut inner) = tube_walls(t)?;
        reverse(&mut inner);
        let z = t.span.unwrap_or((z0, z1));
        breps.push(body(
            &mut w,
            outer,
            if t.inner_radius == 0.0 {
                Vec::new()
            } else {
                vec![inner]
            },
            Vec::new(),
            z,
            name,
            &mut stats,
        ));
    }
    for u in unions {
        let usable = u.wall.is_finite()
            && u.wall > TOLERANCE
            && u.circles.iter().all(|(at, r)| {
                finite(*at)
                    && r.is_finite()
                    && (at.x.abs() + r).is_finite()
                    && (at.y.abs() + r).is_finite()
            });
        if !usable {
            return Err(StepError::Size("a merged tube has unusable numbers".into()));
        }
        if let Some((lo, hi)) = u.span {
            if !(lo.abs() <= MAX_COORDINATE && hi.abs() <= MAX_COORDINATE && hi - lo > TOLERANCE) {
                return Err(StepError::Size(format!(
                    "a merged tube spans {lo} to {hi}; its top must be above its bottom"
                )));
            }
        }
        let too_tangled = || {
            StepError::Size("a merged opening has no single outline, or is too thin to line".into())
        };
        let (outer, mut inner) = if let Some(contour) = &u.outline {
            let outer = contour_edges(contour).map_err(StepError::Outline)?;
            let inner = union::inset(&outer, u.wall).ok_or_else(too_tangled)?;
            (outer, inner)
        } else {
            let pieces = union_outline(&u.circles).ok_or_else(too_tangled)?;
            let inner = inset_outline(&pieces, &u.circles, u.wall).ok_or_else(too_tangled)?;
            (pieces.into_iter().map(|(e, _)| e).collect(), inner)
        };
        reverse(&mut inner);
        let z = u.span.unwrap_or((z0, z1));
        breps.push(body(
            &mut w,
            outer,
            vec![inner],
            Vec::new(),
            z,
            name,
            &mut stats,
        ));
        for island in &u.islands {
            let mut inner = contour_edges(island).map_err(StepError::Outline)?;
            if signed_area2(&polygon(&inner)) > 0.0 {
                reverse(&mut inner);
            }
            let mut outer = union::inset(&inner, u.wall).ok_or_else(too_tangled)?;
            reverse(&mut outer);
            breps.push(body(
                &mut w,
                outer,
                vec![inner],
                vec![],
                z,
                name,
                &mut stats,
            ));
        }
    }
    let mut notes = Vec::new();
    for edge in edges.iter().filter(|h| h.plated) {
        let lining = contour_edges(&edge.clip)
            .ok()
            .and_then(|clip| notch::lining(&clip, edge.at, edge.radius, wall));
        if let Some(outline) = lining {
            breps.push(body(
                &mut w,
                outline,
                vec![],
                vec![],
                (z0, z1),
                name,
                &mut stats,
            ));
        } else {
            notes.push(Note { severity: Severity::Dropped, message: format!(
                "the edge-hole plating at ({}, {}) cannot be clipped exactly: the inner bore must cross the same straight edge twice and leave room for {} mm of plating",
                edge.at.x, edge.at.y, wall) });
        }
    }
    stats.openings = breps.len();
    Ok(BoardStep {
        text: finish(w, &breps, name, "Plating of plated holes"),
        notes,
        stats,
        thickness: z1 - z0,
        holes: Vec::new(),
        merged: Vec::new(),
        edge_holes: Vec::new(),
    })
}

/// The largest sphere radius [`sphere`] writes, in mm.
pub const MAX_SPHERE_RADIUS: f64 = 1.0e6;

/// Writes a ball as a STEP file: one `MANIFOLD_SOLID_BREP` centered on the origin, bounded by
/// an exact `SPHERICAL_SURFACE` of the given `radius` (mm). It is a closed shell of two
/// hemispherical faces (north and south, about the Z axis) that share the equator, which is
/// two half circles. A receiving kernel may add parameter-space seams to each hemisphere;
/// the shared equator already closes the geometric shell: 2 vertices, 2 edges and 2 faces. `name` becomes the product name. An error when
/// the radius is not a finite number above [`TOLERANCE`] and at most [`MAX_SPHERE_RADIUS`].
pub fn sphere(radius: f64, name: &str) -> Result<BoardStep, StepError> {
    colored_sphere(radius, name, None)
}

/// [`sphere`] with a color (red, green, blue) on the solid; `None` gives the same file as
/// [`sphere`].
pub fn colored_sphere(
    radius: f64,
    name: &str,
    color: Option<[u8; 3]>,
) -> Result<BoardStep, StepError> {
    check_text(name)?;
    if !(radius.is_finite() && radius > TOLERANCE && radius <= MAX_SPHERE_RADIUS) {
        return Err(StepError::Size(format!(
            "a sphere's radius must be above {TOLERANCE} mm and at most {MAX_SPHERE_RADIUS} mm \
             (got {radius})"
        )));
    }
    let mut w = Writer {
        color,
        ..Writer::default()
    };
    let mut stats = Stats::default();
    let origin = Point { x: 0.0, y: 0.0 };
    let a = w.point(radius, 0.0, 0.0);
    let va = w.add(format!("VERTEX_POINT('',#{a})"));
    let b = w.point(-radius, 0.0, 0.0);
    let vb = w.add(format!("VERTEX_POINT('',#{b})"));
    let mut equator = Vec::new();
    for (from, to) in [(va, vb), (vb, va)] {
        let curve = w.circle(origin, 0.0, radius);
        let id = w.add(format!("EDGE_CURVE('',#{from},#{to},#{curve},.T.)"));
        equator.push(Edge3 { id });
    }
    // The equator runs counter-clockwise seen from above, so the northern cap (normal out of
    // the sphere, up at the pole) is on its left; the southern face walks it the other way.
    let north_edges: Vec<(Edge3, bool)> = equator.iter().map(|e| (*e, true)).collect();
    let south_edges: Vec<(Edge3, bool)> = equator.iter().rev().map(|e| (*e, false)).collect();
    let frame = w.placement([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let surface = w.add(format!("SPHERICAL_SURFACE('',#{frame},{})", real(radius)));
    let mut faces = Vec::new();
    for edges in [north_edges, south_edges] {
        let lp = edge_loop(&mut w, &edges);
        let bound = w.add(format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        faces.push(w.add(format!("ADVANCED_FACE('',(#{bound}),#{surface},.T.)")));
    }
    stats.vertices = 2;
    stats.edges = 2;
    stats.faces = 2;
    let shell = w.add(format!("CLOSED_SHELL('',({}))", id_list(&faces)));
    let brep = w.add(format!("MANIFOLD_SOLID_BREP({},#{shell})", text(name)));
    Ok(BoardStep {
        text: finish(w, &[brep], name, "Sphere"),
        notes: Vec::new(),
        stats,
        thickness: 2.0 * radius,
        holes: Vec::new(),
        merged: Vec::new(),
        edge_holes: Vec::new(),
    })
}

/// The axis a [`Solid`] is extruded along. Its outline is sketched in the other two, in the
/// order that keeps a right-handed frame: for `Z` (x, y), for `X` (y, z), for `Y` (z, x).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// One closed solid of a [`solids`] file: `outline` with `openings` cut through it, extruded
/// along `axis` from `from` to `to`.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    pub outline: Contour,
    /// Closed contours inside `outline`, cut through the whole solid (either winding).
    pub openings: Vec<Contour>,
    pub axis: Axis,
    pub from: f64,
    pub to: f64,
}

/// The most solids [`solids`] writes into one file.
pub const MAX_SOLIDS: usize = 10_000;

/// Checks one sketch contour and gives its edges, counter-clockwise when `ccw` and clockwise
/// otherwise, and its points.
fn sketch(contour: &Contour, ccw: bool, what: &str) -> Result<(Vec<Edge2>, Vec<Point>), StepError> {
    if contour.segments.is_empty() {
        return Err(StepError::Outline(format!("the {what} has no outline")));
    }
    let mut edges = contour_edges(contour).map_err(StepError::Outline)?;
    let points = polygon(&edges);
    if points.len() > MAX_PRISM_POINTS {
        return Err(StepError::TooLarge(format!(
            "an extruded outline of more than {MAX_PRISM_POINTS} points"
        )));
    }
    if !simple(&points) {
        return Err(StepError::Outline(format!("the {what} crosses itself")));
    }
    let area = signed_area2(&points);
    if area.abs() < TOLERANCE {
        return Err(StepError::Outline(format!("the {what} encloses no area")));
    }
    if (area > 0.0) != ccw {
        reverse(&mut edges);
    }
    Ok((edges, points))
}

/// Writes several closed solids as one STEP file, each a `MANIFOLD_SOLID_BREP` named `name`:
/// each a sketched outline (with openings, which must lie inside it) extruded along an axis,
/// so a chip, a gull-wing lead or a pin header strip is exact. Used for the standard bodies of
/// recognized packages. An error when none is given, more than [`MAX_SOLIDS`], or one cannot
/// make a solid.
pub fn solids(list: &[Solid], name: &str, description: &str) -> Result<BoardStep, StepError> {
    check_text(name)?;
    check_text(description)?;
    if list.is_empty() {
        return Err(StepError::Size("no solids were given".into()));
    }
    if list.len() > MAX_SOLIDS {
        return Err(StepError::TooLarge(format!(
            "more than {MAX_SOLIDS} solids"
        )));
    }
    let mut stats = Stats::default();
    let mut w = Writer::default();
    let mut breps = Vec::new();
    let mut thickness = 0.0f64;
    for s in list {
        breps.push(extrusion(&mut w, s, name, &mut stats)?);
        thickness = thickness.max(s.to - s.from);
    }
    w.turn = 0;
    Ok(BoardStep {
        text: finish(w, &breps, name, description),
        notes: Vec::new(),
        stats,
        thickness,
        holes: Vec::new(),
        merged: Vec::new(),
        edge_holes: Vec::new(),
    })
}

/// Adds one extruded [`Solid`] to `w` and returns the id of its `MANIFOLD_SOLID_BREP`.
fn extrusion(w: &mut Writer, s: &Solid, name: &str, stats: &mut Stats) -> Result<usize, StepError> {
    if !(s.from.abs() <= MAX_COORDINATE
        && s.to.abs() <= MAX_COORDINATE
        && s.to - s.from > TOLERANCE)
    {
        return Err(StepError::Outline(format!(
            "a solid needs its end above its start (from {} to {})",
            s.from, s.to
        )));
    }
    if s.openings.len() > MAX_OPENINGS {
        return Err(StepError::TooLarge(format!(
            "more than {MAX_OPENINGS} solid openings"
        )));
    }
    let (outer, outer_points) = sketch(&s.outline, true, "solid")?;
    let mut openings = Vec::new();
    for o in &s.openings {
        let (edges, points) = sketch(o, false, "opening")?;
        if !points.iter().all(|p| inside(&outer_points, *p)) {
            return Err(StepError::Outline("an opening leaves its solid".into()));
        }
        openings.push(edges);
    }
    stats.openings = stats.openings.saturating_add(openings.len());
    w.turn = match s.axis {
        Axis::Z => 0,
        Axis::X => 1,
        Axis::Y => 2,
    };
    let brep = body(w, outer, openings, Vec::new(), (s.from, s.to), name, stats);
    w.turn = 0;
    Ok(brep)
}

mod polyhedron;
pub use polyhedron::{shapes, Pit, Polyhedron, Shape};

#[cfg(test)]
mod tests;

mod mesh;
pub use mesh::{mesh, MeshFace};

mod notch;

mod union;
