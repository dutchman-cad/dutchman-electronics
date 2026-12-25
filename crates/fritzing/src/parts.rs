//! The parts that a sketch carries: a part file (`part.<name>.fzp`) with the pins, and the
//! drawing of the board view (`svg.pcb.<name>.svg`) with their copper.
//!
//! Every fact here is in docs/fritzing/plan.md, "Parts" and "Pads", with the sketch that shows it.

use std::collections::{BTreeMap, BTreeSet};

use board_model::Point;

use crate::geom::{self, Budget};
use crate::svg::{Geometry, Label, Picture, Shape};
use crate::xml::{Node, Tree};

/// The most elements in one part file.
const MAX_ELEMENTS: usize = 200_000;
/// The groups with the copper of the top and of the bottom, in this order.
pub(crate) const COPPER: [&str; 2] = ["copper1", "copper0"];
/// The groups with the silkscreen of the top and of the bottom, in this order.
const SILKSCREEN: [&str; 2] = ["silkscreen", "silkscreen0"];
/// How far two sizes that mean the same may be apart, as a part of the size.
const SAME_WITHIN: f64 = 0.01;

/// A piece of a pad, in the axes of the part's drawing: units of the board view, with Y down.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Piece {
    Round {
        center: Point,
        diameter: f64,
    },
    /// A rectangle, by the way from its center to the middles of two sides. `ratio` is the
    /// radius of its corners over the shorter side.
    Rect {
        center: Point,
        right: Point,
        up: Point,
        ratio: f64,
    },
    Area(Vec<Point>),
}

impl Piece {
    fn center(&self) -> Point {
        match self {
            Self::Round { center, .. } | Self::Rect { center, .. } => *center,
            Self::Area(points) => middle(points),
        }
    }
}

/// The middle of the box around some points.
fn middle(points: &[Point]) -> Point {
    let (mut low, mut high) = (points.first().copied(), points.first().copied());
    for p in points {
        low = low.map(|l| Point {
            x: l.x.min(p.x),
            y: l.y.min(p.y),
        });
        high = high.map(|h| Point {
            x: h.x.max(p.x),
            y: h.y.max(p.y),
        });
    }
    let (low, high) = (low.unwrap_or_default(), high.unwrap_or_default());
    Point {
        x: (low.x + high.x) / 2.0,
        y: (low.y + high.y) / 2.0,
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The copper of one pin.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Pad {
    /// The hole's center and diameter.
    pub hole: Option<(Point, f64)>,
    /// The pieces on the top and on the bottom, in this order. No pieces: no copper there.
    pub faces: [Vec<Piece>; 2],
}

impl Pad {
    /// The point that the pad is placed by: the hole's center, or the middle of the copper.
    pub fn at(&self) -> Point {
        if let Some((center, _)) = self.hole {
            return center;
        }
        let centers: Vec<Point> = self.faces.iter().flatten().map(Piece::center).collect();
        middle(&centers)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Pin {
    pub id: String,
    pub name: String,
    /// The pad, or why there is none.
    pub pad: Result<Pad, &'static str>,
    /// The part file and the drawing disagree on the sides that the pin is on.
    pub sides_differ: bool,
}

/// What a part's drawing has on one silkscreen.
#[derive(Clone, Debug, Default)]
pub(crate) struct Silkscreen {
    pub shapes: Vec<Shape>,
    pub labels: Vec<Label>,
}

impl Silkscreen {
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && self.labels.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Part {
    /// The width of the drawing, which a part on the bottom is mirrored in.
    pub width: Option<f64>,
    pub pins: Vec<Pin>,
    /// Pins that are joined inside the part, by id.
    pub buses: Vec<Vec<String>>,
    /// Copper in the drawing that belongs to no pin.
    pub loose_copper: usize,
    /// A pad has an edge with curves that are now short straight pieces.
    pub curved: bool,
    /// The silkscreen of the top and of the bottom, in this order.
    pub silkscreen: [Silkscreen; 2],
    /// Silkscreen in the drawing on a layer that the part file does not name.
    pub loose_silkscreen: usize,
    /// Shapes and texts of the drawing that are on no layer we know.
    pub elsewhere: usize,
    /// Why the drawing can't be read, when it can't.
    pub trouble: Option<&'static str>,
}

/// What a part file says, before its drawing is read.
#[derive(Debug, Default)]
pub(crate) struct PartFile {
    pub module: String,
    /// The drawing's name in the archive.
    pub drawing: Option<String>,
    /// Whether the part is on the silkscreen of the top and of the bottom.
    silkscreen: [bool; 2],
    pins: Vec<PinFile>,
    buses: Vec<Vec<String>>,
}

#[derive(Debug, Default)]
struct PinFile {
    id: String,
    name: String,
    /// The ids of the pin's shapes on the top and on the bottom.
    shapes: [Option<String>; 2],
}

/// Whether an id names a layer. Drawing programs add endings: `copper0_1_`, `copper0-4`.
pub(crate) fn is_layer(id: &str, layer: &str) -> bool {
    id.strip_prefix(layer)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '-']))
}

impl PartFile {
    /// Reads a part file. `None` when it is not one.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let tree = Tree::parse(bytes, MAX_ELEMENTS).ok()?;
        let root = tree.root().filter(|root| root.name == "module")?;
        let module = root.attribute("moduleId")?.to_owned();
        let layers = tree.find(root, &["views", "pcbView", "layers"]);
        let silkscreen = SILKSCREEN.map(|name| {
            layers.is_some_and(|layers| {
                tree.all(layers, "layer")
                    .any(|layer| layer.attribute("layerId") == Some(name))
            })
        });
        let drawing = layers
            .and_then(|layers| layers.attribute("image"))
            .map(|image| format!("svg.{}", image.replacen('/', ".", 1)));
        let pins = tree
            .find(root, &["connectors"])
            .map(|all| {
                tree.all(all, "connector")
                    .filter_map(|connector| pin(&tree, connector))
                    .collect()
            })
            .unwrap_or_default();
        let buses = tree
            .find(root, &["buses"])
            .map(|all| {
                tree.all(all, "bus")
                    .map(|bus| {
                        tree.all(bus, "nodeMember")
                            .filter_map(|member| member.attribute("connectorId"))
                            .map(str::to_owned)
                            .collect()
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            module,
            drawing,
            silkscreen,
            pins,
            buses,
        })
    }

    /// The part with the pads that its drawing shows.
    pub fn with_drawing(self, drawing: Result<Picture, &'static str>, budget: &mut Budget) -> Part {
        let (picture, trouble) = match drawing {
            Ok(picture) => (Some(picture), None),
            Err(why) => (None, Some(why)),
        };
        let shapes = picture.as_ref().map_or(&[][..], |p| p.shapes.as_slice());
        // The shapes that each wanted id stands for, found in one pass over the drawing.
        let wanted: BTreeSet<&str> = self
            .pins
            .iter()
            .flat_map(|pin| pin.shapes.iter().flatten())
            .map(String::as_str)
            .collect();
        let mut found: BTreeMap<&str, Vec<(&Shape, [bool; 2])>> = BTreeMap::new();
        let mut loose_copper = 0_usize;
        let mut silkscreen = [Silkscreen::default(), Silkscreen::default()];
        let mut loose_silkscreen = 0_usize;
        let mut elsewhere = 0_usize;
        for shape in shapes {
            let sides = COPPER.map(|layer| shape.ids().any(|id| is_layer(id, layer)));
            let mut is_pin = false;
            for id in shape.ids().filter_map(|id| wanted.get(id).copied()) {
                found.entry(id).or_default().push((shape, sides));
                is_pin = true;
            }
            if !is_pin && !shape.is_drawn() {
                continue;
            }
            if !is_pin && sides.contains(&true) {
                loose_copper = loose_copper.saturating_add(1);
            }
            if is_pin || sides.contains(&true) {
                continue;
            }
            match self.silkscreen_side(shape.ids()) {
                Some(Some(side)) => {
                    if let Some(silk) = silkscreen.get_mut(side) {
                        silk.shapes.push(shape.clone());
                    }
                }
                Some(None) => loose_silkscreen = loose_silkscreen.saturating_add(1),
                None => elsewhere = elsewhere.saturating_add(1),
            }
        }
        for label in picture.iter().flat_map(|p| &p.labels) {
            match self.silkscreen_side(label.ids()) {
                Some(Some(side)) => {
                    if let Some(silk) = silkscreen.get_mut(side) {
                        silk.labels.push(label.clone());
                    }
                }
                Some(None) => loose_silkscreen = loose_silkscreen.saturating_add(1),
                None if label
                    .ids()
                    .any(|id| COPPER.iter().any(|name| is_layer(id, name))) =>
                {
                    loose_copper = loose_copper.saturating_add(1);
                }
                None => elsewhere = elsewhere.saturating_add(1),
            }
        }
        let mut curved = false;
        let pins = self
            .pins
            .iter()
            .map(|pin| {
                let named = pin.shapes.each_ref().map(|id| {
                    id.as_deref()
                        .and_then(|id| found.get(id))
                        .map_or(&[][..], Vec::as_slice)
                });
                // Many pins may name one large group.
                let work = named.iter().fold(1_usize, |n, s| n.saturating_add(s.len()));
                let trouble = if budget.take(work) {
                    trouble
                } else {
                    Some("the sketch holds too much detail")
                };
                let named = if trouble.is_some() {
                    [&[][..]; 2]
                } else {
                    named
                };
                let mut sides_differ = false;
                let faces = [0, 1].map(|side: usize| {
                    let all = named.get(side).copied().unwrap_or_default();
                    let on: Vec<&Shape> = all
                        .iter()
                        .filter(|(_, sides)| sides.get(side) == Some(&true))
                        .map(|(shape, _)| *shape)
                        .collect();
                    let is_named = pin.shapes.get(side).is_some_and(Option::is_some);
                    let is_drawn = all.iter().any(|(_, sides)| sides.get(side) == Some(&true))
                        || named.iter().any(|other| {
                            other
                                .iter()
                                .any(|(_, sides)| sides.get(side) == Some(&true))
                        });
                    sides_differ = sides_differ || is_named != is_drawn;
                    on
                });
                let pad = match trouble {
                    Some(why) => Err(why),
                    None => pad(&faces, budget),
                };
                let has_area = pad.as_ref().is_ok_and(|pad| {
                    let mut pieces = pad.faces.iter().flatten();
                    pieces.any(|piece| matches!(piece, Piece::Area(_)))
                });
                let is_curved = faces.iter().flatten().any(|shape| shape.is_curved());
                curved = curved || (has_area && is_curved);
                Pin {
                    id: pin.id.clone(),
                    name: pin.name.clone(),
                    pad,
                    sides_differ: sides_differ && trouble.is_none(),
                }
            })
            .collect();
        Part {
            width: picture.as_ref().map(|p| p.width),
            pins,
            buses: self.buses,
            loose_copper,
            curved,
            silkscreen,
            loose_silkscreen,
            elsewhere,
            trouble,
        }
    }
}

impl PartFile {
    /// The silkscreen that something with these ids is on: 0 for the top and 1 for the bottom,
    /// or nothing when the part file does not name that layer. `None` for other things.
    fn silkscreen_side<'a>(&self, ids: impl Iterator<Item = &'a str>) -> Option<Option<usize>> {
        let mut ids = ids;
        let side = ids.find_map(|id| SILKSCREEN.iter().position(|name| is_layer(id, name)))?;
        Some(Some(side).filter(|side| self.silkscreen.get(*side) == Some(&true)))
    }
}

/// A pin that the part file puts on a copper side.
fn pin(tree: &Tree, connector: &Node) -> Option<PinFile> {
    let id = connector.attribute("id")?.to_owned();
    let mut shapes = [None, None];
    if let Some(view) = tree.find(connector, &["views", "pcbView"]) {
        for p in tree.all(view, "p") {
            let layer = p.attribute("layer").unwrap_or("");
            for (slot, name) in shapes.iter_mut().zip(COPPER) {
                if layer == name {
                    *slot = p.attribute("svgId").map(str::to_owned);
                }
            }
        }
    }
    Some(PinFile {
        name: connector.attribute("name").unwrap_or("").to_owned(),
        id,
        shapes,
    })
}

/// The pad that the shapes on the top and on the bottom make.
fn pad(faces: &[Vec<&Shape>; 2], budget: &mut Budget) -> Result<Pad, &'static str> {
    let mut out = Pad::default();
    for (shapes, pieces) in faces.iter().zip(out.faces.iter_mut()) {
        let mut frames = Vec::new();
        for shape in shapes {
            let drawn = piece(shape, budget)?;
            if let Some((center, diameter)) = drawn.hole {
                let same = out.hole.is_none_or(|(at, other)| {
                    let near = SAME_WITHIN * other;
                    distance(at, center) <= near && (diameter - other).abs() <= near
                });
                if !same {
                    return Err("it has several holes");
                }
                out.hole = Some((center, diameter));
            }
            if drawn.is_frame {
                frames.push(drawn.piece);
            } else {
                pieces.push(drawn.piece);
            }
        }
        // A frame is a pad's edge when a ring fills it from side to side (plan.md, "Pads").
        for frame in frames {
            let Piece::Rect {
                center, right, up, ..
            } = &frame
            else {
                return Err("it is a line and not an area");
            };
            let across = 2.0 * right.x.hypot(right.y).min(up.x.hypot(up.y));
            let is_filled = pieces.iter().any(|piece| match piece {
                Piece::Round {
                    center: at,
                    diameter,
                } => {
                    distance(*center, *at) <= SAME_WITHIN * across
                        && *diameter >= (1.0 - 20.0 * SAME_WITHIN) * across
                }
                _ => false,
            });
            if !is_filled {
                return Err("it is a frame around nothing");
            }
            pieces.retain(|piece| !matches!(piece, Piece::Round { .. }));
            pieces.push(frame);
        }
    }
    if out.faces.iter().all(Vec::is_empty) {
        return Err("its copper is not in the drawing");
    }
    Ok(out)
}

struct Drawn {
    piece: Piece,
    hole: Option<(Point, f64)>,
    /// Only the edge is drawn, and `piece` is the area within the edge.
    is_frame: bool,
}

const SKEWED: &str = "it is skewed";
const ONLY_LINE: &str = "it is a line and not an area";

/// What one shape adds to a pad.
fn piece(shape: &Shape, budget: &mut Budget) -> Result<Drawn, &'static str> {
    if let Some(flaw) = shape.flaw {
        return Err(flaw);
    }
    if !shape.filled && shape.line.is_none() {
        return Err("it has no paint");
    }
    let line = shape.line.unwrap_or(0.0);
    let circle = |center: Point, radius: f64| -> Result<Drawn, &'static str> {
        let scale = shape.matrix.even_scale().ok_or(SKEWED)?;
        let center = shape.matrix.apply(center);
        let open = (2.0 * radius - line) * scale;
        Ok(Drawn {
            piece: Piece::Round {
                center,
                diameter: (2.0 * radius + line) * scale,
            },
            hole: (!shape.filled && open > 0.0).then_some((center, open)),
            is_frame: false,
        })
    };
    match &shape.geometry {
        Geometry::Circle { center, radius } => circle(*center, *radius),
        Geometry::Rect {
            corner,
            width,
            height,
            round,
        } => {
            if line > 0.0 && shape.matrix.even_scale().is_none() {
                return Err(SKEWED);
            }
            let center = shape.matrix.apply(Point {
                x: corner.x + width / 2.0,
                y: corner.y + height / 2.0,
            });
            let (w, h) = ((width + line) / 2.0, (height + line) / 2.0);
            let m = &shape.matrix;
            let right = Point {
                x: m.a * w,
                y: m.b * w,
            };
            let up = Point {
                x: m.c * h,
                y: m.d * h,
            };
            let lean = (right.x * up.x + right.y * up.y).abs();
            let (long, wide) = (right.x.hypot(right.y), up.x.hypot(up.y));
            if lean > 1e-3 * long * wide || (*round > 0.0 && m.even_scale().is_none()) {
                return Err(SKEWED);
            }
            // The outer edge of a line around a sharp corner is sharp too (SVG 1.1, 11.4: the
            // default join is a miter).
            let ratio = if *round > 0.0 {
                (round + line / 2.0) / (2.0 * w.min(h))
            } else {
                0.0
            };
            Ok(Drawn {
                piece: Piece::Rect {
                    center,
                    right,
                    up,
                    ratio: ratio.min(0.5),
                },
                hole: None,
                is_frame: !shape.filled && line < 2.0 * w.min(h) - line,
            })
        }
        Geometry::Path(pieces) => {
            if let [one] = pieces.as_slice() {
                if let Some((center, radius)) = as_circle(&one.points) {
                    return circle(center, radius);
                }
            }
            if !shape.filled {
                return Err(ONLY_LINE);
            }
            if line > 0.0 {
                return Err("it is a filled shape with a line around it");
            }
            let areas = geom::areas(pieces, shape.even_odd, budget).ok_or("its pieces overlap")?;
            let [area] = areas.as_slice() else {
                return Err("it has several pieces");
            };
            let ring = match area.holes.as_slice() {
                [] => {
                    let points = area.outer.iter().map(|p| shape.matrix.apply(*p)).collect();
                    return Ok(Drawn {
                        piece: Piece::Area(points),
                        hole: None,
                        is_frame: false,
                    });
                }
                [hole] => as_circle(&area.outer).zip(as_circle(hole)),
                _ => None,
            };
            // A ring may be drawn as two circles in one path.
            let ((center, radius), (at, open)) = ring.ok_or("it has gaps")?;
            if distance(center, at) > SAME_WITHIN * open {
                return Err("its hole is not in its middle");
            }
            let scale = shape.matrix.even_scale().ok_or(SKEWED)?;
            let center = shape.matrix.apply(center);
            Ok(Drawn {
                piece: Piece::Round {
                    center,
                    diameter: 2.0 * radius * scale,
                },
                hole: Some((center, 2.0 * open * scale)),
                is_frame: false,
            })
        }
    }
}

/// The center and radius of a chain of points that is a circle to 0.5 percent.
fn as_circle(points: &[Point]) -> Option<(Point, f64)> {
    let first = *points.first()?;
    let last = *points.last()?;
    if points.len() < 16 {
        return None;
    }
    let center = middle(points);
    let radius = distance(center, first);
    let near = 0.005 * radius;
    let whole = distance(first, last) <= near
        && points
            .iter()
            .all(|p| (distance(center, *p) - radius).abs() <= near);
    (radius > 0.0 && whole).then_some((center, radius))
}

/// Reads the drawing of a part.
pub(crate) fn drawing(bytes: Option<&[u8]>, budget: &mut Budget) -> Result<Picture, &'static str> {
    Picture::parse(bytes.ok_or("the file does not hold the drawing")?, budget)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    const FILE: &str = "<module moduleId='m1'><views><pcbView><layers image='pcb/m.svg'>\
        <layer layerId='silkscreen'/></layers>\
        </pcbView></views><connectors><connector id='c0' name='A'><views><pcbView>\
        <p layer='copper0' svgId='pin'/><p layer='copper1' svgId='pin'/></pcbView></views>\
        </connector></connectors><buses><bus id='b'><nodeMember connectorId='c0'/>\
        <nodeMember connectorId='c1'/></bus></buses></module>";

    /// The part with this drawing, 1 inch wide, in units of 1/90 inch.
    fn part(drawing: &str) -> Part {
        let budget = &mut Budget::new(100_000);
        let text = format!("<svg width='1in' height='1in' viewBox='0 0 90 90'>{drawing}</svg>");
        let picture = Picture::parse(text.as_bytes(), budget);
        PartFile::parse(FILE.as_bytes())
            .unwrap()
            .with_drawing(picture, budget)
    }

    fn both(shapes: &str) -> Part {
        part(&format!(
            "<g id='copper1'><g id='copper0'>{shapes}</g></g><g id='silkscreen'>\
             <path d='M0 0H9' stroke='#fff'/></g>"
        ))
    }

    fn why(shapes: &str) -> &'static str {
        both(shapes).pins[0].pad.clone().unwrap_err()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn a_part_file_names_its_drawing_and_pins() {
        let file = PartFile::parse(FILE.as_bytes()).unwrap();
        assert_eq!(file.module, "m1");
        assert_eq!(file.drawing.as_deref(), Some("svg.pcb.m.svg"));
        assert_eq!(file.buses, [["c0", "c1"]]);
        assert!(PartFile::parse(b"<module fritzingVersion='1'/>").is_none());
    }

    #[test]
    fn a_ring_is_a_round_pad_with_a_hole() {
        let part = both(
            "<circle id='pin' cx='9' cy='18' r='3' fill='none' stroke='#f' stroke-width='2'/>",
        );
        let pad = part.pins[0].pad.clone().unwrap();
        let (center, hole) = pad.hole.unwrap();
        assert!(near(center.x, 9.0) && near(center.y, 18.0) && near(hole, 4.0));
        for face in &pad.faces {
            assert!(matches!(face[..], [Piece::Round { diameter, .. }] if near(diameter, 8.0)));
        }
        assert!(
            part.silkscreen[0].shapes.len() == 1
                && !part.pins[0].sides_differ
                && part.loose_copper == 0
        );
    }

    #[test]
    fn silkscreen_counts_only_where_the_part_file_names_it() {
        let part = part(
            "<g id='silkscreen_1_'><path d='M0 0H9' stroke='#f'/><text font-size='2'>A</text></g>\
             <g id='silkscreen0'><circle r='1'/></g>",
        );
        let [top, bottom] = &part.silkscreen;
        assert_eq!((top.shapes.len(), top.labels.len()), (1, 1));
        assert!(bottom.is_empty());
        assert_eq!((part.loose_silkscreen, part.elsewhere), (1, 0));
    }

    #[test]
    fn a_shape_on_no_layer_counts_only_when_it_shows() {
        let part = part(
            "<rect width='9' height='9'/><rect width='9' height='9' fill='none'/>\
             <g id='copper0'><circle r='1' fill='none'/></g><g id='notes'><text>A</text></g>",
        );
        assert_eq!((part.elsewhere, part.loose_copper), (2, 0));
    }

    #[test]
    fn a_frame_around_a_ring_makes_the_pad_square() {
        let ring = "<circle cx='9' cy='9' r='3' fill='none' stroke='#f' stroke-width='2'/>";
        let frame =
            "<rect x='6' y='6' width='6' height='6' fill='none' stroke='#f' stroke-width='2'/>";
        let part = both(&format!("<g id='pin'>{frame}{ring}</g>"));
        let pad = part.pins[0].pad.clone().unwrap();
        assert!(near(pad.hole.unwrap().1, 4.0));
        let [Piece::Rect { right, up, .. }] = &pad.faces[0][..] else {
            panic!("{pad:?}")
        };
        assert!(near(right.x, 4.0) && near(up.y, 4.0));
        assert_eq!(
            why(&format!("<g id='pin'>{frame}</g>")),
            "it is a frame around nothing"
        );
    }

    #[test]
    fn a_ring_drawn_as_a_path_is_the_same_ring() {
        let part = both(
            "<path id='pin' d='M13 9A4 4 0 1 1 5 9A4 4 0 1 1 13 9zM11 9A2 2 0 1 0 7 9A2 2 0 1 0 11 9z'/>",
        );
        let pad = part.pins[0].pad.clone().unwrap();
        let (center, hole) = pad.hole.unwrap();
        assert!((center.x - 9.0).abs() < 1e-3 && (hole - 4.0).abs() < 1e-3);
        assert!(
            matches!(pad.faces[1][..], [Piece::Round { diameter, .. }] if (diameter - 8.0).abs() < 1e-3)
        );
    }

    #[test]
    fn a_shape_outside_the_copper_is_no_pad() {
        let part = part("<rect id='pin' width='3' height='1'/>");
        assert_eq!(
            part.pins[0].pad.clone().unwrap_err(),
            "its copper is not in the drawing"
        );
    }

    #[test]
    fn a_pin_on_one_side_of_the_drawing_is_on_that_side() {
        let part = part(
            "<g id='copper1_1_'><rect id='pin' x='1' y='1' width='3' height='1'/>\
             <path d='M0 0H9V1z'/></g>",
        );
        let pad = part.pins[0].pad.clone().unwrap();
        assert!(pad.hole.is_none() && pad.faces[0].len() == 1 && pad.faces[1].is_empty());
        assert!(part.pins[0].sides_differ);
        assert_eq!(part.loose_copper, 1);
        assert!(near(pad.at().x, 2.5) && near(pad.at().y, 1.5));
    }

    #[test]
    fn a_shape_that_is_no_pad_says_why() {
        assert_eq!(
            why("<circle id='pin' r='3' fill='none'/>"),
            "it has no paint"
        );
        assert_eq!(
            why("<path id='pin' d='M0 0H9' fill='none' stroke='#f'/>"),
            ONLY_LINE
        );
        assert_eq!(
            why("<circle id='pin' r='3' transform='scale(1 2)'/>"),
            SKEWED
        );
        assert_eq!(why("<path id='pin' d='oops'/>"), "its path is unreadable");
        assert_eq!(why("<circle r='3'/>"), "its copper is not in the drawing");
    }
}
