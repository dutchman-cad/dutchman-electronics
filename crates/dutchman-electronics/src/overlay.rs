//! Copper, silkscreen and solder mask as thin overlays for the parts package (`overlays` in
//! `dutchman.parts/1`, agreed on dutchman-cad/dutchman#1005).
//!
//! We build the fallback geometry here: every item becomes a polygon
//! (a track a stroke with round ends, a pad its shape, a via its ring), the polygons of one
//! overlay are united and every drill is cut out. Arcs are polylines within [`CHORD`] mm,
//! with optional source-circle annotations for loaders that draw exact curved edges. Up to
//! fourteen overlays come out, for each side, from the board face outward: an opaque `laminate` sheet
//! (the board face less its cutouts and drills, [`LAMINATE_THICKNESS`] thick), all copper as one
//! overlay ([`COPPER_THICKNESS`] thick from the face), the surface finish (the copper inside the
//! mask openings, [`FINISH_THICKNESS`] on top of the copper), the solder mask (the face less the
//! mask openings and the drills, a conformal coat [`MASK_COAT`] thick that lies on the laminate
//! where there is no copper and on the copper where there is, as two overlays of one color and
//! opacity, see-through) and the silkscreen on top of the mask, [`SILK_THICKNESS`] thick (real
//! ink), in two overlays the same way. Each carries its color from [`crate::colors`] and a `thickness`: every area
//! is extruded from its `z` away from the board. The bottom side mirrors the top. Past
//! [`MAX_SOLID_FACES`] the largest overlays are drawn flat, with all others of their side, and a note says which.
//!
//! Copper on inner layers lies inside the board and is left out by default. With [`Copper::All`]
//! each inner copper layer whose place in the stack is known gets an overlay of its own (side
//! `inner`): its tracks, arcs, pours and texts, every via and every drilled pad through it, with
//! every drill cut out, at its height in the stack and its own copper thickness, extruded upward
//! from its lower face, in plain copper color and with no mask.
//!
//! Copper on a layer whose place in the stack is not known ([`Board::unplaced_copper`]) is drawn on
//! no layer, and a note names the layer; a pad's drill there is still cut. A via that ends on such
//! a layer keeps its face rings and its drill and gets no ring on any inner layer.
//!
//! The default path uses the neutral board model. The KiCad STEP drawing policy
//! uses finer polygons, raised pad copper, and planar mask and ink sheets.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::panic::{catch_unwind, AssertUnwindSafe};

use board_model::{
    Board, Contour, CopperItem, EmbeddedFont, Graphic, Hole, LayerKind, PadShape, Point, Segment,
    Side, TextFont, DEFAULT_SOLDER_MASK_EXPANSION,
};
use geo::buffer::Buffer;
use geo::winding_order::{Winding, WindingOrder};
mod arcs;
mod area_budget;
mod joined;
mod path_budget;
mod shrink;
mod spatial;
mod validity;
use spatial::LocalOps;

use geo::{Area, BooleanOps, BoundingRect, Coord, Intersects, LineString, MultiPolygon, Polygon};
use rstar::{
    primitives::{GeomWithData, Rectangle},
    RTree, AABB,
};
use serde_json::{json, Value};

use crate::colors::{
    hex, pad_look, Finish, BOARD_FINISH, COPPER_COLOR, COPPER_FINISH, LAMINATE_COLOR, MASK_COLOR,
    MASK_FINISH, MASK_OPACITY, MATTE_MASK_FINISH, SILKSCREEN_COLOR, SILKSCREEN_FINISH,
    TSCIRCUIT_SUBSTRATE_COLOR,
};
use crate::package::PLATING_THICKNESS;

/// Which copper layers get overlays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Copper {
    /// The top and bottom copper only: inner copper lies inside the board.
    #[default]
    Outer,
    /// Every copper layer whose place in the stack is known, inner ones too.
    All,
}

impl Copper {
    /// Accepted command-line values and their policies.
    pub const OPTIONS: &'static [(&'static str, Self)] =
        &[("outer", Self::Outer), ("all", Self::All)];

    /// Parses an advertised command-line value.
    pub fn parse(value: &str) -> Option<Self> {
        Self::OPTIONS
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, policy)| *policy)
    }

    /// The advertised command-line name of this policy.
    pub fn name(self) -> &'static str {
        Self::OPTIONS
            .iter()
            .find(|(_, policy)| *policy == self)
            .map(|(name, _)| *name)
            .unwrap_or_default()
    }
}

/// Whether the mask follows copper relief or forms one flat coat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mask {
    /// Follow copper relief with separate coats over copper and laminate.
    #[default]
    Conformal,
    /// Cover laminate and copper with one continuous coat.
    Flat,
}

impl Mask {
    /// Accepted command-line values and their policies.
    pub const OPTIONS: &'static [(&'static str, Self)] =
        &[("conformal", Self::Conformal), ("flat", Self::Flat)];

    /// Parses an advertised command-line value.
    pub fn parse(value: &str) -> Option<Self> {
        Self::OPTIONS
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, policy)| *policy)
    }

    /// The advertised command-line name of this policy.
    pub fn name(self) -> &'static str {
        Self::OPTIONS
            .iter()
            .find(|(_, policy)| *policy == self)
            .map(|(name, _)| *name)
            .unwrap_or_default()
    }
}

/// The most an arc's polyline strays from the true arc, in mm.
pub const CHORD: f64 = board_text::CHORD;
/// The chord tolerance of Altium overlay arcs: every chord, and every corner of a polygon drawn
/// round the outside of an arc (which strays `1 / cos(5.625 deg)` farther), stays within
/// 0.005 mm of the true circle. Circles up to about 1 mm in radius keep the
/// [`MIN_CIRCLE_SIDES`] they already had.
const ALTIUM_CHORD: f64 = 0.004975;
/// KiCad layer comparison needs sub-micron chords on small copper rings.
const KICAD_CHORD: f64 = board_text::KICAD_CHORD;
/// Keep narrow KiCad ink and copper boundaries below the comparison's area bound.
const KICAD_THIN: f64 = 0.0001;
/// How thick copper is, in mm (35 um, 1 oz): bare pads and copper under the mask are each
/// extruded this far from the board face, away from the board.
pub const COPPER_THICKNESS: f64 = 0.035;
/// How thick the laminate sheet at each face is, in mm. Copper starts at the face too, so it
/// stands through the sheet.
pub const LAMINATE_THICKNESS: f64 = 0.005;
/// How thick the surface finish (gold, tin) is on top of the copper, in mm (4 um).
pub const FINISH_THICKNESS: f64 = 0.004;
/// How thick the solder mask coat is, in mm (10 um). The mask is conformal, as on a real board:
/// the coat lies on whatever is under it, so it is this thick everywhere and copper shows through
/// it as relief even when it is opaque. Over bare laminate it rises from the laminate's top
/// ([`LAMINATE_THICKNESS`]; the face without a laminate overlay) up [`MASK_COAT`]. Over copper its
/// top is [`MASK_COAT`] above the copper's top ([`COPPER_THICKNESS`]), and it drapes the copper's
/// edge: the part over copper reaches [`MASK_COAT`] past the copper's outline (a wall of that
/// thickness, which also keeps the bare copper wall from showing as a thin line) and stands from
/// the laminate's top, so the copper lies inside it.
pub const MASK_COAT: f64 = 0.010;
/// How thick the mask over copper is, in mm: from the laminate's top to [`MASK_COAT`] above the
/// copper's top.
pub const MASK_OVER_COPPER_THICKNESS: f64 = COPPER_THICKNESS + MASK_COAT - LAMINATE_THICKNESS;
/// How thick silkscreen ink is, in mm (15 um).
pub const SILK_THICKNESS: f64 = 0.015;
/// How far the mask over bare laminate starts off the board face, in mm.
pub const MASK_LIFT_LAMINATE: f64 = LAMINATE_THICKNESS;
/// How far the mask over copper starts off the board face, in mm: on the laminate's top, round
/// the copper.
pub const MASK_LIFT_COPPER: f64 = LAMINATE_THICKNESS;
/// How far silkscreen over bare laminate starts off the board face, in mm: on top of the mask coat
/// there.
pub const SILK_LIFT_LAMINATE: f64 = MASK_LIFT_LAMINATE + MASK_COAT;
/// How far silkscreen over copper starts off the board face, in mm: on top of the mask coat there.
pub const SILK_LIFT_COPPER: f64 = COPPER_THICKNESS + MASK_COAT;
/// How far a flat laminate sheet (no `thickness`, see [`MAX_SOLID_FACES`]) is drawn off the
/// board face, in mm, away from the board, so it does not share the face's plane. The flat
/// sheets stack in the order of the solids: laminate, copper, finish, mask, silkscreen.
pub const FLAT_LAMINATE_LIFT: f64 = 0.001;
/// The same for a flat sheet of copper, in mm.
pub const FLAT_COPPER_LIFT: f64 = 0.003;
/// The same for a flat sheet of finish, in mm.
pub const FLAT_FINISH_LIFT: f64 = 0.005;
/// The same for a flat solder mask sheet, in mm.
pub const FLAT_MASK_LIFT: f64 = 0.007;
/// The same for a flat silkscreen sheet, in mm.
pub const FLAT_SILK_LIFT: f64 = 0.01;
/// The most faces the solids of one board's overlays may have together, as estimated by
/// [`faces`]. Dutchman refuses more, so the largest overlays are sent flat (without `thickness`)
/// until the rest fit.
pub const MAX_SOLID_FACES: usize = 250_000;
/// The most points one arc is drawn with: enough to hold [`CHORD`] on a whole circle as big as
/// [`MAX_COORDINATE`] allows.
const MAX_ARC_POINTS: usize = 4096;
/// The farthest from the board origin, in mm, an overlay point may be (25 m, the reader's limit).
const MAX_COORDINATE: f64 = board_text::MAX_COORDINATE;
/// The most copper and silkscreen items drawn; the rest are a Dropped note.
const MAX_ITEMS: usize = 200_000;
/// How much smaller than its drill's radius a via's copper bore is, in mm: our KiCad 10.0.8
/// STEP exports draw a 0.374508 mm bore for a 0.4 mm via drill. A plated pad's bore is its
/// drill less [`PLATING_THICKNESS`] on every side.
const VIA_BORE_INSET: f64 = 0.012746;
/// The most holes cut from one copper region; the rest are a Dropped note. Each hole is a polygon
/// that is united with the others before it is cut, so a hostile region of millions of holes
/// must not get that far.
const MAX_REGION_HOLES: usize = 10_000;
/// The most hole vertices cut from copper regions on one board, summed over all regions; a
/// region that would go past it is drawn solid and counted in a note.
const MAX_HOLE_VERTICES: usize = 200_000;
use area_budget::{PointBudgets, MAX_AREA_POINTS};

/// The budgets for copper-region holes and drawn areas. Paths get a separate counter of
/// `holes` points, so neither copper regions nor filled artwork can use up their budget.
const POINTS: PointBudgets = PointBudgets {
    holes: MAX_HOLE_VERTICES,
    areas: MAX_AREA_POINTS,
};
/// The most pen segments (or, for a text drawn with its font's outlines, flattened outline
/// points) drawn for all texts of a board together. Each segment becomes a polygon that is
/// united with the rest, so without a cap a hostile board of many long texts could ask
/// for billions of them. Texts past the budget are counted in a Dropped note.
const MAX_TEXT_SEGMENTS: usize = 2_000_000;
/// The most TrueType font names listed one by one in notes; the rest are counted in one note.
const MAX_FONT_NOTES: usize = 20;
/// The most a board's solder mask expansion may be, in mm; a larger value is taken as a mistake and
/// the default is used.
const MAX_MASK_EXPANSION: f64 = 2.0;
/// How far, in mm, an inner layer may lie outside a via's span ends and still count as in it.
const SPAN_TOLERANCE: f64 = 1e-6;
/// The fewest sides a whole circle is drawn with, so small vias and tracks stay round.
const MIN_CIRCLE_SIDES: f64 = 32.0;
/// Circuit JSON only: minimum resolution for round pads, holes, slots and vias.
/// A 96-side polygon holds 99.93 percent of a circle's area (32 sides hold 99.36).
const PAD_CIRCLE_SIDES: f64 = 96.0;

fn coord(p: Point) -> Coord {
    Coord { x: p.x, y: p.y }
}

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// What an inner copper overlay is called: by its layer's name, and also by its number from the
/// top when another copper layer of the stack has that name.
fn inner_copper_name(layers: &[board_model::Layer], index: usize, name: &str) -> String {
    let same = board_model::copper_stack(layers)
        .iter()
        .filter(|l| l.name == name)
        .count();
    match board_model::copper_number(layers, index).filter(|_| same > 1) {
        Some(number) => format!("Copper {name} ({number})"),
        None => format!("Copper {name}"),
    }
}

/// The names of the layers at `indices`, quoted and listed for a note; past eight, the rest are
/// counted.
fn quoted_layers(layers: &[board_model::Layer], indices: impl Iterator<Item = usize>) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut more = 0usize;
    for i in indices {
        if names.len() < 8 {
            if let Some(l) = layers.get(i) {
                names.push(format!("{:?}", l.name));
            }
        } else {
            more = more.saturating_add(1);
        }
    }
    if more > 0 {
        names.push(format!("{more} more"));
    }
    board_model::english_list(&names, board_model::Conjunction::And)
}

/// Steps needed for the chord tolerance and minimum circle resolution.
#[cfg(test)]
fn arc_steps(radius: f64, sweep_deg: f64) -> usize {
    Geometry {
        chord: CHORD,
        min_sides: MIN_CIRCLE_SIDES,
        pad_sides: MIN_CIRCLE_SIDES,
    }
    .arc_steps(radius, sweep_deg)
}

fn same(a: &Coord, b: &Coord) -> bool {
    (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9
}

/// A polygon from a ring of points, always counter-clockwise: the union picks its fill rule from
/// the first ring's winding, so one clockwise ring would wipe out the others. `None` for a ring
/// that is too far out, not a number, or encloses no area.
fn polygon(mut ring: Vec<Coord>) -> Option<Polygon> {
    if ring
        .iter()
        .any(|c| !(c.x.abs() <= MAX_COORDINATE && c.y.abs() <= MAX_COORDINATE))
    {
        return None;
    }
    ring.dedup_by(|a, b| same(a, b));
    while ring.len() > 1
        && ring
            .first()
            .zip(ring.last())
            .is_some_and(|(a, b)| same(a, b))
    {
        ring.pop();
    }
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let twice_area: f64 = ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if twice_area.abs() < 1e-12 {
        return None;
    }
    arcs::contour(&ring);
    if twice_area < 0.0 {
        ring.reverse();
    }
    Some(Polygon::new(LineString::from(ring), vec![]))
}

/// How far a pad's hole reaches along the pad's own x and y, end to end (its turn in the pad
/// counted, the pad's own not): a round hole's diameter both ways.
fn hole_reach(hole: Hole) -> (f64, f64) {
    let (mut lo, mut hi) = ((0.0f64, 0.0f64), (0.0f64, 0.0f64));
    for segment in &hole.outline(Point { x: 0.0, y: 0.0 }, 0.0).segments {
        let (a, b) = match *segment {
            Segment::Line { from, to } => (from, to),
            Segment::Arc { center, radius, .. } => (
                Point {
                    x: center.x - radius,
                    y: center.y - radius,
                },
                Point {
                    x: center.x + radius,
                    y: center.y + radius,
                },
            ),
        };
        for q in [a, b] {
            lo = (lo.0.min(q.x), lo.1.min(q.y));
            hi = (hi.0.max(q.x), hi.1.max(q.y));
        }
    }
    (hi.0 - lo.0, hi.1 - lo.1)
}

#[cfg(test)]
fn circle(center: Point, radius: f64) -> Option<Polygon> {
    Geometry {
        chord: CHORD,
        min_sides: MIN_CIRCLE_SIDES,
        pad_sides: MIN_CIRCLE_SIDES,
    }
    .circle(center, radius)
}

/// A straight stroke of `width` from `a` to `b` with round ends.
#[cfg(test)]
fn stroke(a: Point, b: Point, width: f64) -> Option<Polygon> {
    Geometry {
        chord: CHORD,
        min_sides: MIN_CIRCLE_SIDES,
        pad_sides: MIN_CIRCLE_SIDES,
    }
    .stroke(a, b, width)
}

/// The counter-clockwise sweep from `start_deg` to `end_deg`; a whole turn when they are equal.
fn sweep(start_deg: f64, end_deg: f64) -> f64 {
    let s = (end_deg - start_deg).rem_euclid(360.0);
    if s < 1e-9 {
        360.0
    } else {
        s
    }
}

/// A board point turned by `deg` about `center`.
fn turned(center: Point, dx: f64, dy: f64, deg: f64) -> Point {
    let (s, c) = deg.to_radians().sin_cos();
    Point {
        x: center.x + dx * c - dy * s,
        y: center.y + dx * s + dy * c,
    }
}

/// A contour grown outwards by `by`: the contour itself plus a round-ended stroke `2 * by` wide
/// along every edge, whose union is the contour offset by `by` (to within the geometry's chord
/// tolerance).
fn grown_with_geometry(c: &Contour, by: f64, geometry: &Geometry) -> Vec<Polygon> {
    let mut out: Vec<Polygon> = geometry.contour(c).into_iter().collect();
    if !(by.is_finite() && by > 0.0) {
        return out;
    }
    for segment in &c.segments {
        match *segment {
            Segment::Line { from, to } => out.extend(geometry.stroke(from, to, 2.0 * by)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let (a, b) = if clockwise {
                    (end_deg, start_deg)
                } else {
                    (start_deg, end_deg)
                };
                if segment.sweep_deg().is_some_and(|s| s.abs() >= 360.0) {
                    out.extend(geometry.circle(center, radius + by));
                } else {
                    out.extend(geometry.arc_stroke(center, radius, a, b, 2.0 * by));
                }
            }
        }
    }
    out
}

/// The solder mask opening of an octagonal pad: Altium draws an octagon of the grown size, each
/// corner cut off at 45 degrees by a quarter of the grown shorter side, not an offset of the
/// pad's outline. `None` unless `c` is exactly such an octagon (see the reader's pad shapes) and
/// it keeps a size above zero.
fn grown_octagon(c: &Contour, by: f64) -> Option<Contour> {
    const SAME: f64 = 1e-6;
    if c.segments.len() != 8 || !by.is_finite() {
        return None;
    }
    let mut points = [Point::default(); 8];
    for (point, segment) in points.iter_mut().zip(&c.segments) {
        let Segment::Line { from, .. } = *segment else {
            return None;
        };
        *point = from;
    }
    let center = Point {
        x: points.iter().map(|p| p.x).sum::<f64>() / 8.0,
        y: points.iter().map(|p| p.y).sum::<f64>() / 8.0,
    };
    let corners = |a: f64, b: f64| {
        let cut = a.min(b) / 2.0;
        [
            (a, -b + cut),
            (a, b - cut),
            (a - cut, b),
            (-a + cut, b),
            (-a, b - cut),
            (-a, -b + cut),
            (-a + cut, -b),
            (a - cut, -b),
        ]
    };
    // One of two neighboring edges is a side of the pad's box: it gives the pad's turn.
    for pair in points.windows(2).take(2) {
        let [from, to] = pair else {
            continue;
        };
        let turn = (to.y - from.y).atan2(to.x - from.x).to_degrees() - 90.0;
        let local = points.map(|p| {
            let q = turned(Point::default(), p.x - center.x, p.y - center.y, -turn);
            (q.x, q.y)
        });
        let a = local.iter().fold(0.0f64, |m, p| m.max(p.0.abs()));
        let b = local.iter().fold(0.0f64, |m, p| m.max(p.1.abs()));
        if !(a > SAME && b > SAME) {
            continue;
        }
        let expected = corners(a, b);
        let matches = (0..8).any(|start| {
            local
                .iter()
                .zip(expected.iter().cycle().skip(start))
                .all(|(p, q)| (p.0 - q.0).abs() <= SAME && (p.1 - q.1).abs() <= SAME)
        });
        if !matches {
            continue;
        }
        let (a, b) = (a + by, b + by);
        if !(a > 0.0 && b > 0.0) {
            return None;
        }
        let grown = corners(a, b).map(|(x, y)| turned(center, x, y, turn));
        return Some(Contour {
            segments: grown
                .iter()
                .zip(grown.iter().cycle().skip(1))
                .map(|(&from, &to)| Segment::Line { from, to })
                .collect(),
        });
    }
    None
}

/// Samples a closed contour for planar overlap checks and overlay drawing.
pub(crate) fn contour(c: &Contour) -> Option<Polygon> {
    Geometry {
        chord: CHORD,
        min_sides: MIN_CIRCLE_SIDES,
        pad_sides: MIN_CIRCLE_SIDES,
    }
    .contour(c)
}

/// Like [`contour`], but the polygon always covers the true region the contour encloses: every
/// arc bulging out of the region is drawn as its circumscribed polygon, every arc cutting into it
/// as its inscribed one (the existing chords).
///
/// The solder mask face needs this. The board body is exact (true arcs), so a face drawn with
/// inscribed chords falls short of a convex corner by up to [`CHORD`] and a hairline of the body
/// shows outside the mask; for a cutout, the cut polygon must hold the whole true hole, or the
/// mask would cover its rim.
///
/// The circumscribed polygon of an arc of step angle `d` (the angle one chord spans) touches the
/// arc at the chord points `k * d` (both ends included, so it joins its neighbors exactly) and
/// has its corners where two neighboring tangents meet: at the middle angles `(k + 1/2) * d`, at
/// radius `r / cos(d / 2)`. Each edge lies on a tangent of the circle, so the polygon holds the
/// arc and strays at most `r * (1 / cos(d / 2) - 1)` from it. [`Geometry::arc_points`] draws with
/// `d <= 360 / MIN_CIRCLE_SIDES` = 11.25 degrees (and, once a chord sags less than [`CHORD`],
/// `r * (1 - cos(d / 2)) <= CHORD`), so the stray is `<= CHORD / cos(5.625 deg)` < 1.005 * [`CHORD`]:
/// 0.0201 mm. With a finer chord (see [`ALTIUM_CHORD`]) the stray shrinks in proportion.
fn contour_covering(c: &Contour, geometry: &Geometry) -> Option<Polygon> {
    // A contour with a bad radius is not drawn at all.
    geometry.contour(c)?;
    // `contour` returns its ring counter-clockwise whatever the contour's own winding, so measure
    // the contour's own turn, on its chord points, to know which side of each arc the region is.
    let mut own = Vec::new();
    for segment in &c.segments {
        match *segment {
            Segment::Line { from, .. } => own.push(coord(from)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => geometry.arc_points(
                center,
                radius,
                start_deg,
                segment.sweep_deg().unwrap_or(360.0),
                &mut own,
            ),
        }
    }
    let own_ccw = own
        .iter()
        .zip(own.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum::<f64>()
        >= 0.0;
    let mut ring = Vec::new();
    for segment in &c.segments {
        match *segment {
            Segment::Line { from, .. } => ring.push(coord(from)),
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => {
                let sweep_deg = segment.sweep_deg().unwrap_or(360.0);
                // The center is on the left of travel for a counter-clockwise arc, which is the
                // region's side when the contour winds counter-clockwise.
                if (sweep_deg > 0.0) == own_ccw {
                    arc_points_covering(geometry, center, radius, start_deg, sweep_deg, &mut ring);
                } else {
                    geometry.arc_points(center, radius, start_deg, sweep_deg, &mut ring);
                }
            }
        }
    }
    polygon(ring)
}

/// The circumscribed counterpart of [`Geometry::arc_points`]: same number of steps, see [`contour_covering`].
fn arc_points_covering(
    geometry: &Geometry,
    center: Point,
    radius: f64,
    start_deg: f64,
    sweep_deg: f64,
    out: &mut Vec<Coord>,
) {
    let mut exact = Vec::new();
    geometry.arc_points(center, radius, start_deg, sweep_deg, &mut exact);
    let (Some(&first), Some(&last)) = (exact.first(), exact.last()) else {
        return;
    };
    let steps = exact.len() - 1;
    let d = sweep_deg / steps as f64;
    let reach = radius / (d.to_radians() / 2.0).cos();
    arcs::record_reach(center, radius, reach);
    out.push(first);
    for k in 0..steps {
        let a = (start_deg + d * (k as f64 + 0.5)).to_radians();
        out.push(Coord {
            x: center.x + reach * a.cos(),
            y: center.y + reach * a.sin(),
        });
    }
    out.push(last);
}

/// What went wrong drawing the holes of copper regions, for the notes.
#[derive(Default)]
struct HoleCounts {
    /// Holes that could not be drawn (or whose cut failed) and were left filled.
    undrawn: usize,
    /// Holes past [`MAX_REGION_HOLES`] in a region.
    over: usize,
    /// Regions drawn solid because the board's hole budget ([`MAX_HOLE_VERTICES`]) was used up.
    solid: usize,
    /// Regions the holes removed entirely: a legitimate empty result, not an unusable item.
    emptied: usize,
    /// Drawn areas omitted because their flattened points exceed the shared budget.
    budget_dropped: usize,
}

/// A copper region: its outline less its holes. A hole that cannot be drawn is counted in
/// `counts.undrawn` and left filled; holes past [`MAX_REGION_HOLES`] are counted in
/// `counts.over`; when the holes' vertices would overspend `budget` (shared by all regions) the
/// region is drawn solid and counted in `counts.solid`. Holes may wind either way, and the union
/// of them is cut from the outline, so a hole that strays outside it or overlaps another cannot
/// break the shape. The cut runs under `catch_unwind`: if it panics the region is drawn solid.
/// Empty when the outline cannot be drawn, or the holes leave nothing.
fn region(
    geometry: &Geometry,
    outline: &Contour,
    holes: &[Contour],
    budget: &mut usize,
    counts: &mut HoleCounts,
) -> Vec<Polygon> {
    let Some(outer) = geometry.contour(outline) else {
        return Vec::new();
    };
    if holes.is_empty() {
        return vec![outer];
    }
    let wanted: usize = holes
        .iter()
        .take(MAX_REGION_HOLES)
        .map(|h| h.segments.len())
        .fold(0, usize::saturating_add);
    if wanted > *budget {
        counts.solid = counts.solid.saturating_add(1);
        return vec![outer];
    }
    *budget -= wanted;
    counts.over = counts
        .over
        .saturating_add(holes.len().saturating_sub(MAX_REGION_HOLES));
    let mut cuts = Vec::new();
    for h in holes.iter().take(MAX_REGION_HOLES) {
        match geometry.contour(h) {
            Some(h) => cuts.push(h),
            None => counts.undrawn = counts.undrawn.saturating_add(1),
        }
    }
    if cuts.is_empty() {
        return vec![outer];
    }
    let cut = catch_unwind(AssertUnwindSafe(|| {
        outer
            .difference(&joined::union(&cuts))
            .0
            .into_iter()
            .collect::<Vec<Polygon>>()
    }));
    match cut {
        Ok(shapes) => {
            if shapes.is_empty() {
                counts.emptied = counts.emptied.saturating_add(1);
            }
            shapes
        }
        Err(_) => {
            counts.undrawn = counts.undrawn.saturating_add(cuts.len());
            vec![outer]
        }
    }
}

/// Bound the flattened geometry of newly drawn areas before allocating it. A segment may
/// expand to a whole arc. Charge the same points that `arc_points` emits.
fn drawn_region(
    geometry: &Geometry,
    outline: &Contour,
    holes: &[Contour],
    budget: &mut usize,
    counts: &mut HoleCounts,
) -> Vec<Polygon> {
    let wanted = area_budget::points(geometry, outline, holes);
    if wanted > *budget {
        counts.budget_dropped = counts.budget_dropped.saturating_add(1);
        return Vec::new();
    }
    // `region` charges hole segments; reserve the full flattened cost instead.
    *budget -= wanted;
    let mut region_budget = usize::MAX;
    region(geometry, outline, holes, &mut region_budget, counts)
}

/// Polygons gathered for one overlay before they are united.
#[derive(Default)]
struct Pile {
    polygons: Vec<Polygon>,
    /// Copper stroke polygons before the STEP contour passes, separate from mask geometry.
    copper_strokes: Vec<(usize, Polygon)>,
    /// Full stroked circles have file-defined rims, even when joined to tracks.
    exact_rings: Vec<Polygon>,
    /// Letter outlines of TrueType texts: drawn like `polygons`, but not thinned.
    outlined: Vec<Polygon>,
    /// Raw KiCad text strokes, united and then simplified as KiCad's STEP
    /// writer does (`step_outline`) before they join `polygons`.
    strokes: Vec<Polygon>,
    /// TrueType ink uses exclusive circle stops at the STEP seam.
    font_ink: Vec<Polygon>,
    font_knockouts: Vec<Polygon>,
    /// KiCad knockout texts: each box with its raw stroke ink cut out. They are
    /// united and simplified like `strokes`, and are not thinned, like `outlined`.
    knockouts: Vec<Polygon>,
}

impl Pile {
    fn add(&mut self, p: Option<Polygon>, unusable: &mut usize) {
        match p {
            Some(p) => self.polygons.push(p),
            None => *unusable = unusable.saturating_add(1),
        }
    }

    fn union(&self) -> MultiPolygon {
        spatial::union(&MultiPolygon::new(
            self.polygons
                .iter()
                .chain(&self.outlined)
                .cloned()
                .collect(),
        ))
    }

    fn copper_union(&self) -> MultiPolygon {
        let mut polygons = self.polygons.clone();
        for (index, raw) in &self.copper_strokes {
            if let Some(polygon) = polygons.get_mut(*index) {
                *polygon = raw.clone();
            }
        }
        polygons.extend(self.outlined.iter().cloned());
        spatial::union(&MultiPolygon::new(polygons))
    }

    fn copper_outline(&self, drills: &MultiPolygon, geometry: &Geometry) -> MultiPolygon {
        let envelope =
            |r: geo::Rect| AABB::from_corners([r.min().x, r.min().y], [r.max().x, r.max().y]);
        let strokes = RTree::bulk_load(
            self.copper_strokes
                .iter()
                .enumerate()
                .filter_map(|(i, (_, p))| {
                    p.bounding_rect().map(|r| {
                        GeomWithData::new(
                            Rectangle::from_corners([r.min().x, r.min().y], [r.max().x, r.max().y]),
                            i,
                        )
                    })
                })
                .collect(),
        );
        let mut written = Vec::new();
        for polygon in self.copper_union().0 {
            let touches_stroke = polygon.bounding_rect().is_some_and(|bounds| {
                strokes
                    .locate_in_envelope_intersecting(&envelope(bounds))
                    .any(|entry| {
                        self.copper_strokes
                            .get(entry.data)
                            .is_some_and(|(_, p)| p.intersects(&polygon))
                    })
            });
            let touches_exact_ring = self
                .exact_rings
                .iter()
                .any(|ring| ring.intersects(&polygon));
            let shape = MultiPolygon::new(vec![polygon]);
            if touches_stroke && !touches_exact_ring {
                written.extend(step_outline::step_outline(&shape, false, drills, geometry).0);
            } else {
                // Independent filled graphics and vias retain their source curves.
                written.extend(shape.difference_fast(drills).0);
            }
        }
        MultiPolygon::new(written)
    }

    /// The letter outlines alone, as one shape.
    fn outlined_union(&self) -> MultiPolygon {
        joined::union(&self.outlined)
    }
}

/// Knockout box margin in text heights; measured against kicad-cli; see docs/kicad-text-metrics.md.
const KNOCKOUT_MARGIN: f64 = 1.0 / 9.0;

/// Build in the text's local frame, then transform the rectangle with its glyphs.
fn knockout(text: &board_model::Text, mut ink: Vec<Polygon>) -> Vec<Polygon> {
    if let Some(shape) = &text.knockout_shape {
        ink.extend(shape.holes.iter().filter_map(contour));
    }
    if let Some(frame) = text.knockout_frame.as_ref().and_then(contour) {
        return frame.difference(&joined::union(&ink)).0;
    }
    let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
    let mirror = if text.mirrored { -1.0 } else { 1.0 };
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let backing = text
        .knockout_shape
        .as_ref()
        .and_then(|s| contour(&s.bounds));
    for c in ink
        .iter()
        .chain(backing.iter())
        .flat_map(|p| p.exterior().coords())
    {
        let dx = c.x - text.at.x;
        let dy = c.y - text.at.y;
        let x = (dx * cos + dy * sin) * mirror;
        let y = -dx * sin + dy * cos;
        let [left, bottom, right, top] = &mut bounds;
        *left = left.min(x);
        *bottom = bottom.min(y);
        *right = right.max(x);
        *top = top.max(y);
    }
    let [left, bottom, right, top] = bounds;
    if !bounds.iter().all(|n| n.is_finite()) {
        return Vec::new();
    }
    let pen = match text.font {
        board_model::TextFont::Stroke { width, .. } => {
            width.min(text.height.min(text.cell_width()) / 4.0)
        }
        _ => text.height * 0.1,
    };
    let margin = text
        .knockout_margin
        .or_else(|| text.knockout_shape.as_ref().map(|s| s.margin))
        .unwrap_or_else(|| (text.height * KNOCKOUT_MARGIN).max(pen / 2.0));
    let world = |x: f64, y: f64| Coord {
        x: text.at.x + x * mirror * cos - y * sin,
        y: text.at.y + x * mirror * sin + y * cos,
    };
    let rectangle = Polygon::new(
        LineString::new(vec![
            world(left - margin, bottom - margin),
            world(right + margin, bottom - margin),
            world(right + margin, top + margin),
            world(left - margin, top + margin),
            world(left - margin, bottom - margin),
        ]),
        vec![],
    );
    rectangle.difference(&joined::union(&ink)).0
}

/// What happened to a board's texts, for the notes.
#[derive(Default)]
struct TextCounts {
    drawn: usize,
    other_layers: usize,
    missing: usize,
    cut: usize,
    /// Texts left out because the board's texts had used up [`MAX_TEXT_SEGMENTS`].
    over_budget: usize,
    /// TrueType texts drawn as strokes, by font name: `false` when the board does not embed the
    /// font, `true` when its file cannot be used.
    truetype: std::collections::BTreeMap<(String, bool), usize>,
    /// Texts drawn with their font's own outlines.
    outlined: usize,
    /// Characters the embedded font has no glyph for.
    no_glyph: usize,
    /// Glyphs left out because the texts' budget was used up.
    glyphs_over_budget: usize,
    /// Glyphs that are too complex, out of range or could not be built.
    glyphs_failed: usize,
}

#[derive(Default)]
struct SideFaces {
    masked: Pile,
    paste: Pile,
    bare: Pile,
    pads: Pile,
    /// The mask openings of the bare pads: each pad grown by the mask expansion.
    opening: Pile,
    /// The drills of vias this side leaves open (not tented): cut from this side's copper, mask,
    /// laminate and silkscreen.
    open_drill: Pile,
    /// The drills of every via that reaches this side, for drawing policies that cut ink
    /// even over a tented via (KiCad and tscircuit).
    via_drill: Pile,
    silk: Pile,
    /// Copper pours (regions), for a look that draws the mask over a pour apart from the mask
    /// over other copper (see `Appearance::top_mask_over_pour`).
    pour: Pile,
}

/// An estimate of the faces of the solid an overlay's `shape` extrudes to: for each area, a top
/// and a bottom, plus one side face for each vertex of its outer ring and its holes.
fn faces(shape: &MultiPolygon) -> usize {
    shape.iter().fold(0usize, |total, p| {
        let ring = |l: &LineString| l.0.len().saturating_sub(1);
        let sides = p
            .interiors()
            .iter()
            .map(ring)
            .fold(ring(p.exterior()), usize::saturating_add);
        total.saturating_add(sides).saturating_add(2)
    })
}

/// Draws the largest overlay flat (no `thickness`) until the solids of the rest have at most
/// `budget` faces together. Returns the names of the overlays drawn flat, in the order they were
/// dropped.
///
/// The flat sheets sit a hair off the face, inside the solids' thickness, so a flat sheet beside
/// a solid one would be hidden by it (a flat mask under solid copper). One flat overlay therefore
/// takes all others of its side along, and their faces count as gone before we look at the next.
fn fit_faces(built: &mut [Built], budget: usize) -> Vec<String> {
    let mut sizes: Vec<(usize, usize)> = built
        .iter()
        .enumerate()
        .filter(|(_, b)| b.thickness.is_some())
        .map(|(i, b)| (faces(&b.shape), i))
        .collect();
    let mut total = sizes.iter().fold(0usize, |t, (n, _)| t.saturating_add(*n));
    // Largest first; the earlier overlay first among equals.
    sizes.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut flat = Vec::new();
    for &(_, largest) in &sizes {
        if total <= budget {
            break;
        }
        let Some(side) = built
            .get(largest)
            .filter(|b| b.thickness.is_some())
            .map(|b| b.side)
        else {
            continue;
        };
        for &(n, i) in &sizes {
            let whole_side = side == "top" || side == "bottom";
            if let Some(b) = built.get_mut(i).filter(|b| {
                b.thickness.is_some() && (i == largest || (whole_side && b.side == side))
            }) {
                b.thickness = None;
                b.z = b.flat_z;
                total = total.saturating_sub(n);
                flat.push(b.name.clone());
            }
        }
    }
    flat
}

/// The area of a multipolygon's rings as the package carries them: `outer` counter-clockwise,
/// `holes` clockwise, each ring open (its first point not repeated), in mm to 1 nm.
#[cfg(test)]
fn areas(shape: &MultiPolygon) -> Vec<Value> {
    areas_with_arcs(shape, None)
}

#[cfg(test)]
thread_local! { static SERIAL_EXPORT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

#[cfg(test)]
fn areas_with_arcs(shape: &MultiPolygon, sources: Option<&arcs::Sources>) -> Vec<Value> {
    areas_with_fill_arcs(shape, sources, false)
}
fn to_nanometers(points: &mut [[f64; 2]]) {
    for p in points {
        for v in p.iter_mut() {
            *v = (*v * 1e9).round() / 1e9;
        }
    }
}

fn areas_with_fill_arcs(
    shape: &MultiPolygon,
    sources: Option<&arcs::Sources>,
    filled: bool,
) -> Vec<Value> {
    let ring = |l: &LineString, want: WindingOrder| -> Vec<[f64; 2]> {
        let mut pts: Vec<[f64; 2]> = l
            .coords()
            .map(|c| [(c.x * 1e6).round() / 1e6, (c.y * 1e6).round() / 1e6])
            .collect();
        // Orient the output buffer directly; cloning the whole multipolygon first
        // doubles the live coordinate storage on large drilled boards.
        if l.winding_order().is_some_and(|order| order != want) {
            pts.reverse();
        }
        pts.dedup();
        while pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        pts
    };
    shape
        .iter()
        .filter_map(|p| {
            let mut outer = ring(p.exterior(), WindingOrder::CounterClockwise);
            if outer.len() < 3 {
                return None;
            }
            let mut holes: Vec<Vec<[f64; 2]>> = p
                .interiors()
                .iter()
                .map(|h| ring(h, WindingOrder::Clockwise))
                .filter(|h| h.len() >= 3)
                .collect();
            if let Some(sources) = sources {
                sources.restore_tangent_points(&mut outer);
                holes
                    .iter_mut()
                    .for_each(|h| sources.restore_tangent_points(h));
            }
            #[cfg(test)]
            let original = (outer.clone(), holes.clone());
            let outer_arcs = sources
                .map(|s| s.rim_with_fills(&mut outer, filled))
                .unwrap_or_default();
            let holes_arcs: Vec<_> = holes
                .iter_mut()
                .map(|h| {
                    sources
                        .map(|s| s.rim_with_fills(h, filled))
                        .unwrap_or_default()
                })
                .collect();
            #[cfg(test)]
            {
                let checked_outer: Vec<_> = outer_arcs.clone().values();
                let checked_holes: Vec<Vec<_>> = holes_arcs
                    .iter()
                    .map(|arcs| arcs.clone().values())
                    .collect();
                arcs::tests::check_snaps(&original, &outer, &holes, &checked_outer, &checked_holes);
            }
            // Snapped rim points come from sin/cos, whose last bit differs between
            // platform math libraries; a 1 nm grid keeps the package bytes the same on
            // every platform. Points already on the 1 µm grid are unchanged.
            to_nanometers(&mut outer);
            holes.iter_mut().for_each(|h| to_nanometers(h));
            let mut area = json!({ "outer": outer, "holes": holes });
            if !outer_arcs.is_empty() || holes_arcs.iter().any(|h| !h.is_empty()) {
                if let Some(map) = area.as_object_mut() {
                    map.insert("outer_arcs".into(), Value::Array(outer_arcs.values()));
                    map.insert(
                        "holes_arcs".into(),
                        Value::Array(
                            holes_arcs
                                .into_iter()
                                .map(|arcs| Value::Array(arcs.values()))
                                .collect(),
                        ),
                    );
                }
            }
            Some(area)
        })
        .collect()
}

/// Use the package's coordinate precision before shared boundaries are clipped.
fn rounded_ring(r: &LineString) -> LineString {
    let mut coords: Vec<Coord> = r
        .coords()
        .map(|c| Coord {
            x: (c.x * 1e6).round() / 1e6,
            y: (c.y * 1e6).round() / 1e6,
        })
        .collect();
    coords.dedup();
    LineString::new(coords)
}

/// Thin the shared boundary once, then restore any copper the simplification left outside.
/// The coat is wider than THIN, but the containment check also protects narrow features.
fn mask_skirt(copper: &MultiPolygon) -> MultiPolygon {
    let large = copper
        .iter()
        .fold(copper.0.len(), |n, p| n.saturating_add(p.interiors().len()))
        >= 4096;
    if let Some(groups) = spatial::components(copper, MASK_COAT) {
        return MultiPolygon::new(
            groups
                .iter()
                .flat_map(|g| mask_skirt_group(g, large).0)
                .collect(),
        );
    }
    mask_skirt_group(copper, large)
}

fn mask_skirt_group(copper: &MultiPolygon, large: bool) -> MultiPolygon {
    let buffer = copper.buffer(MASK_COAT);
    // A positive buffer normally contains the original copper. The containment check below
    // restores it if numerical rounding or thinning left any outside.
    let buffered = if large { buffer } else { copper.union(&buffer) };
    let (skirt, _) = thin::thin_keeping(&buffered, thin::THIN, &MultiPolygon::new(Vec::new()));
    let skirt = MultiPolygon::new(
        skirt
            .iter()
            .map(|p| {
                Polygon::new(
                    rounded_ring(p.exterior()),
                    p.interiors().iter().map(rounded_ring).collect(),
                )
            })
            .collect(),
    );
    if copper.difference_fast(&skirt).0.is_empty() {
        skirt
    } else {
        skirt.union_fast(copper)
    }
}

/// Remove unusable split pieces without simplifying their shared edges. Small usable pieces
/// touching copper stay: removing them could uncover a track or a pad. With `keep_small`, every
/// usable piece stays: a small piece of split ink is part of a stroke, not a leftover.
fn split_pieces(
    shape: MultiPolygon,
    copper: &MultiPolygon,
    keep_small: bool,
) -> (MultiPolygon, usize) {
    let mut validator = validity::Validity::default();
    let mut ring_ok = |r: &LineString| {
        if r.0.len() < 4 {
            return false;
        }
        let polygon = Polygon::new(r.clone(), vec![]);
        polygon.unsigned_area() >= 1e-6 && validator.valid(&polygon)
    };
    let mut dropped = 0usize;
    let mut kept = Vec::new();
    for p in shape {
        // Validate at the package's 1 nm precision, so rounding cannot introduce an
        // unchecked duplicate vertex or crossing after this filter.
        let p = Polygon::new(
            rounded_ring(p.exterior()),
            p.interiors().iter().map(rounded_ring).collect(),
        );
        // Removing an unusable hole fills it, so it cannot uncover copper or discard the
        // surrounding usable piece. Count each removed ring in the same sliver note.
        let holes = p
            .interiors()
            .iter()
            .filter(|h| {
                if ring_ok(h) {
                    true
                } else {
                    dropped = dropped.saturating_add(1);
                    false
                }
            })
            .cloned()
            .collect();
        let p = Polygon::new(p.exterior().clone(), holes);
        if ring_ok(p.exterior())
            && (keep_small || p.unsigned_area() >= thin::MIN_AREA || p.intersects(copper))
        {
            kept.push(p);
        } else {
            dropped = dropped.saturating_add(1);
        }
    }
    (MultiPolygon::new(kept), dropped)
}

/// One overlay before it is written into the manifest.
struct Built {
    name: String,
    kind: &'static str,
    finish: Option<&'static str>,
    side: &'static str,
    z: f64,
    /// The height the overlay is drawn at when it is flat (see [`MAX_SOLID_FACES`]).
    flat_z: f64,
    /// How far the areas are extruded from `z`, away from the board; `None` for a flat sheet.
    thickness: Option<f64>,
    shape: MultiPolygon,
    /// Letter outlines of TrueType texts inside `shape`: areas touching these are not thinned.
    text: MultiPolygon,
    color: String,
    finish_look: Finish,
    opacity: Option<f64>,
}

/// The board's outer contour as a polygon (`None` when it cannot be drawn), its drawable cutouts
/// gathered (united when the mask is cut; at most [`MAX_ITEMS`]), how many cutouts could not be
/// drawn (a further board that cannot be drawn counts with them), and how many were past the cap.
fn mask_outline(
    board: &Board,
    kicad: bool,
    geometry: &Geometry,
) -> (Option<MultiPolygon>, Pile, usize, usize) {
    // STEP sheets use the same fine chord budget as KiCad copper and ink.
    let draw = |c: &Contour| {
        if kicad {
            Geometry {
                chord: KICAD_CHORD,
                min_sides: MIN_CIRCLE_SIDES,
                pad_sides: MIN_CIRCLE_SIDES,
            }
            .contour(c)
        } else {
            contour_covering(c, geometry)
        }
    };
    let outer = draw(&board.outline.outer);
    let mut bad = 0usize;
    let mut cuts = Pile::default();
    let cutouts = || board.outlines().flat_map(|o| &o.cutouts);
    for c in cutouts().take(MAX_ITEMS) {
        cuts.add(draw(c), &mut bad);
    }
    // Further boards of the file, whose boxes touch neither each other nor the main one.
    let outline = outer.map(|p| {
        let mut faces = vec![p];
        for o in &board.more_outlines {
            match draw(&o.outer) {
                Some(face) => faces.push(face),
                None => bad = bad.saturating_add(1),
            }
        }
        MultiPolygon::new(faces)
    });
    let over = cutouts().count().saturating_sub(MAX_ITEMS);
    (outline, cuts, bad, over)
}

/// The board cutouts that overlap `copper` (none when it stays clear of every cutout).
fn cutouts_touching(cutouts: &MultiPolygon, copper: &MultiPolygon) -> MultiPolygon {
    MultiPolygon::new(
        cutouts
            .iter()
            .filter(|cut| copper.intersects(*cut))
            .cloned()
            .collect(),
    )
}

/// Centerline paths and effective pen width for a complete stroke text.
/// Returns `None` for outline fonts, unusable geometry, missing glyphs, or truncated text.
/// This preserves the paths before buffering so fabrication comparisons can measure length.
pub fn stroke_text_paths(text: &board_model::Text) -> Option<(Vec<Vec<Point>>, f64)> {
    if !matches!(text.font, board_model::TextFont::Stroke { .. }) {
        return None;
    }
    let drawn = text::draw(text)?;
    if drawn.missing != 0 || drawn.cut != 0 {
        return None;
    }
    Some((drawn.strokes, drawn.pen))
}

/// The overlays of a board whose substrate is `thickness` thick (its top face at z = thickness,
/// its bottom at z = 0, in the frame of the part named `board_part`), and notes on what was left
/// out. `fonts` are the TrueType files the board embeds, which texts in those fonts are drawn
/// with. `copper` says whether inner copper layers get overlays too.
pub fn overlays(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
) -> (Vec<Value>, Vec<Value>) {
    overlays_with_mask(board, fonts, thickness, board_part, copper, Mask::Conformal)
}

/// [`overlays`] with a choice of mask geometry.
pub fn overlays_with_mask(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    mask: Mask,
) -> (Vec<Value>, Vec<Value>) {
    overlays_within_mask(
        board,
        fonts,
        thickness,
        board_part,
        copper,
        mask,
        MAX_TEXT_SEGMENTS,
        POINTS,
        MAX_SOLID_FACES,
    )
}

/// Fabrication artwork keeps a 0.0005 mm chord tolerance through package drawing.
/// Mask and legend images define their own openings. Drills cut laminate and legend ink at
/// their nominal size, and copper at the plated bore (the nominal size when unplated).
pub fn gerber_overlays(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    mask: Mask,
) -> (Vec<Value>, Vec<Value>) {
    overlays_with_system_fonts_and_budget(
        board,
        fonts,
        thickness,
        board_part,
        copper,
        mask,
        MAX_TEXT_SEGMENTS,
        POINTS,
        MAX_SOLID_FACES,
        false,
        false,
        true,
        &SystemFonts::default(),
    )
}

/// Circuit JSON's small exposed via annuli need pad-level circle resolution.
#[cfg(feature = "tscircuit")]
pub fn tscircuit_overlays(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    mask: Mask,
) -> (Vec<Value>, Vec<Value>) {
    overlays_with_system_fonts_and_budget(
        board,
        fonts,
        thickness,
        board_part,
        copper,
        mask,
        MAX_TEXT_SEGMENTS,
        POINTS,
        MAX_SOLID_FACES,
        false,
        true,
        false,
        &if cfg!(test) {
            SystemFonts::default()
        } else {
            SystemFonts::native()
        },
    )
}

/// Matches the planar geometry observed in KiCad 10.0.8 STEP exports of our CC0 boards.
/// Ink crosses pads; copper has open plated bores even beneath tented mask.
/// Coatings are planar sheets for either mask option; pads extend 0.005 mm
/// beyond tracks. No KiCad file structures enter this drawing policy.
pub fn kicad_overlays(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    mask: Mask,
) -> (Vec<Value>, Vec<Value>) {
    overlays_with_system_fonts_and_budget(
        board,
        fonts,
        thickness,
        board_part,
        copper,
        mask,
        MAX_TEXT_SEGMENTS,
        POINTS,
        MAX_SOLID_FACES,
        true,
        false,
        false,
        &if cfg!(test) {
            SystemFonts::default()
        } else {
            SystemFonts::native()
        },
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn overlays_within(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    text_budget: usize,
    hole_budget: usize,
    face_budget: usize,
) -> (Vec<Value>, Vec<Value>) {
    overlays_within_mask(
        board,
        fonts,
        thickness,
        board_part,
        copper,
        Mask::Conformal,
        text_budget,
        PointBudgets {
            holes: hole_budget,
            areas: hole_budget,
        },
        face_budget,
    )
}

/// [`overlays`] with `text_budget` as the most text segments and outline points drawn (a
/// parameter so a test can use a small one), `points` as the budgets for copper holes and drawn
/// areas and `face_budget` as the most faces the overlays' solids have together.
#[allow(clippy::too_many_arguments)]
fn overlays_within_mask(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    mask_mode: Mask,
    text_budget: usize,
    points: PointBudgets,
    face_budget: usize,
) -> (Vec<Value>, Vec<Value>) {
    overlays_with_system_fonts_and_budget(
        board,
        fonts,
        thickness,
        board_part,
        copper,
        mask_mode,
        text_budget,
        points,
        face_budget,
        false,
        false,
        false,
        &if cfg!(test) {
            SystemFonts::default()
        } else {
            SystemFonts::native()
        },
    )
}

/// Draws with explicit system font roots; use empty roots for reproducible output.
pub fn overlays_with_system_fonts(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    system: &SystemFonts,
) -> (Vec<Value>, Vec<Value>) {
    overlays_with_system_fonts_and_budget(
        board,
        fonts,
        thickness,
        board_part,
        copper,
        Mask::Conformal,
        MAX_TEXT_SEGMENTS,
        POINTS,
        MAX_SOLID_FACES,
        false,
        false,
        false,
        system,
    )
}

#[allow(clippy::too_many_arguments)]
fn overlays_with_system_fonts_and_budget(
    board: &Board,
    fonts: &[EmbeddedFont],
    thickness: f64,
    board_part: &str,
    copper: Copper,
    mask_mode: Mask,
    text_budget: usize,
    points: PointBudgets,
    face_budget: usize,
    kicad: bool,
    tscircuit: bool,
    fabrication: bool,
    system: &SystemFonts,
) -> (Vec<Value>, Vec<Value>) {
    let geometry = Geometry::for_format(kicad || fabrication, tscircuit);
    // The rules measured against Altium's own artwork, for boards of no other format.
    let altium = !(kicad || tscircuit || fabrication);
    let arc_scope = arcs::Scope::new();
    let mut local_fonts = Vec::new();
    let mut local_notes = Vec::new();
    // Resolve each distinct family/style once, within a small total memory budget.
    let mut requested = Vec::new();
    let mut font_bytes = 0usize;
    for t in board.texts.iter().take(MAX_ITEMS) {
        if !matches!(t.font, TextFont::TrueType { .. })
            || t.line_pitch.is_none()
            || board_text::embedded_face(fonts, t).is_some()
            || requested.contains(&t.font)
        {
            continue;
        }
        if requested.len() >= MAX_FONT_NOTES {
            break;
        }
        requested.push(t.font.clone());
        if let Some(face) = system.find(&t.font) {
            font_bytes = font_bytes.saturating_add(face.data.len());
            if font_bytes <= 64 << 20 {
                local_notes.push(json!({"severity":"Info", "message":format!("font {:?} drawn using {}", t.font, face.path.display())}));
                local_fonts.push((t.font.clone(), face));
            }
        }
    }
    let top = SideFaces::default();
    let bottom = SideFaces::default();
    // The drills of pads cut copper, mask and silkscreen. A tented via side (the file says so, or
    // says nothing) is a solid copper disc under its mask (a small raised dot), not a black hole,
    // and its drill leaves the silkscreen whole. A side the file says is not tented gets a mask
    // opening and an open drill (`open_drill`). A via reaches only
    // the faces and inner layers its span covers. The board part and the plating keep the real
    // hole.
    let mut holes = Pile::default();
    let mut ink_holes = Pile::default();
    // Vias drawn tented because the file does not say.
    let mut guessed_tenting = 0usize;
    let mut unshrunk = 0usize;
    let mut ignored_bottom = 0usize;
    let extended_graphics = !board.mask_openings.is_empty()
        || board
            .graphics
            .iter()
            .any(|g| matches!(g, Graphic::Area { .. }));
    let (mut inner, mut unusable, mut other_graphics) = (0usize, 0usize, 0usize);
    let mut hole_counts = HoleCounts::default();
    let mut hole_budget = points.holes;
    let mut path_budget = path_budget::PathBudget::new(points.holes);
    // Where a copper item's layer puts it.
    enum On {
        Face(Side),
        /// An inner copper layer whose place in the stack is known, by layer index.
        Inner(usize),
        /// A layer that stands for all copper (Multi-Layer).
        Through,
        /// A copper layer whose place in the stack is not known: its copper is on no layer we
        /// draw.
        Unplaced,
        /// No such layer, or not a copper layer.
        Unusable,
    }
    let on = |i: usize| match board.layers.get(i) {
        Some(l) if matches!(l.kind, LayerKind::Copper | LayerKind::Plane) => {
            match (l.side, l.position) {
                (Some(side), _) => On::Face(side),
                (None, Some(_)) => On::Inner(i),
                (None, None) if board.is_all_copper(i) => On::Through,
                (None, None) => On::Unplaced,
            }
        }
        _ => On::Unusable,
    };
    // Copper items on layers with no known place, counted by layer, and the vias that end on
    // such a layer.
    let mut unplaced_items = BTreeMap::<usize, usize>::new();
    let mut unplaced_ends = BTreeSet::<usize>::new();
    let mut unplaced_vias = 0usize;
    // The inner layers that get overlays (none unless asked for), and their piles.
    let inner_layers: Vec<usize> = if copper == Copper::All {
        (0..board.layers.len())
            .filter(|&i| matches!(on(i), On::Inner(_)))
            .collect()
    } else {
        Vec::new()
    };
    let mut inner_piles: Vec<Pile> = inner_layers.iter().map(|_| Pile::default()).collect();
    // The drills of the vias that reach each inner layer, cut from it.
    let mut copper_holes = Pile::default();
    let mut copper_via_holes: [Pile; 2] = [Pile::default(), Pile::default()];
    let mut inner_via_drills: Vec<Pile> = inner_layers.iter().map(|_| Pile::default()).collect();
    // Vias and drilled pads have a pad on each inner signal layer, but none on a plane, which
    // has its clearances and reliefs instead.
    let takes_pads: Vec<bool> = inner_layers
        .iter()
        .map(|&i| {
            board
                .layers
                .get(i)
                .is_some_and(|l| l.kind != LayerKind::Plane)
        })
        .collect();
    let mut faces = (top, bottom);
    // Real fabs open the mask a little wider than each pad (and than each via not tented); a
    // board may also say to open it narrower.
    let via_usable = |e: &f64| e.is_finite() && e.abs() <= MAX_MASK_EXPANSION;
    let expansion = board
        .solder_mask_expansion
        .filter(via_usable)
        .unwrap_or(DEFAULT_SOLDER_MASK_EXPANSION);
    // A pad's or via's own expansion on one side (negative allowed), else the board's.
    let side_expansion = |own: Option<f64>| own.filter(via_usable).unwrap_or(expansion);
    // Whether a via with this span reaches a face: one of its end layers is that face's copper.
    let reaches = |span: Option<(usize, usize)>, side: Side| match span {
        None => true,
        Some((a, b)) => [a, b].iter().any(|&i| {
            board
                .layers
                .get(i)
                .is_some_and(|l| l.side == Some(side) && l.kind == LayerKind::Copper)
        }),
    };
    // Whether a via with this span has copper on an inner layer: the layer lies between its ends
    // (every layer when the span is unknown or its ends cannot be placed).
    let in_span = |span: Option<(usize, usize)>, inner_layer: usize| {
        let depth = |i: usize| {
            board
                .layers
                .get(i)
                .and_then(|l| l.position)
                .map(|p| p.depth)
        };
        match span.map(|(a, b)| (depth(a), depth(b), depth(inner_layer))) {
            Some((Some(a), Some(b), Some(d))) => {
                d >= a.min(b) - SPAN_TOLERANCE && d <= a.max(b) + SPAN_TOLERANCE
            }
            _ => true,
        }
    };
    let shown = board.copper.len().min(MAX_ITEMS);
    let shown_graphics = board.graphics.len().min(MAX_ITEMS.saturating_sub(shown));
    let opening_budget = MAX_ITEMS
        .saturating_sub(shown)
        .saturating_sub(shown_graphics);
    let skipped = board
        .copper
        .len()
        .saturating_sub(shown)
        .saturating_add(board.graphics.len().saturating_sub(shown_graphics))
        .saturating_add(board.texts.len().saturating_sub(MAX_ITEMS))
        .saturating_add(board.mask_openings.len().saturating_sub(opening_budget));
    // Share the board outline between drilled-pad clipping and the solder mask.
    let (outline, cutouts, bad_cutouts, over_cutouts) =
        mask_outline(board, kicad || fabrication, &geometry);
    let mapped_drills: std::collections::HashMap<_, _> = board
        .copper
        .iter()
        .take(MAX_ITEMS)
        .filter_map(|item| match item {
            CopperItem::PolygonPad {
                at,
                shapes,
                hole: Some(hole),
                ..
            } if shapes.is_empty() => Some(((at.x.to_bits(), at.y.to_bits()), *hole)),
            _ => None,
        })
        .collect();
    for item in board.copper.iter().take(MAX_ITEMS) {
        let emptied_before = hole_counts.emptied;
        // The mask opening on each side (top, bottom) of a pad: `None` when that side is tented,
        // an empty list when the opening cannot be drawn (the pad itself is opened instead).
        let mut bottom_shapes = None;
        let mut opened: [Option<Vec<Polygon>>; 2] = [Some(Vec::new()), Some(Vec::new())];
        // A drilled pad's hole: `Some(None)` when it cannot be drawn.
        let (layer, shapes, bare, drill): (usize, Vec<Polygon>, bool, Option<Option<Polygon>>) =
            match item {
                CopperItem::Track {
                    layer,
                    from,
                    to,
                    width,
                    ..
                } => (
                    *layer,
                    geometry.stroke(*from, *to, *width).into_iter().collect(),
                    false,
                    None,
                ),
                CopperItem::TrackArc {
                    layer,
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    width,
                    ..
                } => (
                    *layer,
                    geometry.arc_stroke(*center, *radius, *start_deg, *end_deg, *width),
                    false,
                    None,
                ),
                CopperItem::Region {
                    layer,
                    contour: c,
                    holes: cuts,
                    ..
                } => {
                    if kicad {
                        arcs::filled_contour(c);
                        for cut in cuts {
                            arcs::filled_contour(cut);
                        }
                    }
                    (
                        *layer,
                        region(
                            &if altium
                                && board
                                    .layers
                                    .get(*layer)
                                    .is_some_and(|l| l.kind == LayerKind::Plane)
                            {
                                geometry.plane()
                            } else {
                                geometry
                            },
                            c,
                            cuts,
                            &mut hole_budget,
                            &mut hole_counts,
                        ),
                        false,
                        None,
                    )
                }
                CopperItem::Via {
                    protection: _,
                    net: _,
                    at,
                    diameter,
                    drill,
                    tented,
                    mask_expansion,
                    layers: span,
                } => {
                    let via_geometry = Geometry {
                        min_sides: geometry.pad_sides,
                        ..geometry
                    };
                    match via_geometry.circle(*at, diameter / 2.0) {
                        Some(ring) => {
                            // The drill, counted once if it cannot be drawn (no diameter).
                            let hole = via_geometry.circle(*at, drill / 2.0);
                            if hole.is_none() {
                                unusable = unusable.saturating_add(1);
                            }
                            let copper_hole = if kicad || fabrication {
                                geometry.circle(*at, (drill / 2.0 - VIA_BORE_INSET).max(0.0))
                            } else {
                                hole.clone()
                            };
                            // Which inner layers a via with such an end joins is not known: it
                            // gets no ring on any of them, but its drill still cuts them.
                            let lost_end = span.and_then(|(a, b)| {
                                [a, b].into_iter().find(|&i| matches!(on(i), On::Unplaced))
                            });
                            if let Some(end) = lost_end.filter(|_| !inner_layers.is_empty()) {
                                unplaced_ends.insert(end);
                                unplaced_vias = unplaced_vias.saturating_add(1);
                            }
                            for (((pile, drills), takes), &layer) in inner_piles
                                .iter_mut()
                                .zip(&mut inner_via_drills)
                                .zip(&takes_pads)
                                .zip(&inner_layers)
                            {
                                if !in_span(*span, layer) {
                                    continue;
                                }
                                // A fabrication set's copper comes from its layer images,
                                // which give up a via's lands when its ring is its own.
                                if *takes
                                    && (!fabrication || diameter > drill)
                                    && lost_end.is_none()
                                {
                                    pile.polygons.push(ring.clone());
                                }
                                drills.polygons.extend(copper_hole.clone());
                            }
                            // A via's own expansion may be negative (a smaller opening), but the
                            // opening never shrinks below the drill.
                            let mut guessed = false;
                            let sides = [
                                (Side::Top, tented[0], mask_expansion[0]),
                                (Side::Bottom, tented[1], mask_expansion[1]),
                            ];
                            for (side, flag, own) in sides {
                                let open_by = own.filter(via_usable).unwrap_or(expansion);
                                let open_radius = (diameter / 2.0 + open_by).max(drill / 2.0);
                                if !reaches(*span, side) {
                                    continue;
                                }
                                let f = match side {
                                    Side::Top => &mut faces.0,
                                    Side::Bottom => &mut faces.1,
                                };
                                if let Some(pile) =
                                    copper_via_holes.get_mut(usize::from(side == Side::Bottom))
                                {
                                    pile.polygons.extend(copper_hole.clone());
                                }
                                if !fabrication || diameter > drill {
                                    f.masked.polygons.push(ring.clone());
                                }
                                f.via_drill.polygons.extend(hole.clone());
                                match flag {
                                    Some(false) => {
                                        let open = geometry.circle(*at, open_radius);
                                        f.opening.add(open, &mut unusable);
                                        f.open_drill.polygons.extend(hole.clone());
                                    }
                                    Some(true) => {}
                                    None => guessed = true,
                                }
                            }
                            if guessed {
                                guessed_tenting = guessed_tenting.saturating_add(1);
                            }
                        }
                        None => unusable = unusable.saturating_add(1),
                    }
                    continue;
                }
                CopperItem::PolygonPad {
                    layer,
                    at,
                    shapes: outlines,
                    bottom,
                    hole,
                    tented,
                    mask_expansion,
                    ..
                } => {
                    let uses_bottom =
                        hole.is_some() && matches!(on(*layer), On::Through | On::Inner(_));
                    if bottom.is_some() && !uses_bottom {
                        ignored_bottom = ignored_bottom.saturating_add(1);
                    }
                    let bottom = if uses_bottom { bottom.as_ref() } else { None };
                    let sides = opened.iter_mut().zip(tented).zip(mask_expansion);
                    for (k, ((open, side_tented), side_by)) in sides.enumerate() {
                        let by = side_expansion(*side_by);
                        let outlines = if k == 1 {
                            bottom.unwrap_or(outlines)
                        } else {
                            outlines
                        };
                        *open = match side_tented {
                            Some(true) => None,
                            _ => 'open: {
                                if by < 0.0 {
                                    let left = match outlines.as_slice() {
                                        [one] => (if kicad || altium {
                                            geometry
                                        } else {
                                            Geometry {
                                                chord: CHORD,
                                                ..geometry
                                            }
                                        })
                                        .contour(one)
                                        .and_then(|p| shrink::shrunk(&p, -by)),
                                        _ => None,
                                    };
                                    if let Some(left) = left {
                                        // As for a plain pad, the opening is never smaller
                                        // than the drill, and a pad without one that is shrunk
                                        // away has no opening.
                                        let drill = hole
                                            .or_else(|| {
                                                mapped_drills
                                                    .get(&(at.x.to_bits(), at.y.to_bits()))
                                                    .copied()
                                            })
                                            .and_then(|h| geometry.hole_polygon(*at, 0.0, h));
                                        let shapes: Vec<_> =
                                            left.into_iter().chain(drill).collect();
                                        break 'open (!shapes.is_empty()).then_some(shapes);
                                    }
                                    // We cannot shrink this outline: it is opened as itself.
                                    unshrunk = unshrunk.saturating_add(1);
                                }
                                let octagons: Option<Vec<Contour>> = (altium && by > 0.0)
                                    .then(|| {
                                        outlines.iter().map(|c| grown_octagon(c, by)).collect()
                                    })
                                    .flatten();
                                let curved = outlines.iter().any(|c| {
                                    c.segments.len() == 2
                                        && c.segments
                                            .iter()
                                            .any(|s| matches!(s, Segment::Line { .. }))
                                        && c.segments.iter().any(|s| {
                                            s.sweep_deg().is_some_and(|sweep| {
                                                (sweep.abs() - 180.0).abs() < 1e-6
                                            })
                                        })
                                });
                                let shapes: Vec<_> = if let Some(octagons) = &octagons {
                                    octagons
                                        .iter()
                                        .filter_map(|c| geometry.contour(c))
                                        .collect()
                                } else {
                                    outlines
                                        .iter()
                                        .flat_map(|c| {
                                            if kicad && curved && by == 0.0 {
                                                step_outline::mask_contour(c).into_iter().collect()
                                            } else {
                                                // Fabrication and tscircuit pads keep the
                                                // coarse chords of their own comparisons.
                                                grown_with_geometry(
                                                    c,
                                                    by,
                                                    &if kicad || altium {
                                                        geometry
                                                    } else {
                                                        Geometry {
                                                            chord: CHORD,
                                                            ..geometry
                                                        }
                                                    },
                                                )
                                            }
                                        })
                                        .collect()
                                };
                                Some(if kicad && curved && by == 0.0 {
                                    let mut opening = spatial::union(&MultiPolygon::new(shapes));
                                    let faces: Vec<Polygon> = board
                                        .outlines()
                                        .filter_map(|o| geometry.contour(&o.outer))
                                        .collect();
                                    if !faces.is_empty() {
                                        opening = opening.intersection(&MultiPolygon::new(faces));
                                    }
                                    step_outline::mask_opening(&opening, &geometry).0
                                } else {
                                    shapes
                                })
                            }
                        };
                    }
                    bottom_shapes = bottom.map(|outlines| {
                        outlines
                            .iter()
                            .filter_map(|c| geometry.contour(c))
                            .collect::<Vec<_>>()
                    });
                    (
                        *layer,
                        outlines
                            .iter()
                            .filter_map(|c| geometry.contour(c))
                            .collect(),
                        true,
                        hole.map(|h| geometry.hole_polygon(*at, 0.0, h)),
                    )
                }
                CopperItem::Pad {
                    layer,
                    at,
                    shape,
                    size_x,
                    size_y,
                    bottom,
                    rotation_deg,
                    hole,
                    tented,
                    mask_expansion,
                    ..
                } => {
                    let uses_bottom =
                        hole.is_some() && matches!(on(*layer), On::Through | On::Inner(_));
                    if bottom.is_some() && !uses_bottom {
                        ignored_bottom = ignored_bottom.saturating_add(1);
                    }
                    let bottom = if uses_bottom { bottom.as_ref() } else { None };
                    let sides = opened.iter_mut().zip(tented).zip(mask_expansion);
                    for (k, ((open, side_tented), side_by)) in sides.enumerate() {
                        let (shape, size_x, size_y) = if k == 1 {
                            bottom.copied().unwrap_or((*shape, *size_x, *size_y))
                        } else {
                            (*shape, *size_x, *size_y)
                        };
                        let by = side_expansion(*side_by);
                        // The opening is the pad grown by `by` on every side (shrunk when it is
                        // negative), but never smaller than the drill, and never below zero
                        // size: a pad shrunk away has no opening.
                        let mask_hole = hole.or_else(|| {
                            mapped_drills
                                .get(&(at.x.to_bits(), at.y.to_bits()))
                                .map(|h| h.turned(-*rotation_deg))
                        });
                        let (reach_x, reach_y) = mask_hole.map_or((0.0, 0.0), hole_reach);
                        let w = (size_x + 2.0 * by).max(reach_x.max(0.0));
                        let h = (size_y + 2.0 * by).max(reach_y.max(0.0));
                        *open = if *side_tented == Some(true) || w <= 0.0 || h <= 0.0 {
                            None
                        } else {
                            // A rounded corner's radius grows by `by` too (not in proportion to
                            // the size).
                            let open_shape = match shape {
                                PadShape::RoundedRectangle { radius_ratio } => {
                                    let short = size_x.min(size_y);
                                    PadShape::RoundedRectangle {
                                        radius_ratio: ((radius_ratio.clamp(0.0, 0.5) * short + by)
                                            / w.min(h))
                                        .clamp(0.0, 0.5),
                                    }
                                }
                                other => other,
                            };
                            Some(
                                geometry
                                    .pad(*at, open_shape, w, h, *rotation_deg)
                                    .into_iter()
                                    .collect(),
                            )
                        };
                    }
                    bottom_shapes = bottom.map(|(shape, w, h)| {
                        geometry
                            .pad(*at, *shape, *w, *h, *rotation_deg)
                            .into_iter()
                            .collect::<Vec<_>>()
                    });
                    (
                        *layer,
                        geometry
                            .pad(*at, *shape, *size_x, *size_y, *rotation_deg)
                            .into_iter()
                            .collect(),
                        true,
                        hole.map(|h| geometry.hole_polygon(*at, *rotation_deg, h)),
                    )
                }
            };
        if shapes.is_empty() && bottom_shapes.as_ref().is_none_or(Vec::is_empty) {
            // A pad with no artwork can still carry a physical drill after layer mapping.
            if let Some(Some(hole)) = &drill {
                holes.polygons.push(hole.clone());
                if kicad {
                    ink_holes.polygons.push(hole.clone());
                }
                if kicad || fabrication {
                    let (at, shaped, plated) = match item {
                        CopperItem::PolygonPad {
                            at, hole, plated, ..
                        } => (*at, *hole, *plated),
                        _ => (Point::default(), None, false),
                    };
                    if plated {
                        copper_holes.polygons.extend(
                            shaped
                                .and_then(|h| h.inset(PLATING_THICKNESS))
                                .and_then(|h| geometry.hole_polygon(at, 0.0, h)),
                        );
                    } else {
                        copper_holes.polygons.push(hole.clone());
                    }
                }
                continue;
            }
            if hole_counts.emptied == emptied_before {
                unusable = unusable.saturating_add(1);
            }
            continue;
        }
        // Only pads whose drill crosses the outline need edge clipping. Keeping this
        // local preserves the existing geometry of ordinary pads and other copper.
        let edge_clip = drill.as_ref().and_then(|d| d.as_ref()).and_then(|d| {
            outline.as_ref().filter(|o| {
                MultiPolygon::new(vec![d.clone()])
                    .difference_fast(o)
                    .unsigned_area()
                    > 1e-10
            })
        });
        let clip_pad = |shapes: Vec<Polygon>| -> Vec<Polygon> {
            match edge_clip {
                Some(clip) => MultiPolygon::new(shapes).intersection_fast(clip).0,
                None => shapes,
            }
        };
        let shapes = if edge_clip.is_some() {
            clip_pad(shapes)
        } else {
            shapes
        };
        if edge_clip.is_some() {
            bottom_shapes = bottom_shapes.map(clip_pad);
        }
        let sides: &[Side] = match (on(layer), bare && drill.is_some()) {
            (On::Face(Side::Top), _) => &[Side::Top],
            (On::Face(Side::Bottom), _) => &[Side::Bottom],
            // A drilled pad goes through every copper layer.
            (On::Through | On::Inner(_), true) => {
                for ((pile, &layer), _) in inner_piles
                    .iter_mut()
                    .zip(&inner_layers)
                    .zip(&takes_pads)
                    .filter(|(_, takes)| **takes)
                {
                    let overrides = match item {
                        CopperItem::Pad { inner, .. } | CopperItem::PolygonPad { inner, .. } => {
                            Some(inner)
                        }
                        _ => None,
                    };
                    if let Some((_, contours)) =
                        overrides.and_then(|v| v.iter().find(|(i, _)| *i == layer))
                    {
                        pile.polygons.extend(clip_pad(
                            contours
                                .iter()
                                .filter_map(|c| geometry.contour(c))
                                .collect(),
                        ));
                    } else {
                        pile.polygons.extend(shapes.iter().cloned());
                    }
                }
                &[Side::Top, Side::Bottom]
            }
            (On::Inner(i), false) => {
                match inner_layers
                    .iter()
                    .position(|&l| l == i)
                    .and_then(|k| inner_piles.get_mut(k))
                {
                    Some(pile) => pile.polygons.extend(shapes),
                    None => inner = inner.saturating_add(1),
                }
                continue;
            }
            (On::Through, false) => {
                inner = inner.saturating_add(1);
                continue;
            }
            // On no face and no inner layer. A pad's drill is still cut below.
            (On::Unplaced, _) => {
                let n = unplaced_items.entry(layer).or_default();
                *n = n.saturating_add(1);
                &[]
            }
            (On::Unusable, _) => {
                unusable = unusable.saturating_add(1);
                continue;
            }
        };
        let mut empty_side = false;
        for side in sides {
            let f = match side {
                Side::Top => &mut faces.0,
                Side::Bottom => &mut faces.1,
            };
            let k = usize::from(*side == Side::Bottom);
            let shapes = if k == 1 {
                bottom_shapes.as_ref().unwrap_or(&shapes)
            } else {
                &shapes
            };
            empty_side |= shapes.is_empty();
            if kicad && matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }) {
                f.pads.polygons.extend(shapes.iter().cloned());
            }
            if matches!(item, CopperItem::Region { .. }) {
                f.pour.polygons.extend(shapes.iter().cloned());
            }
            // A pad side with no opening is tented: its copper stays under the mask.
            let open = if bare {
                opened.get(k).and_then(|o| o.as_ref())
            } else {
                None
            };
            let target = if open.is_some() {
                &mut f.bare
            } else {
                &mut f.masked
            };
            if kicad {
                if matches!(item, CopperItem::TrackArc { start_deg, end_deg, .. }
                    if sweep(*start_deg, *end_deg) >= 360.0)
                {
                    target.exact_rings.extend(shapes.iter().cloned());
                }
                let raw: Vec<Polygon> = match item {
                    CopperItem::Track {
                        from, to, width, ..
                    } => silk::raw_stroke(*from, *to, *width).into_iter().collect(),
                    CopperItem::TrackArc {
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        width,
                        ..
                    } if sweep(*start_deg, *end_deg) < 360.0 => silk::raw_arc_stroke(
                        &geometry, *center, *radius, *start_deg, *end_deg, *width,
                    ),
                    _ => Vec::new(),
                };
                if raw.len() == shapes.len() {
                    target.copper_strokes.extend(
                        raw.into_iter()
                            .enumerate()
                            .map(|(i, p)| (target.polygons.len() + i, p)),
                    );
                }
            }
            target.polygons.extend(shapes.iter().cloned());
            if let Some(open) = open {
                // A pad whose opening cannot be drawn is opened as the pad itself.
                let opening = if open.is_empty() { shapes } else { open };
                f.opening.polygons.extend(opening.iter().cloned());
            }
        }
        let bad_drill = drill.is_some_and(|hole| {
            let bad = hole.is_none();
            if kicad || fabrication {
                let plated = match item {
                    CopperItem::Pad { plated, .. } | CopperItem::PolygonPad { plated, .. } => {
                        *plated
                    }
                    _ => false,
                };
                if let Some(p) = &hole {
                    if plated {
                        let inset = match item {
                            CopperItem::Pad {
                                at,
                                rotation_deg,
                                hole,
                                ..
                            } => hole
                                .and_then(|h| h.inset(PLATING_THICKNESS))
                                .and_then(|h| geometry.hole_polygon(*at, *rotation_deg, h)),
                            CopperItem::PolygonPad { at, hole, .. } => hole
                                .and_then(|h| h.inset(PLATING_THICKNESS))
                                .and_then(|h| geometry.hole_polygon(*at, 0.0, h)),
                            _ => None,
                        };
                        copper_holes.polygons.extend(inset);
                    } else {
                        copper_holes.polygons.push(p.clone());
                    }
                }
            }
            if kicad {
                let ink_hole = match item {
                    CopperItem::Pad {
                        at,
                        hole: Some(Hole::Round { diameter }),
                        ..
                    }
                    | CopperItem::PolygonPad {
                        at,
                        hole: Some(Hole::Round { diameter }),
                        ..
                    } => silk::drill(*at, *diameter / 2.0),
                    _ => hole.clone(),
                };
                ink_holes.polygons.extend(ink_hole);
            }
            holes.polygons.extend(hole);
            bad
        });
        if empty_side || bad_drill {
            unusable = unusable.saturating_add(1);
        }
    }
    let (mut top, mut bottom) = faces;
    // Texts on a face's copper or silkscreen, drawn as pen strokes.
    let mut texts = TextCounts::default();
    let mut budget = text_budget;
    let boolean_text = arcs::BooleanContours::new();
    for t in board.texts.iter().take(MAX_ITEMS) {
        if matches!(on(t.layer), On::Unplaced) {
            let n = unplaced_items.entry(t.layer).or_default();
            *n = n.saturating_add(1);
            continue;
        }
        let pile = match board.layers.get(t.layer).map(|x| (x.kind, x.side)) {
            Some((LayerKind::Silkscreen, Some(Side::Top))) => &mut top.silk,
            Some((LayerKind::SolderMask, Some(Side::Top))) if kicad => &mut top.opening,
            Some((LayerKind::Paste, Some(Side::Top))) => &mut top.paste,
            Some((LayerKind::Silkscreen, Some(Side::Bottom))) => &mut bottom.silk,
            Some((LayerKind::SolderMask, Some(Side::Bottom))) if kicad => &mut bottom.opening,
            Some((LayerKind::Paste, Some(Side::Bottom))) => &mut bottom.paste,
            Some((LayerKind::Copper, Some(Side::Top))) => &mut top.masked,
            Some((LayerKind::Copper, Some(Side::Bottom))) => &mut bottom.masked,
            Some((LayerKind::Copper, None)) => {
                match inner_layers
                    .iter()
                    .position(|&l| l == t.layer)
                    .and_then(|k| inner_piles.get_mut(k))
                {
                    Some(pile) => pile,
                    None => {
                        inner = inner.saturating_add(1);
                        continue;
                    }
                }
            }
            _ => {
                texts.other_layers = texts.other_layers.saturating_add(1);
                continue;
            }
        };
        if budget == 0 {
            texts.over_budget = texts.over_budget.saturating_add(1);
            continue;
        }
        // A TrueType text whose font the board embeds is drawn with the font's outlines; one
        // whose font is missing or unusable falls back to strokes.
        let mut unreadable = false;
        if let TextFont::TrueType { .. } = &t.font {
            let embedded = board_text::embedded_face(fonts, t);
            let local = local_fonts.iter().find(|(wanted, _)| wanted == &t.font);
            let outlined = embedded
                .map(|font| board_text::outline(t, &font.data, budget))
                .or_else(|| {
                    local.map(|(_, face)| {
                        board_text::outline_face(t, &face.data, face.index, budget)
                    })
                });
            if let Some(outlined) = outlined {
                match outlined {
                    Ok(Some(o)) => {
                        budget = budget.saturating_sub(o.points);
                        texts.cut = texts.cut.saturating_add(o.cut);
                        texts.no_glyph = texts.no_glyph.saturating_add(o.missing);
                        texts.glyphs_over_budget =
                            texts.glyphs_over_budget.saturating_add(o.over_budget);
                        texts.glyphs_failed = texts.glyphs_failed.saturating_add(o.failed);
                        let kicad_silk = kicad
                            && board
                                .layers
                                .get(t.layer)
                                .is_some_and(|l| l.kind == LayerKind::Silkscreen);
                        if kicad_silk {
                            if t.knockout {
                                pile.font_knockouts.extend(knockout(t, o.areas));
                            } else {
                                pile.font_ink.extend(o.areas);
                            }
                        } else if t.knockout {
                            pile.outlined.extend(knockout(t, o.areas));
                        } else {
                            pile.outlined.extend(o.areas);
                        }
                        texts.outlined = texts.outlined.saturating_add(1);
                        continue;
                    }
                    Ok(None) => {
                        unusable = unusable.saturating_add(1);
                        continue;
                    }
                    Err(_) => unreadable = true,
                }
            }
        }
        let Some(drawn) = text::draw(t) else {
            unusable = unusable.saturating_add(1);
            continue;
        };
        texts.missing = texts.missing.saturating_add(drawn.missing);
        texts.cut = texts.cut.saturating_add(drawn.cut);
        let (mut added, mut failed) = (0usize, 0usize);
        let mut glyph_ink = Vec::new();
        // KiCad unites a text's raw strokes with the rest of the layer (a knockout text cuts
        // them from its box first); its STEP writer then simplifies the united outline.
        let kicad_silk = kicad
            && board
                .layers
                .get(t.layer)
                .is_some_and(|l| l.kind == LayerKind::Silkscreen);
        let kicad_mask = kicad
            && board
                .layers
                .get(t.layer)
                .is_some_and(|l| l.kind == LayerKind::SolderMask);
        let kicad_copper = kicad
            && !t.knockout
            && board
                .layers
                .get(t.layer)
                .is_some_and(|l| l.kind == LayerKind::Copper);
        let raw = kicad_silk || kicad_mask || kicad_copper || (kicad && t.knockout);
        let ink_stroke = |a, b| {
            if raw {
                silk::raw_stroke(a, b, drawn.pen)
            } else if kicad_silk {
                silk::stroke(&geometry, a, b, drawn.pen)
            } else {
                geometry.stroke(a, b, drawn.pen)
            }
        };
        let mut segment = |a: Point, b: Point| match ink_stroke(a, b) {
            Some(p) => {
                if t.knockout || kicad_copper {
                    glyph_ink.push(p);
                } else if raw {
                    pile.strokes.push(p);
                } else {
                    pile.polygons.push(p);
                }
                added = added.saturating_add(1);
            }
            None => failed = failed.saturating_add(1),
        };
        for s in &drawn.strokes {
            match s.as_slice() {
                [only] => segment(*only, *only),
                _ => {
                    for pair in s.windows(2) {
                        if let [a, b] = pair {
                            segment(*a, *b);
                        }
                    }
                }
            }
        }
        if kicad_copper && added > 0 {
            let ink = spatial::union(&MultiPolygon::new(std::mem::take(&mut glyph_ink)));
            let written =
                step_outline::step_outline(&ink, false, &MultiPolygon::new(Vec::new()), &geometry);
            pile.polygons.extend(written.0);
        }
        if t.knockout && (added > 0 || t.knockout_shape.is_some()) {
            if kicad {
                pile.knockouts.extend(knockout(t, glyph_ink));
            } else {
                pile.outlined.extend(knockout(t, glyph_ink));
            }
        }
        budget = budget.saturating_sub(added.saturating_add(failed));
        if added > 0 {
            if t.line_pitch.is_none()
                && !matches!(
                    t.font,
                    TextFont::Stroke {
                        font: board_model::StrokeFont::KiCad
                            | board_model::StrokeFont::KiCadBold
                            | board_model::StrokeFont::KiCadItalic
                            | board_model::StrokeFont::KiCadBoldItalic,
                        ..
                    }
                )
            {
                texts.drawn = texts.drawn.saturating_add(1);
            }
            if let TextFont::TrueType { name, .. } = &t.font {
                let n = texts
                    .truetype
                    .entry((name.clone(), unreadable))
                    .or_default();
                *n = n.saturating_add(1);
            }
        }
        if (added == 0 && t.knockout_shape.is_none()) || failed > 0 {
            unusable = unusable.saturating_add(1);
        }
    }
    // Prepare mask text as ink before subtracting it from the coat. Copper
    // knockouts retain their separate measured outline path.
    if kicad {
        let holes = MultiPolygon::new(Vec::new());
        for (opening, pile) in [
            (false, &mut top.masked),
            (false, &mut bottom.masked),
            (true, &mut top.opening),
            (true, &mut bottom.opening),
        ]
        .into_iter()
        .chain(inner_piles.iter_mut().map(|p| (false, p)))
        {
            for (knockout, ink) in [
                (false, std::mem::take(&mut pile.strokes)),
                (true, std::mem::take(&mut pile.knockouts)),
            ] {
                if ink.is_empty() {
                    continue;
                }
                let united = spatial::union(&MultiPolygon::new(ink));
                let prepared = if opening {
                    step_outline::mask_text_outline(&united, knockout, &geometry)
                } else {
                    step_outline::step_outline(&united, knockout, &holes, &geometry)
                };
                pile.polygons.extend(prepared.0);
            }
        }
    }
    drop(boolean_text);
    // Choose the drawn areas and mask openings that are drawn, before drawing any.
    let takes_areas = |l: usize| {
        !matches!(on(l), On::Unplaced)
            && match board.layers.get(l).map(|x| (x.kind, x.side)) {
                Some((
                    LayerKind::Silkscreen
                    | LayerKind::SolderMask
                    | LayerKind::Paste
                    | LayerKind::Copper,
                    Some(_),
                )) => true,
                Some((LayerKind::Copper, None)) => inner_layers.contains(&l),
                _ => false,
            }
    };
    let mask_name = |side: Side| {
        board
            .layers
            .iter()
            .find(|l| l.kind == LayerKind::SolderMask && l.side == Some(side))
            .map_or_else(|| format!("{side:?} solder mask"), |l| l.name.clone())
    };
    let graphic_areas = board
        .graphics
        .iter()
        .take(shown_graphics)
        .filter_map(|g| match g {
            Graphic::Area {
                layer,
                contour,
                holes,
                ..
            } if takes_areas(*layer) => Some(area_budget::Area {
                outline: contour,
                holes,
                layer: board
                    .layers
                    .get(*layer)
                    .map_or_else(String::new, |l| l.name.clone()),
            }),
            _ => None,
        });
    let openings = board
        .mask_openings
        .iter()
        .take(opening_budget)
        .map(|o| area_budget::Area {
            outline: &o.contour,
            holes: &o.holes,
            layer: mask_name(o.side),
        });
    let areas: Vec<area_budget::Area> = graphic_areas.chain(openings).collect();
    let plan = area_budget::plan(&geometry, &areas, points);
    let mut kept = plan.keep.iter().copied();
    let mut area_budget_left = plan.budget;
    for g in board.graphics.iter().take(shown_graphics) {
        let l = match g {
            Graphic::Area { layer, .. }
            | Graphic::Path { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. } => *layer,
        };
        if matches!(on(l), On::Unplaced) {
            let n = unplaced_items.entry(l).or_default();
            *n = n.saturating_add(1);
            continue;
        }
        let pile = match board.layers.get(l).map(|x| (x.kind, x.side)) {
            Some((LayerKind::Silkscreen, Some(Side::Top))) => &mut top.silk,
            Some((LayerKind::SolderMask, Some(Side::Top))) => &mut top.opening,
            Some((LayerKind::Paste, Some(Side::Top))) => &mut top.paste,
            Some((LayerKind::Silkscreen, Some(Side::Bottom))) => &mut bottom.silk,
            Some((LayerKind::SolderMask, Some(Side::Bottom))) => &mut bottom.opening,
            Some((LayerKind::Paste, Some(Side::Bottom))) => &mut bottom.paste,
            Some((LayerKind::Copper, Some(Side::Top))) => &mut top.masked,
            Some((LayerKind::Copper, Some(Side::Bottom))) => &mut bottom.masked,
            Some((LayerKind::Copper, None)) => {
                let Some(pile) = inner_layers
                    .iter()
                    .position(|&i| i == l)
                    .and_then(|k| inner_piles.get_mut(k))
                else {
                    inner = inner.saturating_add(1);
                    continue;
                };
                pile
            }
            _ => {
                other_graphics = other_graphics.saturating_add(1);
                continue;
            }
        };
        if let Graphic::Path { contour, width, .. } = g {
            let mut raw = Vec::new();
            let mut limited = false;
            // Paths retain the measured Bezier outline on every layer, including copper.
            let path_geometry = Geometry::for_format(true, false);
            'segments: for segment in contour.segments.iter().take(path_budget::MAX_PATH_SEGMENTS) {
                match *segment {
                    Segment::Line { from, to } => {
                        if let Some(p) = silk::raw_stroke(from, to, *width) {
                            if !path_budget.take(&p) {
                                limited = true;
                                break 'segments;
                            }
                            raw.push(p);
                        } else {
                            unusable = unusable.saturating_add(1);
                        }
                    }
                    // An arc is stroked exactly, as a standalone arc is; a clockwise one is
                    // the same curve run the other way.
                    Segment::Arc {
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        clockwise,
                    } => {
                        let (from, to) = if clockwise {
                            (end_deg, start_deg)
                        } else {
                            (start_deg, end_deg)
                        };
                        let pieces = path_geometry.arc_stroke(center, radius, from, to, *width);
                        if pieces.is_empty() {
                            unusable = unusable.saturating_add(1);
                        }
                        for p in pieces {
                            if !path_budget.take(&p) {
                                limited = true;
                                break 'segments;
                            }
                            raw.push(p);
                        }
                    }
                }
            }
            let side = board.layers.get(l).and_then(|layer| layer.side);
            if limited {
                path_budget.omit(side, true);
            } else if contour.segments.len() > path_budget::MAX_PATH_SEGMENTS {
                path_budget.omit(side, false);
            }
            let outlined = catch_unwind(AssertUnwindSafe(|| {
                let united = spatial::union(&MultiPolygon::new(raw));
                step_outline::step_outline(
                    &united,
                    false,
                    &MultiPolygon::new(Vec::new()),
                    // Coarser chords can erase short circle runs during union and exceed the
                    // one-micron boundary budget.
                    &path_geometry,
                )
            }));
            match outlined {
                Ok(shapes) => pile.outlined.extend(shapes.0),
                Err(_) => unusable = unusable.saturating_add(1),
            }
            continue;
        }
        let emptied_before = hole_counts.emptied;
        let budget_before = hole_counts.budget_dropped;
        let shapes = match g {
            Graphic::Path { .. } => Vec::new(),
            Graphic::Area { contour, holes, .. } => {
                if kept.next().unwrap_or(false) {
                    drawn_region(
                        &plan.geometry(&geometry, contour),
                        contour,
                        holes,
                        &mut area_budget_left,
                        &mut hole_counts,
                    )
                } else {
                    hole_counts.budget_dropped = hole_counts.budget_dropped.saturating_add(1);
                    Vec::new()
                }
            }
            Graphic::Line {
                from, to, width, ..
            } => if kicad
                && board
                    .layers
                    .get(l)
                    .is_some_and(|l| l.kind == LayerKind::Silkscreen)
            {
                silk::raw_stroke(*from, *to, *width)
            } else {
                geometry.stroke(*from, *to, *width)
            }
            .into_iter()
            .collect(),
            Graphic::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                if kicad
                    && board
                        .layers
                        .get(l)
                        .is_some_and(|l| l.kind == LayerKind::Silkscreen)
                {
                    silk::arc_stroke(&geometry, *center, *radius, *start_deg, *end_deg, *width)
                } else {
                    geometry.arc_stroke(*center, *radius, *start_deg, *end_deg, *width)
                }
            }
        };
        if shapes.is_empty()
            && emptied_before == hole_counts.emptied
            && budget_before == hole_counts.budget_dropped
        {
            unusable = unusable.saturating_add(1);
        }
        // Straight-edged filled chains take the stroke circle pass; filled
        // circles and arcs already carry their exact curves.
        let chained = match g {
            Graphic::Line { .. } => true,
            Graphic::Area { contour, holes, .. } => std::iter::once(contour)
                .chain(holes)
                .flat_map(|c| &c.segments)
                .all(|s| matches!(s, Segment::Line { .. })),
            _ => false,
        };
        if kicad
            && chained
            && board
                .layers
                .get(l)
                .is_some_and(|l| l.kind == LayerKind::Silkscreen)
        {
            pile.strokes.extend(shapes);
        } else {
            pile.polygons.extend(shapes);
        }
    }

    for opening in board.mask_openings.iter().take(opening_budget) {
        let before = hole_counts.emptied;
        let budget_before = hole_counts.budget_dropped;
        let shapes = if kept.next().unwrap_or(false) {
            drawn_region(
                &plan.geometry(&geometry, &opening.contour),
                &opening.contour,
                &opening.holes,
                &mut area_budget_left,
                &mut hole_counts,
            )
        } else {
            hole_counts.budget_dropped = hole_counts.budget_dropped.saturating_add(1);
            Vec::new()
        };
        if shapes.is_empty()
            && before == hole_counts.emptied
            && budget_before == hole_counts.budget_dropped
        {
            unusable = unusable.saturating_add(1);
        }
        let f = match opening.side {
            Side::Top => &mut top,
            Side::Bottom => &mut bottom,
        };
        f.opening.polygons.extend(shapes);
    }
    let mut out = Vec::new();
    let mut notes = Vec::new();
    if bad_cutouts > 0 {
        notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{bad_cutouts} cutout(s) could not be drawn and are not cut from the solder mask"
            ),
        }));
    }
    if over_cutouts > 0 {
        notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{over_cutouts} cutout(s) past the first {MAX_ITEMS} are not cut from the solder \
                 mask"
            ),
        }));
    }
    // A board with no outline at all has nothing to draw (and nothing dropped); one with an
    // outline that cannot be drawn says so.
    if outline.is_none() && !board.outline.outer.segments.is_empty() {
        notes.push(json!({
            "severity": "Dropped",
            "message": "the solder mask overlays could not be drawn: the board outline cannot \
                        be drawn",
        }));
    }
    // A failure inside the polygon library must not take the whole package down with it.
    let built = catch_unwind(AssertUnwindSafe(|| {
        let all_drilled = holes.union();
        let board_cutouts = cutouts.union();
        let copper_drilled = if kicad || fabrication {
            copper_holes.union()
        } else {
            all_drilled.clone()
        };
        let face = outline.as_ref().map(|o| o.difference_fast(&board_cutouts));
        let process_side = |side: &'static str, f: &SideFaces, sign: f64| {
            let mut built = Vec::new();
            let mut slivers = Vec::new();
            let mut past_edge = Vec::new();
            // The top side stacks up from the face at z = thickness, the bottom down from z = 0.
            let base = if sign > 0.0 { thickness } else { 0.0 };
            let at = |lift: f64| base + sign * lift;
            let (copper_thickness, mask_coat) =
                board
                    .stack
                    .as_ref()
                    .map_or((COPPER_THICKNESS, MASK_COAT), |s| {
                        if sign > 0.0 {
                            (s.copper[0], s.mask[0])
                        } else {
                            (s.copper[1], s.mask[1])
                        }
                    });
            let flat_mask = if board.stack.is_some() {
                copper_thickness + 0.015
            } else {
                FLAT_MASK_LIFT
            };
            let flat_silk = if board.stack.is_some() {
                copper_thickness + 0.04
            } else {
                FLAT_SILK_LIFT
            };
            let flat_finish = if board.stack.is_some() {
                copper_thickness + FINISH_THICKNESS / 2.0
            } else {
                FLAT_FINISH_LIFT
            };
            let mask_laminate = MASK_LIFT_LAMINATE;
            let mask_copper = MASK_LIFT_COPPER;
            let mask_height = if board.stack.is_some() {
                (copper_thickness + mask_coat - mask_copper).max(0.0)
            } else {
                MASK_OVER_COPPER_THICKNESS
            };
            let silk_laminate = if board.stack.is_some() {
                mask_laminate + mask_coat
            } else {
                SILK_LIFT_LAMINATE
            };
            let silk_copper = if board.stack.is_some() {
                copper_thickness + mask_coat
            } else {
                SILK_LIFT_COPPER
            };

            // The file's colors for this side, or the defaults.
            let (mask_file, silk_file, finish_file) = if sign > 0.0 {
                (
                    &board.appearance.top_solder_mask,
                    &board.appearance.top_silkscreen,
                    &board.appearance.top_finish,
                )
            } else {
                (
                    &board.appearance.bottom_solder_mask,
                    &board.appearance.bottom_silkscreen,
                    &board.appearance.bottom_finish,
                )
            };
            let mask_color = mask_file.as_ref().map_or(MASK_COLOR.to_string(), hex);
            let mask_finish = if board.appearance.matte_mask {
                MATTE_MASK_FINISH
            } else {
                MASK_FINISH
            };
            let mask_opacity = mask_file
                .as_ref()
                .and_then(|c| c.opacity)
                .filter(|o| o.is_finite() && *o > 0.0 && *o <= 1.0)
                .map_or(MASK_OPACITY, |o| o.max(MASK_OPACITY));
            let silk_color = silk_file.as_ref().map_or(SILKSCREEN_COLOR.to_string(), hex);
            // A view that draws masked copper apart from the rest of the mask (tscircuit's).
            let over_copper_file = if sign > 0.0 {
                &board.appearance.top_mask_over_copper
            } else {
                &board.appearance.bottom_mask_over_copper
            };
            let over_copper_color = over_copper_file
                .as_ref()
                .map_or_else(|| mask_color.clone(), hex);
            let over_pour_file = if sign > 0.0 {
                &board.appearance.top_mask_over_pour
            } else {
                &board.appearance.bottom_mask_over_pour
            };
            let over_pour_color = over_pour_file.as_ref().map(hex);
            let (pads, _) = pad_look(finish_file.as_ref());
            // All copper of the face is one unit; the finish is the part of it the mask opens
            // over (the opening, not the pad, so the ring round a pad is covered too).
            // This side's drills: the pads' and those of its open vias.
            let open_drill = f.open_drill.union();
            // When every via is open, both piles are identical. We reuse the exact union,
            // avoiding another large boolean operation without changing its input or rounding.
            let via_drill = if f.via_drill.polygons == f.open_drill.polygons {
                None
            } else {
                Some(f.via_drill.union())
            };
            let drilled = all_drilled.union_fast(&open_drill);
            let ink_drilled = if kicad {
                ink_holes
                    .union()
                    .union_fast(via_drill.as_ref().unwrap_or(&open_drill))
            } else {
                MultiPolygon::new(Vec::new())
            };
            // Every physical drill reaching this face, at its nominal size, tented or not.
            let nominal_cuts =
                fabrication.then(|| drilled.union_fast(via_drill.as_ref().unwrap_or(&open_drill)));
            let copper_cuts = if kicad || fabrication {
                copper_drilled.union_fast(
                    &copper_via_holes
                        .get(usize::from(sign < 0.0))
                        .map(Pile::union)
                        .unwrap_or_else(|| MultiPolygon::new(Vec::new())),
                )
            } else {
                drilled.clone()
            };
            let copper_raw = f.masked.union().union_fast(&f.bare.union());
            // Board cutouts remove the copper they overlap. Only cutouts the copper touches
            // join the cuts, so a board whose copper stays clear keeps its exact bytes.
            let touched = cutouts_touching(&board_cutouts, &copper_raw);
            let copper_cuts = if touched.0.is_empty() {
                copper_cuts
            } else {
                copper_cuts.union_fast(&touched)
            };
            let copper_all = copper_raw.difference_fast(&copper_cuts);
            let opening_all = f.opening.union();
            let finish = copper_all.intersection_fast(&opening_all);
            // Default silkscreen is clipped by open drills and mask openings.
            // We thin ink before clipping, then remove any extra points the cuts leave.
            // Both passes precede the split, so its shared mask edges stay exact.
            let mut text = f.silk.outlined_union();
            let united = if kicad
                && !(f.silk.strokes.is_empty()
                    && f.silk.knockouts.is_empty()
                    && f.silk.font_ink.is_empty()
                    && f.silk.font_knockouts.is_empty())
            {
                // KiCad's STEP writer drops the straight-run vertices of the united text
                // ink, cuts the drills from what is left, and then writes runs of
                // concyclic vertices as circles (drill edges become drill circles).
                // Knockout texts are cut from their boxes before that and go through the
                // same writer. The other silkscreen shapes keep their own models.
                let mut united = f.silk.union();
                for (knockout, outline_font, pile) in [
                    (false, false, &f.silk.strokes),
                    (true, false, &f.silk.knockouts),
                    (false, true, &f.silk.font_ink),
                    (true, true, &f.silk.font_knockouts),
                ] {
                    if pile.is_empty() {
                        continue;
                    }
                    let ink = spatial::union(&MultiPolygon::new(pile.clone()));
                    let written = if outline_font {
                        step_outline::font_outline(&ink, knockout, &ink_drilled, &geometry)
                    } else {
                        step_outline::step_outline(&ink, knockout, &ink_drilled, &geometry)
                    };
                    if knockout {
                        text = text.union_fast(&written);
                    }
                    united = united.union_fast(&written);
                }
                united
            } else {
                f.silk.union()
            };
            // Fabrication ink keeps the small pieces a drill leaves of a stroke.
            let thin_silk = if kicad || fabrication {
                thin::thin_ink
            } else {
                thin::thin_keeping
            };
            let (silk, before) = thin_silk(
                &united,
                if kicad || fabrication {
                    KICAD_THIN
                } else {
                    thin::THIN
                },
                &text,
            );
            let silk = if let Some(cuts) = &nominal_cuts {
                // Fabrication ink is already plotted artwork: we keep what the legend
                // file draws, across mask openings too. A fab drills after printing, so
                // no ink stays over a drill or slot.
                silk.difference_fast(cuts)
            } else if kicad {
                // KiCad clips ink at the board edge and cuts even tented drills. Ink
                // wholly on the board skips the clip, so its coordinates stay as drawn.
                let clipped = match outline.as_ref() {
                    Some(outline) if silk.difference_fast(outline).unsigned_area() > 0.0 => {
                        silk.intersection_fast(outline)
                    }
                    _ => silk.clone(),
                };
                clipped.difference_fast(&ink_drilled)
            } else if tscircuit {
                // tscircuit's view prints silkscreen over pads too; only drills cut it.
                silk.difference_fast(&drilled)
                    .difference_fast(via_drill.as_ref().unwrap_or(&open_drill))
            } else {
                silk.difference_fast(&drilled).difference_fast(&opening_all)
            };
            // A board is cut out after its ink is printed, so no ink is past its edge or over
            // a cutout. Ink wholly on the board keeps its coordinates as drawn.
            let silk = match face.as_ref().filter(|_| !kicad) {
                Some(face) if silk.difference_fast(face).unsigned_area() > thin::MIN_AREA => {
                    past_edge.push(format!("Silkscreen {side}"));
                    silk.intersection_fast(face)
                }
                _ => silk,
            };
            let (silk, after) = thin_silk(
                &silk,
                if kicad || fabrication {
                    KICAD_THIN
                } else {
                    thin::THIN
                },
                &text,
            );
            let mut silk_slivers = before.saturating_add(after);
            // It lies on the mask coat, so over copper it sits higher than over bare laminate.
            // "Over copper" means over the copper and the skirt of coat round it.
            // We include copper explicitly: a buffer must never leave a hole over a thin
            // track. Mask and silk use the same region and its exact complement.
            let skirt = (!kicad && mask_mode == Mask::Conformal).then(|| mask_skirt(&copper_all));
            let (silk_over_laminate, silk_over_copper) = if let Some(skirt) = &skirt {
                let (silk_over_copper, n) =
                    split_pieces(silk.intersection_fast(skirt), &copper_all, altium);
                silk_slivers = silk_slivers.saturating_add(n);
                let (silk_over_laminate, n) =
                    split_pieces(silk.difference_fast(skirt), &copper_all, altium);
                silk_slivers = silk_slivers.saturating_add(n);
                (silk_over_laminate, Some(silk_over_copper))
            } else {
                (silk, None)
            };
            if silk_slivers > 0 {
                slivers.push((format!("Silkscreen {side}"), silk_slivers));
            }
            let plain = |name: String,
                         kind,
                         finish,
                         lift,
                         flat_lift,
                         height,
                         shape,
                         (color, finish_look): (String, Finish)| Built {
                name,
                kind,
                finish,
                side,
                z: at(lift),
                flat_z: at(flat_lift),
                thickness: Some(height),
                shape,
                text: MultiPolygon::new(Vec::new()),
                color,
                finish_look,
                opacity: None,
            };
            // The mask is a coat on whatever is under it: the face less its openings and the
            // drills, split into the part over copper and the rest over bare laminate. Both come
            // from one cut of the united openings, so no sliver is left where edges meet, and
            // together they are the whole mask, no area counted twice.
            // Our CC0 exports retain a full sheet with no openings, but omit a side
            // absent from the board's layer list, even with --include-soldermask.
            let mask_enabled = !kicad
                || board.layers.iter().any(|layer| {
                    layer.kind == LayerKind::SolderMask
                        && layer.side == Some(if sign > 0.0 { Side::Top } else { Side::Bottom })
                });
            let mask = face.as_ref().filter(|_| mask_enabled).map(|face| {
                if fabrication {
                    // Mask images, rather than drill or tenting guesses, say
                    // which bores are open on this face.
                    face.difference_fast(&opening_all)
                } else {
                    face.difference_fast(&drilled.union_fast(&opening_all))
                }
            });
            let mut mask_slivers = 0usize;
            let mut mask_piece = |shape| {
                let (shape, n) = split_pieces(shape, &copper_all, false);
                mask_slivers = mask_slivers.saturating_add(n);
                shape
            };
            let (mask_over_laminate, mask_over_copper) = if let Some(skirt) = &skirt {
                let over_copper = mask
                    .as_ref()
                    .map(|m| mask_piece(m.intersection_fast(skirt)));
                let over_laminate = mask.as_ref().map(|m| mask_piece(m.difference_fast(skirt)));
                (over_laminate, over_copper)
            } else {
                (mask.map(&mut mask_piece), None)
            };
            // A look that draws the mask over pours in a shade of its own splits that piece off.
            let (mask_over_copper, mask_over_pour) = match (
                mask_over_copper,
                &over_pour_color,
                f.pour.polygons.is_empty(),
            ) {
                (Some(over), Some(_), false) => {
                    let pour = f.pour.union();
                    (
                        Some(mask_piece(over.difference_fast(&pour))),
                        Some(mask_piece(over.intersection_fast(&pour))),
                    )
                }
                (over, _, _) => (over, None),
            };
            if mask_slivers > 0 {
                slivers.push((format!("Solder mask {side}"), mask_slivers));
            }
            if let Some(face) = &face {
                built.push(plain(
                    format!("Laminate {side}"),
                    "laminate",
                    None,
                    0.0,
                    FLAT_LAMINATE_LIFT,
                    LAMINATE_THICKNESS,
                    face.difference_fast(nominal_cuts.as_ref().unwrap_or(&drilled)),
                    // tscircuit's view shows its tan substrate in mask openings.
                    (
                        if tscircuit {
                            TSCIRCUIT_SUBSTRATE_COLOR
                        } else {
                            LAMINATE_COLOR
                        }
                        .to_string(),
                        BOARD_FINISH,
                    ),
                ));
            }
            built.push(Built {
                text: f.masked.outlined_union(),
                ..plain(
                    format!("Copper {side}"),
                    "copper",
                    None,
                    0.0,
                    FLAT_COPPER_LIFT,
                    copper_thickness,
                    if kicad && !f.masked.copper_strokes.is_empty() {
                        f.masked
                            .copper_outline(&copper_cuts, &geometry)
                            .union_fast(&f.bare.union().difference_fast(&copper_cuts))
                    } else {
                        copper_all
                    },
                    (COPPER_COLOR.to_string(), COPPER_FINISH),
                )
            });
            if kicad {
                built.push(plain(
                    format!("Copper pads {side}"),
                    "copper",
                    None,
                    copper_thickness,
                    flat_finish,
                    0.005,
                    f.pads.union().difference_fast(&copper_cuts),
                    (COPPER_COLOR.to_string(), COPPER_FINISH),
                ));
            }
            built.push(plain(
                format!("Finish {side}"),
                "copper",
                Some("bare"),
                copper_thickness,
                flat_finish,
                FINISH_THICKNESS,
                finish,
                (pads.color.to_string(), pads.finish),
            ));
            if !f.paste.polygons.is_empty() || !f.paste.outlined.is_empty() {
                built.push(plain(
                    format!("Paste {side}"),
                    "paste",
                    None,
                    copper_thickness + mask_coat,
                    flat_silk,
                    0.015,
                    f.paste.union().difference_fast(&drilled),
                    ("#b0b0b0".into(), COPPER_FINISH),
                ));
            }
            for (name, lift, flat_lift, shape) in [
                (
                    format!("Silkscreen {side}"),
                    if mask_mode == Mask::Flat {
                        silk_copper
                    } else {
                        silk_laminate
                    },
                    flat_silk,
                    Some(silk_over_laminate),
                ),
                (
                    format!("Silkscreen {side} over copper"),
                    silk_copper,
                    flat_silk,
                    silk_over_copper,
                ),
            ] {
                let Some(shape) = shape else { continue };
                built.push(Built {
                    text: text.clone(),
                    ..plain(
                        name,
                        "silkscreen",
                        None,
                        lift,
                        flat_lift,
                        SILK_THICKNESS,
                        shape,
                        (silk_color.clone(), SILKSCREEN_FINISH),
                    )
                });
            }
            for (name, lift, height, shape, color) in [
                (
                    format!("Solder mask {side}"),
                    if mask_mode == Mask::Flat {
                        if board.stack.is_some() {
                            copper_thickness
                        } else {
                            0.0
                        }
                    } else {
                        mask_laminate
                    },
                    if mask_mode == Mask::Flat && board.stack.is_none() {
                        copper_thickness + mask_coat
                    } else {
                        mask_coat
                    },
                    mask_over_laminate,
                    &mask_color,
                ),
                (
                    format!("Solder mask {side} over copper"),
                    mask_copper,
                    mask_height,
                    mask_over_copper,
                    &over_copper_color,
                ),
                (
                    format!("Solder mask {side} over pour"),
                    mask_copper,
                    mask_height,
                    mask_over_pour,
                    over_pour_color.as_ref().unwrap_or(&over_copper_color),
                ),
            ] {
                if let Some(shape) = shape {
                    built.push(Built {
                        opacity: Some(mask_opacity),
                        ..plain(
                            name,
                            "mask",
                            None,
                            lift,
                            flat_mask,
                            height,
                            shape,
                            (color.clone(), mask_finish),
                        )
                    });
                }
            }
            (built, slivers, past_edge)
        };
        // The two faces read shared inputs and produce independent, ordered results.
        // Failure to start a worker uses the same serial calculation.
        let ((mut built, mut slivers, mut past_edge), (bottom_built, bottom_slivers, bottom_past)) =
            std::thread::scope(|scope| {
                let worker = std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(scope, || {
                        let capture = arcs::Scope::new();
                        let result = process_side("bottom", &bottom, -1.0);
                        (result, capture.finish_worker())
                    });
                let top_result = process_side("top", &top, 1.0);
                let bottom_result = match worker {
                    Ok(worker) => match worker.join() {
                        Ok((result, circles)) => {
                            if kicad {
                                circles.merge();
                            }
                            result
                        }
                        Err(_) => process_side("bottom", &bottom, -1.0),
                    },
                    Err(_) => process_side("bottom", &bottom, -1.0),
                };
                (top_result, bottom_result)
            });
        built.extend(bottom_built);
        slivers.extend(bottom_slivers);
        past_edge.extend(bottom_past);
        // Each inner layer at its height in the stack, drills and via holes cut out.
        for ((&i, pile), via_drills) in inner_layers.iter().zip(&inner_piles).zip(&inner_via_drills)
        {
            let (Some(layer), Some(place)) = (
                board.layers.get(i),
                board.layers.get(i).and_then(|l| l.position),
            ) else {
                continue;
            };
            let t = place.thickness.clamp(0.0, thickness);
            let z = (thickness - place.depth - t).clamp(0.0, (thickness - t).max(0.0));
            built.push(Built {
                name: inner_copper_name(&board.layers, i, &layer.name),
                kind: "copper",
                finish: None,
                side: "inner",
                z,
                flat_z: z + t / 2.0,
                thickness: Some(t),
                shape: {
                    let raw = pile.union();
                    let touched = cutouts_touching(&board_cutouts, &raw);
                    let cut = raw
                        .difference_fast(&copper_drilled)
                        .difference_fast(&via_drills.union());
                    if touched.0.is_empty() {
                        cut
                    } else {
                        cut.difference_fast(&touched)
                    }
                },
                text: pile.outlined_union(),
                color: COPPER_COLOR.to_string(),
                finish_look: COPPER_FINISH,
                opacity: None,
            });
        }
        // Fewer points, the same outlines within THIN, and no slivers without surface (#126);
        // letter outlines of TrueType texts are left as fine as they were drawn.
        for b in &mut built {
            // The split pieces were filtered above. We keep their shared edges exact;
            // the skirt was already thinned once before splitting.
            if matches!(b.kind, "mask" | "silkscreen") {
                continue;
            }
            let (shape, n) = thin::thin_keeping(
                &b.shape,
                if kicad || fabrication {
                    KICAD_THIN
                } else if tscircuit && matches!(b.kind, "copper" | "finish") {
                    thin::THIN / 10.0
                } else {
                    thin::THIN
                },
                &b.text,
            );
            b.shape = shape;
            if n > 0 {
                slivers.push((b.name.clone(), n));
            }
        }
        (built, slivers, past_edge)
    }));
    let (mut arc_sources, arc_limit) = arc_scope.finish();
    if altium {
        arc_sources.keep_tangent_points();
    }
    if kicad {
        arc_sources.allow_fine_union_vertices();
    }
    if arc_limit {
        notes.push(json!({"severity": "Degraded", "message": "overlay arc annotations past the source circle budget are omitted; polygon geometry is retained"}));
    }
    match built {
        Ok((mut built, slivers, past_edge)) => {
            for name in past_edge {
                notes.push(json!({
                    "severity": "Info",
                    "message": format!(
                        "{name}: ink past the board edge or over a cutout is cut off, as on a \
                         finished board"
                    ),
                }));
            }
            for (name, n) in slivers {
                notes.push(json!({
                    "severity": "Info",
                    "message": format!(
                        "{name}: {n} degenerate ring(s) or sliver(s) under {} mm2 are left out",
                        thin::MIN_AREA
                    ),
                }));
            }
            built.retain(|b| !b.shape.0.is_empty());
            for name in fit_faces(&mut built, face_budget) {
                notes.push(json!({
                    "severity": "Degraded",
                    "message": format!(
                        "{name} is drawn flat, without thickness: the solids of all overlays \
                         would pass {face_budget} faces, or another overlay of its side is flat"
                    ),
                }));
            }
            // KiCad STEP exports these coatings as planar faces at fixed offsets
            // from the outer copper, regardless of copper beneath the ink.
            if kicad {
                for b in &mut built {
                    if matches!(b.kind, "mask" | "silkscreen") {
                        b.z = b.flat_z;
                        b.thickness = None;
                    }
                }
            }
            let export = |b: &Built| {
                let mut o = json!({
                    "name": b.name,
                    "part": board_part,
                    "group": crate::package::GROUP_LAYERS,
                    "kind": b.kind,
                    "side": b.side,
                    "z": (b.z * 1e6).round() / 1e6,
                    "color": b.color,
                    "metallic": b.finish_look.metallic,
                    "roughness": b.finish_look.roughness,
                });
                if let Some(map) = o.as_object_mut() {
                    // The areas are already JSON values; move them instead of serializing
                    // and cloning the complete coordinate tree through the outer object.
                    map.insert(
                        "areas".into(),
                        Value::Array(areas_with_fill_arcs(&b.shape, Some(&arc_sources), kicad && b.kind == "copper")),
                    );
                    if let Some(finish) = b.finish {
                        map.insert("finish".into(), json!(finish));
                    }
                    if let Some(height) = b.thickness {
                        map.insert("thickness".into(), json!((height * 1e6).round() / 1e6));
                    }
                    if let Some(opacity) = b.opacity {
                        map.insert("opacity".into(), json!(opacity));
                    }
                }
                o
            };
            let parallel = built.len() > 1;
            #[cfg(test)]
            let parallel = parallel && !SERIAL_EXPORT.with(|s| s.get());
            if parallel {
                // Face overlays are independent. Preserve their existing order while
                // exporting two bounded chunks; failure uses the same serial work.
                let (first, second) = built.split_at(built.len() / 2);
                let (first, second) = std::thread::scope(|scope| {
                    let export_second = || {
                        let values: Vec<_> = second.iter().map(&export).collect();
                        #[cfg(test)]
                        let recognized = arcs::take_recognition_count();
                        #[cfg(not(test))]
                        let recognized = 0;
                        (values, recognized)
                    };
                    let worker = std::thread::Builder::new()
                        .stack_size(16 << 20)
                        .spawn_scoped(scope, export_second);
                    let first: Vec<_> = first.iter().map(&export).collect();
                    let (second, _recognized) = match worker {
                        Ok(worker) => worker.join().unwrap_or_else(|_| export_second()),
                        Err(_) => export_second(),
                    };
                    #[cfg(test)]
                    arcs::add_recognition_count(_recognized);
                    (first, second)
                });
                out.extend(first);
                out.extend(second);
            } else {
                out.extend(built.iter().map(export));
            }
        }
        Err(_) => notes.push(json!({
            "severity": "Dropped",
            "message": "the laminate, copper, finish, silkscreen, and solder mask overlays could not be drawn",
        })),
    }
    if unshrunk > 0 {
        notes.push(json!({
            "severity": "Info",
            "message": format!(
                "{unshrunk} polygon pad side(s) have a negative mask expansion, which is not \
                 applied to a pad of that shape: their openings are the pad itself"
            ),
        }));
    }
    if guessed_tenting > 0 {
        notes.push(json!({
            "severity": "Info",
            "message": format!("{guessed_tenting} via(s) drawn tented; the file doesn't say"),
        }));
    }
    if ignored_bottom > 0 {
        notes.push(json!({
            "severity": "Info",
            "message": format!("{ignored_bottom} pad(s) have bottom geometry, which is ignored"),
        }));
    }
    if let Some(message) = plan.message() {
        notes.push(json!({"severity": "Dropped", "message": message}));
    }
    for message in path_budget.messages() {
        notes.push(json!({"severity": "Dropped", "message": message}));
    }
    for (count, what) in [
        (
            skipped,
            if extended_graphics {
                "copper, graphic, mask opening, or text item(s) past the first 200000 were not drawn"
            } else {
                "copper, silkscreen, or text item(s) past the first 200000 were not drawn"
            },
        ),
        (
            hole_counts.undrawn,
            if extended_graphics {
                "hole(s) of copper regions and drawn areas could not be drawn and were left filled"
            } else {
                "hole(s) of copper regions could not be drawn and were left filled"
            },
        ),
        (
            hole_counts.over,
            if extended_graphics {
                "hole(s) past the first 10000 of a copper region or drawn area were not cut from it"
            } else {
                "hole(s) past the first 10000 of a copper region were not cut from it"
            },
        ),
        (
            hole_counts.solid,
            if extended_graphics {
                "copper region(s) and drawn area(s) are drawn solid: the board's holes went past 200000 vertices"
            } else {
                "copper region(s) are drawn solid: the board's holes went past 200000 vertices"
            },
        ),
        (
            inner,
            "copper item(s) on inner layers are left out, as they lie inside the board",
        ),
        (
            unusable,
            if extended_graphics {
                "copper, silkscreen, graphic, or mask opening item(s) have unusable sizes or layers and were left out"
            } else {
                "copper or silkscreen item(s) have unusable sizes or layers and were left out"
            },
        ),
        (
            other_graphics,
            if extended_graphics {
                "graphic(s) on layers other than copper and silkscreen are not drawn yet"
            } else {
                "line(s) and arc(s) on layers other than the silkscreen are not drawn yet"
            },
        ),
        (
            texts.other_layers,
            "text(s) on layers other than copper and silkscreen are not drawn yet",
        ),
        (
            texts.cut,
            "character(s) past the first 1000 of a text were not drawn",
        ),
        (
            texts.over_budget,
            "text(s) past the drawing limit were not drawn",
        ),
        (
            texts.glyphs_over_budget,
            "glyph(s) past the drawing limit were not drawn",
        ),
        (
            texts.glyphs_failed,
            "glyph(s) were too complex, too far out, or could not be built and were not drawn",
        ),
    ] {
        if count > 0 {
            notes.push(json!({ "severity": "Dropped", "message": format!("{count} {what}") }));
        }
    }
    let lost = unplaced_items
        .values()
        .fold(0usize, |a, &n| a.saturating_add(n));
    if lost > 0 {
        let names = quoted_layers(&board.layers, unplaced_items.keys().copied());
        notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{lost} copper item(s) are drawn on no layer, as the layer stack does not say \
                 where their layers lie: {names}"
            ),
        }));
    }
    if unplaced_vias > 0 {
        let names = quoted_layers(&board.layers, unplaced_ends.iter().copied());
        notes.push(json!({
            "severity": "Dropped",
            "message": format!(
                "{unplaced_vias} via(s) have no ring on any inner layer, as the layer stack does \
                 not say where the layers they end on lie: {names}"
            ),
        }));
    }
    if texts.drawn > 0 {
        notes.push(json!({
            "severity": "Degraded",
            "message": format!(
                "{} text(s) are drawn in the Hershey stroke fonts at their height and pen width, not \
                 in the board's own fonts, so letter shapes differ a little (and, except in the \
                 Default stroke font, so does the spacing)",
                texts.drawn
            ),
        }));
    }
    for ((font, unreadable), n) in texts.truetype.iter().take(MAX_FONT_NOTES) {
        if !*unreadable {
            notes.push(json!({"severity":"Degraded", "message":format!("TrueType font \"{font}\": the board does not embed the font; font {font} not found on this computer, drawn with the stroke font")}));
            continue;
        }
        let why = if *unreadable {
            "the board's copy of the font cannot be read"
        } else {
            "the board does not embed the font"
        };
        notes.push(json!({
            "severity": "Degraded",
            "message": format!(
                "{n} text(s) in the TrueType font \"{font}\" are drawn as single strokes, a \
                 tenth of their height wide, because {why}"
            ),
        }));
    }
    let more_fonts = texts.truetype.len().saturating_sub(MAX_FONT_NOTES);
    if more_fonts > 0 {
        notes.push(json!({
            "severity": "Degraded",
            "message": format!("and {more_fonts} more TrueType font(s) used by drawn texts"),
        }));
    }
    if texts.no_glyph > 0 {
        notes.push(json!({
            "severity": "Degraded",
            "message": format!(
                "{} character(s) the text's font has no glyph for are drawn as the font's \
                 missing-glyph shape, or as nothing if it has none",
                texts.no_glyph
            ),
        }));
    }
    if texts.missing > 0 {
        notes.push(json!({
            "severity": "Degraded",
            "message": format!(
                "{} character(s) the stroke font does not hold are drawn as \"?\"",
                texts.missing
            ),
        }));
    }
    notes.extend(local_notes);
    (out, notes)
}

pub(crate) mod face_shapes;
mod newstroke;
mod system_fonts;
pub use system_fonts::SystemFonts;
mod fit;
pub(crate) use fit::fit_texts;
pub use fit::{frame_layout, letter_measures, LetterMeasures};
mod silk;
mod step_outline;
mod text;
mod thin;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Geometry {
    chord: f64,
    min_sides: f64,
    pad_sides: f64,
}
impl Geometry {
    fn for_format(kicad: bool, tscircuit: bool) -> Self {
        Self {
            chord: if kicad {
                KICAD_CHORD
            } else if tscircuit {
                CHORD
            } else {
                ALTIUM_CHORD
            },
            min_sides: MIN_CIRCLE_SIDES,
            pad_sides: if tscircuit {
                PAD_CIRCLE_SIDES
            } else {
                MIN_CIRCLE_SIDES
            },
        }
    }

    // Overlapping plane clearances amplify chord sag at their intersection. The
    // all-features slot and GND via meet at a shallow angle: 0.004 mm sag
    // displaced the copper corner by 0.016 mm. Sample before the Boolean cut.
    fn plane(self) -> Self {
        Self {
            chord: self.chord.min(0.0005),
            ..self
        }
    }

    fn contour(&self, c: &Contour) -> Option<Polygon> {
        let mut ring = Vec::new();
        for segment in &c.segments {
            match *segment {
                Segment::Line { from, .. } => ring.push(coord(from)),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    if !(radius.is_finite() && radius > 0.0) {
                        return None;
                    }
                    self.arc_points(
                        center,
                        radius,
                        start_deg,
                        segment.sweep_deg().unwrap_or(360.0),
                        &mut ring,
                    );
                }
            }
        }
        polygon(ring)
    }

    fn arc_steps(&self, radius: f64, sweep_deg: f64) -> usize {
        let step = if radius > self.chord {
            2.0 * (1.0 - self.chord / radius).acos()
        } else {
            PI / 4.0
        };
        (sweep_deg.abs().to_radians() / step)
            .max(self.min_sides * sweep_deg.abs() / 360.0)
            .ceil()
            .clamp(1.0, MAX_ARC_POINTS as f64) as usize
    }
    fn arc_points(
        &self,
        center: Point,
        radius: f64,
        start_deg: f64,
        sweep_deg: f64,
        out: &mut Vec<Coord>,
    ) {
        arcs::record(center, radius);
        let begin = out.len();
        let steps = self.arc_steps(radius, sweep_deg);
        for k in 0..=steps {
            let a = (start_deg + sweep_deg * (k as f64) / (steps as f64)).to_radians();
            out.push(Coord {
                x: center.x + radius * a.cos(),
                y: center.y + radius * a.sin(),
            });
        }
        if let Some(points) = out.get(begin..) {
            arcs::run(center, radius, sweep_deg, points);
        }
    }
    fn hole_polygon(&self, at: Point, pad_rotation_deg: f64, hole: Hole) -> Option<Polygon> {
        let turn = pad_rotation_deg + hole.rotation_deg();
        match hole {
            Hole::Round { diameter } => Geometry {
                min_sides: self.pad_sides,
                ..*self
            }
            .circle(at, diameter / 2.0),
            Hole::Square { side, .. } => self.pad(at, PadShape::Rectangle, side, side, turn),
            Hole::Slot { width, length, .. } => self.pad(at, PadShape::Oval, length, width, turn),
        }
    }
    fn circle(&self, center: Point, radius: f64) -> Option<Polygon> {
        if !(radius.is_finite() && radius > 0.0 && finite(center)) {
            return None;
        }
        let mut ring = Vec::new();
        self.arc_points(center, radius, 0.0, 360.0, &mut ring);
        polygon(ring)
    }
    fn stroke(&self, a: Point, b: Point, width: f64) -> Option<Polygon> {
        if !(width.is_finite() && width > 0.0 && finite(a) && finite(b)) {
            return None;
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        if dx.hypot(dy) < 1e-9 {
            return self.circle(a, width / 2.0);
        }
        let heading = dy.atan2(dx).to_degrees();
        let mut ring = Vec::new();
        self.arc_points(b, width / 2.0, heading - 90.0, 180.0, &mut ring);
        self.arc_points(a, width / 2.0, heading + 90.0, 180.0, &mut ring);
        polygon(ring)
    }
    fn arc_stroke(
        &self,
        center: Point,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
        width: f64,
    ) -> Vec<Polygon> {
        if !(radius.is_finite()
            && radius > 0.0
            && width.is_finite()
            && width > 0.0
            && finite(center))
        {
            return Vec::new();
        }
        let sweep = sweep(start_deg, end_deg);
        let (outer, inner) = (radius + width / 2.0, radius - width / 2.0);
        if inner <= self.chord {
            let mut points = Vec::new();
            self.arc_points(center, radius, start_deg, sweep, &mut points);
            return points
                .windows(2)
                .filter_map(|w| match w {
                    [a, b] => {
                        self.stroke(Point { x: a.x, y: a.y }, Point { x: b.x, y: b.y }, width)
                    }
                    _ => None,
                })
                .collect();
        }
        if sweep >= 360.0 {
            let (Some(o), Some(i)) = (self.circle(center, outer), self.circle(center, inner))
            else {
                return Vec::new();
            };
            // The hole runs clockwise, against the outline, so the union leaves it open.
            let mut hole = i.exterior().clone();
            hole.0.reverse();
            return vec![Polygon::new(o.exterior().clone(), vec![hole])];
        }
        let end = start_deg + sweep;
        let at = |deg: f64| turned(center, radius, 0.0, deg);
        let mut ring = Vec::new();
        self.arc_points(center, outer, start_deg, sweep, &mut ring);
        self.arc_points(at(end), width / 2.0, end, 180.0, &mut ring);
        self.arc_points(center, inner, end, -sweep, &mut ring);
        self.arc_points(
            at(start_deg),
            width / 2.0,
            start_deg + 180.0,
            180.0,
            &mut ring,
        );
        polygon(ring).into_iter().collect()
    }
    fn pad(
        &self,
        at: Point,
        shape: PadShape,
        size_x: f64,
        size_y: f64,
        rotation_deg: f64,
    ) -> Option<Polygon> {
        if !(size_x.is_finite() && size_y.is_finite() && size_x > 0.0 && size_y > 0.0) {
            return None;
        }
        let (hx, hy) = (size_x / 2.0, size_y / 2.0);
        match shape {
            PadShape::Rectangle => polygon(
                [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)]
                    .iter()
                    .map(|&(x, y)| coord(turned(at, x, y, rotation_deg)))
                    .collect(),
            ),
            PadShape::RoundedRectangle { radius_ratio } => {
                let r = radius_ratio.clamp(0.0, 0.5) * size_x.min(size_y);
                if r.is_nan() || r <= self.chord / 10.0 {
                    return self.pad(at, PadShape::Rectangle, size_x, size_y, rotation_deg);
                }
                // The four corner arcs, counter-clockwise from the bottom left; the ring closes with
                // straight edges between them.
                let mut ring = Vec::new();
                for (sx, sy, start) in [
                    (-1.0, -1.0, 180.0),
                    (1.0, -1.0, 270.0),
                    (1.0, 1.0, 0.0),
                    (-1.0, 1.0, 90.0),
                ] {
                    let center = turned(at, sx * (hx - r), sy * (hy - r), rotation_deg);
                    self.arc_points(center, r, start + rotation_deg, 90.0, &mut ring);
                }
                polygon(ring)
            }
            PadShape::Round | PadShape::Oval if (size_x - size_y).abs() < 1e-9 => Geometry {
                min_sides: self.pad_sides,
                ..*self
            }
            .circle(at, hx),
            PadShape::Round | PadShape::Oval => {
                // A slot: a stroke along the longer side, as wide as the shorter one.
                let (along, width) = if size_x > size_y {
                    ((hx - hy, 0.0), size_y)
                } else {
                    ((0.0, hy - hx), size_x)
                };
                Geometry {
                    min_sides: self.pad_sides,
                    ..*self
                }
                .stroke(
                    turned(at, -along.0, -along.1, rotation_deg),
                    turned(at, along.0, along.1, rotation_deg),
                    width,
                )
            }
        }
    }
}

#[cfg(test)]
mod text_cross_format;

#[cfg(test)]
mod inner_name_tests {
    use super::inner_copper_name;
    use board_model::{Layer, LayerKind, StackPosition};

    #[test]
    fn inner_copper_layers_with_one_name_get_two_names() {
        let layer = |name: &str, depth: f64| Layer {
            name: name.into(),
            kind: LayerKind::Copper,
            side: None,
            position: Some(StackPosition {
                depth,
                thickness: 0.035,
            }),
            purpose: None,
            pair: None,
            counts: None,
        };
        let layers = [
            layer("Top", 0.0),
            layer("Ground", 1.0),
            layer("Ground", 0.5),
            layer("Power", 1.5),
        ];
        let name = |i: usize| inner_copper_name(&layers, i, &layers[i].name);
        assert_eq!(name(1), "Copper Ground (3)");
        assert_eq!(name(2), "Copper Ground (2)");
        assert_eq!(name(3), "Copper Power");
    }
}
