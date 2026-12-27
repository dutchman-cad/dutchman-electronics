//! For each copper layer and net, the area of the copper before a conversion is its area after,
//! and the numbers of pads, holes, vias, parts, and texts are the same. What is less must be
//! named by a note, object by object: the numbers may be off by what the notes name and by
//! nothing else.
//!
//! This runs the command itself and reads the file that it wrote.
#![cfg(all(
    feature = "altium",
    feature = "kicad",
    feature = "tscircuit",
    feature = "gerber",
    feature = "eagle",
    feature = "ipc2581",
    feature = "odbpp",
    feature = "easyeda",
    feature = "librepcb",
    feature = "gencad",
    feature = "fritzing"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{
    copper_number, pad_outline, Board, Contour, CopperItem, Graphic, LayerKind, PadShape, Point,
    ReadOutcome, Segment, Side,
};
use dutchman_board_model::{name_nets, sample_path, CurveUse, Document};
use dutchman_electronics::convert::Target;
use every_board::{command, every_format, Scratch, Shown, Source};
use geo::{Area, BooleanOps, ConvexHull, Coord, LineString, MultiPolygon, Polygon};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/every_board.rs"]
mod every_board;
#[path = "support/note_paths.rs"]
mod note_paths;

use board_pieces::{has_no_ring, measures, on_circle, start_of, TOLERANCE};
use note_paths::Named;

/// Millimeters: how far the straight edges we put in the place of a curve stray from it. Half of
/// the tolerance, so that they matter less than what is measured.
const CHORD: f64 = TOLERANCE / 2.0;

/// A copper layer by its face or its place between the faces, and a net.
type Place = (String, String);

/// What stands for the net of copper that is on none, or whose net the file does not say.
const NO_NET: &str = "no net";

/// Copper, and the number of the source object it comes from. `None` is copper that may be there
/// and need not: the letters of a text, which the document holds as copper of their own.
struct Shape {
    copper: Option<usize>,
    /// Whether the number counts copper or drawings.
    drawn: bool,
    polygon: Polygon,
}

/// What a board has on each layer and net, and the holes through it.
#[derive(Default)]
struct Inventory {
    shapes: BTreeMap<Place, Vec<Shape>>,
    /// By the face, with the number of the copper object.
    holes: BTreeMap<String, Vec<(usize, Polygon)>>,
    /// How many there are of each kind of object, and how many of them no note names.
    counts: BTreeMap<String, (usize, usize)>,
    /// Where the texts of each kind among them are.
    text_places: BTreeMap<String, String>,
    /// Where a drilled pad or via has no ring: the face and the place of its hole.
    bare: BTreeSet<Ringless>,
    /// The holes whose ring here was not counted because the new file states that it has none.
    removed: BTreeSet<Hole>,
}

/// The place of a hole, in micrometers.
type Hole = (i64, i64);

/// A face without a ring, and the hole it goes around.
type Ringless = (String, Hole);

fn hole_at(at: Point) -> Hole {
    let micrometers = |v: f64| (v * 1000.0).round() as i64;
    (micrometers(at.x), micrometers(at.y))
}

/// The copper layers of the plated pads with a hole, by the place of the hole.
fn pad_layers(board: &Board) -> BTreeMap<Hole, BTreeSet<usize>> {
    let mut all: BTreeMap<Hole, BTreeSet<usize>> = BTreeMap::new();
    for item in &board.copper {
        let (CopperItem::Pad {
            layer,
            at,
            hole: Some(_),
            plated: true,
            ..
        }
        | CopperItem::PolygonPad {
            layer,
            at,
            hole: Some(_),
            plated: true,
            ..
        }) = item
        else {
            continue;
        };
        all.entry(hole_at(*at)).or_default().insert(*layer);
    }
    all
}

/// Whether the pads at one hole are on every copper layer: a plated pad that a file gives face by
/// face is the same pad as one on all copper.
fn on_every_face(rows: &[usize], layers: Option<&BTreeSet<usize>>) -> bool {
    rows.len() > 1 && layers.is_some_and(|layers| rows.iter().all(|row| layers.contains(row)))
}

/// The points of a contour, its curves cut into straight pieces.
fn points(contour: &Contour) -> LineString {
    let mut points = Vec::new();
    for segment in &contour.segments {
        let start = start_of(segment);
        points.push(Coord {
            x: start.x,
            y: start.y,
        });
        let Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } = *segment
        else {
            continue;
        };
        let sweep = segment.sweep_deg().unwrap_or_default();
        // A chord over the angle a strays from its circle by r (1 - cos(a / 2)).
        let most = 2.0 * (1.0 - CHORD / radius).clamp(0.0, 1.0).acos();
        // A circle of 100 m takes fewer pieces than the most here; a larger one is no board.
        let pieces = (sweep.to_radians().abs() / most)
            .ceil()
            .clamp(1.0, 100_000.0) as usize;
        points.extend((1..pieces).map(|i| {
            let p = on_circle(center, radius, start_deg + sweep * i as f64 / pieces as f64);
            Coord { x: p.x, y: p.y }
        }));
    }
    LineString::new(points)
}

/// Twice the area inside, negative when the points run clockwise.
fn winding(ring: &LineString) -> f64 {
    let next = ring.0.iter().cycle().skip(1);
    let pairs = ring.0.iter().zip(next);
    pairs.map(|(a, b)| a.x * b.y - b.x * a.y).sum()
}

/// The ring, run counter-clockwise or clockwise.
fn run(mut ring: LineString, clockwise: bool) -> LineString {
    if (winding(&ring) < 0.0) != clockwise {
        ring.0.reverse();
    }
    ring
}

fn polygon(outer: &Contour, holes: &[Contour]) -> Polygon {
    let holes = holes.iter().map(|hole| run(points(hole), true)).collect();
    Polygon::new(run(points(outer), false), holes)
}

/// Whether nothing of a pad's shape reaches out of its hole.
fn within(shape: &Contour, hole: &Polygon) -> bool {
    let sides = hole.exterior().lines();
    let around: f64 = sides.map(|side| side.dx().hypot(side.dy())).sum();
    polygon(shape, &[]).difference(hole).unsigned_area() <= around * TOLERANCE
}

fn circle(at: Point, diameter: f64) -> Polygon {
    polygon(
        &pad_outline(PadShape::Round, diameter, diameter, at, 0.0),
        &[],
    )
}

/// A line drawn with a round pen.
fn stroke(from: Point, to: Point, width: f64) -> Polygon {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let middle = Point {
        x: (from.x + to.x) / 2.0,
        y: (from.y + to.y) / 2.0,
    };
    let long = dx.hypot(dy) + width;
    let turn = dy.atan2(dx).to_degrees();
    polygon(&pad_outline(PadShape::Oval, long, width, middle, turn), &[])
}

/// An arc drawn with a round pen: the band, and a circle at each end.
fn bow(arc: &Segment, width: f64) -> Vec<Polygon> {
    let Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    } = *arc
    else {
        return Vec::new();
    };
    let (start_deg, end_deg) = if clockwise {
        (end_deg, start_deg)
    } else {
        (start_deg, end_deg)
    };
    let edge = |radius: f64, start_deg: f64, end_deg: f64, clockwise: bool| Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    };
    let (outside, inside) = (radius + width / 2.0, (radius - width / 2.0).max(0.0));
    let ends = [start_deg, end_deg].map(|end| on_circle(center, radius, end));
    if arc.sweep_deg().is_some_and(|sweep| sweep.abs() >= 360.0) {
        let ring = |radius| Contour {
            segments: vec![edge(radius, 0.0, 360.0, false)],
        };
        let hole = (inside > 0.0).then(|| ring(inside));
        return vec![polygon(&ring(outside), hole.as_slice())];
    }
    let mut segments = vec![edge(outside, start_deg, end_deg, false)];
    let from = on_circle(center, outside, end_deg);
    let to = on_circle(center, inside, end_deg);
    segments.push(Segment::Line { from, to });
    if inside > 0.0 {
        segments.push(edge(inside, end_deg, start_deg, true));
    }
    segments.push(Segment::Line {
        from: on_circle(center, inside, start_deg),
        to: on_circle(center, outside, start_deg),
    });
    vec![
        polygon(&Contour { segments }, &[]),
        circle(ends[0], width),
        circle(ends[1], width),
    ]
}

/// The name of a copper layer that both boards know it by.
fn face(board: &Board, layer: usize) -> String {
    let Some(row) = board.layers.get(layer) else {
        return format!("no layer {layer}");
    };
    match (row.side, copper_number(&board.layers, layer)) {
        (Some(Side::Top), _) => "the top".into(),
        (Some(Side::Bottom), _) => "the bottom".into(),
        (None, Some(number)) => format!("copper {number}"),
        (None, None) => format!("the layer {:?}", row.name),
    }
}

/// The rows of the copper layers of the stack, from the top down. A layer with neither a side nor
/// a place in the stack is not among them: nothing says that a hole or a pad on all copper meets
/// it, and the conversion says so.
fn copper_rows(board: &Board) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..board.layers.len())
        .filter(|&i| {
            let row = &board.layers[i];
            matches!(row.kind, LayerKind::Copper | LayerKind::Plane)
                && (row.side.is_some() || row.position.is_some())
        })
        .collect();
    // A face may have a side and no place.
    rows.sort_by_key(|&i| {
        let face = match board.layers[i].side {
            Some(Side::Top) => 0,
            None => 1,
            Some(Side::Bottom) => 2,
        };
        (face, copper_number(&board.layers, i))
    });
    rows
}

/// Where a text is, as far as both kinds of file say it.
fn drawn_on(board: &Board, layer: usize) -> String {
    let Some(row) = board.layers.get(layer) else {
        return "no layer".into();
    };
    match (row.kind, row.side) {
        (LayerKind::Copper | LayerKind::Plane, _) if !board.is_all_copper(layer) => {
            face(board, layer)
        }
        (LayerKind::Silkscreen | LayerKind::SolderMask | LayerKind::Paste, Some(side)) => {
            format!("the {:?} of the {side:?}", row.kind)
        }
        _ => "another layer".into(),
    }
}

impl Inventory {
    /// `nets` gives the new name of each net that has one; `named` is what the notes name, and
    /// `absent` the rings that the board does not have and its file states it has none of.
    fn of(
        board: &Board,
        nets: &BTreeMap<String, String>,
        named: &Named,
        absent: &BTreeSet<Ringless>,
    ) -> Inventory {
        let mut all = Inventory::default();
        let rows = copper_rows(board);
        let drilled = pad_layers(board);
        for (i, item) in board.copper.iter().enumerate() {
            let net = item.net().map(|net| {
                let new = nets.get(net).map_or(net, String::as_str);
                format!("net {new:?}")
            });
            let net = net.unwrap_or(NO_NET.into());
            let known = named.copper.contains(&i);
            all.copper(
                board,
                (rows.as_slice(), &drilled, absent),
                (i, item),
                &net,
                known,
            );
            if named.netless.contains(&i) && item.net().is_some() {
                let mut other = Inventory::default();
                other.copper(
                    board,
                    (rows.as_slice(), &drilled, absent),
                    (i, item),
                    NO_NET,
                    true,
                );
                all.add_possible(other);
            }
        }
        for (i, item) in board.graphics.iter().enumerate() {
            all.graphic(board, i, item);
        }
        for (i, part) in board.components.iter().enumerate() {
            let what = format!("parts {:?} on the {:?}", part.designator, part.side);
            let known = named.parts.contains(&i);
            all.count(what, known);
            if known {
                // The first part with a designator keeps it, and a later one has none.
                all.count(format!("parts \"\" on the {:?}", part.side), true);
            }
        }
        for (i, text) in board.texts.iter().enumerate() {
            let place = drawn_on(board, text.layer);
            all.text(&text.content, place, named.texts.contains(&i));
        }
        all
    }

    fn count(&mut self, what: String, named: bool) {
        let (all, unnamed) = self.counts.entry(what).or_default();
        *all += 1;
        *unnamed += usize::from(!named);
    }

    fn text(&mut self, content: &str, place: String, named: bool) {
        let what = format!("texts {content:?} on {place}");
        self.text_places.insert(what.clone(), place);
        self.count(what, named);
    }

    /// Adds what may be in the new file in the place of something that is already in this list. The
    /// holes are the same ones.
    fn add_possible(&mut self, other: Inventory) {
        for (place, shapes) in other.shapes {
            for shape in shapes {
                self.put(place.clone(), None, shape.drawn, shape.polygon);
            }
        }
        for (what, (count, _)) in other.counts {
            for _ in 0..count {
                self.count(what.clone(), true);
            }
        }
    }

    fn put(&mut self, place: Place, copper: Option<usize>, drawn: bool, polygon: Polygon) {
        self.shapes.entry(place).or_default().push(Shape {
            copper,
            drawn,
            polygon,
        });
    }

    fn copper(
        &mut self,
        board: &Board,
        (rows, drilled, absent): Stack<'_>,
        (i, item): (usize, &CopperItem),
        net: &str,
        named: bool,
    ) {
        let place = |layer: usize| (face(board, layer), net.to_string());
        match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => self.put(place(*layer), Some(i), false, stroke(*from, *to, *width)),
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                let arc = Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                };
                for polygon in bow(&arc, *width) {
                    self.put(place(*layer), Some(i), false, polygon);
                }
            }
            CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } => self.put(place(*layer), Some(i), false, polygon(contour, holes)),
            CopperItem::Via {
                at,
                diameter,
                drill,
                layers,
                ..
            } => {
                let row = |layer: usize| rows.iter().position(|&row| row == layer);
                let through = (0, rows.len().saturating_sub(1));
                let ends = layers.and_then(|(first, last)| row(first).zip(row(last)));
                let (first, last) = ends.map_or(through, |(a, b)| (a.min(b), a.max(b)));
                let on = rows.get(first..=last).unwrap_or_default();
                let rings = board.via_rings.get(&i);
                for &layer in on {
                    let own = rings.into_iter().flatten().find(|(row, _)| *row == layer);
                    let ring = own.map_or(*diameter, |(_, ring)| *ring);
                    // The board model: a ring no larger than the drill is no ring, and a via has
                    // none on an internal plane.
                    let on_face = (face(board, layer), hole_at(*at));
                    if ring <= *drill || has_no_ring(board, layer, true) {
                        self.bare.insert(on_face);
                    } else if absent.contains(&on_face) {
                        self.removed.insert(on_face.1);
                    } else {
                        self.put(place(layer), Some(i), false, circle(*at, ring));
                    }
                    let hole = (i, circle(*at, *drill));
                    self.holes.entry(face(board, layer)).or_default().push(hole);
                }
                let ends = [on.first(), on.last()].map(|row| row.map(|&row| face(board, row)));
                self.count(format!("vias of {net} from and to {ends:?}"), named);
            }
            CopperItem::Pad {
                inner,
                layer,
                at,
                shape,
                size_x,
                size_y,
                bottom,
                rotation_deg,
                hole,
                plated,
                ..
            } => {
                let drawn = |(shape, x, y)| vec![pad_outline(shape, x, y, *at, *rotation_deg)];
                let pad = Pad {
                    at: *at,
                    layer: *layer,
                    top: drawn((*shape, *size_x, *size_y)),
                    bottom: bottom.map(drawn),
                    inner,
                    hole: hole.map(|hole| hole.outline(*at, *rotation_deg)),
                    plated: *plated,
                };
                self.pad(board, (rows, drilled, absent), (i, pad), net, named);
            }
            CopperItem::PolygonPad {
                inner,
                layer,
                at,
                shapes,
                bottom,
                hole,
                plated,
                ..
            } => {
                let pad = Pad {
                    at: *at,
                    layer: *layer,
                    top: shapes.clone(),
                    bottom: bottom.clone(),
                    inner,
                    hole: hole.map(|hole| hole.outline(*at, 0.0)),
                    plated: *plated,
                };
                self.pad(board, (rows, drilled, absent), (i, pad), net, named);
            }
        }
    }

    fn pad(
        &mut self,
        board: &Board,
        (rows, drilled, absent): Stack<'_>,
        (i, pad): (usize, Pad<'_>),
        net: &str,
        named: bool,
    ) {
        let through = board.is_all_copper(pad.layer);
        let own = [pad.layer];
        let on: &[usize] = if through { rows } else { &own };
        for &layer in on {
            let said = pad.inner.iter().find(|(row, _)| *row == layer);
            let on_face = (face(board, layer), hole_at(pad.at));
            if through && said.is_none() && has_no_ring(board, layer, pad.hole.is_some()) {
                self.bare.insert(on_face);
                continue;
            }
            let row = board.layers.get(layer);
            let bottom = through && row.is_some_and(|row| row.side == Some(Side::Bottom));
            let shapes = match (said, &pad.bottom) {
                (Some((_, shapes)), _) => shapes,
                (None, Some(shapes)) if bottom => shapes,
                _ => &pad.top,
            };
            if pad.hole.is_some() {
                // A shape no larger than the hole is no ring either: how a file writes a
                // drilled hole without copper.
                let drilled = pad.hole.as_ref().map(|hole| polygon(hole, &[]));
                if drilled.is_some_and(|hole| shapes.iter().all(|shape| within(shape, &hole))) {
                    self.bare.insert(on_face);
                    continue;
                }
                if absent.contains(&on_face) {
                    self.removed.insert(on_face.1);
                    continue;
                }
            }
            for shape in shapes {
                let place = (face(board, layer), net.to_string());
                self.put(place, Some(i), false, polygon(shape, &[]));
            }
        }
        if let Some(hole) = &pad.hole {
            for &layer in rows {
                let hole = (i, polygon(hole, &[]));
                self.holes.entry(face(board, layer)).or_default().push(hole);
            }
        }
        if board.further_layers.contains(&i) {
            // It is another layer of a pad that is counted already.
            return;
        }
        if pad.hole.is_some() {
            let how = if pad.plated { "plated" } else { "bare" };
            self.count(format!("{how} holes of pads"), named);
        }
        if !pad.is_only_a_hole() {
            let every = through || on_every_face(rows, drilled.get(&hole_at(pad.at)));
            let on = if every {
                "all copper".into()
            } else {
                face(board, pad.layer)
            };
            self.count(format!("pads of {net} on {on}"), named);
        }
    }

    fn graphic(&mut self, board: &Board, i: usize, item: &Graphic) {
        let (Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }
        | Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }) = item;
        let copper = board
            .layers
            .get(*layer)
            .is_some_and(|row| matches!(row.kind, LayerKind::Copper | LayerKind::Plane));
        if !copper {
            return;
        }
        let on = if board.is_all_copper(*layer) {
            copper_rows(board)
        } else {
            vec![*layer]
        };
        let polygons = match item {
            Graphic::Area { contour, holes, .. } => vec![polygon(contour, holes)],
            Graphic::Line {
                from, to, width, ..
            } => vec![stroke(*from, *to, *width)],
            Graphic::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                let arc = Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                };
                bow(&arc, *width)
            }
            Graphic::Path { contour, width, .. } => contour
                .segments
                .iter()
                .flat_map(|segment| match segment {
                    Segment::Line { from, to } => vec![stroke(*from, *to, *width)],
                    arc => bow(arc, *width),
                })
                .collect(),
        };
        for layer in on {
            for polygon in &polygons {
                let place = (face(board, layer), NO_NET.to_string());
                self.put(place, Some(i), true, polygon.clone());
            }
        }
    }

    /// Adds what the document has beside the objects of the source: the letters of texts on
    /// copper, and the parts that it adds for pads and 3D shapes of no part. They may be in the
    /// new file, so they raise the most that may be there and not the least.
    fn add_made(&mut self, board: &Board, document: &Document) {
        for out in document.boards.values() {
            let letters = out.copper_regions.iter();
            for (_, area) in letters.filter(|(id, _)| id.starts_with("copper-text-")) {
                let layer = area.layer.strip_prefix("layer-").unwrap().parse().unwrap();
                for region in &area.regions {
                    // The letters are straight lines, so the number of pieces of a curve does
                    // not matter.
                    let ring = |path: &[CurveUse]| {
                        let points = sample_path(path, 1);
                        let points = points.iter().map(|p| Coord { x: p.x, y: p.y });
                        LineString::new(points.collect())
                    };
                    let holes = region.holes.iter().map(|hole| run(ring(hole), true));
                    let polygon = Polygon::new(run(ring(&region.outer), false), holes.collect());
                    let place = (face(board, layer), NO_NET.to_string());
                    self.put(place, None, false, polygon);
                }
            }
            for (id, part) in &out.components {
                let added = ["loose-component-", "free-component-"];
                if added.iter().any(|added| id.starts_with(added)) {
                    // The document's word for a side is the board model's, in small letters.
                    let side = match part.placement.side {
                        dutchman_board_model::Side::Bottom => Side::Bottom,
                        _ => Side::Top,
                    };
                    self.count(format!("parts {:?} on the {side:?}", part.designator), true);
                }
            }
        }
    }

    /// The area at one place, with its edge. `keep` says which objects are there, and `drilled`
    /// which copper objects have their holes.
    fn area(
        &self,
        place: &Place,
        keep: &dyn Fn(Option<usize>, bool) -> bool,
        drilled: &dyn Fn(usize) -> bool,
    ) -> (f64, f64) {
        let shapes = self.shapes.get(place);
        let shapes = shapes.into_iter().flatten();
        let own: Vec<&Polygon> = shapes
            .filter(|shape| keep(shape.copper, shape.drawn))
            .map(|shape| &shape.polygon)
            .collect();
        let holes = self.holes.get(&place.0).into_iter().flatten();
        let holes: Vec<&Polygon> = holes
            .filter(|(copper, _)| drilled(*copper))
            .map(|(_, hole)| hole)
            .collect();
        let mut copper: MultiPolygon = geo::unary_union(own);
        if !holes.is_empty() {
            copper = copper.difference(&geo::unary_union(holes));
        }
        let rings = copper
            .0
            .iter()
            .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()));
        let edge = rings
            .flat_map(LineString::lines)
            .map(|line| line.dx().hypot(line.dy()))
            .sum();
        (copper.unsigned_area(), edge)
    }
}

/// The copper rows of a board, the layers of its plated pads by hole, and the rings to leave out.
type Stack<'a> = (
    &'a [usize],
    &'a BTreeMap<Hole, BTreeSet<usize>>,
    &'a BTreeSet<Ringless>,
);

struct Pad<'a> {
    at: Point,
    layer: usize,
    top: Vec<Contour>,
    bottom: Option<Vec<Contour>>,
    inner: &'a [(usize, Vec<Contour>)],
    hole: Option<Contour>,
    plated: bool,
}

impl Pad<'_> {
    /// Whether a bare hole takes all of the pad away.
    fn is_only_a_hole(&self) -> bool {
        let Some(hole) = self.hole.as_ref().filter(|_| !self.plated) else {
            return false;
        };
        let top: Vec<&Contour> = self.top.iter().collect();
        let (pad, hole) = (measures(&top, &[]), measures(&[hole], &[]));
        pad.zip(hole)
            .is_none_or(|(pad, hole)| pad.area <= hole.area + hole.edge * TOLERANCE)
    }
}

/// The new name of every net whose name the writers change.
fn new_names(document: &Document) -> BTreeMap<String, String> {
    let (renamed, _) = name_nets(document);
    let boards = renamed.boards.values();
    boards
        .flat_map(|board| &board.nets)
        .filter_map(|(id, net)| {
            let old = id.strip_prefix("net-")?;
            (old != net.net_name).then(|| (old.to_string(), net.net_name.clone()))
        })
        .collect()
}

/// The texts of a Circuit JSON file, and the file without them. Our reader of the format draws
/// silkscreen text as strokes, so the texts are counted in the file itself.
fn take_texts(bytes: &[u8]) -> (Vec<(String, String)>, Vec<Value>) {
    let elements: Vec<Value> = serde_json::from_slice(bytes).unwrap();
    let mut texts = Vec::new();
    let mut rest = Vec::new();
    for element in elements {
        let layer = &element["layer"];
        let layer = layer.as_str().or_else(|| layer["name"].as_str());
        let layer = layer.unwrap_or_default();
        let place = match element["type"].as_str().unwrap_or_default() {
            "pcb_silkscreen_text" => match layer {
                "bottom" => "the Silkscreen of the Bottom".to_string(),
                _ => "the Silkscreen of the Top".to_string(),
            },
            "pcb_copper_text" => match layer.strip_prefix("inner") {
                Some(inner) => format!("copper {}", inner.parse::<usize>().unwrap() + 1),
                None => format!("the {layer}"),
            },
            "pcb_fabrication_note_text" | "pcb_note_text" => "another layer".to_string(),
            _ => {
                rest.push(element);
                continue;
            }
        };
        texts.push((element["text"].as_str().unwrap().to_string(), place));
    }
    (texts, rest)
}

/// The inner faces that the elements of a Circuit JSON file leave out of the layers of a via or
/// plated pad.
fn unlisted(elements: &[Value], bare: &BTreeSet<Ringless>) -> BTreeSet<Ringless> {
    let mut listed: BTreeMap<Hole, BTreeSet<String>> = BTreeMap::new();
    for element in elements {
        let kind = element["type"].as_str();
        if !matches!(kind, Some("pcb_via" | "pcb_plated_hole")) {
            continue;
        }
        let (Some(x), Some(y), Some(layers)) = (
            element["x"].as_f64(),
            element["y"].as_f64(),
            element["layers"].as_array(),
        ) else {
            continue;
        };
        let faces = layers.iter().filter_map(|layer| {
            let inner = layer.as_str()?.strip_prefix("inner")?;
            Some(format!("copper {}", inner.parse::<usize>().ok()? + 1))
        });
        listed
            .entry(hole_at(Point { x, y }))
            .or_default()
            .extend(faces);
    }
    let left_out = bare.iter().filter(|(face, hole)| {
        let listed = listed.get(hole);
        face.starts_with("copper ") && listed.is_some_and(|faces| !faces.contains(face))
    });
    left_out.cloned().collect()
}

/// How many drilled items a KiCad board says it removes unused rings of, as its reader counts
/// them.
fn removals(back: &ReadOutcome) -> usize {
    let counted = back.notes.iter().filter_map(|note| {
        let (count, what) = note.message.split_once(' ')?;
        what.starts_with("via(s) and pad(s) that remove unused copper rings")
            .then(|| count.parse::<usize>().ok())
            .flatten()
    });
    counted.sum()
}

/// A text without its line breaks and spaces: what stays the same when a text frame's lines are
/// broken in the text itself.
fn squashed(content: &str) -> String {
    content
        .chars()
        .filter(|c| !matches!(c, ' ' | '\n'))
        .collect()
}

/// Adds the hull of each pad whose gaps a note says are filled: it may have that much copper.
fn fill_gaps(inventory: &mut Inventory, filled: &BTreeSet<usize>) {
    for shapes in inventory.shapes.values_mut() {
        for &i in filled {
            let own = shapes.iter().filter(|shape| shape.copper == Some(i));
            let own: Vec<Polygon> = own.map(|shape| shape.polygon.clone()).collect();
            if !own.is_empty() {
                shapes.push(Shape {
                    copper: Some(i),
                    drawn: false,
                    polygon: MultiPolygon::new(own).convex_hull(),
                });
            }
        }
    }
}

/// How many more pads of some kinds there may be, because one pad is written as several.
struct Pieces {
    kinds: Vec<String>,
    more: usize,
}

fn pieces(source: &Board, nets: &BTreeMap<String, String>, named: &Named) -> Vec<Pieces> {
    let rows = copper_rows(source);
    let drilled = pad_layers(source);
    let mut all = Vec::new();
    for (&i, split) in &named.split {
        let (Some(CopperItem::Pad { layer, at, .. })
        | Some(CopperItem::PolygonPad { layer, at, .. })) = source.copper.get(i)
        else {
            continue;
        };
        let net = source.copper.get(i).and_then(|item| item.net()).map(|net| {
            let new = nets.get(net).map_or(net, String::as_str);
            format!("net {new:?}")
        });
        let net = net.unwrap_or(NO_NET.into());
        let every =
            source.is_all_copper(*layer) || on_every_face(&rows, drilled.get(&hole_at(*at)));
        let mut faces = vec![face(source, *layer)];
        if every {
            faces = rows.iter().map(|&row| face(source, row)).collect();
        } else if split.outer_faces {
            faces = vec!["the top".into(), "the bottom".into()];
        }
        // A pad of the file on some layers is one item for each: it becomes a pad on each.
        let further = (i + 1..).take_while(|j| source.further_layers.contains(j));
        for item in further.filter_map(|j| source.copper.get(j)) {
            if let CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. } = item {
                let face = face(source, *layer);
                if !faces.contains(&face) {
                    faces.push(face);
                }
            }
        }
        let kinds = faces.iter().map(|face| format!("pads of {net} on {face}"));
        all.push(Pieces {
            kinds: kinds.collect(),
            // A pad on all copper leaves its own kind when it becomes pads on single faces.
            more: if every {
                split.pads
            } else {
                split.pads.saturating_sub(1)
            },
        });
    }
    all
}

fn compare(
    shown: &Shown,
    back: &ReadOutcome,
    texts: &[(String, String)],
    file: &[Value],
) -> Vec<String> {
    let source = &shown.source.board;
    let named = Named::by(&shown.notes, source);
    let nets = new_names(&shown.document);
    let mut before = Inventory::of(source, &nets, &named, &BTreeSet::new());
    before.add_made(source, &shown.document);
    fill_gaps(&mut before, &named.filled);

    // The lines of a text frame may be broken in the text of the new file.
    let framed = source.texts.iter().filter(|text| text.wrap_width.is_some());
    let framed: BTreeMap<(String, String), &str> = framed
        .map(|text| {
            let place = drawn_on(source, text.layer);
            ((squashed(&text.content), place), text.content.as_str())
        })
        .collect();
    let unbroken = |content: &str, place: &str| {
        let frame = framed.get(&(squashed(content), place.to_string()));
        frame.map_or_else(|| content.to_string(), |frame| frame.to_string())
    };
    let mut new = back.board.clone();
    for i in 0..new.texts.len() {
        let place = drawn_on(&new, new.texts[i].layer);
        new.texts[i].content = unbroken(&new.texts[i].content, &place);
    }

    // A ring that the board does not have is not there if the file says so.
    let stated = if file.is_empty() {
        before.bare.clone()
    } else {
        unlisted(file, &before.bare)
    };
    let mut after = Inventory::of(&new, &BTreeMap::new(), &Named::default(), &stated);
    for (content, place) in texts {
        after.text(&unbroken(content, place), place.clone(), false);
    }

    let mut wrong = Vec::new();
    if file.is_empty() && after.removed.len() > removals(back) {
        wrong.push(format!(
            "{} hole(s) have a ring on a layer where the board has none, and the file removes \
             unused rings of {}",
            after.removed.len(),
            removals(back)
        ));
    }
    let mut pieces = pieces(source, &nets, &named);
    // By place: the texts that are missing there.
    let mut missing: BTreeMap<&str, (u64, Vec<String>)> = BTreeMap::new();
    let mut kinds: Vec<&String> = before.counts.keys().chain(after.counts.keys()).collect();
    kinds.sort();
    kinds.dedup();
    for kind in kinds {
        let (most, least) = before.counts.get(kind).copied().unwrap_or_default();
        let (now, _) = after.counts.get(kind).copied().unwrap_or_default();
        let mut extra = now.saturating_sub(most);
        for pool in pieces.iter_mut().filter(|pool| pool.kinds.contains(kind)) {
            let taken = extra.min(pool.more);
            pool.more -= taken;
            extra -= taken;
        }
        if now >= least && extra == 0 {
            continue;
        }
        let said = format!(
            "{kind}: {most} before, {} of them named by a note, and {now} after",
            most - least
        );
        match before.text_places.get(kind).filter(|_| now < least) {
            Some(place) => {
                let (short, said_of) = missing.entry(place).or_default();
                *short += (least - now) as u64;
                said_of.push(said);
            }
            None => wrong.push(said),
        }
    }
    for (place, (short, said)) in missing {
        let counted = named.unlisted_texts.iter();
        let counted = counted.filter(|entry| drawn_on(source, *entry.0) == place);
        if short > counted.map(|(_, &count)| count).sum::<u64>() {
            wrong.extend(said);
        }
    }
    let mut places: Vec<&Place> = before.shapes.keys().chain(after.shapes.keys()).collect();
    places.sort();
    places.dedup();
    // The layers that a note leaves out with all their copper, also that of pads and vias that go
    // through them.
    let gone: BTreeSet<String> = named.layers.iter().map(|&l| face(source, l)).collect();
    for place in places {
        let (now, edge) = after.area(place, &|_, _| true, &|_| true);
        // The most is there when no copper is lost, and the holes that may be lost are.
        let holes_stay = |copper: usize| !named.copper.contains(&copper);
        let (most, most_edge) = before.area(place, &|_, _| true, &holes_stay);
        // The least is there when all copper that may be lost is, and no hole.
        let stays = |copper, drawn| sure(copper, drawn, &named);
        let mut shapes = before.shapes.get(place).into_iter().flatten();
        let all_stay = shapes.all(|s| stays(s.copper, s.drawn));
        let least = if gone.contains(&place.0) {
            0.0
        } else if all_stay && named.copper.is_empty() {
            // The same copper and the same holes.
            most
        } else {
            before.area(place, &stays, &|_| true).0
        };
        // Every point of both edges may be off by the tolerance and by what a chord strays.
        let near = edge.max(most_edge) * (TOLERANCE + CHORD);
        if now < least - near || now > most + near {
            wrong.push(format!(
                "copper of {} on {}: {most:.4} mm² before, {least:.4} mm² of it not named by a \
                 note, and {now:.4} mm² after, where {near:.4} mm² may be lost to rounding",
                place.1, place.0
            ));
        }
    }
    wrong
}

/// Whether an object must be in the new file.
fn sure(copper: Option<usize>, drawn: bool, named: &Named) -> bool {
    copper.is_some_and(|i| {
        let list = if drawn {
            &named.graphics
        } else {
            &named.copper
        };
        !list.contains(&i)
    })
}

fn check(source: &Source, target: Target) -> Vec<String> {
    let scratch = Scratch::new(&format!("counts-{}-{target:?}", source.name));
    // A board that its reader takes and that no file is written for loses everything. No other of
    // these tests says so.
    let shown = match command(&source.path, target, &scratch.0) {
        Ok(shown) => shown,
        Err(why) => return vec![format!("{target:?}: the board is refused: {why}")],
    };
    let mut board = shown.board().to_path_buf();
    let mut texts = Vec::new();
    let mut file = Vec::new();
    if target == Target::Tscircuit {
        let (taken, rest) = take_texts(&std::fs::read(&board).unwrap());
        board = scratch.0.join("without-texts.circuit.json");
        std::fs::write(&board, serde_json::to_vec(&rest).unwrap()).unwrap();
        (texts, file) = (taken, rest);
    }
    let back = every_board::read(&board);
    let wrong = match back {
        Ok(back) => compare(&shown, &back, &texts, &file),
        Err(why) => vec![format!("the new file cannot be read: {why}")],
    };
    wrong
        .into_iter()
        .map(|what| format!("{target:?}: {what}"))
        .collect()
}

fn to_kicad(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Kicad)
}

fn to_circuit_json(source: &Source, _: &ReadOutcome) -> Vec<String> {
    check(source, Target::Tscircuit)
}

mod kicad {
    use super::*;

    every_format!(to_kicad);
}

mod circuit_json {
    use super::*;

    every_format!(to_circuit_json);
}
