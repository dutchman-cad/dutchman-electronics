//! Bounded polygon filling from saved Eagle geometry; see docs/eagle/format-notes.md.
mod cutout;
mod joined;
mod pen;
pub(crate) mod thermal;
use joined::batch;

use super::{
    copper::{Attrs, Islands},
    *,
};
use board_model::crossings::{CrossingBudget, Edge};
use board_model::source_shorts::printable;
use geo::algorithm::bool_ops::FillRule;
use geo::buffer::{BufferStyle, LineJoin};
use geo::Area as _;
use geo::{
    BooleanOps, BoundingRect, Buffer, Coord, Intersects, Line, LineString, MultiPolygon, Polygon,
    Rect,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

// Edge has 10,395 wires, vias, and contacts: nearly 4x item headroom per pour.
// The vertex budget fits nearly 3x that item count at 100 vertices each.
const VERTICES: usize = 3_000_000;
/// The least area, in square millimeters, that the two fill rules must differ by before an outline
/// counts as going around a place twice. Less is what rounding leaves along a slit.
const TWICE_AREA: f64 = 0.001;
const OPERATIONS: usize = 40_000;
/// The obstacle and anchor vertices all pours of a board may use together.
const TOTAL_VERTICES: usize = 10 * VERTICES;
const TOLERANCE: f64 = 0.001;
/// Two fills that share no more than this, in mm², only touch.
const SHARED: f64 = 1e-6;
/// Points closer than this are one point: an arc's computed end and the saved vertex there.
const SAME_POINT: f64 = 1e-6;
/// The smallest place, in mm, in which edges that lie close together are counted as a crowd.
const CROWDED_PLACE: f64 = 0.1;
type Area = MultiPolygon<f64>;

// A zone is only written when filling it again in KiCad loses no connection. These are the
// least distances a refill in KiCad 10 keeps, in mm, when the project states no smaller one:
// the clearance of its default net class, its clearance to an unplated hole, and its distance
// from the board's edge. We measured all three by filling zones again with `kicad-cli`.
const REFILL_CLEARANCE: f64 = 0.2;
const REFILL_HOLE_CLEARANCE: f64 = 0.25;
const REFILL_EDGE_CLEARANCE: f64 = 0.5;
/// A polygon with a narrower pen than this, in mm, gets no zone: a zone needs a minimum width.
const MIN_ZONE_WIDTH: f64 = 0.0254;

/// The shapes that pours take out of their fill, each grown by the isolation of the pour. Pours
/// that lie over one another ask for the same ones, and growing a shape is slow. Up to
/// `VERTICES` are kept, and a shape past that is made again.
#[derive(Default)]
struct Grown {
    shapes: BTreeMap<(Source, usize, usize, u64), Area>,
    vertices: usize,
}
/// Where a grown shape comes from; with it go its place there, its layer, and its growth.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Source {
    Graphic,
    Copper,
    Fill,
}
impl Grown {
    fn get(
        &mut self,
        (source, index, layer, grow): (Source, usize, usize, f64),
        make: impl FnOnce() -> Result<Option<Area>, ReadError>,
    ) -> Result<Option<Area>, ReadError> {
        let key = (source, index, layer, grow.to_bits());
        if let Some(shape) = self.shapes.get(&key) {
            return Ok(Some(shape.clone()));
        }
        let made = make()?;
        if let Some(shape) = &made {
            let count = shape
                .0
                .iter()
                .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
                .fold(self.vertices, |n, ring| n.saturating_add(ring.0.len()));
            if count <= VERTICES {
                self.vertices = count;
                self.shapes.insert(key, shape.clone());
            }
        }
        Ok(made)
    }
}

/// Version-dependent pour behavior, kept together so the fill has one policy argument.
#[derive(Default)]
pub(super) struct Settings {
    islands: Islands,
    measured_pen: bool,
    version: String,
    pub(super) pads: thermal::Pads,
    pub(super) walls: Walls,
}
impl Settings {
    pub(super) fn new(version: &str) -> Self {
        Self {
            islands: Islands::unsaid(version),
            measured_pen: pen::measured_version(version),
            version: version.chars().take(80).collect(),
            pads: BTreeMap::new(),
            walls: Walls::default(),
        }
    }
}

/// The pieces of the board's outline and of its holes, each with half the width of its line.
/// Eagle counts `mdCopperDimension` from the edge of the line, and the outline is its middle.
#[derive(Default)]
pub(super) struct Walls {
    pieces: Vec<(Segment, f64)>,
    /// Pieces whose width we do not take, and count as 0.
    bad: usize,
}
impl Walls {
    pub(super) fn push(&mut self, segment: Segment, width: Option<f64>) {
        self.bad = self.bad.saturating_add(usize::from(width.is_none()));
        self.pieces.push((segment, width.unwrap_or(0.0) / 2.0));
    }
    /// The lines of one contour and the segments made of them, in the same order.
    pub(super) fn add(&mut self, edges: &[crate::Edge], contour: &Contour) {
        for (edge, segment) in edges.iter().zip(&contour.segments) {
            self.push(segment.clone(), edge.width);
        }
    }
    /// Half the width of the widest line.
    pub(super) fn widest(&self) -> f64 {
        self.pieces.iter().fold(0.0, |most, p| most.max(p.1))
    }
    fn differ(&self) -> bool {
        let widest = self.widest();
        self.pieces.iter().any(|p| widest - p.1 > SAME_POINT)
    }
    /// What no pour may cover along the lines that have a width: `margin` and half the width
    /// from the middle of each. `None` when no line has one.
    fn strips(&self, margin: f64) -> Result<Option<Area>, ReadError> {
        let mut pieces = Vec::new();
        let mut vertices = 0usize;
        for (segment, half) in self.pieces.iter().filter(|p| p.1 > 0.0) {
            // A sampled arc can lie that much inside the real one.
            let chord = match segment {
                Segment::Line { .. } => 0.0,
                Segment::Arc { .. } => TOLERANCE,
            };
            let line = points(&Contour {
                segments: vec![segment.clone()],
            })?;
            append(
                &mut pieces,
                &mut vertices,
                stroke(&line, margin + half + chord)?,
            )?;
        }
        if pieces.is_empty() {
            return Ok(None);
        }
        batch(pieces).map(Some)
    }
    fn notes(&self, notes: &mut Vec<Note>) {
        if self.bad > 0 {
            note(
                notes,
                Severity::Warning,
                format!(
                    "Polygon fills: {} outline line(s) state a width that is not from 0 to 10 mm; we count it as 0, so pours can come too near the board's edge there",
                    self.bad
                ),
            );
        }
        if self.differ() {
            note(
                notes,
                Severity::Warning,
                "Polygon fills: the outline's lines have different widths. Each keeps pours away by half its own width, which we measured only with one width on a board. A zone has one edge distance, that of the widest line, so filling it again in KiCad leaves more room at the narrower lines",
            );
        }
    }
}

/// Why a filled polygon stays fixed copper. The order is the order of the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fixed {
    Hatched,
    PenNeck,
    NoWidth,
    NoClearance,
    Boundary,
    EqualRank,
    Clearance,
    Refill,
    Unchecked,
}

impl Fixed {
    fn words(self) -> &'static str {
        match self {
            Fixed::PenNeck => "a retained neck is narrower than the fill pen, and a refill could cut its connection",
            Fixed::Hatched => "their hatch grid is not established",
            Fixed::NoWidth => "their edge width is too small to be the minimum width of a zone",
            Fixed::NoClearance => "no clearance is saved for them",
            Fixed::Boundary => "their edge does not make one boundary without holes",
            Fixed::EqualRank => "they overlap a polygon of another net with the same rank",
            Fixed::Clearance => "a polygon of another net lies closer to them than their clearance, so that a refill would cut them back",
            Fixed::Refill => "filling them again in KiCad could lose a connection",
            Fixed::Unchecked => "we could not check that filling them again keeps every connection",
        }
    }
}

/// A pour that was filled already, as the pours after it see it.
struct Earlier {
    layer: usize,
    net: String,
    rank: u8,
    isolate: f64,
    /// Its whole drawn area: the outline and the pen along it, whether filled or not.
    pen: Area,
    /// What the pen draws of its fill.
    inked: Area,
}

/// One filled polygon, and what its zone would say.
struct Drawn {
    layer: usize,
    net: String,
    rank: u8,
    width: f64,
    isolate: f64,
    /// The gap of the thermal reliefs, when the polygon asks for them and the rules give one.
    gap: Option<f64>,
    /// How the fill joins the pads and vias of its net, when the polygon asks for thermals.
    joints: Vec<thermal::Joint>,
    remove_islands: bool,
    /// Whether it overlaps the area of a pour of another net that goes first.
    behind: bool,
    /// The area inside the pen's outer edge, before anything is taken from it.
    pen: Area,
    /// The same edge as one boundary with sharp corners, for the zone.
    boundary: Option<Contour>,
    fill: Area,
    /// Copper before fitting the pen, only when fitting removed measurable copper.
    before_pen: Option<Area>,
    /// The fill in `Board::copper`.
    items: Vec<usize>,
    fixed: Option<Fixed>,
}

fn check(area: &Area) -> Result<(), ReadError> {
    let count = area.0.iter().try_fold(0usize, |n, p| {
        p.interiors()
            .iter()
            .chain(std::iter::once(p.exterior()))
            .try_fold(n, |n, r| {
                n.checked_add(r.0.len()).filter(|n| *n <= VERTICES)
            })
    });
    if area.0.iter().any(|p| {
        std::iter::once(p.exterior())
            .chain(p.interiors())
            .any(|r| r.0.iter().any(|c| !c.x.is_finite() || !c.y.is_finite()))
    }) {
        return Err(invalid("nonfinite pour geometry"));
    }
    if count.is_none() {
        return Err(invalid("pour vertex limit exceeded"));
    }
    Ok(())
}
fn checked(area: Area) -> Result<Area, ReadError> {
    check(&area)?;
    Ok(area)
}
fn points(c: &Contour) -> Result<LineString<f64>, ReadError> {
    let mut out = Vec::new();
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                out.push(Coord {
                    x: from.x,
                    y: from.y,
                });
                out.push(Coord { x: to.x, y: to.y });
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let sweep = if clockwise {
                    -((start_deg - end_deg).rem_euclid(360.0))
                } else {
                    (end_deg - start_deg).rem_euclid(360.0)
                };
                let sweep = if sweep.abs() < 1e-9 {
                    if clockwise {
                        -360.0
                    } else {
                        360.0
                    }
                } else {
                    sweep
                };
                let step = (2.0
                    * (1.0 - TOLERANCE / radius.max(TOLERANCE))
                        .clamp(-1.0, 1.0)
                        .acos())
                .to_degrees()
                .max(0.01);
                let count = (sweep.abs() / step).ceil() as usize;
                if count > 10_000 {
                    return Err(invalid("pour arc sampling limit exceeded"));
                }
                for i in 0..=count {
                    let a = (start_deg + sweep * i as f64 / count.max(1) as f64).to_radians();
                    out.push(Coord {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
        if out.len() > VERTICES {
            return Err(invalid("pour sampling limit exceeded"));
        }
    }
    out.dedup_by(|b, a| same_point(*a, *b));
    Ok(LineString::new(out))
}
fn same_point(a: Coord<f64>, b: Coord<f64>) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= SAME_POINT
}
/// A closed contour's points. The last point is left out when it repeats the first: a
/// rounding-error gap there can make the geometry engine read the ring backward, and a
/// backward exterior grows to nothing.
fn ring(c: &Contour) -> Result<LineString<f64>, ReadError> {
    let mut line = points(c)?;
    while line.0.len() > 1
        && line
            .0
            .first()
            .zip(line.0.last())
            .is_some_and(|(a, b)| same_point(*a, *b))
    {
        line.0.pop();
    }
    Ok(line)
}
fn area(c: &Contour, holes: &[Contour]) -> Result<Area, ReadError> {
    Ok(MultiPolygon(vec![Polygon::new(
        ring(c)?,
        holes.iter().map(ring).collect::<Result<_, _>>()?,
    )]))
}
/// Whether the geometry engine may widen this area by `by`. The outline of a pour can cross itself
/// half a million times with 2,000 edges, and the engine then takes minutes or longer, so what
/// crosses too often is left out by name before the engine sees it.
fn check_crossings(
    area: &Area,
    by: f64,
    left: &mut CrossingBudget,
    what: &str,
) -> Result<Option<Point>, ReadError> {
    let edges: Vec<Edge> = area
        .0
        .iter()
        .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
        .flat_map(LineString::lines)
        .map(|line| {
            let at = |c: Coord<f64>| Point { x: c.x, y: c.y };
            (at(line.start), at(line.end))
        })
        .collect();
    left.find(&edges, (2.0 * by.abs()).max(CROWDED_PLACE))
        .ok_or_else(|| {
            invalid(format!(
                "{what} crosses itself too many times, or has too many edges in one place"
            ))
        })
}
/// Every point that the outlines of an area go around, whichever way and however often (the nonzero
/// rule). Widening the outline as it is can lose a lobe that runs against the others.
fn every_lobe(area: &Area) -> Result<Area, ReadError> {
    let mut all = MultiPolygon(Vec::new());
    for polygon in &area.0 {
        let lobes = catch_unwind(AssertUnwindSafe(|| {
            polygon.union_with_fill_rule(&MultiPolygon::new(Vec::new()), FillRule::NonZero)
        }));
        let lobes = lobes.map_err(|_| invalid("polygon geometry engine panicked"))?;
        all.0.extend(checked(lobes)?);
    }
    Ok(all)
}
/// What a drawn area covers whose outline goes around some place twice, such as a hole drawn the
/// same way as the outline that a slit joins it to: everything that the outline goes around (the
/// nonzero rule, as for a pour), without the holes that are stated apart from it. Which way those
/// are drawn means nothing. Each piece is an outline with its holes. `None` for any other area, which
/// keeps its own edges, and for one that is beyond what is left for crossings.
pub(super) fn twice_around(
    outline: &Contour,
    holes: &[Contour],
    left: &mut CrossingBudget,
) -> Option<Vec<(Contour, Vec<Contour>)>> {
    // A single edge, such as a whole circle, goes around nothing twice.
    if outline.segments.len() < 2 {
        return None;
    }
    checked(area(outline, holes).ok()?).ok()?;
    let drawn = area(outline, &[]).ok()?;
    check_crossings(&drawn, 0.0, left, "a mask opening").ok()?;
    let mut nonzero = every_lobe(&drawn).ok()?;
    let empty = MultiPolygon::new(Vec::new());
    let mut odd = 0.0;
    for polygon in &drawn.0 {
        let union = catch_unwind(AssertUnwindSafe(|| {
            polygon.union_with_fill_rule(&empty, FillRule::EvenOdd)
        }));
        odd += union.ok()?.unsigned_area();
    }
    if nonzero.unsigned_area() - odd <= TWICE_AREA {
        return None;
    }
    for hole in holes {
        let hole = area(hole, &[]).ok()?;
        check_crossings(&hole, 0.0, left, "a mask opening").ok()?;
        let hole = every_lobe(&hole).ok()?;
        nonzero = catch_unwind(AssertUnwindSafe(|| nonzero.difference(&hole))).ok()?;
    }
    // A slit leaves slivers that are no larger than the rounding: they are no part of the drawing.
    let real =
        |r: &LineString<f64>| Polygon::new(r.clone(), Vec::new()).unsigned_area() > TWICE_AREA;
    let pieces = nonzero.0.iter().filter(|p| real(p.exterior())).map(|p| {
        let holes = p.interiors().iter().filter(|r| real(r)).map(contour);
        (contour(p.exterior()), holes.collect())
    });
    Some(pieces.collect())
}
fn contour(r: &LineString<f64>) -> Contour {
    Contour {
        segments: r
            .0
            .windows(2)
            .filter_map(|w| {
                let (a, b) = (w.first()?, w.get(1)?);
                Some(Segment::Line {
                    from: Point { x: a.x, y: a.y },
                    to: Point { x: b.x, y: b.y },
                })
            })
            .collect(),
    }
}
// Circumscribed disks and stadiums keep every clearance at least its requested size.
fn stadium(from: Point, to: Point, radius: f64, outward: bool) -> Result<Area, ReadError> {
    let step = 2.0 * (radius / (radius + TOLERANCE)).clamp(0.0, 1.0).acos();
    let half = (std::f64::consts::PI / step.max(1e-9)).ceil().max(4.0) as usize;
    if half > 5_000 {
        return Err(invalid("pour arc sampling limit exceeded"));
    }
    let sampled_radius = if outward {
        radius / (std::f64::consts::PI / (2.0 * half as f64)).cos()
    } else {
        radius
    };
    let direction = (to.y - from.y).atan2(to.x - from.x);
    let mut coords = Vec::new();
    for (at, start) in [
        (to, direction - std::f64::consts::FRAC_PI_2),
        (from, direction + std::f64::consts::FRAC_PI_2),
    ] {
        // Exact tangent endpoints keep the two straight sides at the requested
        // distance. Half-step vertices circumscribe only the rounded caps.
        if outward {
            coords.push(Coord {
                x: at.x + radius * start.cos(),
                y: at.y + radius * start.sin(),
            });
        }
        for i in 0..=half {
            if outward && i == half {
                break;
            }
            let offset = if outward { 0.5 } else { 0.0 };
            let angle = start + std::f64::consts::PI * (i as f64 + offset) / half as f64;
            coords.push(Coord {
                x: at.x + sampled_radius * angle.cos(),
                y: at.y + sampled_radius * angle.sin(),
            });
        }
        if outward {
            let end = start + std::f64::consts::PI;
            coords.push(Coord {
                x: at.x + radius * end.cos(),
                y: at.y + radius * end.sin(),
            });
        }
    }
    Ok(MultiPolygon(vec![Polygon::new(
        LineString::new(coords),
        vec![],
    )]))
}

// Analytic, conservative bounds are computed once, without sampling curves.
fn contour_bounds(c: &Contour) -> Option<Rect<f64>> {
    let mut coords = Vec::new();
    for segment in &c.segments {
        match *segment {
            Segment::Line { from, to } => {
                coords.extend([(from.x, from.y), (to.x, to.y)]);
            }
            Segment::Arc { center, radius, .. } => {
                coords.extend([
                    (center.x - radius, center.y - radius),
                    (center.x + radius, center.y + radius),
                ]);
            }
        }
    }
    LineString::from(coords).bounding_rect()
}
fn grown(bounds: Rect<f64>, distance: f64) -> Rect<f64> {
    Rect::new(
        Coord {
            x: bounds.min().x - distance,
            y: bounds.min().y - distance,
        },
        Coord {
            x: bounds.max().x + distance,
            y: bounds.max().y + distance,
        },
    )
}
fn item_bounds(item: &CopperItem) -> Option<Rect<f64>> {
    let (at, radius) = match item {
        CopperItem::Track {
            from, to, width, ..
        } => {
            return Some(grown(
                Rect::new(
                    Coord {
                        x: from.x,
                        y: from.y,
                    },
                    Coord { x: to.x, y: to.y },
                ),
                *width / 2.0,
            ));
        }
        CopperItem::TrackArc {
            center,
            radius,
            width,
            ..
        } => (*center, radius + width / 2.0),
        CopperItem::Via { at, diameter, .. } => (*at, diameter / 2.0),
        CopperItem::Pad {
            at,
            size_x,
            size_y,
            inner,
            ..
        } => {
            // An inner ring can be wider than the saved pad.
            let reach = inner
                .iter()
                .flat_map(|(_, contours)| contours)
                .flat_map(|contour| &contour.segments)
                .fold(size_x.hypot(*size_y) / 2.0, |most, s| match s {
                    Segment::Arc { radius, .. } => most.max(*radius),
                    Segment::Line { .. } => most,
                });
            (*at, reach)
        }
        CopperItem::PolygonPad { shapes, inner, .. } => {
            let coords: Vec<_> = shapes
                .iter()
                .chain(inner.iter().flat_map(|(_, contours)| contours))
                .filter_map(contour_bounds)
                .flat_map(|r| [r.min(), r.max()])
                .collect();
            return LineString::new(coords).bounding_rect();
        }
        CopperItem::Region { contour, .. } => return contour_bounds(contour),
    };
    Some(Rect::new(
        Coord {
            x: at.x - radius,
            y: at.y - radius,
        },
        Coord {
            x: at.x + radius,
            y: at.y + radius,
        },
    ))
}
fn on_layer(item: &CopperItem, layer: usize, board: &Board) -> bool {
    match item {
        CopperItem::Via { layers, .. } => layers.is_none_or(|(a, b)| (a..=b).contains(&layer)),
        CopperItem::Pad { layer: l, .. } | CopperItem::PolygonPad { layer: l, .. } => {
            *l == layer
                || board
                    .layers
                    .get(*l)
                    .is_some_and(|l| l.name == "all copper layers")
        }
        CopperItem::Track { layer: l, .. }
        | CopperItem::TrackArc { layer: l, .. }
        | CopperItem::Region { layer: l, .. } => *l == layer,
    }
}
// Stroke sampled boundaries with circumscribed capsules instead of relying on
// the offset engine's default round-join resolution. The extra tolerance covers
// the chord error of sampled input curves.
fn stroke(line: &LineString<f64>, radius: f64) -> Result<Area, ReadError> {
    let mut pieces = Vec::new();
    let mut vertices = 0usize;
    for pair in line.0.windows(2) {
        if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
            append(
                &mut pieces,
                &mut vertices,
                stadium(
                    Point { x: a.x, y: a.y },
                    Point { x: b.x, y: b.y },
                    radius,
                    true,
                )?,
            )?;
        }
    }
    batch(pieces)
}
fn expanded(shape: Area, distance: f64) -> Result<Area, ReadError> {
    let mut pieces = Vec::new();
    let mut vertices = 0usize;
    for polygon in &shape.0 {
        for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()) {
            append(
                &mut pieces,
                &mut vertices,
                stroke(ring, distance + TOLERANCE)?,
            )?;
        }
    }
    append(&mut pieces, &mut vertices, shape)?;
    batch(pieces)
}
fn append(
    pieces: &mut Vec<Polygon<f64>>,
    vertices: &mut usize,
    shape: Area,
) -> Result<(), ReadError> {
    for p in &shape.0 {
        for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
            *vertices = vertices
                .checked_add(ring.0.len())
                .filter(|n| *n <= VERTICES)
                .ok_or_else(|| invalid("pour vertex limit exceeded"))?;
        }
    }
    pieces.extend(shape.0);
    Ok(())
}

fn geometry(
    item: &CopperItem,
    layer: usize,
    board: &Board,
    grow: f64,
    outward: bool,
) -> Result<Option<Area>, ReadError> {
    // A through pad's own copper on an inner layer. This reader makes only circles there.
    if let CopperItem::Pad { inner, .. } | CopperItem::PolygonPad { inner, .. } = item {
        let ring = inner
            .iter()
            .find(|(l, _)| *l == layer)
            .and_then(|(_, contours)| contours.first())
            .and_then(|contour| contour.segments.first());
        if let Some(Segment::Arc { center, radius, .. }) = ring {
            return Ok(Some(stadium(*center, *center, *radius + grow, outward)?));
        }
    }
    Ok(match item {
        CopperItem::Track {
            layer: l,
            from,
            to,
            width,
            ..
        } if *l == layer => Some(if outward {
            stadium(*from, *to, *width / 2.0 + grow, true)?
        } else {
            LineString::from(vec![(from.x, from.y), (to.x, to.y)]).buffer(*width / 2.0)
        }),
        CopperItem::TrackArc {
            layer: l,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } if *l == layer => {
            let line = points(&Contour {
                segments: vec![Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                }],
            })?;
            Some(if outward {
                stroke(&line, *width / 2.0 + grow + TOLERANCE)?
            } else {
                line.buffer(*width / 2.0)
            })
        }
        CopperItem::Via {
            at,
            diameter,
            layers,
            ..
        } if layers.is_none_or(|(a, b)| (a..=b).contains(&layer)) => {
            Some(stadium(*at, *at, *diameter / 2.0 + grow, outward)?)
        }
        CopperItem::Pad {
            layer: l,
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            ..
        } if *l == layer
            || board
                .layers
                .get(*l)
                .is_some_and(|l| l.name == "all copper layers") =>
        {
            let (sx, sy) = (*size_x, *size_y);
            if matches!(shape, PadShape::Round) {
                return Ok(Some(stadium(*at, *at, sx / 2.0 + grow, outward)?));
            }
            let r = match shape {
                PadShape::Round => sx.min(sy) / 2.0,
                PadShape::Oval => sx.min(sy) / 2.0,
                PadShape::RoundedRectangle { radius_ratio } => sx.min(sy) * radius_ratio,
                _ => 0.0,
            };
            let mut coords = Vec::new();
            for (x, y) in [
                (-sx / 2.0 + r, -sy / 2.0 + r),
                (sx / 2.0 - r, -sy / 2.0 + r),
                (sx / 2.0 - r, sy / 2.0 - r),
                (-sx / 2.0 + r, sy / 2.0 - r),
            ] {
                let p = copper::transform(Point { x, y }, *at, *rotation_deg, false);
                coords.push(Coord { x: p.x, y: p.y });
            }
            // Buffer a center line for stadiums/discs; a reduced rectangle otherwise.
            if sx <= 2.0 * r + 1e-12 || sy <= 2.0 * r + 1e-12 {
                coords.dedup();
                if coords.len() == 1 {
                    Some(stadium(*at, *at, r + grow, outward)?)
                } else {
                    Some(if outward {
                        stroke(&LineString::new(coords), r + grow)?
                    } else {
                        LineString::new(coords).buffer(r)
                    })
                }
            } else {
                Some({
                    let shape = MultiPolygon(vec![Polygon::new(LineString::new(coords), vec![])]);
                    if outward {
                        expanded(shape, r + grow)?
                    } else {
                        shape.buffer(r)
                    }
                })
            }
        }
        CopperItem::PolygonPad {
            layer: l, shapes, ..
        } if *l == layer
            || board
                .layers
                .get(*l)
                .is_some_and(|l| l.name == "all copper layers") =>
        {
            let mut pieces = Vec::new();
            let mut vertices = 0usize;
            for c in shapes {
                append(&mut pieces, &mut vertices, area(c, &[])?)?;
            }
            let result = batch(pieces)?;
            Some(if outward {
                expanded(result, grow)?
            } else {
                result
            })
        }
        _ => None,
    })
}

pub(super) fn draw(
    saved: Vec<(String, Attrs, Vec<Attrs>)>,
    ids: &[u8],
    rules: &Attrs,
    settings: Settings,
    copied: &mut crate::NameCopies,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    if saved.is_empty() {
        unkept_settings(&settings.pads, out);
        return Ok(());
    }
    fill(saved, ids, rules, settings, copied, out)
}
/// Counts the pads whose own thermal setting no zone holds. A fill still honors it.
fn unkept_settings(pads: &thermal::Pads, out: &mut ReadOutcome) {
    let count = pads
        .iter()
        .filter(|(index, pad)| pad.off && !out.board.zone_settings.pads.contains_key(index))
        .count();
    if count > 0 {
        note(
            &mut out.notes,
            Severity::Warning,
            format!("{count} pad(s) with a thermal setting of their own: the setting was omitted"),
        );
    }
}

/// Whether a polygon loses its islands without a connection: as its `orphans` says, or as the
/// program did when it says nothing.
fn leaves_out_islands(orphans: Option<&String>, unsaid: Islands) -> bool {
    orphans.map_or(unsaid.removes(), |v| v == "no")
}
fn fill(
    mut saved: Vec<(String, Attrs, Vec<Attrs>)>,
    ids: &[u8],
    rules: &Attrs,
    settings: Settings,
    copied: &mut crate::NameCopies,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    let unsaid = settings.islands;
    if !settings.measured_pen {
        note(
            &mut out.notes,
            Severity::Info,
            format!("Polygon fill pen behavior is unmeasured for saved Eagle version {}; we assume a round pen of the polygon's own width, as in measured versions", settings.version),
        );
    }
    let mut clearance: f64 = 0.0;
    for key in [
        "mdWireWire",
        "mdWirePad",
        "mdWireVia",
        "mdPadPad",
        "mdPadVia",
        "mdViaVia",
    ] {
        if let Some(v) = rules.get(key) {
            let value = copper::rule_length(v)?;
            if value < 0.0 {
                return Err(invalid("negative copper clearance"));
            }
            clearance = clearance.max(value);
        }
    }
    let edge = rules
        .get("mdCopperDimension")
        .map(|v| copper::rule_length(v))
        .transpose()?;
    if edge.is_some_and(|v| v < 0.0) {
        return Err(invalid("negative board clearance"));
    }
    if out.board.outline.outer.segments.is_empty() {
        note(
            &mut out.notes,
            Severity::Warning,
            "Polygon fills could not be clipped: no board outline",
        );
    }
    let copper_bounds: Vec<_> = out.board.copper.iter().map(item_bounds).collect();
    let graphic_bounds: Vec<_> = out
        .board
        .graphics
        .iter()
        .map(|g| match g {
            Graphic::Area { contour, .. } => contour_bounds(contour),
            Graphic::Path { contour, width, .. } => {
                contour_bounds(contour).map(|r| grown(r, *width / 2.0))
            }
            _ => None,
        })
        .collect();
    // Smaller rank wins. Stable order gives deterministic handling of equal ranks.
    saved.sort_by_key(|(_, a, _)| {
        a.get("rank")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(1)
    });
    if clearance > 0.0 {
        note(&mut out.notes, Severity::Info, "Polygon clearance conservatively uses the largest saved copper rule for every obstacle");
    }
    let mut previous: Vec<Earlier> = Vec::new();
    let mut drawn: Vec<Drawn> = Vec::new();
    let mut spent = 0usize;
    let mut grown_shapes = Grown::default();
    let thermal_rule = thermal::Rule::new(rules);
    let checks = Work::new();
    // Only polygons that we try to fill count against the limit, not those left out by style.
    let mut attempted = 0usize;
    let mut crossings = CrossingBudget::default();
    // The board's outline clips every pour, and its crossings are counted once.
    let mut outline_checked = false;
    let cutouts = cutout::take(&mut saved, ids, out);
    let walls = &settings.walls;
    walls.notes(&mut out.notes);
    // The strips along the outline are the same for every pour.
    let mut strips: Option<Option<Area>> = None;
    for (net, a, vertices) in saved {
        let get = |k: &str| {
            a.get(k)
                .map(String::as_str)
                .ok_or_else(|| invalid(format!("missing polygon {k}")))
        };
        let id: u8 = get("layer")?.parse().map_err(invalid)?;
        let Some(layer) = ids.iter().position(|v| *v == id) else {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!(
                    "Polygon net {} on unavailable layer {id} omitted",
                    short(&net)
                ),
            );
            continue;
        };
        let width = num(get("width")?)?;
        let isolate = a.get("isolate").map(|v| num(v)).transpose()?.unwrap_or(0.0);
        let rank = a
            .get("rank")
            .map(|v| v.parse::<u8>().map_err(invalid))
            .transpose()?
            .unwrap_or(1);
        if width < 0.0 || !(1..=6).contains(&rank) || isolate < 0.0 {
            return Err(invalid("invalid polygon attributes"));
        }
        let isolate = isolate.max(clearance);
        if let Some(spacing) = a.get("spacing") {
            if num(spacing)? < 0.0 {
                return Err(invalid("negative polygon spacing"));
            }
        }
        let style = a.get("pour").map(String::as_str).unwrap_or("solid");
        match style {
            "solid" => (),
            "hatch" => note(
                &mut out.notes,
                Severity::Warning,
                format!("Polygon net {}: hatch rendered solid; grid orientation and origin are not established by the test boards, so spacing is not drawn", short(&net)),
            ),
            _ => {
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!("Polygon net {}: unsupported pour style omitted", short(&net)),
                );
                continue;
            }
        }
        let pour_index = attempted;
        attempted = attempted.saturating_add(1);
        // Where the pour's outline crosses itself.
        let mut crossed = None;
        // Whether a pour of another net that goes first shares some of its area.
        let mut behind = false;
        let computed = catch_unwind(AssertUnwindSafe(|| -> Result<_, ReadError> {
            if pour_index >= 256 {
                return Err(invalid("pour count limit exceeded"));
            }
            let shapes = copper::shape(
                "polygon",
                &a,
                &vertices,
                layer,
                Point { x: 0.0, y: 0.0 },
                0.0,
                false,
                "",
            )?;
            let Some(Graphic::Area { contour: c, .. }) = shapes.first() else {
                return Err(invalid("polygon has no area"));
            };
            let mut shape = area(c, &[])?;
            // What other pours lose to this one is widened by up to its isolation.
            let widest = (width / 2.0).max(isolate);
            crossed = check_crossings(&shape, widest, &mut crossings, "its outline")?;
            if crossed.is_some() {
                shape = every_lobe(&shape)?;
            }
            let pen = checked(shape.buffer(width / 2.0))?;
            // A zone has one outline that does not cross itself.
            let boundary = if width >= MIN_ZONE_WIDTH && crossed.is_none() {
                sharp_edge(c, width / 2.0).ok().flatten()
            } else {
                None
            };
            let mut result = pen.clone();
            let Some(bounds) = result.bounding_rect() else {
                return Err(invalid("empty polygon geometry"));
            };
            if !out.board.outline.outer.segments.is_empty() {
                let board = area(&out.board.outline.outer, &out.board.outline.cutouts)?;
                let margin = edge.unwrap_or(0.0);
                if !outline_checked {
                    let what = "the board outline, which clips it,";
                    check_crossings(&board, margin, &mut crossings, what)?;
                    outline_checked = true;
                }
                let mut board = board.buffer(-margin);
                if strips.is_none() {
                    strips = Some(walls.strips(margin)?);
                }
                if let Some(Some(strips)) = &strips {
                    board = checked(board.difference(strips))?;
                }
                result = checked(result.intersection(&board))?;
            }
            let mut work = 0usize;
            let mut obstacles = Vec::new();
            // Only islands that may be left out are looked at for what connects them.
            let remove_islands = leaves_out_islands(a.get("orphans"), unsaid);
            let mut anchors = Vec::new();
            let mut earlier = Vec::new();
            let thermals = a.get("thermals").is_none_or(|v| v != "no");
            let mut joints = Vec::new();
            let mut obstacle_vertices = 0usize;
            let mut anchor_vertices = 0usize;
            let mut count = || -> Result<(), ReadError> {
                work = work.saturating_add(1);
                if work > OPERATIONS {
                    return Err(invalid("pour operation limit exceeded"));
                }
                Ok(())
            };
            for (index, (graphic, cached)) in
                out.board.graphics.iter().zip(&graphic_bounds).enumerate()
            {
                let key = (Source::Graphic, index, layer, isolate);
                if !cached.is_some_and(|r| grown(r, isolate + TOLERANCE).intersects(&bounds)) {
                    continue;
                }
                let shape = match graphic {
                    Graphic::Area {
                        layer: l,
                        contour,
                        holes,
                        ..
                    } if *l == layer => {
                        count()?;
                        grown_shapes.get(key, || {
                            let shape = area(contour, holes)?;
                            let what = "a copper area in it";
                            check_crossings(&shape, isolate, &mut crossings, what)?;
                            Ok(Some(expanded(shape, isolate)?))
                        })?
                    }
                    Graphic::Path {
                        layer: l,
                        contour,
                        width,
                        ..
                    } if *l == layer => {
                        count()?;
                        grown_shapes.get(key, || {
                            let radius = *width / 2.0 + isolate + TOLERANCE;
                            Ok(Some(stroke(&points(contour)?, radius)?))
                        })?
                    }
                    _ => None,
                };
                if let Some(shape) = shape {
                    append(&mut obstacles, &mut obstacle_vertices, shape)?;
                }
            }
            for (index, (item, cached)) in out.board.copper.iter().zip(&copper_bounds).enumerate() {
                let same = item.net() == Some(net.as_str());
                let grow = if same { 0.0 } else { isolate };
                // A relief also reaches into the pour from a pad just outside it.
                let near = match thermal_rule.gap {
                    Some(gap) if same && thermals => gap,
                    _ => grow,
                };
                if !on_layer(item, layer, &out.board)
                    || !cached.is_some_and(|r| grown(r, near + TOLERANCE).intersects(&bounds))
                {
                    continue;
                }
                count()?;
                // A straight track, a via, and a round pad are made as fast as they are found.
                let slow = matches!(
                    item,
                    CopperItem::TrackArc { .. }
                        | CopperItem::Pad { .. }
                        | CopperItem::PolygonPad { .. }
                );
                let shape = if slow && !same {
                    grown_shapes.get((Source::Copper, index, layer, grow), || {
                        geometry(item, layer, &out.board, grow, true)
                    })?
                } else {
                    geometry(item, layer, &out.board, grow, !same)?
                };
                if let Some(shape) = shape {
                    if same {
                        if thermals {
                            let under = thermal::Under {
                                layer,
                                width,
                                pen: &result,
                                board: &out.board,
                            };
                            let join = thermal_rule.join(index, &under, &settings.pads, &checks)?;
                            if let Some((joint, cut)) = join {
                                joints.push(joint);
                                if let Some(cut) = cut {
                                    append(&mut obstacles, &mut obstacle_vertices, cut)?;
                                }
                            }
                        }
                        if remove_islands {
                            append(&mut anchors, &mut anchor_vertices, shape)?;
                        }
                    } else {
                        append(&mut obstacles, &mut obstacle_vertices, shape)?;
                    }
                }
            }
            for (index, before) in previous.iter().enumerate() {
                // The larger of the two isolations parts the two pours.
                let apart = isolate.max(before.isolate);
                if before.layer != layer
                    || !before
                        .pen
                        .bounding_rect()
                        .is_some_and(|b| grown(b, apart + TOLERANCE).intersects(&bounds))
                {
                    continue;
                }
                if before.net == net {
                    count()?;
                    if remove_islands {
                        earlier.push(&before.inked);
                    }
                } else if before.rank < rank {
                    count()?;
                    behind = behind
                        || checked(pen.intersection(&before.pen))?.unsigned_area() > TOLERANCE;
                    let shape = grown_shapes.get((Source::Fill, index, layer, apart), || {
                        Ok(Some(expanded(before.pen.clone(), apart)?))
                    })?;
                    if let Some(shape) = shape {
                        append(&mut obstacles, &mut obstacle_vertices, shape)?;
                    }
                }
            }
            spent = spent
                .saturating_add(obstacle_vertices)
                .saturating_add(anchor_vertices);
            if spent > TOTAL_VERTICES {
                return Err(invalid("vertex limit of all pours together exceeded"));
            }
            if !obstacles.is_empty() {
                result = checked(result.difference(&batch(obstacles)?))?;
            }
            // Thermal spokes are part of the pour, so the cutouts are taken out after them.
            let (cut, cutout_vertices) = cutouts.cut(layer, result)?;
            result = cut;
            spent = spent.saturating_add(cutout_vertices);
            if spent > TOTAL_VERTICES {
                return Err(invalid("vertex limit of all pours together exceeded"));
            }
            let before_pen = if style == "solid"
                && width > 0.0
                && pen.unsigned_area() - result.unsigned_area() > SHARED
            {
                let fitted = pen::fit(&result, width)?;
                let lost = (result.unsigned_area() - fitted.unsigned_area()).max(0.0);
                if lost > SHARED {
                    note(
                        &mut out.notes,
                        Severity::Info,
                        format!("Polygon net {net} on layer {id}: {lost:.6} mm2 omitted where the {width:.6} mm fill pen does not fit"),
                    );
                    for p in &result.0 {
                        for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
                            spent = spent.saturating_add(ring.0.len());
                        }
                    }
                    if spent > TOTAL_VERTICES {
                        return Err(invalid("vertex limit of all pours together exceeded"));
                    }
                    Some(std::mem::replace(&mut result, fitted))
                } else {
                    None
                }
            } else {
                None
            };
            if remove_islands {
                let anchors = batch(anchors)?;
                let anchors = with_bounds(&anchors);
                let earlier: Vec<_> = earlier
                    .into_iter()
                    .flat_map(|fill| &fill.0)
                    .filter_map(|p| Some((p, p.bounding_rect()?)))
                    .collect();
                let before = result.0.len();
                for p in std::mem::take(&mut result.0) {
                    if meets_any(&p, &anchors, &checks)? || meets_any(&p, &earlier, &checks)? {
                        result.0.push(p);
                    }
                }
                if result.0.len() != before {
                    let count = before.saturating_sub(result.0.len());
                    // The program's own exports lack them too, so nothing of the board is lost.
                    let (severity, why) = match (a.get("orphans"), unsaid) {
                        (None, Islands::Remove) => (Severity::Info, ", as the program leaves them out"),
                        (None, _) => (
                            Severity::Info,
                            "; we assume that this version of the program leaves them out, as versions 7 and 9 do",
                        ),
                        _ => (Severity::Dropped, ""),
                    };
                    note(
                        &mut out.notes,
                        severity,
                        format!("Polygon net {net}: {count} unconnected islands omitted{why}"),
                    );
                }
            }
            Ok((result, pen, boundary, before_pen, joints))
        }));
        let (result, pen, boundary, before_pen, joints) = match computed {
            Ok(Ok(computed)) => computed,
            failure => {
                let reason = match failure {
                    Ok(Err(error)) => error.to_string(),
                    _ => "polygon geometry engine panicked".to_string(),
                };
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!(
                        "Polygon net {} on layer {id} omitted: {reason}",
                        short(&net)
                    ),
                );
                continue;
            }
        };
        if let Some(at) = crossed {
            note(
                &mut out.notes,
                Severity::Warning,
                format!(
                    "Polygon net {} on layer {id}: its outline crosses itself near ({:.3}, {:.3}) \
                     mm, so every area it goes around is filled. How EAGLE fills such an outline \
                     is not known to us: check the copper there",
                    short(&net),
                    at.x,
                    at.y
                ),
            );
        }
        // Its whole drawn area also reserves any neck the connection safeguard may retain.
        previous.push(Earlier {
            layer,
            net: net.clone(),
            rank,
            isolate,
            pen: pen.clone(),
            inked: result.clone(),
        });
        let fixed = if style == "hatch" {
            Some(Fixed::Hatched)
        } else if width < MIN_ZONE_WIDTH {
            Some(Fixed::NoWidth)
        } else if isolate <= 0.0 {
            Some(Fixed::NoClearance)
        } else if boundary.is_none() {
            Some(Fixed::Boundary)
        } else {
            None
        };
        drawn.push(Drawn {
            layer,
            net,
            rank,
            width,
            isolate,
            gap: thermal_rule
                .gap
                .filter(|_| a.get("thermals").is_none_or(|v| v != "no")),
            joints,
            remove_islands: leaves_out_islands(a.get("orphans"), unsaid),
            behind,
            pen,
            boundary,
            fill: result,
            before_pen,
            items: Vec::new(),
            fixed,
        });
    }
    pen::connections(&mut drawn, &out.board, &mut out.notes);
    keep_apart(&mut drawn, ids, &out.board, &mut out.notes);
    for d in &mut drawn {
        for p in &d.fill.0 {
            copied.add(d.net.len())?;
            d.items.push(out.board.copper.len());
            out.board.copper.push(CopperItem::Region {
                layer: d.layer,
                contour: contour(p.exterior()),
                holes: p.interiors().iter().map(contour).collect(),
                net: Some(d.net.clone()),
            });
        }
    }
    thermal::report(&drawn, thermal_rule, &out.board, &mut out.notes);
    let edge = edge.unwrap_or(0.0) + walls.widest();
    zones(drawn, edge, &settings.pads, out);
    unkept_settings(&settings.pads, out);
    Ok(())
}

/// A name in a note that can hold several, such as one about two nets, of which there can be one
/// for each pair of pours.
pub(super) fn short(net: &str) -> &str {
    net.char_indices()
        .nth(200)
        .and_then(|(end, _)| net.get(..end))
        .unwrap_or(net)
}

/// The distance of a point from a line segment.
fn off(point: Coord<f64>, line: Line<f64>) -> f64 {
    let (dx, dy) = (line.end.x - line.start.x, line.end.y - line.start.y);
    let (px, py) = (point.x - line.start.x, point.y - line.start.y);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 {
        ((px * dx + py * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - along * dx).hypot(py - along * dy)
}

/// Whether two line segments come closer than `distance`.
fn closer(a: Line<f64>, b: Line<f64>, distance: f64) -> bool {
    a.intersects(&b)
        || [
            off(a.start, b),
            off(a.end, b),
            off(b.start, a),
            off(b.end, a),
        ]
        .iter()
        .any(|gap| *gap < distance)
}

/// Whether an edge of `other` comes closer than `distance` to an edge of one of the `pieces`.
/// Each edge is compared only with those in the cells of the grid near it.
fn near_edges(
    pieces: &[Piece<'_>],
    other: &Area,
    distance: f64,
    work: &Work,
) -> Result<bool, ReadError> {
    for polygon in &other.0 {
        for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()) {
            for line in ring.lines() {
                let reach = grown(line.bounding_rect(), distance);
                for piece in pieces {
                    work.spend(1)?;
                    if !reach.intersects(&piece.bounds) {
                        continue;
                    }
                    for key in piece.cells(reach) {
                        let edges = piece.edges.get(&key).map_or(&[][..], Vec::as_slice);
                        work.spend(edges.len().saturating_add(1))?;
                        if edges.iter().any(|edge| closer(line, *edge, distance)) {
                            return Ok(true);
                        }
                    }
                }
            }
        }
    }
    Ok(false)
}

/// Two fills of one rank and different nets that overlap or touch, and what each loses.
struct Meeting {
    first: usize,
    second: usize,
    distance: f64,
    /// Around the first fill and the second, as far as the copper of the other must stay.
    around: [Area; 2],
    /// The middle of the largest place where they meet, and how many places there are.
    place: (Coord<f64>, usize),
    /// The copper that the two lose, in mm².
    lost: f64,
}

/// The middle of the box around the largest polygon of an area, and the number of polygons.
fn place(area: &Area) -> Option<(Coord<f64>, usize)> {
    let largest = area
        .0
        .iter()
        .max_by(|a, b| a.unsigned_area().total_cmp(&b.unsigned_area()))?;
    let bounds = largest.bounding_rect()?;
    Some((bounds.center(), area.0.len()))
}

/// The gap between two fills that meet: each loses what is within `distance` of the other.
/// Both are measured before either is cut, so neither gives way to the other.
fn meeting(
    drawn: &[Drawn],
    first: usize,
    second: usize,
    distance: f64,
    spent: &mut usize,
) -> Result<Meeting, ReadError> {
    let (Some(a), Some(b)) = (drawn.get(first), drawn.get(second)) else {
        return Err(invalid("missing pour"));
    };
    let around = [
        expanded(a.fill.clone(), distance)?,
        expanded(b.fill.clone(), distance)?,
    ];
    for polygon in around.iter().flat_map(|area| &area.0) {
        for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()) {
            *spent = spent.saturating_add(ring.0.len());
        }
    }
    if *spent > TOTAL_VERTICES {
        return Err(invalid("vertex limit of all gaps together exceeded"));
    }
    let [around_a, around_b] = &around;
    let from_a = checked(a.fill.intersection(around_b))?;
    let from_b = checked(b.fill.intersection(around_a))?;
    let shared = checked(a.fill.intersection(&b.fill))?;
    let place = place(&shared)
        .or_else(|| place(&from_a))
        .or_else(|| place(&from_b))
        .ok_or_else(|| invalid("no place where the pours meet"))?;
    Ok(Meeting {
        first,
        second,
        distance,
        lost: from_a.unsigned_area() + from_b.unsigned_area(),
        around,
        place,
    })
}

/// Which pairs of fills of two nets with one rank overlap or touch. Each pair that only comes
/// closer than the clearance that one of the two states gets its note here, and keeps its
/// copper. A pair whose outlines meet and that cannot be compared counts as meeting.
fn meetings(
    drawn: &[Drawn],
    ids: &[u8],
    notes: &mut Vec<Note>,
    work: &Work,
) -> Vec<(usize, usize, f64)> {
    let mut found = Vec::new();
    let mut unchecked = 0usize;
    for (i, a) in drawn.iter().enumerate() {
        let Some(bounds) = a.fill.bounding_rect() else {
            continue;
        };
        let mut pieces: Option<Vec<Piece<'_>>> = None;
        for (j, b) in drawn.iter().enumerate().skip(i.saturating_add(1)) {
            // To a ten-thousandth of a millimeter, so that the note reads as the source does.
            let distance = (a.isolate.max(b.isolate) * 1e4).round() / 1e4;
            if a.layer != b.layer
                || a.rank != b.rank
                || a.net == b.net
                || !b
                    .fill
                    .bounding_rect()
                    .is_some_and(|r| grown(r, distance.max(TOLERANCE)).intersects(&bounds))
            {
                continue;
            }
            // A fill lies within its pen, so only pens that meet can hold shared copper.
            let outlines = pens_meet(&a.pen, &b.pen, work);
            let compared = catch_unwind(AssertUnwindSafe(|| -> Result<_, ReadError> {
                if outlines {
                    // Taking the shared area reads every vertex of both fills.
                    work.overlap(vertex_count(&a.fill).saturating_add(vertex_count(&b.fill)))?;
                }
                let pieces =
                    pieces.get_or_insert_with(|| a.fill.0.iter().filter_map(Piece::new).collect());
                let meets = (outlines && a.fill.intersection(&b.fill).unsigned_area() > SHARED)
                    || near_edges(pieces, &b.fill, TOLERANCE, work)?;
                let close = !meets && near_edges(pieces, &b.fill, distance - TOLERANCE, work)?;
                Ok((meets, close))
            }));
            let (meets, close) = match compared {
                Ok(Ok(compared)) => compared,
                _ if outlines => (true, false),
                _ => {
                    unchecked = unchecked.saturating_add(1);
                    continue;
                }
            };
            if meets {
                found.push((i, j, distance));
            }
            if !close {
                continue;
            }
            let source = if outlines {
                "and their outlines overlap in the source file"
            } else {
                "though their outlines do not overlap in the source file"
            };
            let id = ids.get(a.layer).copied().unwrap_or_default();
            note(
                notes,
                Severity::Warning,
                format!(
                    "Polygon nets {} and {} on layer {id}: their copper comes closer than the {distance} mm clearance that the source file states. Both polygons have one rank, so neither gives way, {source}; check them",
                    short(&a.net), short(&b.net)
                ),
            );
        }
    }
    if unchecked > 0 {
        note(
            notes,
            Severity::Warning,
            format!("{unchecked} pair(s) of polygons of one rank and different nets were not compared: whether their copper comes too close is unknown"),
        );
    }
    found
}

/// Leaves a gap where fills of two nets with one rank overlap or touch, since copper there would
/// short the nets, and says where the gap cuts a net apart. Other fills are not changed.
fn keep_apart(drawn: &mut [Drawn], ids: &[u8], board: &Board, notes: &mut Vec<Note>) {
    let work = Work::new();
    let pairs = meetings(drawn, ids, notes, &work);
    if pairs.is_empty() {
        return;
    }
    let mut spent = 0usize;
    let mut gaps = Vec::new();
    // Pours whose gap cannot be computed are left out: we write no copper that we know shorts.
    let mut omitted = BTreeSet::new();
    for (i, j, distance) in pairs {
        let gap = catch_unwind(AssertUnwindSafe(|| {
            meeting(drawn, i, j, distance, &mut spent)
        }));
        match gap {
            Ok(Ok(gap)) => gaps.push(gap),
            _ => omitted.extend([i, j]),
        }
    }
    let mut around: BTreeMap<usize, Vec<Polygon<f64>>> = BTreeMap::new();
    for gap in &gaps {
        let [first, second] = &gap.around;
        around
            .entry(gap.first)
            .or_default()
            .extend(second.0.iter().cloned());
        around
            .entry(gap.second)
            .or_default()
            .extend(first.0.iter().cloned());
    }
    let mut cut = BTreeMap::new();
    for (i, shapes) in around {
        let Some(d) = drawn.get(i) else {
            continue;
        };
        let left = catch_unwind(AssertUnwindSafe(|| -> Result<_, ReadError> {
            let mut left = checked(d.fill.difference(&batch(shapes)?))?;
            left.0.retain(|p| p.unsigned_area() > SHARED);
            Ok(left)
        }));
        match left {
            Ok(Ok(left)) => {
                cut.insert(i, left);
            }
            _ => {
                omitted.insert(i);
            }
        }
    }
    for &i in &omitted {
        let Some(d) = drawn.get(i) else {
            continue;
        };
        let id = ids.get(d.layer).copied().unwrap_or_default();
        note(
            notes,
            Severity::Dropped,
            format!(
                "Polygon net {} on layer {id} omitted: its area overlaps one of another net in the source file, and the gap between them could not be computed",
                d.net
            ),
        );
        cut.insert(i, MultiPolygon(Vec::new()));
    }
    for gap in gaps {
        if omitted.contains(&gap.first) || omitted.contains(&gap.second) {
            continue;
        }
        let (Some(a), Some(b)) = (drawn.get(gap.first), drawn.get(gap.second)) else {
            continue;
        };
        let id = ids.get(a.layer).copied().unwrap_or_default();
        let (at, places) = gap.place;
        let more = if places > 1 {
            format!(" and at {} more place(s)", places.saturating_sub(1))
        } else {
            String::new()
        };
        note(
            notes,
            Severity::Warning,
            format!(
                "Polygon nets {} and {} on layer {id}: these two areas overlap in the source file. We left a gap of at least {} mm between them near ({:.3}, {:.3}) mm{more}, which takes {:.3} mm2 of copper out of the two; please check this place before making the board",
                short(&a.net), short(&b.net), gap.distance, at.x, at.y, gap.lost
            ),
        );
    }
    // The fills as they were, to compare what each net joins with them and with the gaps.
    let nets: BTreeSet<String> = cut
        .keys()
        .filter_map(|&i| drawn.get(i).map(|d| d.net.clone()))
        .collect();
    for net in nets {
        let checked = catch_unwind(AssertUnwindSafe(|| {
            cut_apart(drawn, &mut cut, &net, board, &work)
        }));
        match checked {
            Ok(Ok((islands, parts))) => {
                if islands > 0 {
                    note(
                        notes,
                        Severity::Dropped,
                        format!("Polygon net {net}: {islands} unconnected islands omitted"),
                    );
                }
                if let Some(at) = parts.first() {
                    note(
                        notes,
                        Severity::Warning,
                        format!(
                            "Polygon net {net}: the gap cuts off {} part(s) of the net that this copper joined before, one at ({:.3}, {:.3}) mm; connect them before making the board",
                            parts.len(), at.x, at.y
                        ),
                    );
                }
            }
            _ => note(
                notes,
                Severity::Warning,
                format!("Polygon net {net}: whether the gap cuts a part of the net off was not checked; check its connections before making the board"),
            ),
        }
    }
    for (i, fill) in cut {
        if let Some(d) = drawn.get_mut(i) {
            d.fill = fill;
            d.fixed.get_or_insert(Fixed::EqualRank);
        }
    }
}

/// For one net: drops the islands that the gaps leave without a connection, where the polygon
/// asks for that, and finds what the net's copper joined before and no longer does. Returns the
/// number of islands dropped and a place in each part that is cut off.
fn cut_apart(
    drawn: &[Drawn],
    cut: &mut BTreeMap<usize, Area>,
    net: &str,
    board: &Board,
    work: &Work,
) -> Result<(usize, Vec<Coord<f64>>), ReadError> {
    let contacts = Contacts::new(board, net, work)?;
    let of_net: Vec<(usize, &Drawn)> = drawn
        .iter()
        .enumerate()
        .filter(|(_, d)| d.net == net)
        .collect();
    let mut dropped = 0usize;
    for &(i, d) in &of_net {
        if !d.remove_islands {
            continue;
        }
        let Some(left) = cut.get(&i) else {
            continue;
        };
        let under = contacts.under(d.layer, left)?;
        let mut kept = Vec::new();
        for (polygon, items) in left.0.iter().zip(under) {
            let mut anchored = !items.is_empty();
            for &(k, other) in &of_net {
                if anchored {
                    break;
                }
                if k != i && other.layer == d.layer {
                    work.spend(1)?;
                    let fill = cut.get(&k).unwrap_or(&other.fill);
                    let pieces: Vec<_> = fill
                        .0
                        .iter()
                        .filter_map(|p| Some((p, p.bounding_rect()?)))
                        .collect();
                    anchored = meets_any(polygon, &pieces, work)?;
                }
            }
            if anchored {
                kept.push(polygon.clone());
            } else {
                dropped = dropped.saturating_add(1);
            }
        }
        cut.insert(i, MultiPolygon(kept));
    }
    let mut before = Vec::new();
    let mut after = Vec::new();
    for &(i, d) in &of_net {
        before.push(Filled::new(&contacts, d.layer, &d.fill)?);
        after.push(Filled::new(
            &contacts,
            d.layer,
            cut.get(&i).unwrap_or(&d.fill),
        )?);
    }
    let before = roots(&contacts, &before.iter().collect::<Vec<_>>())?;
    let after = roots(&contacts, &after.iter().collect::<Vec<_>>())?;
    // The items of each group of before, by the group they are in now.
    let mut groups: BTreeMap<usize, BTreeMap<usize, Vec<usize>>> = BTreeMap::new();
    for (item, (&was, &is)) in before.iter().zip(&after).enumerate() {
        groups
            .entry(was)
            .or_default()
            .entry(is)
            .or_default()
            .push(item);
    }
    let mut places = Vec::new();
    for parts in groups.into_values() {
        let mut parts: Vec<Vec<usize>> = parts.into_values().collect();
        // The largest part stays; the others are cut off from it.
        parts.sort_by_key(|part| std::cmp::Reverse(part.len()));
        for part in parts.iter().skip(1) {
            let at = contacts
                .shapes
                .iter()
                .find(|shape| part.first() == Some(&shape.0))
                .map(|shape| shape.3.center());
            places.extend(at);
        }
    }
    Ok((dropped, places))
}

/// The edge of the pen's area with sharp corners: a refill rounds them again with half the
/// minimum width. `None` when it is not one boundary without holes.
fn sharp_edge(c: &Contour, radius: f64) -> Result<Option<Contour>, ReadError> {
    let style = BufferStyle::new(radius).line_join(LineJoin::Miter(0.5));
    let edge = checked(area(c, &[])?.buffer_with_style(style))?;
    Ok(match edge.0.as_slice() {
        [one] if one.interiors().is_empty() => Some(contour(one.exterior())),
        _ => None,
    })
}

/// Polygons of two nets with one rank that overlap have no fill order, so neither is a zone.
fn equal_ranks(drawn: &mut [Drawn]) {
    let work = Work::new();
    let mut tied = BTreeSet::new();
    for (i, a) in drawn.iter().enumerate() {
        for (j, b) in drawn.iter().enumerate().skip(i.saturating_add(1)) {
            if a.layer == b.layer
                && a.rank == b.rank
                && a.net != b.net
                && pens_meet(&a.pen, &b.pen, &work)
            {
                tied.extend([i, j]);
            }
        }
    }
    for (i, d) in drawn.iter_mut().enumerate() {
        if tied.contains(&i) {
            d.fixed.get_or_insert(Fixed::EqualRank);
        }
    }
}

/// No more than what a refill in KiCad gives for this polygon: its fill without a margin of
/// `extra` for the clearance that KiCad may add, away from the board's edge and from copper
/// text, and without what is narrower than the minimum width.
fn refilled(d: &Drawn, board: &Board, edge: f64, extra: f64) -> Result<Area, ReadError> {
    let mut left = d.fill.clone();
    let Some(bounds) = left.bounding_rect() else {
        return Ok(left);
    };
    if !board.outline.outer.segments.is_empty() {
        let inside = area(&board.outline.outer, &board.outline.cutouts)?
            .buffer(-edge.max(REFILL_EDGE_CLEARANCE));
        left = checked(left.intersection(&inside))?;
    }
    let mut texts = Vec::new();
    let mut vertices = 0usize;
    for text in board.texts.iter().filter(|t| t.layer == d.layer) {
        // More room than the letters of any anchor take.
        let radius = text.height * (text.content.chars().count() as f64 + 1.0);
        let at = Coord {
            x: text.at.x,
            y: text.at.y,
        };
        if grown(Rect::new(at, at), radius).intersects(&bounds) {
            append(
                &mut texts,
                &mut vertices,
                stadium(text.at, text.at, radius, true)?,
            )?;
        }
    }
    if !texts.is_empty() {
        left = checked(left.difference(&batch(texts)?))?;
    }
    let half = d.width / 2.0;
    checked(left.buffer(-(half + extra)).buffer(half))
}

/// The group of `i` among joined things.
fn root(parents: &mut [usize], mut i: usize) -> usize {
    while let Some(&next) = parents.get(i) {
        if next == i {
            break;
        }
        let skip = parents.get(next).copied().unwrap_or(next);
        if let Some(slot) = parents.get_mut(i) {
            *slot = skip;
        }
        i = skip;
    }
    i
}
fn join(parents: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parents, a), root(parents, b));
    if let Some(slot) = parents.get_mut(a) {
        *slot = b;
    }
}

/// One piece of a fill, with its edges in a grid, so that a small shape is compared only with
/// the edges near it.
struct Piece<'a> {
    polygon: &'a Polygon<f64>,
    bounds: Rect<f64>,
    cell: f64,
    edges: BTreeMap<(u16, u16), Vec<Line<f64>>>,
}

/// The most cells along one side of a piece's grid.
const CELLS: f64 = 128.0;
/// The most cells that the edges of a piece go into, on average.
const CELLS_PER_EDGE: usize = 16;

impl<'a> Piece<'a> {
    fn new(polygon: &'a Polygon<f64>) -> Option<Self> {
        let bounds = polygon.bounding_rect()?;
        let cell = (bounds.width().max(bounds.height()) / CELLS).max(0.5);
        let mut piece = Piece {
            polygon,
            bounds,
            cell,
            edges: BTreeMap::new(),
        };
        // An edge goes into every cell of its box, and that of a slanted one across the whole
        // piece holds them all. Larger cells keep the grid in proportion to the edges; with one
        // cell each edge is in it once.
        let lines = || {
            std::iter::once(polygon.exterior())
                .chain(polygon.interiors())
                .flat_map(LineString::lines)
        };
        let most = lines().count().saturating_mul(CELLS_PER_EDGE);
        for _ in 0..8 {
            let entries = lines().fold(0usize, |n, line| {
                let ((x0, x1), (y0, y1)) = piece.span(line.bounding_rect());
                let (wide, high) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
                let cells = usize::from(wide)
                    .saturating_add(1)
                    .saturating_mul(usize::from(high).saturating_add(1));
                n.saturating_add(cells)
            });
            if entries <= most {
                break;
            }
            piece.cell *= 2.0;
        }
        for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()) {
            for line in ring.lines() {
                for key in piece.cells(line.bounding_rect()) {
                    piece.edges.entry(key).or_default().push(line);
                }
            }
        }
        Some(piece)
    }

    /// The first and last cell that `area` reaches along each side of the grid.
    fn span(&self, area: Rect<f64>) -> ((u16, u16), (u16, u16)) {
        let (low, cell) = (self.bounds.min(), self.cell);
        let at = move |v: f64| (v / cell).floor().clamp(0.0, CELLS) as u16;
        (
            (at(area.min().x - low.x), at(area.max().x - low.x)),
            (at(area.min().y - low.y), at(area.max().y - low.y)),
        )
    }

    /// The cells of the grid that `area` reaches.
    fn cells(&self, area: Rect<f64>) -> impl Iterator<Item = (u16, u16)> {
        let ((x0, x1), (y0, y1)) = self.span(area);
        (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
    }

    /// Whether `shape` touches or overlaps this piece.
    fn touches(&self, shape: &Area, bounds: Rect<f64>, work: &Work) -> Result<bool, ReadError> {
        work.spend(1)?;
        if !bounds.intersects(&self.bounds) {
            return Ok(false);
        }
        let mut crossed = false;
        for key in self.cells(bounds) {
            let edges = self.edges.get(&key).map_or(&[][..], Vec::as_slice);
            work.spend(edges.len().saturating_add(1))?;
            if edges.iter().any(|line| shape.intersects(line)) {
                crossed = true;
                break;
            }
        }
        // With no edge in it, the shape lies wholly inside the piece or wholly outside.
        Ok(crossed
            || shape.0.iter().any(|p| {
                p.exterior()
                    .0
                    .first()
                    .is_some_and(|c| self.polygon.intersects(c))
            }))
    }

    /// Whether another polygon touches or overlaps this piece. Edges are compared with those
    /// near them, so that two large fills cost no more than what lies near their edges.
    fn meets(&self, other: &Polygon<f64>, work: &Work) -> Result<bool, ReadError> {
        for ring in std::iter::once(other.exterior()).chain(other.interiors()) {
            for line in ring.lines() {
                work.overlap(1)?;
                let reach = line.bounding_rect();
                if !reach.intersects(&self.bounds) {
                    continue;
                }
                for key in self.cells(reach) {
                    let edges = self.edges.get(&key).map_or(&[][..], Vec::as_slice);
                    work.overlap(edges.len().saturating_add(1))?;
                    if edges.iter().any(|edge| edge.intersects(&line)) {
                        return Ok(true);
                    }
                }
            }
        }
        // No edges meet: one lies wholly inside the other, or they are apart.
        let starts = |inner: &Polygon<f64>, outer: &Polygon<f64>| {
            let start = inner.exterior().0.first();
            start.is_some_and(|c| outer.intersects(c))
        };
        Ok(starts(other, self.polygon) || starts(self.polygon, other))
    }
}

/// The pieces of an area, each with its bounds.
fn with_bounds(area: &Area) -> Vec<(&Polygon<f64>, Rect<f64>)> {
    area.0
        .iter()
        .filter_map(|p| Some((p, p.bounding_rect()?)))
        .collect()
}

fn vertex_count(area: &Area) -> usize {
    area.0
        .iter()
        .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
        .fold(0usize, |n, ring| n.saturating_add(ring.0.len()))
}

/// Whether one of the `shapes` touches or overlaps a fill. True also when that takes too many
/// comparisons, since the answer only adds a warning.
fn any_meets(fill: &Area, shapes: &[Area], work: &Work) -> bool {
    let shapes: Vec<_> = shapes.iter().flat_map(with_bounds).collect();
    fill.0
        .iter()
        .any(|p| meets_any(p, &shapes, work).unwrap_or(true))
}

/// Whether the edges of two polygons touch or overlap. True also when that cannot be told, or
/// takes too many comparisons: polygons that may meet are checked further and get no zones.
fn pens_meet(a: &Area, b: &Area, work: &Work) -> bool {
    let met = catch_unwind(AssertUnwindSafe(|| -> Result<bool, ReadError> {
        let others = with_bounds(b);
        for polygon in &a.0 {
            if meets_any(polygon, &others, work)? {
                return Ok(true);
            }
        }
        Ok(false)
    }));
    !matches!(met, Ok(Ok(false)))
}

/// Whether a polygon touches or overlaps one of the `others`, each given with its bounds.
fn meets_any(
    polygon: &Polygon<f64>,
    others: &[(&Polygon<f64>, Rect<f64>)],
    work: &Work,
) -> Result<bool, ReadError> {
    let mut piece = None;
    let Some(bounds) = polygon.bounding_rect() else {
        return Ok(false);
    };
    for (other, reach) in others {
        work.overlap(1)?;
        if !reach.intersects(&bounds) {
            continue;
        }
        if piece.is_none() {
            piece = Piece::new(polygon);
        }
        if let Some(piece) = &piece {
            if piece.meets(other, work)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The most comparisons of shapes and pieces of fill that the refill check makes for one board.
const COMPARISONS: usize = 50_000_000;

/// The most comparisons of the edges of two fills of one net that one check makes.
const OVERLAPS: usize = 200_000_000;

/// Counts comparisons, and ends a check that needs too many.
struct Work {
    comparisons: Cell<usize>,
    overlaps: Cell<usize>,
}

impl Work {
    fn new() -> Self {
        Work {
            comparisons: Cell::new(COMPARISONS),
            overlaps: Cell::new(OVERLAPS),
        }
    }
    fn take(from: &Cell<usize>, count: usize) -> Result<(), ReadError> {
        let left = from
            .get()
            .checked_sub(count)
            .ok_or_else(|| invalid("pour refill check limit exceeded"))?;
        from.set(left);
        Ok(())
    }
    fn spend(&self, count: usize) -> Result<(), ReadError> {
        Self::take(&self.comparisons, count)
    }
    fn overlap(&self, count: usize) -> Result<(), ReadError> {
        Self::take(&self.overlaps, count)
    }
}

/// For two fills: a piece of the one and a piece of the other that touch.
type Touching = Vec<(usize, usize)>;

/// The tracks, vias, and pads of one net, and which of them touch one another.
struct Contacts<'a> {
    /// Each shape on each layer: the number of its item among these, its layer, and its bounds.
    shapes: Vec<(usize, usize, Area, Rect<f64>)>,
    joined: Vec<usize>,
    work: &'a Work,
    /// How many fills were made for this net; each has its number.
    fills: Cell<usize>,
    /// For the numbers of two fills: which pieces of the one touch which of the other.
    met: RefCell<BTreeMap<(usize, usize), Touching>>,
}

impl<'a> Contacts<'a> {
    fn new(board: &Board, net: &str, work: &'a Work) -> Result<Self, ReadError> {
        let mut shapes = Vec::new();
        let mut count = 0usize;
        for item in board.copper.iter().filter(|c| c.net() == Some(net)) {
            if matches!(item, CopperItem::Region { .. }) {
                continue;
            }
            for (layer, l) in board.layers.iter().enumerate() {
                if l.kind != LayerKind::Copper || l.name == "all copper layers" {
                    continue;
                }
                if let Some(shape) = geometry(item, layer, board, 0.0, false)? {
                    if let Some(bounds) = shape.bounding_rect() {
                        shapes.push((count, layer, shape, bounds));
                    }
                }
            }
            count = count.saturating_add(1);
        }
        // Left to right, so that each shape is compared only with those that start under it.
        shapes.sort_by(|a, b| a.3.min().x.total_cmp(&b.3.min().x));
        let mut joined: Vec<usize> = (0..count).collect();
        for (i, a) in shapes.iter().enumerate() {
            for b in shapes
                .iter()
                .skip(i.saturating_add(1))
                .take_while(|b| b.3.min().x <= a.3.max().x)
            {
                work.spend(1)?;
                if a.1 == b.1
                    && a.3.intersects(&b.3)
                    && root(&mut joined, a.0) != root(&mut joined, b.0)
                    && a.2.intersects(&b.2)
                {
                    join(&mut joined, a.0, b.0);
                }
            }
        }
        Ok(Contacts {
            shapes,
            joined,
            work,
            fills: Cell::new(0),
            met: RefCell::default(),
        })
    }

    /// The items that each piece of a fill on `layer` touches.
    fn under(&self, layer: usize, fill: &Area) -> Result<Vec<Vec<usize>>, ReadError> {
        let mut all = Vec::new();
        for polygon in &fill.0 {
            // A shape on another layer is passed over many times faster than two edges compare.
            self.work.overlap(self.shapes.len() / 16)?;
            let mut items = Vec::new();
            if let Some(piece) = Piece::new(polygon) {
                for s in self.shapes.iter().filter(|s| s.1 == layer) {
                    if piece.touches(&s.2, s.3, self.work)? {
                        items.push(s.0);
                    }
                }
            }
            all.push(items);
        }
        Ok(all)
    }

    /// Finds which pieces of a fill touch those of the `others`. A pair is compared only once:
    /// the check asks about the same fills again for each polygon of the net.
    fn compare(&self, a: &Filled<'_>, others: &[&Filled<'_>]) -> Result<(), ReadError> {
        let mut grids: Option<Vec<Option<Piece<'_>>>> = None;
        for b in others {
            self.work.overlap(1)?;
            let apart = a.layer != b.layer
                || !a
                    .bounds
                    .zip(b.bounds)
                    .is_some_and(|(x, y)| x.intersects(&y));
            let known = {
                let met = self.met.borrow();
                met.contains_key(&(a.id, b.id)) || met.contains_key(&(b.id, a.id))
            };
            if apart || known {
                continue;
            }
            let grids = grids.get_or_insert_with(|| a.fill.0.iter().map(Piece::new).collect());
            let mut found = Vec::new();
            for (k, piece) in grids.iter().enumerate() {
                let Some(piece) = piece else {
                    continue;
                };
                for (n, (other, bounds)) in b.fill.0.iter().zip(&b.boxes).enumerate() {
                    self.work.overlap(1)?;
                    if bounds.is_some_and(|r| r.intersects(&piece.bounds))
                        && piece.meets(other, self.work)?
                    {
                        found.push((k, n));
                    }
                }
            }
            self.met.borrow_mut().insert((a.id, b.id), found);
        }
        Ok(())
    }

    /// The island of each item of the net when pieces of fill join these items, with `overlaps`
    /// naming the pieces that touch one another.
    fn roots(&self, pieces: &[&Vec<usize>], overlaps: &[(usize, usize)]) -> Vec<usize> {
        let items = self.joined.len();
        let mut joined = self.joined.clone();
        joined.extend(items..items.saturating_add(pieces.len()));
        for (k, under) in pieces.iter().enumerate() {
            for &item in under.iter() {
                join(&mut joined, items.saturating_add(k), item);
            }
        }
        for &(a, b) in overlaps {
            join(
                &mut joined,
                items.saturating_add(a),
                items.saturating_add(b),
            );
        }
        (0..items).map(|i| root(&mut joined, i)).collect()
    }
}

/// A fill, and the items under each of its pieces.
struct Filled<'a> {
    /// Its number among the fills of its net.
    id: usize,
    layer: usize,
    fill: &'a Area,
    bounds: Option<Rect<f64>>,
    /// The bounds of each piece.
    boxes: Vec<Option<Rect<f64>>>,
    under: Vec<Vec<usize>>,
}

impl<'a> Filled<'a> {
    fn new(contacts: &Contacts<'_>, layer: usize, fill: &'a Area) -> Result<Self, ReadError> {
        let id = contacts.fills.get();
        contacts.fills.set(id.saturating_add(1));
        Ok(Filled {
            id,
            layer,
            fill,
            bounds: fill.bounding_rect(),
            boxes: fill.0.iter().map(|p| p.bounding_rect()).collect(),
            under: contacts.under(layer, fill)?,
        })
    }
}

/// The islands of a net with these fills.
fn islands(contacts: &Contacts<'_>, fills: &[&Filled<'_>]) -> Result<usize, ReadError> {
    let roots = roots(contacts, fills)?;
    Ok(roots.into_iter().collect::<BTreeSet<_>>().len())
}

/// The island of each item of a net with these fills.
fn roots(contacts: &Contacts<'_>, fills: &[&Filled<'_>]) -> Result<Vec<usize>, ReadError> {
    let pieces: Vec<&Vec<usize>> = fills.iter().flat_map(|f| &f.under).collect();
    // Fills of two polygons of the net may join where they overlap, with nothing else there.
    let mut overlaps = Vec::new();
    let mut before = 0usize;
    for (i, a) in fills.iter().enumerate() {
        let mut start = before.saturating_add(a.fill.0.len());
        let later = fills.get(i.saturating_add(1)..).unwrap_or_default();
        contacts.compare(a, later)?;
        let met = contacts.met.borrow();
        for b in later {
            let known = met.get(&(a.id, b.id)).into_iter().flatten().copied();
            let turned = met.get(&(b.id, a.id)).into_iter().flatten();
            for (k, n) in known.chain(turned.map(|&(n, k)| (k, n))) {
                contacts.work.overlap(1)?;
                overlaps.push((before.saturating_add(k), start.saturating_add(n)));
            }
            start = start.saturating_add(b.fill.0.len());
        }
        before = before.saturating_add(a.fill.0.len());
    }
    Ok(contacts.roots(&pieces, &overlaps))
}

/// Marks each polygon whose refill would split its net into more islands than the saved copper.
fn refill_check(drawn: &mut [Drawn], board: &Board, edge: f64) {
    let mut refills = BTreeMap::new();
    for (i, d) in drawn.iter().enumerate() {
        if d.fixed.is_some() || d.items.is_empty() {
            continue;
        }
        let Some(bounds) = d.fill.bounding_rect() else {
            continue;
        };
        let hole = board.copper.iter().any(|item| {
            matches!(
                item,
                CopperItem::Pad {
                    plated: false,
                    hole: Some(_),
                    ..
                }
            ) && item_bounds(item)
                .is_some_and(|r| grown(r, REFILL_HOLE_CLEARANCE).intersects(&bounds))
        });
        let keep = if hole {
            REFILL_HOLE_CLEARANCE
        } else {
            REFILL_CLEARANCE
        };
        // The saved copper around this polygon keeps at least the least isolation of its layer.
        let isolate = drawn
            .iter()
            .filter(|o| o.layer == d.layer)
            .fold(d.isolate, |least, o| least.min(o.isolate));
        let extra = (keep - isolate).max(0.0);
        let refill = catch_unwind(AssertUnwindSafe(|| refilled(d, board, edge, extra)));
        refills.insert(i, refill.ok().and_then(Result::ok));
    }
    let nets: BTreeSet<String> = refills
        .keys()
        .filter_map(|&i| drawn.get(i).map(|d| d.net.clone()))
        .collect();
    let work = Work::new();
    let mut failed = BTreeMap::new();
    for net in nets {
        let of_net: Vec<usize> = refills
            .keys()
            .copied()
            .filter(|&i| drawn.get(i).is_some_and(|d| d.net == net))
            .collect();
        let checked = catch_unwind(AssertUnwindSafe(|| -> Result<_, ReadError> {
            let contacts = Contacts::new(board, &net, &work)?;
            let saved: Vec<(usize, Filled)> = drawn
                .iter()
                .enumerate()
                .filter(|(_, d)| d.net == net)
                .map(|(i, d)| Ok((i, Filled::new(&contacts, d.layer, &d.fill)?)))
                .collect::<Result<_, ReadError>>()?;
            let again: BTreeMap<usize, Filled> = of_net
                .iter()
                .filter_map(|&i| {
                    let fill = refills.get(&i)?.as_ref()?;
                    let filled = Filled::new(&contacts, drawn.get(i)?.layer, fill);
                    Some(filled.map(|filled| (i, filled)))
                })
                .collect::<Result<_, ReadError>>()?;
            // Each refill is compared with all others at once, so that its edges are put in a
            // grid only once.
            for (i, new) in &again {
                let mut others: Vec<&Filled> = saved
                    .iter()
                    .filter(|(k, _)| k != i)
                    .map(|(_, f)| f)
                    .collect();
                others.extend(again.range(i.saturating_add(1)..).map(|(_, f)| f));
                contacts.compare(new, &others)?;
            }
            // The islands when these polygons are filled again and the others are not.
            let with = |these: &[usize]| {
                let fills: Vec<&Filled> = saved
                    .iter()
                    .map(|(i, f)| match again.get(i) {
                        Some(new) if these.contains(i) => new,
                        _ => f,
                    })
                    .collect();
                islands(&contacts, &fills)
            };
            let before = with(&[])?;
            let mut lost = BTreeSet::new();
            for &i in again.keys() {
                if with(&[i])? > before {
                    lost.insert(i);
                }
            }
            // Two refills can lose together what neither loses alone.
            let others: Vec<usize> = again
                .keys()
                .copied()
                .filter(|i| !lost.contains(i))
                .collect();
            if with(&others)? > before {
                lost.extend(others);
            }
            let unchecked: Vec<usize> = of_net
                .iter()
                .copied()
                .filter(|i| !again.contains_key(i))
                .collect();
            Ok((lost, unchecked))
        }));
        match checked {
            Ok(Ok((lost, unchecked))) => {
                failed.extend(lost.into_iter().map(|i| (i, Fixed::Refill)));
                failed.extend(unchecked.into_iter().map(|i| (i, Fixed::Unchecked)));
            }
            _ => failed.extend(of_net.into_iter().map(|i| (i, Fixed::Unchecked))),
        }
    }
    for (i, why) in failed {
        if let Some(d) = drawn.get_mut(i) {
            d.fixed = Some(why);
        }
    }
}

/// Keeps fixed each polygon that a refill would cut back, or that would make a refill cut
/// another. KiCad keeps a zone's clearance from the fixed copper of another net, and the larger
/// clearance of two zones from the one of lower priority. So a polygon whose fill lies closer to
/// a polygon of another net than its own clearance is no zone. The zones that are left state no
/// clearance larger than the gaps around them.
fn clearance_check(drawn: &mut [Drawn]) {
    let work = Work::new();
    let mut close = Vec::new();
    for (i, d) in drawn.iter().enumerate() {
        if d.fixed.is_some() || d.boundary.is_none() || d.items.is_empty() {
            continue;
        }
        let pieces: Vec<Piece<'_>> = d.fill.0.iter().filter_map(Piece::new).collect();
        for other in drawn.iter() {
            if other.layer != d.layer || other.net == d.net || other.items.is_empty() {
                continue;
            }
            let near = catch_unwind(AssertUnwindSafe(|| {
                near_edges(&pieces, &other.fill, d.isolate - TOLERANCE, &work)
            }));
            let why = match near {
                Ok(Ok(false)) => continue,
                Ok(Ok(true)) => Fixed::Clearance,
                _ => Fixed::Unchecked,
            };
            close.push((i, why));
            break;
        }
    }
    for (i, why) in close {
        if let Some(d) = drawn.get_mut(i) {
            d.fixed = Some(why);
        }
    }
}

/// Lists the polygons that can be filled again as pours, and says why the others cannot.
fn zones(mut drawn: Vec<Drawn>, edge: f64, pads: &thermal::Pads, out: &mut ReadOutcome) {
    drawn.retain(|d| d.pen.bounding_rect().is_some());
    equal_ranks(&mut drawn);
    refill_check(&mut drawn, &out.board, edge);
    clearance_check(&mut drawn);
    let mut fixed = BTreeMap::<Fixed, usize>::new();
    let mut zones = Vec::new();
    for d in drawn.into_iter().filter(|d| !d.items.is_empty()) {
        match (d.fixed, d.boundary.clone()) {
            (None, Some(boundary)) => zones.push((d.rank, size(&d.pen), boundary, d)),
            (why, _) => {
                let count = fixed.entry(why.unwrap_or(Fixed::Boundary)).or_default();
                *count = count.saturating_add(1);
            }
        }
    }
    for (why, count) in fixed {
        note(
            &mut out.notes,
            Severity::Info,
            format!(
                "{count} polygon pour(s) are computed by us and written as fixed copper, not as zones, because {}: a target program cannot fill them again",
                why.words()
            ),
        );
    }
    let count = zones.len();
    if count == 0 {
        return;
    }
    if zones
        .iter()
        .any(|(rank, ..)| Some(*rank) != zones.first().map(|z| z.0))
    {
        note(
            &mut out.board.pour_notes,
            Severity::Info,
            "Zone priorities follow the polygon ranks, with a smaller rank filled first, as in our fill; no test board of ours shows the order of ranks",
        );
    }
    let behind = zones.iter().filter(|(.., d)| d.behind).count();
    if behind > 0 {
        note(
            &mut out.board.pour_notes,
            Severity::Info,
            format!(
                "{behind} copper zone(s) overlap the area of a zone of another net that goes first. Where that one has no copper, we leave them empty too, as the program does. KiCad puts copper there when it fills the zones again"
            ),
        );
    }
    // Highest first: the smaller rank, then the smaller outline, so that no two are equal.
    zones.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut priority = i32::try_from(count).unwrap_or(i32::MAX);
    let mut relieved = Vec::new();
    for (_, _, outline, d) in zones {
        priority = priority.saturating_sub(1);
        let on = out
            .board
            .layers
            .get(d.layer)
            .map_or("", |l| l.name.as_str());
        // Only solid pours can reach zone output; hatch pours always stay fixed copper.
        let refill = format!("The copper zone(s) of net {} on {} use the polygon fill pen width, {:.3} mm, as minimum width; computed copper excludes places where that pen does not fit; KiCad leaves out copper narrower than that when it fills them again", printable(&d.net), printable(on), d.width);
        note(
            out.board
                .zone_settings
                .notes
                .entry(out.board.pours.len())
                .or_default(),
            Severity::Info,
            refill,
        );
        out.board.pours.push(Pour {
            outline,
            layers: BTreeSet::from([d.layer]),
            net: Some(d.net),
            fill: PourFill::Solid,
            copper: d.items,
            clearance: Some(d.isolate),
            thermal: Some(match d.gap {
                Some(gap) if d.width > 0.0 => PourThermal::Relief {
                    gap,
                    spoke_width: 2.0 * d.width,
                    spoke_count: 4,
                    spoke_angle: Some(90.0),
                },
                _ => PourThermal::Solid,
            }),
            min_width: Some(d.width),
            islands: Some(if d.remove_islands {
                PourIslands::Remove
            } else {
                PourIslands::Keep
            }),
            priority: Some(priority),
        });
        if d.gap.is_some() {
            relieved.push((2.0 * d.width, d.joints));
        } else {
            // A solid zone joins a pad whatever it says, so only the pad's own wish is kept.
            let own = d
                .joints
                .into_iter()
                .filter(|j| pads.get(&j.index()).is_some_and(|p| p.off))
                .collect();
            relieved.push((2.0 * d.width, own));
        }
    }
    thermal::pad_settings(&relieved, pads, out);
}

/// The area of the box around a shape, to order outlines by size.
fn size(area: &Area) -> f64 {
    area.bounding_rect().map_or(0.0, |r| r.width() * r.height())
}

#[cfg(test)]
#[path = "pour_tests.rs"]
mod pour_tests;

#[cfg(test)]
#[path = "pour/joined_tests.rs"]
mod joined_tests;
