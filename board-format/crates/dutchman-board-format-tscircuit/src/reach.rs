//! What lies near the copper of a pad. A pad whose layers differ gets one shape on all of them, so
//! on some layer it may be larger than in the source. There it must stay clear of other nets.
use super::areas::{segments_cross, Copper};
use super::joined::Contour;
use super::shapes::{chords, sampled, ROUGH};
use super::transform;
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use dutchman_board_model::*;
use std::collections::{btree_map::Entry, BTreeMap};

/// Millimeters: copper this close to other copper counts as touching it. It is more than our chords
/// of both may be off.
const CLEAR: f64 = 0.02;

static UNKNOWN: NetRef = NetRef::Unknown;

/// A pad of one part. A footprint, and so its pads, may be shared.
pub(super) type Own<'a> = (&'a Component, &'a Pad);

/// How a shape of a padstack lies on the board.
struct Spot<'a> {
    offset: Point,
    rotation: f64,
    /// The place of the via, or the pad's own place and turn in its part.
    at: Point,
    turn: f64,
    part: Option<&'a Placement>,
}

fn turned(p: Point, degrees: f64) -> Point {
    let (sn, cs) = (degrees % 360.0).to_radians().sin_cos();
    Point::new(p.x * cs - p.y * sn, p.x * sn + p.y * cs)
}

impl Spot<'_> {
    fn on_board(&self, p: Point) -> Point {
        let p = turned(p, self.rotation);
        let p = turned(
            Point::new(p.x + self.offset.x, p.y + self.offset.y),
            self.turn,
        );
        let p = Point::new(p.x + self.at.x, p.y + self.at.y);
        self.part.map_or(p, |place| transform(p, place))
    }
}

enum Drawn<'a> {
    Shape(&'a Shape, Spot<'a>),
    /// A straight piece with half its width.
    Piece(Point, Point, f64),
}

struct Thing<'a> {
    net: &'a NetRef,
    pad: Option<Own<'a>>,
    drawn: Drawn<'a>,
}

impl Thing<'_> {
    fn bounds(&self) -> Bounds {
        match &self.drawn {
            Drawn::Shape(shape, spot) => {
                let points = sampled(shape).into_iter().flatten();
                Bounds::around(points.map(|p| spot.on_board(p))).grown(ROUGH)
            }
            Drawn::Piece(a, b, half) => Bounds::around([*a, *b]).grown(*half),
        }
    }
}

/// The copper of one layer. Tracks and the edges of areas are pieces; `areas` holds the insides.
#[derive(Default)]
struct Layered<'a> {
    things: Vec<Thing<'a>>,
    areas: Vec<(Contour, Vec<Contour>, &'a NetRef)>,
}

impl<'a> Layered<'a> {
    fn piece(&mut self, net: &'a NetRef, a: Point, b: Point, half: f64) {
        self.things.push(Thing {
            net,
            pad: None,
            drawn: Drawn::Piece(a, b, half),
        });
    }

    fn area(
        &mut self,
        net: &'a NetRef,
        region: &Region,
        work: &mut WorkMeter,
    ) -> Result<(), BudgetExceeded> {
        let outer = Contour::new(&region.outer, work)?;
        let mut holes = Vec::new();
        for hole in &region.holes {
            holes.push(Contour::new(hole, work)?);
        }
        for contour in std::iter::once(&outer).chain(&holes) {
            let ends = contour.points.iter().cycle().skip(1);
            for (a, b) in contour.points.iter().zip(ends) {
                self.piece(net, *a, *b, 0.0);
            }
        }
        self.areas.push((outer, holes, net));
        Ok(())
    }
}

/// Whether the copper that a pad has on the layer `from` of its padstack lies on `to`. A part on
/// the bottom side mirrors all copper layers. Without the order of the strata we do not know which
/// inner layer is which there, so it counts on every one.
fn lands(board: &Board, copper: &Copper, from: &str, bottom: bool, to: &str) -> bool {
    let (from, bottom) = if bottom && copper.has_order() {
        (copper.placed(from, true), false)
    } else {
        (from, bottom)
    };
    let (Some(own), Some(other)) = (board.layers.get(from), board.layers.get(to)) else {
        return false;
    };
    if own.kind != LayerKind::Copper || other.kind != LayerKind::Copper {
        return false;
    }
    // Where a layer without a side lies is not known, so its copper is on that layer only.
    if own.side == Side::None || other.side == Side::None {
        return from == to;
    }
    match own.side {
        Side::Top if bottom => other.side == Side::Bottom,
        Side::Bottom if bottom => other.side == Side::Top,
        _ if bottom => other.side == Side::Internal,
        _ => from == to,
    }
}

/// Collects the copper of one layer.
fn collect<'a>(
    board: &'a Board,
    copper: &Copper,
    layer: &str,
    work: &mut WorkMeter,
) -> Result<(BoxIndex, Layered<'a>), BudgetExceeded> {
    let mut found = Layered::default();
    for component in board.components.values() {
        let Some(footprint) = board.footprints.get(&component.footprint) else {
            continue;
        };
        let bottom = component.placement.side == Side::Bottom;
        for (id, pad) in &footprint.pads {
            for (from, drawn) in &pad.padstack.layers {
                work.spend(1)?;
                let LayerShape::Shape {
                    shape,
                    offset,
                    rotation,
                } = drawn
                else {
                    continue;
                };
                if !lands(board, copper, from, bottom, layer) {
                    continue;
                }
                let spot = Spot {
                    offset: *offset,
                    rotation: *rotation,
                    at: pad.position,
                    turn: pad.rotation,
                    part: Some(&component.placement),
                };
                found.things.push(Thing {
                    net: component.pad_nets.get(id).unwrap_or(&UNKNOWN),
                    pad: Some((component, pad)),
                    drawn: Drawn::Shape(shape, spot),
                });
            }
        }
    }
    for via in board.vias.values() {
        for (from, drawn) in &via.padstack.layers {
            work.spend(1)?;
            let LayerShape::Shape {
                shape,
                offset,
                rotation,
            } = drawn
            else {
                continue;
            };
            if lands(board, copper, from, false, layer) {
                let spot = Spot {
                    offset: *offset,
                    rotation: *rotation,
                    at: via.position,
                    turn: 0.0,
                    part: None,
                };
                found.things.push(Thing {
                    net: &via.net,
                    pad: None,
                    drawn: Drawn::Shape(shape, spot),
                });
            }
        }
    }
    for route in board.routes.values() {
        work.spend(1)?;
        if !lands(board, copper, &route.layer, false, layer) {
            continue;
        }
        let width = match &route.width {
            Width::Fixed { width } => *width,
            Width::Profile { stations } => stations.iter().map(|s| s.width).fold(0.0, f64::max),
        };
        for used in &route.path {
            let points = used.sample(chords(&used.curve));
            work.spend(points.len() as u64)?;
            for (a, b) in points.iter().zip(points.iter().skip(1)) {
                found.piece(&route.net, *a, *b, width / 2.0);
            }
        }
    }
    for region in board.copper_regions.values() {
        if lands(board, copper, &region.layer, false, layer) {
            for area in &region.regions {
                found.area(&region.net, area, work)?;
            }
        }
    }
    for zone in board.zones.values() {
        for (from, regions) in zone.fill.iter().flat_map(|fill| &fill.regions) {
            if lands(board, copper, from, false, layer) {
                for area in regions {
                    found.area(&zone.net, area, work)?;
                }
            }
        }
    }
    for text in board.texts.values() {
        if lands(board, copper, &text.layer, false, layer) {
            // Letters lie around the place of their text, no farther than their number allows.
            let far = 1.5 * text.size * (text.text.chars().count() as f64 + 2.0);
            found.piece(&UNKNOWN, text.position, text.position, far);
        }
    }
    work.spend(found.things.len() as u64)?;
    let index = BoxIndex::new(found.things.iter().map(Thing::bounds));
    Ok((index, found))
}

/// The copper of the board, layer by layer. A layer is collected when a pad first asks about it.
pub(super) struct Others<'a> {
    board: &'a Board,
    layers: BTreeMap<&'a str, (BoxIndex, Layered<'a>)>,
}

impl<'a> Others<'a> {
    pub(super) fn new(board: &'a Board) -> Self {
        Others {
            board,
            layers: BTreeMap::new(),
        }
    }

    /// Whether a contour around copper, in board coordinates, keeps away from all copper of other
    /// nets where the pad `own` has its layer `from`.
    pub(super) fn clear(
        &mut self,
        copper: &Copper,
        (from, bottom): (&str, bool),
        contour: &[Point],
        (own, net): (Own, Option<&NetRef>),
        work: &mut WorkMeter,
    ) -> Result<bool, BudgetExceeded> {
        let board = self.board;
        // Copper lies on one layer, but for a part on the bottom of a board whose strata do not
        // give the order: only there we look at every layer.
        let one = !bottom || copper.has_order();
        let named = board.layers.get_key_value(copper.placed(from, bottom));
        let named = named.filter(|_| one).into_iter();
        let every = board.layers.iter().filter(|_| !one);
        work.spend(if one { 1 } else { board.layers.len() as u64 })?;
        for (id, layer) in named.chain(every) {
            if !lands(board, copper, from, bottom, id) {
                continue;
            }
            // Where drawings are gaps, there is copper everywhere else.
            if layer.polarity == Some(Polarity::Negative) {
                return Ok(false);
            }
            let (index, layered) = match self.layers.entry(id.as_str()) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(new) => new.insert(collect(board, copper, id, work)?),
            };
            if touches(index, layered, contour, own, net, work)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn same_net(a: &NetRef, b: Option<&NetRef>) -> bool {
    matches!((a, b), (NetRef::Net { id: a }, Some(NetRef::Net { id: b })) if a == b)
}

fn touches(
    index: &BoxIndex,
    layered: &Layered,
    contour: &[Point],
    own: Own,
    net: Option<&NetRef>,
    work: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    let Some(first) = contour.first() else {
        return Ok(false);
    };
    let place = Bounds::around(contour.iter().copied()).grown(CLEAR);
    for i in index.near(&place, work)? {
        let Some(thing) = layered.things.get(i) else {
            continue;
        };
        let itself = thing
            .pad
            .is_some_and(|(part, pad)| std::ptr::eq(part, own.0) && std::ptr::eq(pad, own.1));
        if itself || same_net(thing.net, net) {
            continue;
        }
        let (drawn, half) = match &thing.drawn {
            Drawn::Piece(a, b, half) => (vec![vec![*a, *b]], *half),
            Drawn::Shape(shape, spot) => {
                let on_board = |points: Vec<Point>| -> Vec<Point> {
                    points.into_iter().map(|p| spot.on_board(p)).collect()
                };
                (sampled(shape).into_iter().map(on_board).collect(), 0.0)
            }
        };
        for other in &drawn {
            if meet(contour, other, half + CLEAR, work)? {
                return Ok(true);
            }
        }
    }
    // An edge that comes near was found above, so one point tells whether an area holds the pad.
    for (outer, holes, other) in &layered.areas {
        if same_net(other, net) || !outer.contains(*first, work)? {
            continue;
        }
        let mut gap = false;
        for hole in holes {
            gap = gap || hole.contains(*first, work)?;
        }
        if !gap {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether two closed contours overlap, or come closer than `gap`.
fn meet(a: &[Point], b: &[Point], gap: f64, work: &mut WorkMeter) -> Result<bool, BudgetExceeded> {
    work.spend((a.len() as u64).saturating_add(b.len() as u64))?;
    let holds = |a: &[Point], b: &[Point]| b.first().is_some_and(|p| point_in_polygon(*p, a));
    if holds(a, b) || holds(b, a) {
        return Ok(true);
    }
    let place = Bounds::around(a.iter().copied()).grown(gap);
    for (c, d) in b.iter().zip(b.iter().cycle().skip(1)) {
        if !Bounds::around([*c, *d]).touches(&place) {
            continue;
        }
        work.spend(a.len() as u64)?;
        for (p, q) in a.iter().zip(a.iter().cycle().skip(1)) {
            let near = [
                from_line(*p, *c, *d),
                from_line(*q, *c, *d),
                from_line(*c, *p, *q),
                from_line(*d, *p, *q),
            ];
            if near.iter().any(|far| *far < gap) || segments_cross(*p, *q, *c, *d) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// How far a point is from the straight line between two others.
pub(super) fn from_line(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(Point::new(a.x + dx * t, a.y + dy * t))
}
