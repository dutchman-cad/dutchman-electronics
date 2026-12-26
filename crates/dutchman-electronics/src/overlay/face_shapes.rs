//! The copper, holes, and mask openings of one board face as polygons, item by item, for code
//! that measures them. The shapes are those that the overlays draw.

use board_model::{Board, Contour, CopperItem, LayerKind, PadShape, Point, Segment, Side};
use board_model::{MaskOpening, DEFAULT_SOLDER_MASK_EXPANSION};
use geo::{Coord, Polygon, Rect};

use super::{area_budget, grown_with_geometry, hole_reach, region, Geometry, HoleCounts};
use super::{MAX_COORDINATE, MAX_MASK_EXPANSION};

/// Draws the items of a board, until the points it may draw run out.
pub(crate) struct FaceShapes<'a> {
    board: &'a Board,
    geometry: Geometry,
    points: usize,
}

/// What the solder mask does over one item.
pub(crate) enum Opening {
    Closed,
    Open(Vec<Polygon>),
    /// The file does not say; the mask may be open here.
    Unknown(Vec<Polygon>),
}

/// The points left were too few for a shape.
#[derive(Debug)]
pub(crate) struct Spent;

/// A hole through the board, with the diameter of the circle around it.
pub(crate) struct Drill {
    pub at: Point,
    pub reach: f64,
    pub plated: bool,
}

fn index(side: Side) -> usize {
    usize::from(side == Side::Bottom)
}

/// The box around contours; an arc counts as its whole circle.
fn around<'c>(contours: impl Iterator<Item = &'c Contour>) -> Option<Rect> {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    let mut take = |p: Point, r: f64| {
        let ([x0, y0], [x1, y1]) = (&mut lo, &mut hi);
        (*x0, *y0) = (x0.min(p.x - r), y0.min(p.y - r));
        (*x1, *y1) = (x1.max(p.x + r), y1.max(p.y + r));
    };
    for segment in contours.flat_map(|c| &c.segments) {
        match *segment {
            Segment::Line { from, to } => {
                take(from, 0.0);
                take(to, 0.0);
            }
            Segment::Arc { center, radius, .. } => take(center, radius.abs()),
        }
    }
    rect(lo, hi)
}

fn rect([x0, y0]: [f64; 2], [x1, y1]: [f64; 2]) -> Option<Rect> {
    [x0, y0, x1, y1]
        .iter()
        .all(|v| v.abs() <= MAX_COORDINATE)
        .then(|| Rect::new(Coord { x: x0, y: y0 }, Coord { x: x1, y: y1 }))
}

fn about(p: Point, r: f64) -> Option<Rect> {
    rect([p.x - r, p.y - r], [p.x + r, p.y + r])
}

/// Whether two boxes touch.
pub(crate) fn touch(a: &Rect, b: &Rect) -> bool {
    a.min().x <= b.max().x
        && b.min().x <= a.max().x
        && a.min().y <= b.max().y
        && b.min().y <= a.max().y
}

impl<'a> FaceShapes<'a> {
    pub fn new(board: &'a Board, kicad: bool, points: usize) -> Self {
        Self {
            board,
            geometry: Geometry::for_format(kicad, false),
            points,
        }
    }

    /// Whether the item has copper on this outer face.
    pub fn on_face(&self, item: &CopperItem, side: Side) -> bool {
        let layer = |i: usize| self.board.layers.get(i).filter(|l| is_copper(l.kind));
        match item {
            CopperItem::Via { layers: None, .. } => true,
            CopperItem::Via {
                layers: Some((a, b)),
                ..
            } => [*a, *b]
                .iter()
                .any(|&i| layer(i).is_some_and(|l| l.side == Some(side))),
            CopperItem::Track { layer: i, .. }
            | CopperItem::TrackArc { layer: i, .. }
            | CopperItem::Region { layer: i, .. } => {
                layer(*i).is_some_and(|l| l.side == Some(side))
            }
            CopperItem::Pad { layer: i, hole, .. }
            | CopperItem::PolygonPad { layer: i, hole, .. } => {
                layer(*i).is_some_and(|l| match (l.side, l.position) {
                    (Some(own), _) => own == side,
                    // A drilled pad goes through every copper layer.
                    (None, Some(_)) => hole.is_some(),
                    (None, None) => hole.is_some() && self.board.is_all_copper(*i),
                })
            }
        }
    }

    /// The item's hole, when it goes through this face.
    pub fn drill(&self, item: &CopperItem, side: Side) -> Option<Drill> {
        match item {
            CopperItem::Via { at, drill, .. } => self.on_face(item, side).then_some(Drill {
                at: *at,
                reach: *drill,
                plated: true,
            }),
            CopperItem::Pad {
                at, hole, plated, ..
            }
            | CopperItem::PolygonPad {
                at, hole, plated, ..
            } => hole.map(|h| Drill {
                at: *at,
                reach: h.bounding_diameter(),
                plated: *plated,
            }),
            _ => None,
        }
        .filter(|d| d.reach.is_finite() && d.reach > 0.0)
    }

    /// The hole's shape.
    pub fn drill_shape(&self, item: &CopperItem) -> Option<Polygon> {
        match item {
            CopperItem::Via { at, drill, .. } => self.geometry.circle(*at, drill / 2.0),
            CopperItem::Pad {
                at,
                hole,
                rotation_deg,
                ..
            } => self.geometry.hole_polygon(*at, *rotation_deg, (*hole)?),
            CopperItem::PolygonPad { at, hole, .. } => {
                self.geometry.hole_polygon(*at, 0.0, (*hole)?)
            }
            _ => None,
        }
    }

    /// A box around the item on both faces, with its hole.
    pub fn bounds(item: &CopperItem) -> Option<Rect> {
        match item {
            CopperItem::Track {
                from, to, width, ..
            } => {
                let r = width.abs() / 2.0;
                rect(
                    [from.x.min(to.x) - r, from.y.min(to.y) - r],
                    [from.x.max(to.x) + r, from.y.max(to.y) + r],
                )
            }
            CopperItem::TrackArc {
                center,
                radius,
                width,
                ..
            } => about(*center, radius.abs() + width.abs() / 2.0),
            CopperItem::Via {
                at,
                diameter,
                drill,
                ..
            } => about(*at, diameter.abs().max(drill.abs()) / 2.0),
            CopperItem::Pad {
                at,
                size_x,
                size_y,
                bottom,
                hole,
                ..
            } => {
                let mut r = size_x.hypot(*size_y);
                if let Some((_, x, y)) = bottom {
                    r = r.max(x.hypot(*y));
                }
                about(
                    *at,
                    r.max(hole.map_or(0.0, |h| h.bounding_diameter())) / 2.0,
                )
            }
            CopperItem::PolygonPad {
                at,
                shapes,
                bottom,
                hole,
                ..
            } => {
                let drawn = around(shapes.iter().chain(bottom.iter().flatten()));
                let drill = hole.and_then(|h| about(*at, h.bounding_diameter() / 2.0));
                match (drawn, drill) {
                    (Some(a), Some(b)) => rect(
                        [a.min().x.min(b.min().x), a.min().y.min(b.min().y)],
                        [a.max().x.max(b.max().x), a.max().y.max(b.max().y)],
                    ),
                    (a, b) => a.or(b),
                }
            }
            CopperItem::Region { contour, .. } => around(std::iter::once(contour)),
        }
    }

    pub fn opening_bounds(opening: &MaskOpening) -> Option<Rect> {
        Self::contour_bounds(&opening.contour)
    }

    pub fn contour_bounds(contour: &Contour) -> Option<Rect> {
        around(std::iter::once(contour))
    }

    fn spend(&mut self, outline: &Contour, holes: &[Contour]) -> Result<(), Spent> {
        let wanted = area_budget::points(&self.geometry, outline, holes);
        self.points = self.points.checked_sub(wanted).ok_or(Spent)?;
        Ok(())
    }

    /// An outline less the holes that reach into `near`.
    fn area(
        &mut self,
        outline: &Contour,
        holes: &[Contour],
        near: &Rect,
    ) -> Result<Vec<Polygon>, Spent> {
        let holes: Vec<Contour> = holes
            .iter()
            .filter(|h| around(std::iter::once(*h)).is_some_and(|b| touch(&b, near)))
            .cloned()
            .collect();
        self.spend(outline, &holes)?;
        if holes.len() > super::MAX_REGION_HOLES {
            return Err(Spent);
        }
        let (mut budget, mut counts) = (usize::MAX, HoleCounts::default());
        let shapes = region(&self.geometry, outline, &holes, &mut budget, &mut counts);
        // A hole that could not be cut would show as copper.
        if counts.undrawn > 0 {
            return Err(Spent);
        }
        Ok(shapes)
    }

    /// The item's copper on a face it is on. Holes in a pour that do not reach into `near` may
    /// be filled.
    pub fn copper(
        &mut self,
        item: &CopperItem,
        side: Side,
        near: &Rect,
    ) -> Result<Vec<Polygon>, Spent> {
        self.points = self.points.checked_sub(64).ok_or(Spent)?;
        let g = self.geometry;
        Ok(match item {
            CopperItem::Track {
                from, to, width, ..
            } => g.stroke(*from, *to, *width).into_iter().collect(),
            CopperItem::TrackArc {
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => g.arc_stroke(*center, *radius, *start_deg, *end_deg, *width),
            CopperItem::Via { at, diameter, .. } => {
                g.circle(*at, diameter / 2.0).into_iter().collect()
            }
            CopperItem::Pad {
                at, rotation_deg, ..
            } => {
                let (shape, x, y) = pad_shape(item, side).unwrap_or((PadShape::Round, 0.0, 0.0));
                g.pad(*at, shape, x, y, *rotation_deg).into_iter().collect()
            }
            CopperItem::PolygonPad { .. } => {
                let mut out = Vec::new();
                for contour in pad_contours(item, side) {
                    self.spend(contour, &[])?;
                    out.extend(g.contour(contour));
                }
                out
            }
            CopperItem::Region { contour, holes, .. } => self.area(contour, holes, near)?,
        })
    }

    /// The opening of the solder mask over a pad or a via on a face it is on.
    pub fn opening(&mut self, item: &CopperItem, side: Side) -> Result<Opening, Spent> {
        self.points = self.points.checked_sub(64).ok_or(Spent)?;
        let k = index(side);
        let usable = |e: &f64| e.is_finite() && e.abs() <= MAX_MASK_EXPANSION;
        let board = self
            .board
            .solder_mask_expansion
            .filter(usable)
            .unwrap_or(DEFAULT_SOLDER_MASK_EXPANSION);
        let by = |own: &[Option<f64>; 2]| {
            let own = own.get(k).copied().flatten();
            own.filter(usable).unwrap_or(board)
        };
        let g = self.geometry;
        match item {
            CopperItem::Via {
                at,
                diameter,
                drill,
                tented,
                mask_expansion,
                ..
            } => {
                let radius = (diameter / 2.0 + by(mask_expansion)).max(drill / 2.0);
                let open: Vec<Polygon> = g.circle(*at, radius).into_iter().collect();
                Ok(match tented.get(k).copied().flatten() {
                    Some(true) => Opening::Closed,
                    Some(false) => Opening::Open(open),
                    None => Opening::Unknown(open),
                })
            }
            CopperItem::Pad { tented, .. } | CopperItem::PolygonPad { tented, .. }
                if tented.get(k) == Some(&Some(true)) =>
            {
                Ok(Opening::Closed)
            }
            CopperItem::Pad {
                at,
                rotation_deg,
                hole,
                mask_expansion,
                ..
            } => {
                let by = by(mask_expansion);
                let (shape, x, y) = pad_shape(item, side).unwrap_or((PadShape::Round, 0.0, 0.0));
                let (reach_x, reach_y) = hole.map_or((0.0, 0.0), hole_reach);
                let (w, h) = (
                    (x + 2.0 * by).max(reach_x).max(0.0),
                    (y + 2.0 * by).max(reach_y).max(0.0),
                );
                let shape = match shape {
                    PadShape::RoundedRectangle { radius_ratio } if w > 0.0 && h > 0.0 => {
                        let radius = radius_ratio.clamp(0.0, 0.5) * x.min(y) + by;
                        PadShape::RoundedRectangle {
                            radius_ratio: (radius / w.min(h)).clamp(0.0, 0.5),
                        }
                    }
                    other => other,
                };
                let open = g.pad(*at, shape, w, h, *rotation_deg);
                Ok(Opening::Open(open.into_iter().collect()))
            }
            CopperItem::PolygonPad { mask_expansion, .. } => {
                let by = by(mask_expansion);
                let mut open = Vec::new();
                for contour in pad_contours(item, side) {
                    // Each edge is drawn again as a stroke with two round ends.
                    self.spend(contour, &[])?;
                    let edges = contour.segments.len().saturating_mul(64);
                    self.points = self.points.checked_sub(edges).ok_or(Spent)?;
                    open.extend(grown_with_geometry(contour, by, &g));
                }
                Ok(Opening::Open(open))
            }
            _ => Ok(Opening::Closed),
        }
    }

    /// A mask opening that the board draws by itself.
    pub fn drawn_opening(
        &mut self,
        opening: &MaskOpening,
        near: &Rect,
    ) -> Result<Vec<Polygon>, Spent> {
        self.area(&opening.contour, &opening.holes, near)
    }
}

fn is_copper(kind: LayerKind) -> bool {
    matches!(kind, LayerKind::Copper | LayerKind::Plane)
}

/// A pad's shape and size on one face.
fn pad_shape(item: &CopperItem, side: Side) -> Option<(PadShape, f64, f64)> {
    let CopperItem::Pad {
        shape,
        size_x,
        size_y,
        bottom,
        hole,
        ..
    } = item
    else {
        return None;
    };
    let own = bottom.filter(|_| side == Side::Bottom && hole.is_some());
    Some(own.unwrap_or((*shape, *size_x, *size_y)))
}

/// A polygon pad's contours on one face.
fn pad_contours(item: &CopperItem, side: Side) -> &[Contour] {
    let CopperItem::PolygonPad {
        shapes,
        bottom,
        hole,
        ..
    } = item
    else {
        return &[];
    };
    match bottom {
        Some(own) if side == Side::Bottom && hole.is_some() => own,
        _ => shapes,
    }
}
