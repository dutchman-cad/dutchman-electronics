//! A board as a list of pieces that two boards can be compared by, whatever order they hold them
//! in and whatever way their contours run.
//!
//! A piece has a label, which must be equal, and numbers, which must be equal within
//! [`TOLERANCE`]. A filled shape is compared by its bounds, its area, and its first moments, all
//! exact for lines and arcs. So it does not matter where a contour starts, or whether a hole is
//! a contour of its own or joined to the outside by a cut of no width.
#![allow(dead_code)]

use board_model::{
    copper_number, Board, Contour, CopperItem, Graphic, Layer, LayerKind, Point, ReadOutcome,
    Segment, Side, TextFont,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Millimeters: the tolerance that `AGENTS.md` sets for the tests of this repository.
pub const TOLERANCE: f64 = 0.001;

/// Directions are compared at the end of an arm this long, in millimeters. With [`TOLERANCE`] it
/// lets a direction differ by about 0.006 degrees.
const ARM: f64 = 10.0;

/// One number and how far it may be off.
type Size = (f64, f64);

#[derive(Clone, Debug)]
pub struct Piece {
    pub label: String,
    pub sizes: Vec<Size>,
}

impl Piece {
    pub fn fits(&self, other: &Piece) -> bool {
        self.sizes.len() == other.sizes.len()
            && self
                .sizes
                .iter()
                .zip(&other.sizes)
                .all(|((a, near_a), (b, near_b))| {
                    // A number that is not finite is equal only to itself.
                    a.to_bits() == b.to_bits() || (a - b).abs() <= near_a.max(*near_b)
                })
    }

    fn distance(&self, other: &Piece) -> f64 {
        let pairs = self.sizes.iter().zip(&other.sizes);
        pairs.map(|((a, _), (b, _))| (a - b).abs()).sum()
    }

    fn shown(&self) -> String {
        let sizes: Vec<String> = self
            .sizes
            .iter()
            .map(|(size, _)| format!("{size:.4}"))
            .collect();
        format!("{} [{}]", self.label, sizes.join(", "))
    }
}

/// A length or a coordinate.
fn length(value: f64) -> Size {
    (value, TOLERANCE)
}

fn place(at: Point) -> [Size; 2] {
    [length(at.x), length(at.y)]
}

fn direction(degrees: f64) -> [Size; 2] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [length(ARM * cos), length(ARM * sin)]
}

pub fn on_circle(center: Point, radius: f64, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

pub fn start_of(segment: &Segment) -> Point {
    match *segment {
        Segment::Line { from, .. } => from,
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => on_circle(center, radius, start_deg),
    }
}

pub fn end_of(segment: &Segment) -> Point {
    match *segment {
        Segment::Line { to, .. } => to,
        Segment::Arc {
            center,
            radius,
            end_deg,
            ..
        } => on_circle(center, radius, end_deg),
    }
}

/// What a filled shape is compared by.
#[derive(Clone, Copy, Debug)]
pub struct Measures {
    pub low: Point,
    pub high: Point,
    pub area: f64,
    /// The integrals of x and of y over the area, from the middle of the bounds.
    pub moments: [f64; 2],
    pub edge: f64,
}

/// The bounds of closed contours, with the outermost points of their arcs.
pub fn bounds(contours: &[&Contour]) -> Option<(Point, Point)> {
    let mut points = Vec::new();
    for segment in contours.iter().flat_map(|c| &c.segments) {
        points.extend([start_of(segment), end_of(segment)]);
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
        for quarter in [0.0, 90.0, 180.0, 270.0] {
            let ahead: f64 = if sweep < 0.0 {
                start_deg - quarter
            } else {
                quarter - start_deg
            };
            if ahead.rem_euclid(360.0) <= sweep.abs() {
                points.push(on_circle(center, radius, quarter));
            }
        }
    }
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(low, high), p| {
        (
            Point {
                x: low.x.min(p.x),
                y: low.y.min(p.y),
            },
            Point {
                x: high.x.max(p.x),
                y: high.y.max(p.y),
            },
        )
    }))
}

/// The area inside a closed contour, its first moments about `middle`, and its length. The area
/// is negative when the contour runs clockwise. These are line integrals around the edge
/// (Green's theorem): the area is that of (x dy - y dx) / 2, and the moments are those of
/// x² dy / 2 and -y² dx / 2.
fn integrals(contour: &Contour, middle: Point) -> (f64, [f64; 2], f64) {
    let (mut area, mut mx, mut my, mut edge) = (0.0, 0.0, 0.0, 0.0);
    let mut line = |from: Point, to: Point| {
        let (x0, y0) = (from.x - middle.x, from.y - middle.y);
        let (x1, y1) = (to.x - middle.x, to.y - middle.y);
        area += (x0 * y1 - x1 * y0) / 2.0;
        mx += (x0 * x0 + x0 * x1 + x1 * x1) / 6.0 * (y1 - y0);
        my -= (y0 * y0 + y0 * y1 + y1 * y1) / 6.0 * (x1 - x0);
        edge += (x1 - x0).hypot(y1 - y0);
    };
    let mut arcs = Vec::new();
    for (i, segment) in contour.segments.iter().enumerate() {
        match segment {
            Segment::Line { from, to } => line(*from, *to),
            Segment::Arc { .. } => arcs.push(segment),
        }
        // A gap between two pieces, if there is one, closes with a straight line.
        let next = &contour.segments[(i + 1) % contour.segments.len()];
        line(end_of(segment), start_of(next));
    }
    for arc in arcs {
        let Segment::Arc {
            center,
            radius: r,
            start_deg,
            ..
        } = *arc
        else {
            continue;
        };
        let (cx, cy) = (center.x - middle.x, center.y - middle.y);
        let turn = arc.sweep_deg().unwrap_or_default().to_radians();
        let (a, b) = (start_deg.to_radians(), start_deg.to_radians() + turn);
        // The integrals of cos, sin, cos², sin², cos³, and sin³ from a to b.
        let cos1 = b.sin() - a.sin();
        let sin1 = a.cos() - b.cos();
        let double = ((2.0 * b).sin() - (2.0 * a).sin()) / 4.0;
        let cos2 = turn / 2.0 + double;
        let sin2 = turn / 2.0 - double;
        let cos3 = cos1 - (b.sin().powi(3) - a.sin().powi(3)) / 3.0;
        let sin3 = sin1 - (a.cos().powi(3) - b.cos().powi(3)) / 3.0;
        area += (r * r * turn + r * cx * cos1 + r * cy * sin1) / 2.0;
        mx += r / 2.0 * (cx * cx * cos1 + 2.0 * cx * r * cos2 + r * r * cos3);
        my += r / 2.0 * (cy * cy * sin1 + 2.0 * cy * r * sin2 + r * r * sin3);
        edge += r * turn.abs();
    }
    (area, [mx, my], edge)
}

/// The measures of the outside contours without the holes. `None` when there is no contour.
pub fn measures(outside: &[&Contour], holes: &[&Contour]) -> Option<Measures> {
    let (low, high) = bounds(outside)?;
    let middle = Point {
        x: (low.x + high.x) / 2.0,
        y: (low.y + high.y) / 2.0,
    };
    let mut all = Measures {
        low,
        high,
        area: 0.0,
        moments: [0.0; 2],
        edge: 0.0,
    };
    let shapes = outside.iter().map(|c| (c, 1.0));
    for (contour, sign) in shapes.chain(holes.iter().map(|c| (c, -1.0))) {
        let (area, moments, edge) = integrals(contour, middle);
        let sign = if area < 0.0 { -sign } else { sign };
        all.area += sign * area;
        all.moments[0] += sign * moments[0];
        all.moments[1] += sign * moments[1];
        all.edge += edge;
    }
    Some(all)
}

/// The numbers of a filled shape. When every point of the edge may be off by [`TOLERANCE`], the
/// area may be off by that times the length of the edge, and a moment by that times half of the
/// size of the shape. The middle that moments start from may be off by the same.
fn filled(outside: &[&Contour], holes: &[&Contour]) -> Vec<Size> {
    let Some(m) = measures(outside, holes) else {
        return Vec::new();
    };
    let near_area = m.edge * TOLERANCE;
    let reach = (m.high.x - m.low.x).hypot(m.high.y - m.low.y) / 2.0;
    let near_moment = near_area * reach + (m.area.abs() + near_area) * TOLERANCE;
    let mut sizes = Vec::from(place(m.low));
    sizes.extend(place(m.high));
    sizes.push((m.area, near_area));
    sizes.extend(m.moments.map(|moment| (moment, near_moment)));
    sizes
}

fn refs(contours: &[Contour]) -> Vec<&Contour> {
    contours.iter().collect()
}

/// A straight stroke, the same from either end.
fn stroke(from: Point, to: Point, width: f64) -> Vec<Size> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let long = dx.hypot(dy);
    // Which way it leans, as a length: |dx| and |dy| alone do not tell / from \.
    let lean = if long > 0.0 { dx * dy / long } else { 0.0 };
    // Both ends may be off, so a difference of them may be off by twice as much.
    let twice = 2.0 * TOLERANCE;
    vec![
        length((from.x + to.x) / 2.0),
        length((from.y + to.y) / 2.0),
        (dx.abs(), twice),
        (dy.abs(), twice),
        // Its change with dx and with dy is at most 1.
        (lean, 2.0 * twice),
        length(width),
    ]
}

/// A stroked arc that runs counter-clockwise from `start` to `end`.
fn bow(center: Point, radius: f64, start: f64, end: f64, width: f64) -> Vec<Size> {
    let mut sizes = Vec::from(place(center));
    let sweep = (end - start).rem_euclid(360.0);
    sizes.extend([length(radius), length(width)]);
    // A whole circle is the same wherever it starts. Turning it may round its angles, so ends as
    // near as this are one, as in `Segment::sweep_deg`.
    if sweep.min(360.0 - sweep) >= 1e-9 {
        sizes.extend(place(on_circle(center, radius, start)));
        sizes.extend(place(on_circle(center, radius, end)));
    }
    sizes
}

/// An open path of lines and arcs, the same from either end.
fn path(contour: &Contour, width: f64) -> Vec<Size> {
    let mut sizes = vec![length(width)];
    let Some((low, high)) = bounds(&[contour]) else {
        return sizes;
    };
    sizes.extend(place(low));
    sizes.extend(place(high));
    let long: f64 = contour
        .segments
        .iter()
        .map(|segment| match segment {
            Segment::Line { from, to } => (to.x - from.x).hypot(to.y - from.y),
            Segment::Arc { radius, .. } => {
                radius * segment.sweep_deg().unwrap_or_default().to_radians().abs()
            }
        })
        .sum();
    let ends = 2.0 * TOLERANCE * contour.segments.len() as f64;
    sizes.push((long, ends));
    if let (Some(first), Some(last)) = (contour.segments.first(), contour.segments.last()) {
        let (a, b) = (start_of(first), end_of(last));
        sizes.extend([
            length((a.x + b.x) / 2.0),
            length((a.y + b.y) / 2.0),
            ((b.x - a.x).abs(), 2.0 * TOLERANCE),
            ((b.y - a.y).abs(), 2.0 * TOLERANCE),
        ]);
    }
    sizes
}

/// A layer by what it is, not by its place in the table or its name: files name one layer
/// differently, and a turned board shows its layers in another order. Only a layer without a
/// side and without a place in the stack is known by its name.
pub fn layer_label(board: &Board, index: usize) -> String {
    let Some(layer) = board.layers.get(index) else {
        return format!("no layer {index}");
    };
    // The board model asks only for a missing side and place, and a drawn layer may miss both.
    let copper = matches!(layer.kind, LayerKind::Copper | LayerKind::Plane);
    if copper && board.is_all_copper(index) {
        return "all copper".into();
    }
    if let Some(number) = copper_number(&board.layers, index) {
        return format!("copper {number}");
    }
    let mut label = format!("{:?}", layer.kind);
    match layer.side {
        Some(side) => {
            let _ = write!(label, " {side:?} {}", side_name(layer).unwrap_or_default());
        }
        None => {
            let _ = write!(label, " {:?}", layer.name);
        }
    }
    if let Some(purpose) = &layer.purpose {
        let _ = write!(label, " {purpose:?}");
    }
    label
}

/// What follows the side in the name of a layer that starts with one: the names of the KiCad
/// boards in this repository start with `F.` and `B.`.
pub fn side_name(layer: &Layer) -> Option<&str> {
    let name = layer.name.as_str();
    name.strip_prefix("F.").or_else(|| name.strip_prefix("B."))
}

fn net_label(net: Option<&String>) -> String {
    net.map_or("no net".into(), |net| format!("net {net:?}"))
}

fn optional(value: Option<f64>) -> Size {
    // Not a number stands for "not said"; it is equal to itself bit by bit.
    value.map_or((f64::NAN, 0.0), length)
}

/// One item of copper; a pad is a piece on each layer, and its hole is one more.
pub fn copper(board: &Board, inner_layers: &[usize], item: &CopperItem) -> Vec<Piece> {
    let net = net_label(match item {
        CopperItem::Track { net, .. }
        | CopperItem::TrackArc { net, .. }
        | CopperItem::Via { net, .. }
        | CopperItem::Pad { net, .. }
        | CopperItem::PolygonPad { net, .. }
        | CopperItem::Region { net, .. } => net.as_ref(),
    });
    let on = |layer: usize| layer_label(board, layer);
    let one = |label: String, sizes: Vec<Size>| vec![Piece { label, sizes }];
    match item {
        CopperItem::Track {
            layer,
            from,
            to,
            width,
            ..
        } => one(
            format!("track on {}, {net}", on(*layer)),
            stroke(*from, *to, *width),
        ),
        CopperItem::TrackArc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => one(
            format!("curved track on {}, {net}", on(*layer)),
            bow(*center, *radius, *start_deg, *end_deg, *width),
        ),
        CopperItem::Via {
            protection,
            at,
            diameter,
            drill,
            tented,
            mask_expansion,
            layers,
            ..
        } => {
            let mut span: Vec<String> = layers
                .iter()
                .flat_map(|(first, last)| [on(*first), on(*last)])
                .collect();
            span.sort();
            let mut sizes = Vec::from(place(*at));
            sizes.extend([length(*diameter), length(*drill)]);
            sizes.extend(mask_expansion.map(optional));
            one(
                format!("via {span:?}, tented {tented:?}, {protection:?}, {net}"),
                sizes,
            )
        }
        CopperItem::Region {
            layer,
            contour,
            holes,
            ..
        } => one(
            format!("copper area on {}, {net}", on(*layer)),
            filled(&[contour], &refs(holes)),
        ),
        CopperItem::Pad {
            number,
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
            owner,
            tented,
            mask_expansion,
            ..
        } => {
            let drawn = |(shape, x, y)| board_model::pad_outline(shape, x, y, *at, *rotation_deg);
            let pad = Pad {
                said: format!("{number:?} of {owner:?}, tented {tented:?}, {net}"),
                layer: *layer,
                top: vec![drawn((*shape, *size_x, *size_y))],
                bottom: bottom.map(|bottom| vec![drawn(bottom)]),
                inner,
                hole: hole.map(|hole| (hole.outline(*at, *rotation_deg), *plated)),
                mask: *mask_expansion,
            };
            pad.pieces(board, inner_layers)
        }
        CopperItem::PolygonPad {
            number,
            inner,
            layer,
            at,
            shapes,
            bottom,
            hole,
            plated,
            owner,
            tented,
            mask_expansion,
            ..
        } => {
            let pad = Pad {
                said: format!("{number:?} of {owner:?}, tented {tented:?}, {net}"),
                layer: *layer,
                top: shapes.clone(),
                bottom: bottom.clone(),
                inner,
                hole: hole.map(|hole| (hole.outline(*at, 0.0), *plated)),
                mask: *mask_expansion,
            };
            pad.pieces(board, inner_layers)
        }
    }
}

/// A pad of either kind, as what it is on each layer.
struct Pad<'a> {
    said: String,
    layer: usize,
    top: Vec<Contour>,
    bottom: Option<Vec<Contour>>,
    inner: &'a [(usize, Vec<Contour>)],
    hole: Option<(Contour, bool)>,
    mask: [Option<f64>; 2],
}

impl Pad<'_> {
    fn pieces(&self, board: &Board, inner_layers: &[usize]) -> Vec<Piece> {
        let mut found = Vec::new();
        let mut face = |layer: String, shapes: &[Contour], mask: &[Option<f64>]| {
            let mut sizes = filled(&refs(shapes), &[]);
            sizes.extend(mask.iter().copied().map(optional));
            found.push(Piece {
                label: format!("pad on {layer}, {}", self.said),
                sizes,
            });
        };
        if board.is_all_copper(self.layer) {
            face("the top".into(), &self.top, &self.mask[..1]);
            let bottom = self.bottom.as_ref().unwrap_or(&self.top);
            face("the bottom".into(), bottom, &self.mask[1..]);
            // The board model: an inner layer that a pad says nothing of has the top's shape.
            for &layer in inner_layers {
                let said = self.inner.iter().any(|(own, _)| *own == layer);
                if !said && !has_no_ring(board, layer, self.hole.is_some()) {
                    face(layer_label(board, layer), &self.top, &[]);
                }
            }
        } else {
            let layer = layer_label(board, self.layer);
            face(layer, &self.top, &self.mask);
        }
        for (layer, shapes) in self.inner {
            face(layer_label(board, *layer), shapes, &[]);
        }
        if let Some((hole, plated)) = &self.hole {
            let plated = if *plated { "plated" } else { "bare" };
            found.push(Piece {
                label: format!("{plated} hole of pad {}", self.said),
                sizes: filled(&[hole], &[]),
            });
        }
        found
    }
}

pub fn graphic(board: &Board, item: &Graphic) -> Piece {
    let on = |layer: usize, owner: &Option<String>| {
        format!("on {}, of {owner:?}", layer_label(board, layer))
    };
    match item {
        Graphic::Path {
            layer,
            contour,
            width,
            owner,
        } => Piece {
            label: format!("drawn path {}", on(*layer, owner)),
            sizes: path(contour, *width),
        },
        Graphic::Area {
            layer,
            contour,
            holes,
            owner,
        } => Piece {
            label: format!("drawn area {}", on(*layer, owner)),
            sizes: filled(&[contour], &refs(holes)),
        },
        Graphic::Line {
            layer,
            from,
            to,
            width,
            owner,
        } => Piece {
            label: format!("drawn line {}", on(*layer, owner)),
            sizes: stroke(*from, *to, *width),
        },
        Graphic::Arc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            owner,
        } => Piece {
            label: format!("drawn arc {}", on(*layer, owner)),
            sizes: bow(*center, *radius, *start_deg, *end_deg, *width),
        },
    }
}

/// Everything on a board that this comparison knows, each as a piece. Not among them: colors,
/// the frame of a knockout text, the paste settings of single pads, and marks.
pub fn pieces(read: &ReadOutcome) -> Vec<Piece> {
    let board = &read.board;
    let mut all = Vec::new();
    let mut add = |label: String, sizes: Vec<Size>| all.push(Piece { label, sizes });
    add("outline".into(), filled(&[&board.outline.outer], &[]));
    for cutout in &board.outline.cutouts {
        add("cutout".into(), filled(&[cutout], &[]));
    }
    add("thickness".into(), vec![optional(board.thickness)]);
    let inner_layers = inner_layers(board);
    for item in &board.copper {
        for piece in copper(board, &inner_layers, item) {
            add(piece.label, piece.sizes);
        }
    }
    for item in &board.graphics {
        let piece = graphic(board, item);
        add(piece.label, piece.sizes);
    }
    for text in &board.texts {
        let part = text.component.and_then(|part| board.components.get(part));
        let part = part.map(|part| &part.designator);
        let mut sizes = Vec::from(place(text.at));
        sizes.extend(direction(text.rotation_deg));
        sizes.extend([length(text.height), optional(text.width)]);
        let font = match &text.font {
            TextFont::Stroke { width, font } => {
                sizes.push(length(*width));
                format!("{font:?}")
            }
            named => format!("{named:?}"),
        };
        add(
            format!(
                "text {:?} on {}, of {part:?}, mirrored {}, knockout {}, {:?}, {font}",
                text.content,
                layer_label(board, text.layer),
                text.mirrored,
                text.knockout,
                text.anchor,
            ),
            sizes,
        );
    }
    for part in &board.components {
        let models: Vec<&str> = part.models.iter().map(|m| m.name.as_str()).collect();
        let mut sizes = Vec::from(place(part.at));
        sizes.extend(direction(part.rotation_deg));
        add(
            format!(
                "part {:?} on {:?}, footprint {:?}, value {:?}, fitted {}, fields {:?}, models {models:?}",
                part.designator,
                part.side,
                part.footprint,
                part.comment,
                part.fitted,
                part.properties,
            ),
            sizes,
        );
    }
    for opening in &board.mask_openings {
        add(
            format!("mask opening on {:?}", opening.side),
            filled(&[&opening.contour], &refs(&opening.holes)),
        );
    }
    for keepout in &board.keepouts {
        let on = labels(board, keepout.layers.iter());
        add(
            format!(
                "keepout on {on:?}: tracks {:?}, vias {:?}, pads {:?}, pours {:?}, parts {:?}",
                keepout.tracks, keepout.vias, keepout.pads, keepout.pours, keepout.parts
            ),
            filled(&[&keepout.contour], &refs(&keepout.holes)),
        );
    }
    for pour in &board.pours {
        let on = labels(board, pour.layers.iter());
        let mut sizes = filled(&[&pour.outline], &[]);
        sizes.extend([optional(pour.clearance), optional(pour.min_width)]);
        add(
            format!(
                "pour on {on:?}, {}, {:?}, {:?}, {} saved piece(s)",
                net_label(pour.net.as_ref()),
                pour.thermal,
                pour.islands,
                pour.copper.len()
            ),
            sizes,
        );
    }
    for size in &board.dimensions {
        add(
            format!(
                "dimension {:?} on {}",
                size.kind,
                layer_label(board, size.layer)
            ),
            stroke(size.from, size.to, size.line_width),
        );
    }
    for class in &board.net_classes {
        add(
            format!("net class {:?}: {:?}", class.name, class.nets),
            vec![],
        );
    }
    for pair in &board.differential_pairs {
        add(format!("{pair:?}"), vec![]);
    }
    for variant in &board.variants {
        add(format!("variant {:?}", variant.name), vec![]);
    }
    all
}

fn labels<'a>(board: &Board, layers: impl Iterator<Item = &'a usize>) -> Vec<String> {
    let mut labels: Vec<String> = layers.map(|layer| layer_label(board, *layer)).collect();
    labels.sort();
    labels
}

/// The copper layers between the two faces, by their rows in the layer table.
pub fn inner_layers(board: &Board) -> Vec<usize> {
    (0..board.layers.len())
        .filter(|&i| copper_number(&board.layers, i).is_some() && board.layers[i].side.is_none())
        .collect()
}

/// Whether a pad has no copper of its own on a layer that it says nothing of: the board model says
/// that a pad with a hole has none on an internal plane.
pub fn has_no_ring(board: &Board, layer: usize, drilled: bool) -> bool {
    let layer = board.layers.get(layer);
    drilled && layer.is_some_and(|layer| layer.kind == LayerKind::Plane)
}

/// How many copper layers a board has, by their places in the stack.
pub fn copper_layers(board: &Board) -> usize {
    let copper = |layer: &&Layer| matches!(layer.kind, LayerKind::Copper | LayerKind::Plane);
    board
        .layers
        .iter()
        .filter(copper)
        .filter(|layer| layer.position.is_some())
        .count()
}

/// What one list of pieces has and the other has not. Each piece takes the closest free one with
/// its label that fits.
pub fn differences(expected: &[Piece], found: &[Piece]) -> Vec<String> {
    let mut groups: BTreeMap<&str, (Vec<&Piece>, Vec<&Piece>)> = BTreeMap::new();
    for piece in expected {
        groups.entry(&piece.label).or_default().0.push(piece);
    }
    for piece in found {
        groups.entry(&piece.label).or_default().1.push(piece);
    }
    let mut wrong = Vec::new();
    for (expected, mut found) in groups.into_values() {
        let key = |piece: &Piece| piece.sizes.first().map_or(0.0, |(size, _)| *size);
        found.sort_by(|a, b| key(a).total_cmp(&key(b)));
        let mut free = vec![true; found.len()];
        for piece in expected {
            // Only pieces whose first number is near can fit; the list is in its order.
            let near = piece.sizes.first().map_or(0.0, |(_, near)| *near);
            let from = found.partition_point(|other| key(other) < key(piece) - near);
            let best = (from..found.len())
                .take_while(|&i| {
                    let end = key(piece) + near;
                    key(found[i]).partial_cmp(&end) != Some(std::cmp::Ordering::Greater)
                })
                .filter(|&i| free[i] && piece.fits(found[i]))
                .min_by(|&a, &b| {
                    let far = |i: usize| piece.distance(found[i]);
                    far(a).total_cmp(&far(b))
                });
            match best {
                Some(i) => free[i] = false,
                None => wrong.push(format!("missing: {}", piece.shown())),
            }
        }
        let extra = found.iter().zip(free).filter(|(_, free)| *free);
        wrong.extend(extra.map(|(piece, _)| format!("not expected: {}", piece.shown())));
    }
    wrong
}

/// The other side.
pub fn other(side: Side) -> Side {
    match side {
        Side::Top => Side::Bottom,
        Side::Bottom => Side::Top,
    }
}
