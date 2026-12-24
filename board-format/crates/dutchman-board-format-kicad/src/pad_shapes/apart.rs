//! Pads that the saved fill of a zone of their net stays away from.
//!
//! The document keeps the fill and not why it has that form, such as a rule that joins no zone to
//! a pad. KiCad fills zones again and would join such a pad, so we write it as joined by no zone,
//! unless a track, a via, or filled copper of its net reaches it, which joins it all the same. A
//! zone that is written as filled shapes is never filled again, so it asks for nothing here.
//! The measurement is in `docs/neutral-format/kicad-writer.md`.
use super::super::copper_areas;
use super::{add, length, turned, Flip};
use dutchman_board_core::{Budget, WorkMeter};
use dutchman_board_model::{
    point_in_polygon, Board, Component, Curve, DrillProfile, FillValidity, LayerShape, NetRef, Pad,
    Point, Region, Route, Shape, Via, Width,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Pads and fills this close touch, millimeters.
const TOUCH: f64 = 0.001;

/// One area: its outline and then its holes, as corners.
struct Area {
    contours: Vec<Vec<Point>>,
    low: Point,
    high: Point,
}

impl Area {
    fn new(region: &Region, meter: &mut WorkMeter) -> Option<Area> {
        let mut contours = Vec::with_capacity(region.holes.len().saturating_add(1));
        for path in std::iter::once(&region.outer).chain(&region.holes) {
            contours.push(copper_areas::chords(path, meter).ok()??);
        }
        let mut low = Point::new(f64::INFINITY, f64::INFINITY);
        let mut high = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in contours.iter().flatten() {
            low = Point::new(low.x.min(p.x), low.y.min(p.y));
            high = Point::new(high.x.max(p.x), high.y.max(p.y));
        }
        Some(Area {
            contours,
            low,
            high,
        })
    }

    fn corners(&self) -> u64 {
        self.contours.iter().map(|c| c.len() as u64).sum()
    }

    /// Whether the box of the area comes within `reach` of a point.
    fn near(&self, p: Point, reach: f64) -> bool {
        p.x >= self.low.x - reach
            && p.x <= self.high.x + reach
            && p.y >= self.low.y - reach
            && p.y <= self.high.y + reach
    }

    /// Whether a point lies in the outline and in no hole.
    fn holds(&self, p: Point) -> bool {
        let mut contours = self.contours.iter();
        contours
            .next()
            .is_some_and(|outline| point_in_polygon(p, outline))
            && !contours.any(|hole| point_in_polygon(p, hole))
    }

    /// Whether the area comes within `reach` of a point.
    fn reaches(&self, p: Point, reach: f64) -> bool {
        self.holds(p)
            || self.contours.iter().any(|contour| {
                let next = contour.iter().cycle().skip(1);
                contour
                    .iter()
                    .zip(next)
                    .any(|(a, b)| distance(p, *a, *b) <= reach)
            })
    }
}

fn distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let square = dx * dx + dy * dy;
    let t = if square > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length(Point::new(p.x - a.x - t * dx, p.y - a.y - t * dy))
}

/// The boundary and the saved fill of one zone on one layer.
struct Poured {
    boundary: Vec<Area>,
    fill: Vec<Area>,
}

/// A net ID and a layer ID.
type Key<'a> = (&'a str, &'a str);

/// The zones with a current fill that are written as KiCad zones, by net ID and layer ID.
pub(super) struct Fills<'a> {
    zones: BTreeMap<Key<'a>, Vec<Poured>>,
    /// The copper regions of the nets of those zones, and the fills of their zones that are
    /// written as filled shapes, by net ID and layer ID.
    regions: BTreeMap<Key<'a>, Vec<Area>>,
    /// The tracks of those nets, by net ID.
    routes: BTreeMap<&'a str, Vec<&'a Route>>,
    /// The vias of those nets, by net ID: each place and how far its copper reaches.
    vias: BTreeMap<&'a str, Vec<(Point, f64)>>,
    /// Where a fill or a copper region has a contour we cannot compare.
    unreadable: BTreeSet<Key<'a>>,
    meter: RefCell<WorkMeter>,
}

impl<'a> Fills<'a> {
    pub(super) fn new(board: &'a Board) -> Fills<'a> {
        let mut meter = WorkMeter::new(&Budget::default());
        let mut zones: BTreeMap<_, Vec<Poured>> = BTreeMap::new();
        let mut unreadable = BTreeSet::new();
        for zone in board.zones.values() {
            let NetRef::Net { id: net } = &zone.net else {
                continue;
            };
            let Some(fill) = &zone.fill else {
                continue;
            };
            // A zone with KiCad's own settings keeps a fill away by those, and the pads keep theirs.
            if fill.validity != FillValidity::Current
                || copper_areas::written_as_shapes(zone)
                || copper_areas::has_kicad_settings(zone)
            {
                continue;
            }
            for layer in &zone.layers {
                let key = (net.as_str(), layer.as_str());
                let boundary = zone
                    .boundary
                    .iter()
                    .filter_map(|region| Area::new(region, &mut meter))
                    .collect();
                let mut areas = Vec::new();
                for region in fill.regions.get(layer).into_iter().flatten() {
                    match Area::new(region, &mut meter) {
                        Some(area) => areas.push(area),
                        None => {
                            unreadable.insert(key);
                        }
                    }
                }
                zones.entry(key).or_default().push(Poured {
                    boundary,
                    fill: areas,
                });
            }
        }
        let nets: BTreeSet<&str> = zones.keys().map(|(net, _)| *net).collect();
        let mut regions: BTreeMap<_, Vec<Area>> = BTreeMap::new();
        let shaped = board
            .zones
            .values()
            .filter(|zone| copper_areas::written_as_shapes(zone))
            .flat_map(|zone| {
                let fill = zone.fill.iter().flat_map(|fill| &fill.regions);
                fill.map(move |(layer, pieces)| (&zone.net, layer, pieces))
            });
        let filled = board
            .copper_regions
            .values()
            .map(|region| (&region.net, &region.layer, &region.regions))
            .chain(shaped);
        for (net, layer, pieces) in filled {
            let NetRef::Net { id: net } = net else {
                continue;
            };
            if !nets.contains(net.as_str()) {
                continue;
            }
            let key = (net.as_str(), layer.as_str());
            for piece in pieces {
                match Area::new(piece, &mut meter) {
                    Some(area) => regions.entry(key).or_default().push(area),
                    None => {
                        unreadable.insert(key);
                    }
                }
            }
        }
        let mut routes: BTreeMap<_, Vec<&Route>> = BTreeMap::new();
        for route in board.routes.values() {
            if let NetRef::Net { id: net } = &route.net {
                if nets.contains(net.as_str()) {
                    routes.entry(net.as_str()).or_default().push(route);
                }
            }
        }
        let mut vias: BTreeMap<_, Vec<(Point, f64)>> = BTreeMap::new();
        for via in board.vias.values() {
            if let NetRef::Net { id: net } = &via.net {
                if nets.contains(net.as_str()) {
                    let around = (via.position, via_reach(via));
                    vias.entry(net.as_str()).or_default().push(around);
                }
            }
        }
        Fills {
            zones,
            vias,
            regions,
            routes,
            unreadable,
            meter: RefCell::new(meter),
        }
    }

    /// Whether a pad lies in a zone of its net and no saved fill, copper region, track, or via of
    /// that net touches it, on any layer. We say no when we cannot tell.
    pub(super) fn keep_away(
        &self,
        stack: &[(String, String)],
        component: &Component,
        (id, pad): (&str, &Pad),
        flip: Flip,
    ) -> bool {
        let Some(NetRef::Net { id: net }) = component.pad_nets.get(id) else {
            return false;
        };
        let Ok(mut meter) = self.meter.try_borrow_mut() else {
            return false;
        };
        let placement = &component.placement;
        let at = add(
            placement.position,
            turned(flip.apply(pad.position), placement.rotation),
        );
        let mut inside = false;
        // The farthest the pad reaches on any layer.
        let mut widest = 0.0_f64;
        // The padstack of a part on the bottom is described as if the part were on top.
        for ((layer, _), (mirrored, _)) in stack.iter().zip(stack.iter().rev()) {
            let described = if flip.bottom { mirrored } else { layer };
            let Some(shape) = pad.padstack.layers.get(described) else {
                continue;
            };
            let key = (net.as_str(), layer.as_str());
            let Some(reach) = reach(pad, shape).filter(|_| !self.unreadable.contains(&key)) else {
                return false;
            };
            widest = widest.max(reach);
            let reach = reach + TOUCH;
            for area in self.regions.get(&key).into_iter().flatten() {
                if meter.spend(area.corners()).is_err()
                    || (area.near(at, reach) && area.reaches(at, reach))
                {
                    return false;
                }
            }
            for zone in self.zones.get(&key).into_iter().flatten() {
                let areas = zone.boundary.iter().chain(&zone.fill);
                let corners: u64 = areas.map(Area::corners).sum();
                if meter.spend(corners).is_err() {
                    return false;
                }
                inside |= zone.boundary.iter().any(|area| area.holds(at));
                if zone
                    .fill
                    .iter()
                    .any(|area| area.near(at, reach) && area.reaches(at, reach))
                {
                    return false;
                }
            }
        }
        if !inside {
            return false;
        }
        let beside = self
            .vias
            .get(net.as_str())
            .into_iter()
            .flatten()
            .any(|(p, r)| {
                let gap = length(Point::new(at.x - p.x, at.y - p.y));
                meter.spend(1).is_err() || gap <= widest + r + TOUCH
            });
        if beside {
            return false;
        }
        let Some(routes) = self.routes.get(net.as_str()) else {
            return true;
        };
        !routes.iter().any(|route| {
            meter.spend(route.path.len() as u64).is_err() || may_reach(route, at, widest)
        })
    }
}

/// How far the copper or the hole of a via may reach from its place.
fn via_reach(via: &Via) -> f64 {
    let rings = via
        .padstack
        .layers
        .values()
        .filter_map(|shape| match shape {
            LayerShape::Shape {
                shape: Shape::Circle { diameter },
                ..
            } => Some(diameter / 2.0),
            _ => None,
        });
    let holes = via.drills.iter().filter_map(|drill| match &drill.profile {
        DrillProfile::Round { diameter } => Some(diameter / 2.0),
        _ => None,
    });
    rings.chain(holes).fold(0.0, f64::max)
}

/// Whether a track may come within `reach` of a point, on whatever layer.
fn may_reach(route: &Route, p: Point, reach: f64) -> bool {
    let Width::Fixed { width } = &route.width else {
        return true;
    };
    let reach = reach + width / 2.0 + TOUCH;
    route.path.iter().any(|used| match &used.curve {
        Curve::Line { start, end } => distance(p, *start, *end) <= reach,
        // The whole circle of an arc: a track near it only costs the token.
        Curve::Arc { center, radius, .. } | Curve::Circle { center, radius } => {
            (length(Point::new(p.x - center.x, p.y - center.y)) - radius).abs() <= reach
        }
        _ => true,
    })
}

/// How far the copper of a pad on one layer, or its hole where it has no copper, may reach from
/// the pad's place. `None` for a shape we do not measure.
fn reach(pad: &Pad, shape: &LayerShape) -> Option<f64> {
    let hole = pad
        .drills
        .iter()
        .map(|drill| match &drill.profile {
            DrillProfile::Round { diameter } => Some(diameter / 2.0),
            DrillProfile::Slot { length, width, .. } => Some(length.max(*width) / 2.0),
            _ => None,
        })
        .try_fold(0.0_f64, |most, one| one.map(|one| most.max(one)))?;
    let LayerShape::Shape { shape, offset, .. } = shape else {
        return (*shape == LayerShape::NoCopper && hole > 0.0).then_some(hole);
    };
    let copper = match shape {
        Shape::Circle { diameter } => diameter / 2.0,
        Shape::Oval { width, height } => width.max(*height) / 2.0,
        Shape::Rectangle { width, height }
        | Shape::RoundedRectangle { width, height, .. }
        | Shape::ChamferedRectangle { width, height, .. } => width.hypot(*height) / 2.0,
        Shape::Trapezoid {
            width,
            top_width,
            height,
        } => width.max(*top_width).hypot(*height) / 2.0,
        Shape::Polygon { .. } | Shape::Custom { .. } => return None,
    };
    Some((copper + length(*offset)).max(hole))
}
