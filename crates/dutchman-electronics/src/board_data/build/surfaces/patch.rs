//! The copper on the board's other face that a chip gives its heat to through vias.
//!
//! We work in the chip's own frame, turned and moved but never flipped, so that the largest
//! rectangle along its axes is one along x and y.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

use board_model::{CopperItem, Placement, Point, Side};
use geo::{
    Area, BooleanOps, BoundingRect, Contains, Coord, Distance, Euclidean, Intersects, MapCoords,
    MultiPolygon, Orient, Polygon, Rect,
};

use super::super::controls;
use super::{Notes, Request};
use crate::board_data::{formats, pads::Pad};
use crate::overlay::face_shapes::{touch, FaceShapes, Opening, Spent};

/// How far past the thermal pad a surface may reach, in mm.
const MARGIN: f64 = 5.0;
/// Copper of other nets this near the surface is named, in mm.
const NEAR: f64 = 1.0;
/// A hole up to this wide is no gap in the copper, in mm.
const SMALL_HOLE: f64 = 0.6;
/// The most copper shapes of one face that a surface is looked for in.
const MAX_SHAPES: usize = 20_000;
/// The most lines along y between which a surface may start and end, and how many of them follow
/// edges of the copper. The others are spread evenly.
const MAX_LINES: usize = 400;
const EDGE_LINES: usize = 200;
/// The most nets that are named beside a surface.
const MAX_BESIDE: usize = 100;
/// The most points of the shapes of all surfaces together.
const MAX_POINTS: usize = 20_000_000;
/// The most comparisons of pads with holes.
const MAX_TESTS: usize = 50_000_000;
/// Lengths below this are nothing, in mm.
const TINY: f64 = 1e-6;

const TOO_MUCH: &str = "its copper is too detailed for our limits";

/// The pad under a chip, with the holes that take its heat through the board.
pub(super) struct ThermalPad<'a> {
    pub net: &'a str,
    /// Around the pad, in the chip's frame.
    bounds: Rect,
    /// Each hole's index in the board's copper, its center in the chip's frame, and its radius.
    holes: Vec<(usize, Coord, f64)>,
    /// The same holes again, by index into the board's copper: a reader may give a pad with a
    /// hole as one item for each layer.
    again: Vec<usize>,
}

/// The surface that was found.
pub(super) struct Patch {
    pub center: [f64; 2],
    pub size: [f64; 2],
    pub bare: Option<bool>,
    /// `None` when copper that the file does not hold may lie there.
    pub beside: Option<BTreeSet<String>>,
    /// A pad of the surface's copper lies under it, so it stands as high as pads do.
    on_pad: bool,
}

impl Patch {
    pub fn height(&self, request: &Request<'_>, side: Side) -> Option<f64> {
        if self.on_pad {
            controls::pad_height(request, side)
        } else {
            controls::copper_height(request, side)
        }
    }
}

/// The chip's place and turn on the board.
struct Frame {
    at: Point,
    sin: f64,
    cos: f64,
}

impl Frame {
    fn of(part: &Placement) -> Self {
        let (sin, cos) = part.rotation_deg.to_radians().sin_cos();
        Self {
            at: part.at,
            sin,
            cos,
        }
    }

    /// A point of the board in the chip's frame.
    fn local(&self, p: Coord) -> Coord {
        let (x, y) = (p.x - self.at.x, p.y - self.at.y);
        Coord {
            x: x * self.cos + y * self.sin,
            y: y * self.cos - x * self.sin,
        }
    }

    fn on_board(&self, p: Coord) -> Coord {
        Coord {
            x: self.at.x + p.x * self.cos - p.y * self.sin,
            y: self.at.y + p.x * self.sin + p.y * self.cos,
        }
    }

    /// The box on the board around a box of the chip's frame.
    fn around(&self, r: &Rect) -> Rect {
        let turned = r.to_polygon().map_coords(|p| self.on_board(p));
        turned.bounding_rect().unwrap_or(*r)
    }

    fn take(&self, shapes: Vec<Polygon>) -> Vec<Polygon> {
        let turned = |p: Polygon| p.map_coords(|c| self.local(c));
        shapes.into_iter().map(turned).collect()
    }
}

fn grown(r: &Rect, by: f64) -> Rect {
    let (lo, hi) = (r.min(), r.max());
    Rect::new(
        Coord {
            x: lo.x - by,
            y: lo.y - by,
        },
        Coord {
            x: hi.x + by,
            y: hi.y + by,
        },
    )
}

/// Runs a polygon calculation that may give up on a hostile shape.
fn safely<T>(work: impl FnOnce() -> T) -> Result<T, &'static str> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|_| "its copper could not be worked out")
}

/// The shapes cut to `window` and united, two by two.
fn united(shapes: Vec<Polygon>, window: &Rect) -> Result<MultiPolygon, &'static str> {
    safely(|| {
        let window = window.to_polygon();
        let mut parts: Vec<MultiPolygon> = shapes
            .into_iter()
            .map(|p| p.orient(geo::orient::Direction::Default))
            .map(|p| p.intersection(&window))
            .filter(|p| !p.0.is_empty())
            .collect();
        while parts.len() > 1 {
            parts = parts
                .chunks(2)
                .map(|pair| match pair {
                    [a, b] => a.union(b),
                    [a] => a.clone(),
                    _ => MultiPolygon::new(Vec::new()),
                })
                .collect();
        }
        parts.pop().unwrap_or(MultiPolygon::new(Vec::new()))
    })
}

/// A hole of a named net that joins both faces.
struct Joint {
    index: usize,
    at: Point,
    radius: f64,
    /// Another layer of the pad of a joint before it.
    again: bool,
}

/// Whether two items are two layers of one drilled pad.
fn layers_of_one_pad(a: &CopperItem, b: &CopperItem) -> bool {
    let (Some(a), Some(b)) = (Pad::of(a), Pad::of(b)) else {
        return false;
    };
    a.drilled && b.drilled && a.layer != b.layer && a.key().is_some() && a.key() == b.key()
}

/// The board's copper, ready to be asked about one chip after another.
pub(super) struct Copper<'a> {
    request: &'a Request<'a>,
    shapes: FaceShapes<'a>,
    /// The items on the top and on the bottom face, with a box around each.
    faces: [Vec<(&'a CopperItem, usize, Rect)>; 2],
    /// The pads of each part, by index into the board's copper.
    pads: BTreeMap<&'a str, Vec<usize>>,
    joints: BTreeMap<&'a str, Vec<Joint>>,
    /// The reader may give a pad that goes through the board as one item for each layer.
    by_layer: bool,
    tests: usize,
}

impl<'a> Copper<'a> {
    pub fn new(request: &'a Request<'_>) -> Self {
        let board = request.board;
        let shapes = FaceShapes::new(board, request.format == "kicad_pcb", MAX_POINTS);
        let mut out = Self {
            request,
            faces: [Vec::new(), Vec::new()],
            pads: BTreeMap::new(),
            joints: BTreeMap::new(),
            by_layer: !formats::is_first(request.format),
            tests: MAX_TESTS,
            shapes,
        };
        let mut seen = BTreeMap::new();
        for (index, item) in board.copper.iter().enumerate() {
            let Some(bounds) = FaceShapes::bounds(item) else {
                continue;
            };
            let [top, bottom] = &mut out.faces;
            for (side, list) in [(Side::Top, top), (Side::Bottom, bottom)] {
                // A hole counts on both faces, also when its pad has copper on one.
                if out.shapes.on_face(item, side) || out.shapes.drill(item, side).is_some() {
                    list.push((item, index, bounds));
                }
            }
            if let CopperItem::Pad {
                owner: Some(owner), ..
            }
            | CopperItem::PolygonPad {
                owner: Some(owner), ..
            } = item
            {
                out.pads.entry(owner).or_default().push(index);
            }
            let through = [Side::Top, Side::Bottom].map(|side| out.shapes.drill(item, side));
            if let (Some(net), [Some(hole), Some(_)]) = (item.net(), through) {
                if hole.plated {
                    let pad = Pad::of(item).filter(|_| out.by_layer);
                    let first = pad.and_then(|p| Some((p.key()?, p.layer)));
                    let again = first
                        .is_some_and(|(key, layer)| *seen.entry(key).or_insert(layer) != layer);
                    out.joints.entry(net).or_default().push(Joint {
                        index,
                        at: hole.at,
                        radius: hole.reach / 2.0,
                        again,
                    });
                }
            }
        }
        out
    }

    fn face(&self, side: Side) -> &[(&'a CopperItem, usize, Rect)] {
        let [top, bottom] = &self.faces;
        match side {
            Side::Top => top,
            Side::Bottom => bottom,
        }
    }

    /// The largest pad on the chip's face that has a hole of its own net in it. The hole of the
    /// pad itself, as of a pin, does not count.
    pub fn thermal_pad(&mut self, part: &Placement) -> Result<ThermalPad<'a>, &'static str> {
        const NONE: &str = "no pad of the chip has a via of its own net in it that goes through \
                            the board";
        let frame = Frame::of(part);
        let mut best: Option<(f64, ThermalPad<'a>)> = None;
        let own = self.pads.get(part.designator.as_str());
        for &index in own.into_iter().flatten() {
            let Some(item) = self.request.board.copper.get(index) else {
                continue;
            };
            let (Some(net), Some(bounds)) = (item.net(), FaceShapes::bounds(item)) else {
                continue;
            };
            let Some(joints) = self.joints.get(net) else {
                continue;
            };
            if !self.shapes.on_face(item, part.side) {
                continue;
            }
            self.tests = self.tests.checked_sub(joints.len()).ok_or(TOO_MUCH)?;
            let near: Vec<&Joint> = joints
                .iter()
                .filter(|j| j.index != index && bounds.intersects(&at(j.at)))
                .filter(|j| !(self.by_layer && self.same_pad(item, j.index)))
                .collect();
            if near.is_empty() {
                continue;
            }
            let shape = self.shapes.copper(item, part.side, &bounds);
            let shape = united(shape.map_err(|Spent| TOO_MUCH)?, &grown(&bounds, 1.0))?;
            let (again, inside): (Vec<&Joint>, Vec<&Joint>) = near
                .into_iter()
                .filter(|j| shape.iter().any(|p| p.intersects(&at(j.at))))
                .partition(|j| j.again);
            let holes: Vec<_> = inside
                .iter()
                .map(|j| (j.index, frame.local(at(j.at)), j.radius))
                .collect();
            let again = again.iter().map(|j| j.index).collect();
            let area = shape.unsigned_area();
            if holes.is_empty() || best.as_ref().is_some_and(|(most, _)| *most >= area) {
                continue;
            }
            let turned = shape.map_coords(|c| frame.local(c));
            if let Some(bounds) = turned.bounding_rect() {
                best = Some((
                    area,
                    ThermalPad {
                        net,
                        bounds,
                        holes,
                        again,
                    },
                ));
            }
        }
        best.map(|(_, pad)| pad).ok_or(NONE)
    }

    fn same_pad(&self, item: &CopperItem, other: usize) -> bool {
        let other = self.request.board.copper.get(other);
        other.is_some_and(|other| layers_of_one_pad(item, other))
    }

    /// Whether the net has a pour whose copper the file does not hold.
    fn unfilled(&self, net: &str) -> bool {
        let board = self.request.board;
        board.zone_settings.unfilled_nets.contains(net)
            || (formats::never_saves_fills(self.request.format)
                && board.pours.iter().any(|p| p.net.as_deref() == Some(net)))
    }

    /// Whether a pour of another net, whose copper the file does not hold, may lie near the
    /// surface on this side.
    fn unfilled_beside(&self, frame: &Frame, surface: &Rect, own: &str, side: Side) -> bool {
        let board = self.request.board;
        let near = frame.around(&grown(surface, NEAR));
        formats::never_saves_fills(self.request.format)
            && board.pours.iter().any(|pour| {
                pour.net.as_deref() != Some(own)
                    && pour.layers.iter().any(|&i| {
                        let layer = board.layers.get(i);
                        layer.is_some_and(|l| l.side == Some(side))
                    })
                    && FaceShapes::contour_bounds(&pour.outline).is_some_and(|b| touch(&b, &near))
            })
    }

    /// The surface behind a thermal pad, or why there is none.
    pub fn patch(
        &mut self,
        part: &Placement,
        pad: &ThermalPad<'a>,
        side: Side,
        notes: &mut Notes,
    ) -> Result<Patch, &'static str> {
        if self.unfilled(pad.net) {
            return Err("a pour of its net has no fill in the file");
        }
        let frame = Frame::of(part);
        let window = grown(&pad.bounds, MARGIN);
        // Wide enough for the mask openings of pads just outside.
        let near = frame.around(&grown(&window, 2.0 * NEAR));
        let center = middle(&pad.holes);
        let mut items: Vec<(&CopperItem, usize)> = self
            .face(side)
            .iter()
            .filter(|(_, _, bounds)| touch(bounds, &near))
            .map(|(item, index, _)| (*item, *index))
            .collect();
        if items.len() > MAX_SHAPES {
            notes.add(
                "copper shapes near the chip after the first 20000 are left out",
                &part.designator,
            );
            items.truncate(MAX_SHAPES);
        }
        let joined: BTreeSet<usize> = pad
            .holes
            .iter()
            .map(|(index, ..)| *index)
            .chain(pad.again.iter().copied())
            .collect();
        // The rings of the vias alone are no place for a heat sink.
        let (mut rings, mut solid, mut drills) = (Vec::new(), Vec::new(), Vec::new());
        for &(item, index) in &items {
            let drill = self.shapes.drill(item, side);
            if drill.is_some_and(|d| d.reach > SMALL_HOLE + TINY) {
                drills.extend(self.shapes.drill_shape(item));
            }
            if item.net() != Some(pad.net) || !self.shapes.on_face(item, side) {
                continue;
            }
            let shape = self.shapes.copper(item, side, &near);
            let shape = shape.map_err(|Spent| TOO_MUCH)?;
            if matches!(item, CopperItem::Via { .. }) || joined.contains(&index) {
                rings.extend(shape);
            } else {
                solid.extend(shape);
            }
        }
        let solid = united(frame.take(solid), &window)?;
        if solid.0.is_empty() {
            return Err("its net has no copper behind it on the board's other face");
        }
        let rings = united(frame.take(rings), &window)?;
        let drills = united(frame.take(drills), &window)?;
        let copper = safely(|| solid.union(&rings).difference(&drills))?;
        let piece = copper
            .0
            .into_iter()
            .find(|p| p.intersects(&center))
            .ok_or("no copper of its net covers the middle of its vias on the other face")?;
        let reached = pad.holes.iter().any(|(_, at, radius)| {
            Euclidean.distance(&geo::Point::from(*at), &piece) <= radius + TINY
        });
        if !reached || safely(|| solid.intersection(&piece).unsigned_area())? <= TINY {
            return Err("the copper at the middle of its vias is not joined to them there");
        }
        let (found, more_edges) = largest(&piece, center, &window)
            .ok_or("the copper at the middle of its vias has no room for a surface")?;
        if more_edges {
            notes.add(
                "the copper for the chip's heat sink has more edges than we follow, so its \
                 surface may be a little larger",
                &part.designator,
            );
        }
        let bare = self.bare(&frame, &found, &items, side)?;
        match bare {
            Bare::Partly => notes.add(
                "the solder mask is open over a part of the heat sink surface only",
                &part.designator,
            ),
            Bare::Unknown => notes.add(
                "the file does not say whether the solder mask covers the vias in the heat sink \
                 surface",
                &part.designator,
            ),
            Bare::Yes | Bare::No => {}
        }
        let mut beside = self.beside(&frame, &found, pad.net, side)?;
        if beside.len() > MAX_BESIDE {
            notes.add(
                "nets beside the heat sink surface after the first 100 are left out",
                &part.designator,
            );
            beside = beside.into_iter().take(MAX_BESIDE).collect();
        }
        let beside = if self.unfilled_beside(&frame, &found, pad.net, side) {
            notes.add(
                "a pour whose fill is not in the file may lie beside the heat sink surface, so \
                 the nets beside it are not known",
                &part.designator,
            );
            None
        } else {
            Some(beside)
        };
        let on_pad = self.on_pad(&frame, &found, pad.net, &items, side)?;
        let at = frame.on_board(found.center());
        Ok(Patch {
            center: [at.x, at.y],
            size: [found.width(), found.height()],
            bare: match bare {
                Bare::Yes => Some(true),
                Bare::No => Some(false),
                Bare::Partly | Bare::Unknown => None,
            },
            beside,
            on_pad,
        })
    }

    /// Whether a pad of the net lies under the surface.
    fn on_pad(
        &mut self,
        frame: &Frame,
        surface: &Rect,
        net: &str,
        items: &[(&CopperItem, usize)],
        side: Side,
    ) -> Result<bool, &'static str> {
        let near = frame.around(surface);
        for (item, _) in items {
            let pad = matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. });
            if !pad
                || item.net() != Some(net)
                || !self.shapes.on_face(item, side)
                || !FaceShapes::bounds(item).is_some_and(|b| touch(&b, &near))
            {
                continue;
            }
            let shape = self.shapes.copper(item, side, &near);
            let shape = frame.take(shape.map_err(|Spent| TOO_MUCH)?);
            if united(shape, surface)?.unsigned_area() > TINY {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What the solder mask does over the surface.
    fn bare(
        &mut self,
        frame: &Frame,
        surface: &Rect,
        items: &[(&CopperItem, usize)],
        side: Side,
    ) -> Result<Bare, &'static str> {
        let near = frame.around(surface);
        let (mut open, mut unknown) = (Vec::new(), Vec::new());
        for (item, _) in items {
            if !self.shapes.on_face(item, side) {
                continue;
            }
            match self.shapes.opening(item, side).map_err(|Spent| TOO_MUCH)? {
                Opening::Closed => {}
                Opening::Open(shapes) => open.extend(shapes),
                Opening::Unknown(shapes) => unknown.extend(shapes),
            }
        }
        for opening in &self.request.board.mask_openings {
            if opening.side == side
                && FaceShapes::opening_bounds(opening).is_some_and(|b| touch(&b, &near))
            {
                let shapes = self.shapes.drawn_opening(opening, &near);
                open.extend(shapes.map_err(|Spent| TOO_MUCH)?);
            }
        }
        let share = |shapes| -> Result<f64, &'static str> {
            Ok(united(frame.take(shapes), surface)?.unsigned_area())
        };
        let whole = surface.width() * surface.height();
        // Round corners and openings are drawn with straight edges.
        let slack = 1e-3 * whole.min(1.0);
        let open = share(open)?;
        Ok(if open >= whole - slack {
            Bare::Yes
        } else if open > slack {
            Bare::Partly
        } else if share(unknown)? > slack {
            Bare::Unknown
        } else {
            Bare::No
        })
    }

    /// The other nets with copper near the surface, one more than we name at most.
    fn beside(
        &mut self,
        frame: &Frame,
        surface: &Rect,
        own: &str,
        side: Side,
    ) -> Result<BTreeSet<String>, &'static str> {
        let reach = grown(surface, NEAR);
        let near = frame.around(&reach);
        let inside = surface.to_polygon();
        // The items by net, so that the names come in order.
        let mut nets: BTreeMap<&str, Vec<&CopperItem>> = BTreeMap::new();
        for &(item, _, ref bounds) in self.face(side) {
            if let Some(net) = item.net().filter(|n| *n != own && !n.is_empty()) {
                if touch(bounds, &near) && self.shapes.on_face(item, side) {
                    nets.entry(net).or_default().push(item);
                }
            }
        }
        let mut found = BTreeSet::new();
        'nets: for (net, items) in nets {
            for item in items {
                let shape = self.shapes.copper(item, side, &near);
                let shape = frame.take(shape.map_err(|Spent| TOO_MUCH)?);
                let shape = united(shape, &grown(&reach, NEAR))?;
                let close = safely(|| {
                    shape
                        .iter()
                        .any(|p| Euclidean.distance(p, &inside) <= NEAR + TINY)
                })?;
                if close {
                    found.insert(net.to_string());
                    if found.len() > MAX_BESIDE {
                        break 'nets;
                    }
                    continue 'nets;
                }
            }
        }
        Ok(found)
    }
}

#[derive(Clone, Copy)]
enum Bare {
    Yes,
    No,
    Partly,
    Unknown,
}

fn at(p: Point) -> Coord {
    Coord { x: p.x, y: p.y }
}

/// The average of the holes' centers.
fn middle(holes: &[(usize, Coord, f64)]) -> Coord {
    let count = holes.len().max(1) as f64;
    let sum = |of: fn(&Coord) -> f64| holes.iter().map(|(_, at, _)| of(at)).sum::<f64>();
    Coord {
        x: sum(|c| c.x) / count,
        y: sum(|c| c.y) / count,
    }
}

/// The places along x where a rectangle may start and end: the window's sides, the long upright
/// edges of the copper, and lines spread evenly. The second answer says that edges were left out.
fn candidates(copper: &Polygon, window: &Rect) -> (Vec<f64>, bool) {
    let (lo, hi) = (window.min().x, window.max().x);
    let mut edges: Vec<(f64, f64)> = std::iter::once(copper.exterior())
        .chain(copper.interiors())
        .flat_map(|ring| ring.lines())
        // A turned edge is upright only as far as the file's own rounding goes.
        .filter(|l| l.dx().abs() <= 2.0 * TINY && l.dy().abs() > 0.01)
        .map(|l| (l.dy().abs(), l.start.x))
        .filter(|(_, x)| *x > lo && *x < hi)
        .collect();
    edges.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<f64> = vec![lo, hi];
    let mut more = false;
    // Edges at one place are one line.
    let mut seen = BTreeSet::new();
    for (_, x) in edges {
        if !seen.insert((x * 1e5).round() as i64) {
            continue;
        }
        if seen.len() > EDGE_LINES {
            more = true;
            break;
        }
        kept.push(x);
    }
    let spread = MAX_LINES.saturating_sub(kept.len());
    let step = (hi - lo) / (spread.saturating_add(1) as f64);
    for i in 1..=spread {
        let x = lo + step * i as f64;
        if !seen.contains(&((x * 1e5).round() as i64)) {
            kept.push(x);
        }
    }
    kept.sort_by(f64::total_cmp);
    (kept, more)
}

/// The free height above and below the center in one strip between two neighboring lines, or
/// `None` when the center's height is not copper all across the strip.
type Strip = Option<(f64, f64)>;

fn strips(copper: &Polygon, center: Coord, window: &Rect, lines: &[f64]) -> Vec<Strip> {
    let spans: Vec<(f64, f64)> = lines
        .windows(2)
        .filter_map(|pair| match pair {
            [a, b] => Some((*a, *b)),
            _ => None,
        })
        .collect();
    let mut out: Vec<Strip> = vec![Some((window.min().y, window.max().y)); spans.len()];
    let edges = std::iter::once(copper.exterior())
        .chain(copper.interiors())
        .flat_map(|ring| ring.lines());
    for edge in edges {
        let (a, b) = if edge.start.x <= edge.end.x {
            (edge.start, edge.end)
        } else {
            (edge.end, edge.start)
        };
        let first = spans.partition_point(|(_, right)| *right <= a.x);
        for (span, strip) in spans.iter().zip(&mut out).skip(first) {
            if span.0 >= b.x + 2.0 * TINY {
                break;
            }
            // An edge along the side of a strip does not cut it.
            let (l, r) = (a.x.max(span.0 + 2.0 * TINY), b.x.min(span.1 - 2.0 * TINY));
            if r < l {
                continue;
            }
            let height = |x: f64| a.y + (b.y - a.y) * ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0);
            let (p, q) = if b.x - a.x < TINY {
                (a.y, b.y)
            } else {
                (height(l), height(r))
            };
            let Some((down, up)) = strip else { continue };
            if p.min(q) >= center.y - TINY {
                *up = up.min(p.min(q));
            } else if p.max(q) <= center.y + TINY {
                *down = down.max(p.max(q));
            } else {
                *strip = None;
            }
        }
    }
    for (span, strip) in spans.iter().zip(&mut out) {
        let Some((down, up)) = *strip else { continue };
        let inside = geo::Point::new(span.0.midpoint(span.1), down.midpoint(up));
        if up - down <= TINY || !copper.contains(&inside) {
            *strip = None;
        }
    }
    out
}

/// The largest rectangle in the copper and the window that covers the center.
fn largest(copper: &Polygon, center: Coord, window: &Rect) -> Option<(Rect, bool)> {
    let (lines, more) = candidates(copper, window);
    let strips = strips(copper, center, window, &lines);
    let mut best: Option<(f64, Rect)> = None;
    for (first, left) in lines.iter().enumerate() {
        if *left > center.x + TINY {
            break;
        }
        let (mut down, mut up) = (window.min().y, window.max().y);
        let ends = lines.iter().skip(first.saturating_add(1));
        for (strip, right) in strips.iter().skip(first).zip(ends) {
            let Some((lower, upper)) = strip else { break };
            (down, up) = (down.max(*lower), up.min(*upper));
            let area = (right - left) * (up - down);
            if up <= down {
                break;
            }
            if *right >= center.x - TINY && best.is_none_or(|(most, _)| area > most + TINY) {
                let corners = (Coord { x: *left, y: down }, Coord { x: *right, y: up });
                best = Some((area, Rect::new(corners.0, corners.1)));
            }
        }
    }
    best.map(|(_, rect)| (rect, more))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use geo::polygon;

    fn window(half: f64) -> Rect {
        Rect::new(Coord { x: -half, y: -half }, Coord { x: half, y: half })
    }

    fn found(copper: &Polygon, center: (f64, f64), half: f64) -> Option<[f64; 4]> {
        let (r, _) = largest(copper, center.into(), &window(half))?;
        Some([r.min().x, r.min().y, r.max().x, r.max().y])
    }

    fn close(got: Option<[f64; 4]>, want: [f64; 4], by: f64) {
        let got = got.unwrap();
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() <= by, "{got:?} {want:?}");
        }
    }

    #[test]
    fn the_rectangle_is_the_largest_that_covers_the_center() {
        // An L: 10 by 3 along the bottom, 3 by 10 along the left.
        let l = polygon![
            (x: -5., y: -5.), (x: 5., y: -5.), (x: 5., y: -2.), (x: -2., y: -2.),
            (x: -2., y: 5.), (x: -5., y: 5.),
        ];
        close(found(&l, (3., -3.), 20.), [-5., -5., 5., -2.], 1e-9);
        close(found(&l, (-3., 3.), 20.), [-5., -5., -2., 5.], 1e-9);
        assert_eq!(found(&l, (3., 3.), 20.), None);
        // The window cuts it.
        close(found(&l, (3., -3.), 4.), [-4., -4., 4., -2.], 1e-9);
    }

    #[test]
    fn a_gap_is_never_part_of_the_rectangle() {
        let ring = polygon!(
            exterior: [(x: -5., y: -5.), (x: 5., y: -5.), (x: 5., y: 5.), (x: -5., y: 5.)],
            interiors: [[(x: 1., y: 1.), (x: 2., y: 1.), (x: 2., y: 2.), (x: 1., y: 2.)]],
        );
        close(found(&ring, (0., 0.), 20.), [-5., -5., 1., 5.], 1e-9);
        assert_eq!(found(&ring, (1.5, 1.5), 20.), None);
    }

    #[test]
    fn slanted_copper_gives_a_rectangle_inside_it() {
        // A square on its corner: the largest upright square in it has half its area.
        let diamond = polygon![(x: 4., y: 0.), (x: 0., y: 4.), (x: -4., y: 0.), (x: 0., y: -4.)];
        let got = found(&diamond, (0., 0.), 5.).unwrap();
        close(Some(got), [-2., -2., 2., 2.], 0.06);
        for (x, y) in [(got[0], got[1]), (got[2], got[3]), (got[0], got[3])] {
            assert!(x.abs() + y.abs() <= 4.0 + 1e-4);
        }
    }

    #[test]
    fn a_comb_with_many_edges_says_that_some_are_left_out() {
        let mut ring: Vec<(f64, f64)> = vec![(9., -5.), (9., 1.)];
        for i in 0..150 {
            let x = 8.9 - f64::from(i) * 0.1;
            ring.extend([(x, 1.), (x, 3.), (x - 0.05, 3.), (x - 0.05, 1.)]);
        }
        ring.push((-9., -5.));
        let comb = Polygon::new(ring.into(), Vec::new());
        let (rect, more) = largest(&comb, Coord { x: 0., y: 0. }, &window(10.)).unwrap();
        assert!(more);
        assert!((rect.max().y - 1.0).abs() < 1e-9 && rect.max().x <= 9.0 + 1e-9);
    }
}
