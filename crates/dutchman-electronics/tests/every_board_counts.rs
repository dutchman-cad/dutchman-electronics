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
    feature = "easyeda"
))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{
    copper_number, pad_outline, Board, Contour, CopperItem, Graphic, LayerKind, PadShape, Point,
    ReadOutcome, Segment, Side,
};
use dutchman_board_model::{name_nets, sample_path, CurveUse, Document};
use dutchman_electronics::convert::Target;
use every_board::{command, every_format, Scratch, Shown, Source};
use geo::{Area, BooleanOps, Coord, LineString, MultiPolygon, Polygon};
use std::collections::BTreeMap;

#[path = "support/board_pieces.rs"]
mod board_pieces;
#[path = "support/every_board.rs"]
mod every_board;
#[path = "support/note_paths.rs"]
mod note_paths;

use board_pieces::{measures, on_circle, start_of, TOLERANCE};
use note_paths::Named;

/// Millimeters: how far the straight edges we put in the place of a curve stray from it. Half of
/// the tolerance, so that they matter less than what is measured.
const CHORD: f64 = TOLERANCE / 2.0;

/// A copper layer by its face or its place between the faces, and a net.
type Place = (String, String);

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
    let row = &board.layers[layer];
    match (row.side, copper_number(&board.layers, layer)) {
        (Some(Side::Top), _) => "the top".into(),
        (Some(Side::Bottom), _) => "the bottom".into(),
        (None, Some(number)) => format!("copper {number}"),
        (None, None) => format!("the layer {:?}", row.name),
    }
}

/// The rows of single copper layers, from the top down as far as their places are known.
fn copper_rows(board: &Board) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..board.layers.len())
        .filter(|&i| {
            matches!(board.layers[i].kind, LayerKind::Copper | LayerKind::Plane)
                && !board.is_all_copper(i)
        })
        .collect();
    rows.sort_by_key(|&i| copper_number(&board.layers, i));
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
    /// `nets` gives the new name of each net that has one; `named` is what the notes name.
    fn of(board: &Board, nets: &BTreeMap<String, String>, named: &Named) -> Inventory {
        let mut all = Inventory::default();
        let rows = copper_rows(board);
        for (i, item) in board.copper.iter().enumerate() {
            let net = item.net().map(|net| {
                let new = nets.get(net).map_or(net, String::as_str);
                format!("net {new:?}")
            });
            let net = net.unwrap_or("no net".into());
            let known = named.copper.contains(&i);
            all.copper(board, &rows, (i, item), &net, known);
        }
        for (i, item) in board.graphics.iter().enumerate() {
            all.graphic(board, i, item);
        }
        for (i, part) in board.components.iter().enumerate() {
            let what = format!("parts {:?} on the {:?}", part.designator, part.side);
            all.count(what, named.parts.contains(&i));
        }
        for (i, text) in board.texts.iter().enumerate() {
            let what = format!(
                "texts {:?} on {}",
                text.content,
                drawn_on(board, text.layer)
            );
            all.count(what, named.texts.contains(&i));
        }
        all
    }

    fn count(&mut self, what: String, named: bool) {
        let (all, unnamed) = self.counts.entry(what).or_default();
        *all += 1;
        *unnamed += usize::from(!named);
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
        rows: &[usize],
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
                    // The board model: a ring no larger than the drill is no ring.
                    if ring > *drill {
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
                    layer: *layer,
                    top: drawn((*shape, *size_x, *size_y)),
                    bottom: bottom.map(drawn),
                    inner,
                    hole: hole.map(|hole| hole.outline(*at, *rotation_deg)),
                    plated: *plated,
                };
                self.pad(board, rows, (i, pad), net, named);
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
                    layer: *layer,
                    top: shapes.clone(),
                    bottom: bottom.clone(),
                    inner,
                    hole: hole.map(|hole| hole.outline(*at, 0.0)),
                    plated: *plated,
                };
                self.pad(board, rows, (i, pad), net, named);
            }
        }
    }

    fn pad(
        &mut self,
        board: &Board,
        rows: &[usize],
        (i, pad): (usize, Pad<'_>),
        net: &str,
        named: bool,
    ) {
        let through = board.is_all_copper(pad.layer);
        let own = [pad.layer];
        let on: &[usize] = if through { rows } else { &own };
        for &layer in on {
            let said = pad.inner.iter().find(|(row, _)| *row == layer);
            let bottom = through && board.layers[layer].side == Some(Side::Bottom);
            let shapes = match (said, &pad.bottom) {
                (Some((_, shapes)), _) => shapes,
                (None, Some(shapes)) if bottom => shapes,
                _ => &pad.top,
            };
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
            let on = if through {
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
                let place = (face(board, layer), "no net".to_string());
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
                    let place = (face(board, layer), "no net".to_string());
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

    /// The area at one place, with its edge. `keep` says which objects are there.
    fn area(&self, place: &Place, keep: &dyn Fn(Option<usize>, bool) -> bool) -> (f64, f64) {
        let shapes = self.shapes.get(place);
        let shapes = shapes.into_iter().flatten();
        let own: Vec<&Polygon> = shapes
            .filter(|shape| keep(shape.copper, shape.drawn))
            .map(|shape| &shape.polygon)
            .collect();
        let holes = self.holes.get(&place.0).into_iter().flatten();
        let holes: Vec<&Polygon> = holes.map(|(_, hole)| hole).collect();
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

struct Pad<'a> {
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

fn compare(shown: &Shown, back: &ReadOutcome) -> Vec<String> {
    let source = &shown.source.board;
    let named = Named::by(&shown.notes, source);
    let mut before = Inventory::of(source, &new_names(&shown.document), &named);
    before.add_made(source, &shown.document);
    let after = Inventory::of(&back.board, &BTreeMap::new(), &Named::default());

    let mut wrong = Vec::new();
    let mut kinds: Vec<&String> = before.counts.keys().chain(after.counts.keys()).collect();
    kinds.sort();
    kinds.dedup();
    for kind in kinds {
        let (most, least) = before.counts.get(kind).copied().unwrap_or_default();
        let (now, _) = after.counts.get(kind).copied().unwrap_or_default();
        if now < least || now > most {
            wrong.push(format!(
                "{kind}: {most} before, {} of them named by a note, and {now} after",
                most - least
            ));
        }
    }
    let mut places: Vec<&Place> = before.shapes.keys().chain(after.shapes.keys()).collect();
    places.sort();
    places.dedup();
    for place in places {
        let (now, edge) = after.area(place, &|_, _| true);
        let (most, most_edge) = before.area(place, &|_, _| true);
        let all_sure = before
            .shapes
            .get(place)
            .into_iter()
            .flatten()
            .all(|shape| sure(shape.copper, shape.drawn, &named));
        let least = if all_sure {
            most
        } else {
            before
                .area(place, &|copper, drawn| sure(copper, drawn, &named))
                .0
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
    // A board that is refused has no copper to compare. The other tests look at refusals.
    let Ok(shown) = command(&source.path, target, &scratch.0) else {
        return Vec::new();
    };
    let back = every_board::read(shown.written.last().unwrap());
    let wrong = match back {
        Ok(back) => compare(&shown, &back),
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
