//! The board of a sketch. Every fact about the format is in docs/fritzing/plan.md, with the
//! published sketch that shows it.

use std::collections::{BTreeMap, BTreeSet};

use board_model::{
    Board, Contour, CopperItem, Graphic, Hole, Keepout, Layer, LayerKind, Outline, PadShape,
    Placement, Point, ReadError, ReadOutcome, Segment, Severity, Side, StackPosition, StrokeFont,
    Text, TextAnchor, TextFont, VerticalAnchor, ViaProtection,
};

use crate::geom::{self, Budget, Matrix};
use crate::invalid;
use crate::nets::{self, Group, Joined};
use crate::notes::{counted, Kind, Notes};
use crate::parts::{self, Pad, Part, PartFile, Piece};
use crate::svg::{Label, Picture, Shape, UNITS_PER_INCH};
use crate::xml::{Node, Tree};
use crate::zip::Archive;

/// The most elements in a sketch.
const MAX_ELEMENTS: usize = 2_000_000;
/// The most points and pieces of copper in a sketch.
const MAX_POINTS: usize = 4_000_000;
/// Places and sizes beyond this many units (over 280 m) are not from a real board.
const MAX_PLACE: f64 = 1e6;
/// Longer names and values are cut.
const MAX_WORDS: usize = 200;
/// The most data fields kept for one part.
const MAX_PROPERTIES: usize = 100;

const MM_PER_UNIT: f64 = 25.4 / UNITS_PER_INCH;
const MM_PER_MIL: f64 = 0.0254;
/// From the corner of a via or hole to the edge of its ring, in units (plan.md, "Vias and holes").
const VIA_MARGIN: f64 = 2.0;
/// The bit of `wireFlags` that a trace of the board has (plan.md, "Traces").
const TRACE_FLAG: u32 = 4;
/// The height of a capital over the font size (plan.md, "Texts": to confirm).
const CAPITAL: f64 = 0.7;

/// The sketch states no thickness. 1.6 mm is the usual board.
const BOARD_THICKNESS: f64 = 1.6;
const COPPER_THICKNESS: f64 = 0.035;

/// Indexes into the board's layers.
const TOP: usize = 0;
const BOTTOM: usize = 1;
const ALL_COPPER: usize = 2;
const TOP_SILK: usize = 3;
const BOTTOM_SILK: usize = 4;

const TRACE: Kind = ("trace", "traces");
const VIA: Kind = ("via", "vias");
const HOLE: Kind = ("hole", "holes");
const PART: Kind = ("part", "parts");
const PIN: Kind = ("pin's pad", "pins' pads");
const FILL: Kind = ("piece of a copper fill", "pieces of copper fills");
const DRAWING: Kind = ("text or picture", "texts or pictures");
const SHAPE: Kind = ("shape of a picture", "shapes of pictures");
const PART_SHAPE: Kind = ("silkscreen shape of a part", "silkscreen shapes of parts");
const LABEL: Kind = ("text", "texts");
const FIELD: Kind = ("data field", "data fields");
const BLOCKER: Kind = ("area that keeps copper out", "areas that keep copper out");
const EDGE: Kind = ("piece of the outline", "pieces of the outline");
const OTHER: Kind = ("item", "items");

/// Points closer than this are one point, in millimeters: only rounding keeps them apart.
const SAME_POINT: f64 = 1e-7;

const NO_PLACE: &str = "its place is unreadable";

fn layers() -> Vec<Layer> {
    let layer = |name: &str, kind: LayerKind, side: Option<Side>, depth: Option<f64>| Layer {
        name: name.to_owned(),
        kind,
        side,
        position: depth.map(|depth| StackPosition {
            depth,
            thickness: COPPER_THICKNESS,
        }),
        purpose: None,
        pair: None,
        counts: None,
    };
    let under = BOARD_THICKNESS - COPPER_THICKNESS;
    vec![
        layer("copper1", LayerKind::Copper, Some(Side::Top), Some(0.0)),
        layer(
            "copper0",
            LayerKind::Copper,
            Some(Side::Bottom),
            Some(under),
        ),
        layer("all copper layers", LayerKind::Copper, None, None),
        layer("silkscreen", LayerKind::Silkscreen, Some(Side::Top), None),
        layer(
            "silkscreen0",
            LayerKind::Silkscreen,
            Some(Side::Bottom),
            None,
        ),
    ]
}

/// One `instance` of the sketch that is in the board view.
struct Item<'t> {
    node: &'t Node,
    /// The number that connections name it by.
    index: &'t str,
    module: &'t str,
    title: &'t str,
    view: &'t Node,
    layer: &'t str,
    on_bottom: bool,
    geometry: Option<&'t Node>,
    /// A wire that is a trace of the board (plan.md, "Traces").
    is_trace: bool,
    /// What a net label, power symbol, or ground symbol calls its net.
    net_name: String,
}

/// A number of an attribute that is a place or a size.
fn place(node: &Node, name: &str) -> Option<f64> {
    geom::number(node.attribute(name)?).filter(|v| v.abs() <= MAX_PLACE)
}

/// Names and values, cut to a length that no real one reaches.
fn words(text: &str) -> String {
    text.trim().chars().take(MAX_WORDS).collect()
}

/// Whether [`words`] cuts this text.
fn is_long(text: &str) -> bool {
    text.trim().chars().nth(MAX_WORDS).is_some()
}

impl<'t> Item<'t> {
    fn new(tree: &'t Tree, node: &'t Node) -> Option<Self> {
        let view = tree.find(node, &["views", "pcbView"])?;
        let geometry = tree.find(view, &["geometry"]);
        let layer = view.attribute("layer").unwrap_or("");
        let module = node.attribute("moduleIdRef").unwrap_or("");
        let flags = geometry
            .and_then(|g| g.attribute("wireFlags"))
            .and_then(|flags| flags.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let mut item = Self {
            node,
            index: node.attribute("modelIndex").unwrap_or(""),
            module,
            title: tree.find(node, &["title"]).map_or("", |t| t.text.trim()),
            view,
            layer,
            on_bottom: view.attribute("bottom") == Some("true"),
            geometry,
            is_trace: module == "WireModuleID"
                && trace_layer(layer).is_some()
                && flags & TRACE_FLAG != 0,
            net_name: String::new(),
        };
        let names_net = match module {
            "NetLabelModuleID" => Some("label"),
            "PowerLabelModuleID" | "GroundModuleID" => Some("voltage"),
            _ => None,
        };
        if let Some(name) = names_net.and_then(|name| item.property(tree, name)) {
            item.net_name = words(name);
        }
        Some(item)
    }

    fn property(&self, tree: &'t Tree, name: &str) -> Option<&'t str> {
        tree.all(self.node, "property")
            .find(|p| p.attribute("name") == Some(name))
            .and_then(|p| p.attribute("value"))
    }

    /// From the axes of the item's drawing to those of the sketch: first the turn, then the
    /// place (plan.md, "Parts").
    fn matrix(&self, tree: &'t Tree) -> Option<Matrix> {
        let geometry = self.geometry?;
        let turn = match tree.find(geometry, &["transform"]) {
            None => Matrix::IDENTITY,
            Some(t) => {
                let v = |name: &str| place(t, name);
                // Without these three it would be a view in perspective.
                if v("m13")? != 0.0 || v("m23")? != 0.0 || v("m33")? != 1.0 {
                    return None;
                }
                Matrix {
                    a: v("m11")?,
                    b: v("m12")?,
                    c: v("m21")?,
                    d: v("m22")?,
                    e: v("m31")?,
                    f: v("m32")?,
                }
            }
        };
        let all = Matrix::shift(place(geometry, "x")?, place(geometry, "y")?).after(&turn);
        all.is_usable().then_some(all)
    }

    /// The corners of a thing that has its size in millimeters in the properties `width` and
    /// `height`, counter-clockwise as seen on the board (plan.md, "The outline" and "Areas that
    /// keep copper out"). `matrix` leads from its upper left corner to the wanted axes.
    fn rectangle(&self, tree: &'t Tree, matrix: &Matrix) -> Option<[Point; 4]> {
        let size = |name: &str| {
            self.property(tree, name)
                .and_then(geom::number)
                .filter(|mm| *mm > 0.0 && *mm <= 10_000.0)
                .map(|mm| mm / MM_PER_UNIT)
        };
        let (w, h) = (size("width")?, size("height")?);
        let corners = [(0.0, h), (w, h), (w, 0.0), (0.0, 0.0)];
        Some(corners.map(|(x, y)| matrix.apply(Point { x, y })))
    }

    /// The copper side of a part. Things on other layers are not on the board as parts.
    fn is_part(&self) -> bool {
        matches!(self.layer, "copper0" | "copper1")
            && !matches!(
                self.module,
                "ViaModuleID"
                    | "HoleModuleID"
                    | "Copper0BlockerModuleID"
                    | "Copper1BlockerModuleID"
            )
    }
}

fn trace_layer(name: &str) -> Option<usize> {
    match name {
        "copper1trace" => Some(TOP),
        "copper0trace" => Some(BOTTOM),
        _ => None,
    }
}

/// The layer that a drawing of its own (a text, a picture, or a fill) lies on.
fn drawn_layer(name: &str) -> Option<usize> {
    match name {
        "copper1" | "groundplane1" => Some(TOP),
        "copper0" | "groundplane" => Some(BOTTOM),
        "silkscreen" => Some(TOP_SILK),
        "silkscreen0" => Some(BOTTOM_SILK),
        _ => None,
    }
}

/// A length with a unit, in millimeters.
fn millimeters(text: &str) -> Option<f64> {
    let (value, unit) = geom::length(text)?;
    let value = match unit {
        "mm" => value,
        "in" => value * 25.4,
        _ => return None,
    };
    (0.0..=1_000.0).contains(&value).then_some(value)
}

/// The two lengths of `hole size`: the hole's diameter, and the width of the ring around it.
fn hole_size(text: &str) -> Option<(f64, f64)> {
    let (hole, ring) = text.split_once(',')?;
    let hole = millimeters(hole)?;
    (hole > 0.0).then_some((hole, millimeters(ring)?))
}

fn lines(points: &[Point], closed: bool) -> Vec<Segment> {
    let same = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y) < SAME_POINT;
    let mut points: Vec<Point> = points.to_vec();
    points.dedup_by(|b, a| same(*a, *b));
    let ends = points.first().copied().zip(points.last().copied());
    if closed && points.len() > 1 && ends.is_some_and(|(a, b)| same(a, b)) {
        points.pop();
    }
    let next = points
        .iter()
        .skip(1)
        .chain(points.first().filter(|_| closed && points.len() > 1));
    points
        .iter()
        .zip(next)
        .map(|(from, to)| Segment::Line {
            from: *from,
            to: *to,
        })
        .collect()
}

fn contour(points: &[Point]) -> Contour {
    Contour {
        segments: lines(points, true),
    }
}

/// A drawing on a layer, in millimeters.
enum Ink {
    Area { outer: Contour, holes: Vec<Contour> },
    Line { segments: Vec<Segment>, width: f64 },
}

/// What a shape of a drawing covers. `matrix` leads from the drawing's axes to the board's.
fn ink(shape: &Shape, matrix: &Matrix, budget: &mut Budget) -> Result<Vec<Ink>, &'static str> {
    if let Some(flaw) = shape.flaw {
        return Err(flaw);
    }
    let matrix = matrix.after(&shape.matrix);
    let chains = shape.chains(budget).ok_or("its shape is unreadable")?;
    let moved =
        |points: &[Point]| -> Vec<Point> { points.iter().map(|p| matrix.apply(*p)).collect() };
    let mut out = Vec::new();
    if shape.filled {
        for area in geom::areas(&chains, shape.even_odd, budget).ok_or("its pieces overlap")? {
            out.push(Ink::Area {
                outer: contour(&moved(&area.outer)),
                holes: area.holes.iter().map(|h| contour(&moved(h))).collect(),
            });
        }
    }
    if let Some(line) = shape.line {
        let scale = matrix.even_scale().ok_or("it is skewed")?;
        for chain in &chains {
            let segments = lines(&moved(&chain.points), chain.closed);
            if !segments.is_empty() {
                out.push(Ink::Line {
                    segments,
                    width: line * scale,
                });
            }
        }
    }
    Ok(out)
}

struct Reader<'t> {
    tree: &'t Tree,
    budget: Budget,
    notes: Notes,
    board: Board,
    /// From the axes of the sketch to those of the board, in millimeters.
    to_board: Matrix,
    /// The board has copper on the bottom only.
    one_layer: bool,
    /// The lower left and the upper right corner of the box around the outline.
    corners: (Point, Point),
    parts: BTreeMap<String, Part>,
    nets: BTreeMap<nets::Terminal<'t>, String>,
    /// A curve became short straight lines.
    curved: bool,
    /// There is copper that the sketch names no net of.
    unnamed_copper: bool,
}

/// Reads a sketch, with the parts from the archive that it came in.
pub(crate) fn read(
    bytes: &[u8],
    archive: Option<&mut Archive<'_>>,
) -> Result<ReadOutcome, ReadError> {
    let tree = Tree::parse(bytes, MAX_ELEMENTS)?;
    let root = tree
        .root()
        .filter(|root| root.name == "module" && root.attribute("moduleId").is_none())
        .filter(|root| root.attribute("fritzingVersion").is_some())
        .ok_or_else(|| invalid("this is not a sketch"))?;
    let all = tree
        .find(root, &["instances"])
        .ok_or_else(|| invalid("the sketch has no instances"))?;
    let items: Vec<Item<'_>> = tree
        .all(all, "instance")
        .filter_map(|node| Item::new(&tree, node))
        .collect();
    let mut reader = Reader {
        tree: &tree,
        budget: Budget::new(MAX_POINTS),
        notes: Notes::default(),
        board: Board {
            thickness: Some(BOARD_THICKNESS),
            thickness_assumed: true,
            layers: layers(),
            ..Board::default()
        },
        to_board: Matrix::IDENTITY,
        one_layer: false,
        corners: (Point::default(), Point::default()),
        parts: BTreeMap::new(),
        nets: BTreeMap::new(),
        curved: false,
        unnamed_copper: false,
    };
    let edge = reader.outline(&items)?;
    reader.carried_parts(&items, archive)?;
    let all_known = reader.join_nets(all, &items);
    reader.copper(&items);
    reader.placements(&items);
    for item in &items {
        reader.rest(item, edge);
    }
    reader.closing_notes(&items);
    if reader.budget.is_spent() {
        return Err(invalid("the sketch holds too much detail"));
    }
    reader.board.nets_stated = all_known && !reader.unnamed_copper;
    Ok(ReadOutcome {
        board: reader.board,
        notes: reader.notes.finish(),
        ..ReadOutcome::default()
    })
}

impl<'t> Reader<'t> {
    /// Finds the board, sets its outline and the axes, and returns the number of its instance.
    fn outline(&mut self, items: &[Item<'t>]) -> Result<&'t str, ReadError> {
        let mut found: Vec<(&Item<'t>, Vec<Vec<Point>>)> = Vec::new();
        let mut unreadable = Vec::new();
        let mut why = "the sketch has no circuit board";
        for item in items.iter().filter(|item| item.layer == "board") {
            match self.edges(item) {
                Ok(Some(edges)) => found.push((item, edges)),
                // A text gets its note with the other texts.
                Ok(None) if is_label(item.module) => {}
                Ok(None) => self
                    .notes
                    .omit(OTHER, "nothing shows what it is on the board"),
                Err(reason) => {
                    why = reason;
                    unreadable.push(reason);
                }
            }
        }
        let area = |edges: &[Vec<Point>]| {
            edges
                .first()
                .map_or(0.0, |edge| geom::doubled_area(edge).abs())
        };
        found.sort_by(|a, b| area(&b.1).total_cmp(&area(&a.1)));
        let more = found.len().saturating_sub(1);
        let Some((item, edges)) = found.into_iter().next() else {
            return Err(invalid(why));
        };
        for why in unreadable {
            self.notes.omit(("more board", "more boards"), why);
        }
        if more > 0 {
            self.notes.add(
                Severity::Warning,
                format!(
                    "omitted the outline of {}: we read one board of a sketch, so the largest one is \
                     used, and what lies on the others stays in its place beside it",
                    counted(more, ("more board", "more boards"))
                ),
            );
        }
        self.one_layer = item.property(self.tree, "layers") == Some("1");

        let corner = |pick: fn(f64, f64) -> f64, start: f64| {
            let points = edges.first().map_or(&[][..], Vec::as_slice);
            points
                .iter()
                .fold((start, start), |(x, y), p| (pick(x, p.x), pick(y, p.y)))
        };
        let low = corner(f64::min, f64::INFINITY);
        let high = corner(f64::max, f64::NEG_INFINITY);
        // The origin is the lower left corner, and Y points up.
        self.to_board = Matrix {
            a: MM_PER_UNIT,
            b: 0.0,
            c: 0.0,
            d: -MM_PER_UNIT,
            e: -low.0 * MM_PER_UNIT,
            f: high.1 * MM_PER_UNIT,
        };
        self.corners = (
            Point::default(),
            Point {
                x: (high.0 - low.0) * MM_PER_UNIT,
                y: (high.1 - low.1) * MM_PER_UNIT,
            },
        );
        let mut contours = edges.iter().map(|edge| {
            let mut points: Vec<Point> = edge.iter().map(|p| self.to_board.apply(*p)).collect();
            if geom::doubled_area(&points) < 0.0 {
                points.reverse();
            }
            contour(&points)
        });
        self.board.outline = Outline {
            outer: contours.next().unwrap_or_default(),
            cutouts: contours.collect(),
        };
        if !self.board.outline.cutouts.is_empty() {
            self.notes.add(
                Severity::Warning,
                format!(
                    "{} inside the outline {} read as cut out of the board: no sketch that we \
                     have seen shows how such a shape is meant",
                    counted(self.board.outline.cutouts.len(), ("shape", "shapes")),
                    if self.board.outline.cutouts.len() == 1 {
                        "is"
                    } else {
                        "are"
                    }
                ),
            );
        }
        Ok(item.index)
    }

    /// The edges of a board in the axes of the sketch, the outer one first. `None` for a thing on
    /// the board's layer that is not a board.
    fn edges(&mut self, item: &Item<'t>) -> Result<Option<Vec<Vec<Point>>>, &'static str> {
        let matrix = item
            .matrix(self.tree)
            .ok_or("the board's place is unreadable");
        if item.module == "TwoLayerRectanglePCBModuleID" {
            let edge = item
                .rectangle(self.tree, &matrix?)
                .ok_or("the board's size is unreadable")?;
            return Ok(Some(vec![edge.to_vec()]));
        }
        let Some(drawing) = item.property(self.tree, "shape") else {
            return Err("the board's shape comes from a library part that the file does not hold");
        };
        let picture = Picture::parse(drawing.as_bytes(), &mut self.budget)
            .map_err(|_| "the drawing of the board's shape is unreadable")?;
        let mut edges: Vec<Vec<Point>> = Vec::new();
        let mut is_board = false;
        let mut others = picture.labels.len();
        for shape in &picture.shapes {
            if !shape.ids().any(|id| parts::is_layer(id, "board")) {
                others = others.saturating_add(usize::from(shape.is_drawn()));
                continue;
            }
            is_board = true;
            let chains = match shape.flaw {
                None => shape
                    .chains(&mut self.budget)
                    .ok_or("its shape is unreadable"),
                Some(flaw) => Err(flaw),
            };
            let chains = match chains {
                Ok(chains) => chains,
                Err(why) => {
                    self.notes.omit(EDGE, why);
                    continue;
                }
            };
            for chain in chains {
                let ends_meet =
                    chain.points.len() > 3 && chain.points.first() == chain.points.last();
                if !(chain.closed || ends_meet || shape.filled) {
                    self.notes.omit(EDGE, "it is not closed");
                    continue;
                }
                self.curved = self.curved || chain.curved;
                edges.push({
                    let matrix = matrix?.after(&shape.matrix);
                    chain.points.iter().map(|p| matrix.apply(*p)).collect()
                });
            }
        }
        if !is_board {
            return Ok(None);
        }
        for _ in 0..others {
            self.notes.omit(
                ("shape in a board's drawing", "shapes in a board's drawing"),
                "it is no part of the outline, and no sketch shows whether it is printed",
            );
        }
        edges.retain(|edge| geom::doubled_area(edge) != 0.0);
        edges.sort_by(|a, b| {
            let (a, b) = (geom::doubled_area(a), geom::doubled_area(b));
            b.abs().total_cmp(&a.abs())
        });
        let mut edges = edges.into_iter();
        let outer = edges.next().ok_or("the board's outline is empty")?;
        let mut all = vec![outer];
        for edge in edges {
            let first = edge.first().copied().unwrap_or_default();
            let mut around = all.iter();
            let in_board = around.next().is_some_and(|o| geom::contains(o, first));
            if !self.budget.take(all.iter().map(Vec::len).sum()) {
                break;
            }
            if !in_board {
                self.notes.omit(EDGE, "it lies outside the largest one");
            } else if around.any(|cutout| geom::contains(cutout, first)) {
                self.notes.omit(EDGE, "it lies in a cutout");
            } else {
                all.push(edge);
            }
        }
        Ok(Some(all))
    }

    /// Reads the parts that the archive carries and the sketch uses.
    fn carried_parts(
        &mut self,
        items: &[Item<'t>],
        archive: Option<&mut Archive<'_>>,
    ) -> Result<(), ReadError> {
        let Some(archive) = archive else {
            return Ok(());
        };
        let used: BTreeSet<&str> = items.iter().map(|item| item.module).collect();
        let files: Vec<String> = archive
            .names()
            .filter(|name| name.ends_with(".fzp"))
            .map(str::to_owned)
            .collect();
        for file in files {
            let Some(part) = PartFile::parse(&archive.read(&file)?) else {
                self.notes
                    .omit(("part file", "part files"), "it is unreadable");
                continue;
            };
            if !used.contains(part.module.as_str()) {
                continue;
            }
            if self.parts.contains_key(&part.module) {
                self.notes.omit(
                    ("part file", "part files"),
                    "another one is for the same kind of part",
                );
                continue;
            }
            let drawing = match part.drawing.as_deref().filter(|name| archive.has(name)) {
                Some(name) => Some(archive.read(name)?),
                None => None,
            };
            let picture = parts::drawing(drawing.as_deref(), &mut self.budget);
            let module = part.module.clone();
            let part = part.with_drawing(picture, &mut self.budget);
            self.parts.insert(module, part);
        }
        Ok(())
    }

    /// Joins what the sketch connects, in all of its views, and names the nets. Returns whether
    /// the net of every pin is then known.
    fn join_nets(&mut self, all: &'t Node, items: &[Item<'t>]) -> bool {
        let tree = self.tree;
        let known: BTreeSet<&str> = tree
            .all(all, "instance")
            .filter_map(|node| node.attribute("modelIndex"))
            .collect();
        let mut joined = Joined::default();
        let mut lost = 0_usize;
        for node in tree.all(all, "instance") {
            let Some(index) = node.attribute("modelIndex") else {
                continue;
            };
            let views = tree.all(node, "views").flat_map(|views| &views.children);
            for view in views.filter_map(|id| tree.node(*id)) {
                for list in tree.all(view, "connectors") {
                    for connector in tree.all(list, "connector") {
                        let Some(pin) = connector.attribute("connectorId") else {
                            continue;
                        };
                        for list in tree.all(connector, "connects") {
                            for other in tree.all(list, "connect") {
                                let to = other
                                    .attribute("modelIndex")
                                    .filter(|to| known.contains(to))
                                    .zip(other.attribute("connectorId"));
                                match to {
                                    Some(to) => joined.join((index, pin), to),
                                    None => lost = lost.saturating_add(1),
                                }
                            }
                        }
                    }
                }
            }
            if node.attribute("moduleIdRef") == Some("WireModuleID") {
                joined.join((index, "connector0"), (index, "connector1"));
            }
        }
        // Pins that a carried part joins inside.
        for item in items {
            let Some(part) = self.parts.get(item.module) else {
                continue;
            };
            // A sketch may use one part many times, and a part file may list many pins.
            let members = part
                .buses
                .iter()
                .fold(0_usize, |n, bus| n.saturating_add(bus.len()));
            if !self.budget.take(members) {
                break;
            }
            let pins: BTreeMap<&str, &'t str> = self.pins_of(item);
            for bus in &part.buses {
                let mut ids = bus.iter().filter_map(|id| pins.get(id.as_str()).copied());
                if let Some(first) = ids.next() {
                    for id in ids {
                        joined.join((item.index, first), (item.index, id));
                    }
                }
            }
        }
        if lost > 0 {
            self.notes.add(
                Severity::Warning,
                format!(
                    "omitted {}: the other end is not in the sketch",
                    counted(lost, ("connection", "connections"))
                ),
            );
        }
        let groups = joined.groups();
        let unsure = self.name_nets(items, &groups);
        lost == 0 && !unsure
    }

    /// The ids of an item's connected pins, as the sketch has them.
    fn pins_of(&self, item: &Item<'t>) -> BTreeMap<&'t str, &'t str> {
        let tree = self.tree;
        tree.all(item.node, "views")
            .flat_map(|views| &views.children)
            .filter_map(|id| tree.node(*id))
            .flat_map(|view| tree.all(view, "connectors"))
            .flat_map(|list| tree.all(list, "connector"))
            .filter_map(|connector| connector.attribute("connectorId"))
            .map(|id| (id, id))
            .collect()
    }

    /// Names the nets. Returns whether a part may join pins in a way that the file doesn't say.
    fn name_nets(
        &mut self,
        items: &[Item<'t>],
        terminals: &BTreeMap<nets::Terminal<'t>, usize>,
    ) -> bool {
        let mut groups: BTreeMap<usize, Group> = BTreeMap::new();
        let mut by_index: BTreeMap<&str, &Item<'t>> = BTreeMap::new();
        for item in items {
            by_index.entry(item.index).or_insert(item);
        }
        let pin_names: BTreeMap<(&str, &str), &str> = self
            .parts
            .iter()
            .flat_map(|(module, part)| {
                part.pins
                    .iter()
                    .filter(|pin| !pin.name.trim().is_empty())
                    .map(move |pin| ((module.as_str(), pin.id.as_str()), pin.name.as_str()))
            })
            .collect();
        let mut library: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for ((index, pin), id) in terminals {
            let Some(item) = by_index.get(index) else {
                continue;
            };
            let group = groups.entry(*id).or_default();
            let name = item.net_name.as_str();
            match item.module {
                "WireModuleID" => group.has_trace = group.has_trace || item.is_trace,
                "NetLabelModuleID" | "PowerLabelModuleID" | "GroundModuleID" => {
                    if !name.is_empty() {
                        let names = if item.module == "NetLabelModuleID" {
                            &mut group.labels
                        } else {
                            &mut group.voltages
                        };
                        if !names.contains(name) {
                            names.insert(name.to_owned());
                        }
                    }
                }
                "ViaModuleID" => group.add_pin(&words(item.title), pin),
                _ if item.is_part() => {
                    let name = pin_names
                        .get(&(item.module, *pin))
                        .map_or_else(|| words(pin), |name| words(name));
                    group.add_pin(&words(item.title), &name);
                    if !self.parts.contains_key(item.module) {
                        library.entry(*index).or_default().insert(*id);
                    }
                }
                _ => {}
            }
        }
        let two_labels = groups.values().filter(|g| g.labels.len() > 1).count();
        let (names, shared) = nets::names(&groups);
        self.nets = terminals
            .iter()
            .filter_map(|(terminal, id)| Some((*terminal, names.get(id)?.clone())))
            .collect();
        if shared > 0 {
            self.notes.add(
                Severity::Warning,
                format!(
                    "{} the label or voltage of another net without a connection to it: they stay \
                     apart, with a number behind the name",
                    counted(shared, ("net has", "nets have"))
                ),
            );
        }
        if two_labels > 0 {
            self.notes.add(
                Severity::Info,
                format!(
                    "{} more than one label: the first in the alphabet is the name, and the others \
                     are omitted",
                    counted(two_labels, ("net has", "nets have"))
                ),
            );
        }
        let unsure = library.values().filter(|ids| ids.len() > 1).count();
        if unsure > 0 {
            self.notes.add(
                Severity::Warning,
                format!(
                    "{} that the file does not hold may join pins inside, which would make one net \
                     of two",
                    counted(unsure, ("connected library part", "connected library parts"))
                ),
            );
        }
        unsure > 0
    }

    fn net(&self, item: &Item<'t>, pin: &str) -> Option<String> {
        self.nets.get(&(item.index, pin)).cloned()
    }

    /// Traces, vias, and holes.
    fn copper(&mut self, items: &[Item<'t>]) {
        let mut others = 0_usize;
        let mut rings = 0_usize;
        let mut strange = 0_usize;
        for item in items {
            let (kind, made) = match item.module {
                "WireModuleID" if item.is_trace => (TRACE, self.trace(item)),
                "WireModuleID" => {
                    others = others.saturating_add(1);
                    continue;
                }
                "ViaModuleID" => (VIA, self.via(item)),
                "HoleModuleID" => (HOLE, self.hole(item)),
                _ => continue,
            };
            if !self.budget.take(1) {
                return;
            }
            match made {
                Ok(copper) => self.board.copper.push(copper),
                Err(why) => {
                    self.notes.omit(kind, why);
                    continue;
                }
            }
            if kind == HOLE && self.ring(item).is_some_and(|(_, ring)| ring > 0.0) {
                rings = rings.saturating_add(1);
            }
            let is_plain = |node: &Node| {
                node.children.iter().all(|id| {
                    self.tree.node(*id).is_some_and(|child| {
                        matches!(
                            child.name.as_str(),
                            "geometry" | "wireExtras" | "connectors" | "titleGeometry"
                        )
                    })
                })
            };
            let inner_plain = tree_children(self.tree, item.view)
                .filter(|child| matches!(child.name.as_str(), "geometry" | "wireExtras"))
                .all(|child| child.children.is_empty());
            if kind == TRACE && !(is_plain(item.view) && inner_plain) {
                strange = strange.saturating_add(1);
            }
        }
        if strange > 0 {
            self.notes.add(
                Severity::Warning,
                format!(
                    "{} more data than we know, perhaps a curve, which is omitted: drawn straight",
                    counted(strange, ("trace has", "traces have"))
                ),
            );
        }
        if rings > 0 {
            self.notes.add(
                Severity::Warning,
                format!(
                    "omitted the ring around {}: no sketch shows whether it is copper",
                    counted(rings, ("hole", "holes"))
                ),
            );
        }
        if others > 0 {
            self.notes.add(
                Severity::Info,
                format!(
                    "{} to the breadboard or schematic view: only the connections were read",
                    counted(others, ("wire belongs", "wires belong"))
                ),
            );
        }
    }

    fn trace(&self, item: &Item<'t>) -> Result<CopperItem, &'static str> {
        let layer = trace_layer(item.layer).ok_or("its layer is unknown")?;
        let g = item.geometry.ok_or(NO_PLACE)?;
        if self.tree.find(g, &["transform"]).is_some() {
            return Err("it is turned, which no sketch that we have seen shows");
        }
        let end = |x: &str, y: &str| -> Option<Point> {
            Some(self.to_board.apply(Point {
                x: place(g, "x")? + place(g, x)?,
                y: place(g, "y")? + place(g, y)?,
            }))
        };
        let from = end("x1", "y1").ok_or(NO_PLACE)?;
        let to = end("x2", "y2").ok_or(NO_PLACE)?;
        let width = self
            .tree
            .find(item.view, &["wireExtras"])
            .and_then(|extras| place(extras, "mils"))
            .filter(|mils| *mils > 0.0)
            .ok_or("its width is unreadable")?;
        Ok(CopperItem::Track {
            layer,
            from,
            to,
            width: width * MM_PER_MIL,
            net: self.net(item, "connector0"),
        })
    }

    fn ring(&self, item: &Item<'t>) -> Option<(f64, f64)> {
        hole_size(item.property(self.tree, "hole size")?)
    }

    /// The center of a via or hole (plan.md, "Vias and holes"), its diameter, and its ring.
    fn drilled(&self, item: &Item<'t>) -> Result<(Point, f64, f64), &'static str> {
        let (hole, ring) = self.ring(item).ok_or("its size is unreadable")?;
        let middle = (hole / 2.0 + ring) / MM_PER_UNIT + VIA_MARGIN;
        let matrix = item.matrix(self.tree).ok_or(NO_PLACE)?;
        let at = self.to_board.apply(matrix.apply(Point {
            x: middle,
            y: middle,
        }));
        Ok((at, hole, ring))
    }

    fn via(&self, item: &Item<'t>) -> Result<CopperItem, &'static str> {
        let (at, drill, ring) = self.drilled(item)?;
        Ok(CopperItem::Via {
            protection: ViaProtection::default(),
            net: self.net(item, "connector0"),
            at,
            diameter: drill + 2.0 * ring,
            drill,
            tented: [None; 2],
            mask_expansion: [None; 2],
            layers: None,
        })
    }

    fn hole(&self, item: &Item<'t>) -> Result<CopperItem, &'static str> {
        let (at, diameter, _) = self.drilled(item)?;
        Ok(CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer: ALL_COPPER,
            at,
            shape: PadShape::Round,
            size_x: diameter,
            size_y: diameter,
            bottom: None,
            rotation_deg: 0.0,
            hole: Some(Hole::Round { diameter }),
            plated: false,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        })
    }

    /// Parts, with the pads of those that the file carries.
    fn placements(&mut self, items: &[Item<'t>]) {
        let mut titles = BTreeSet::new();
        let mut twice = 0_usize;
        let mut outside = 0_usize;
        let mut library = 0_usize;
        let mut one_sided = 0_usize;
        let mut differ = 0_usize;
        let mut loose = 0_usize;
        let mut low_silk = 0_usize;
        let mut loose_silk = 0_usize;
        let mut elsewhere = 0_usize;
        let mut cut = 0_usize;
        // Taken out for the time that the pads are made, and not needed afterward.
        let parts = std::mem::take(&mut self.parts);
        for item in items.iter().filter(|item| item.is_part()) {
            if is_drawing(item.property(self.tree, "shape")) {
                continue;
            }
            if !self.budget.take(1) {
                return;
            }
            let Some(matrix) = item.matrix(self.tree) else {
                self.notes.omit(PART, NO_PLACE);
                continue;
            };
            let total = self.to_board.after(&matrix);
            let designator = words(item.title);
            if !designator.is_empty() && !titles.insert(designator.clone()) {
                twice = twice.saturating_add(1);
            }
            let at = total.apply(Point::default());
            // Seen from the top, a part on the bottom has its own right side on the left.
            let turned = if item.on_bottom { 180.0 } else { 0.0 };
            let mut properties = BTreeMap::new();
            for field in self.tree.all(item.node, "property") {
                let Some((name, value)) = field.attribute("name").zip(field.attribute("value"))
                else {
                    continue;
                };
                let is_full = properties.len() >= MAX_PROPERTIES;
                if is_full || is_long(name) || is_long(value) {
                    cut = cut.saturating_add(1);
                }
                if !is_full {
                    properties.insert(words(name), words(value));
                }
            }
            self.board.components.push(Placement {
                designator: designator.clone(),
                footprint: words(item.module),
                at,
                rotation_deg: tidy_turn(total.b.atan2(total.a).to_degrees() + turned),
                side: if item.on_bottom {
                    Side::Bottom
                } else {
                    Side::Top
                },
                models: Vec::new(),
                models_hidden: false,
                footprint_library: None,
                hidden_models: Vec::new(),
                source_kind: String::new(),
                comment: String::new(),
                fitted: true,
                height: None,
                properties,
            });
            let mut is_outside = !self.is_on_board(at);
            if let Some(part) = parts.get(item.module) {
                is_outside = false;
                loose = loose.saturating_add(part.loose_copper);
                loose_silk = loose_silk.saturating_add(part.loose_silkscreen);
                elsewhere = elsewhere.saturating_add(part.elsewhere);
                if part.silkscreen.iter().any(|silk| !silk.is_empty()) {
                    if item.on_bottom {
                        low_silk = low_silk.saturating_add(1);
                    } else {
                        self.silkscreen(part, &total, &designator);
                    }
                }
                self.curved = self.curved || part.curved;
                for pin in &part.pins {
                    if !self.budget.take(1) {
                        return;
                    }
                    let made = pin
                        .pad
                        .as_ref()
                        .map_err(|why| *why)
                        .and_then(|pad| self.pad(item, &total, part, pad));
                    let made = match made {
                        Ok(made) => made,
                        Err(why) => {
                            self.notes.omit(PIN, why);
                            continue;
                        }
                    };
                    differ = differ.saturating_add(usize::from(pin.sides_differ));
                    one_sided = one_sided.saturating_add(usize::from(made.lost_top));
                    let number = if pin.name.trim().is_empty() {
                        &pin.id
                    } else {
                        &pin.name
                    };
                    is_outside = is_outside || !self.is_on_board(made.at);
                    let net = self.net(item, &pin.id);
                    self.add_pad(made, words(number), net, &designator);
                }
                if part.pins.is_empty() && part.trouble.is_some() {
                    self.notes
                        .omit(PART, "its drawing is unreadable, so it has no pads");
                }
            } else {
                library = library.saturating_add(1);
            }
            outside = outside.saturating_add(usize::from(is_outside));
        }
        let mut say = |count: usize, severity: Severity, kind: Kind, text: &str| {
            if count > 0 {
                self.notes
                    .add(severity, text.replacen("{}", &counted(count, kind), 1));
            }
        };
        say(
            library,
            Severity::Dropped,
            PART,
            "omitted the pads of {}: they come from Fritzing's parts library, and the file does \
             not hold their drawings",
        );
        say(
            loose,
            Severity::Dropped,
            ("copper shape", "copper shapes"),
            "omitted {} in the drawings of parts that belong to no pin",
        );
        say(
            low_silk,
            Severity::Dropped,
            PART,
            "omitted the silkscreen drawing of {} on the bottom: no sketch shows where it is \
             printed then",
        );
        say(
            loose_silk,
            Severity::Dropped,
            ("silkscreen shape", "silkscreen shapes"),
            "omitted {} in the drawings of parts, on a layer that the part file does not name",
        );
        say(
            elsewhere,
            Severity::Dropped,
            ("shape", "shapes"),
            "omitted {} in the drawings of parts, on no layer that we know",
        );
        say(
            cut,
            Severity::Dropped,
            FIELD,
            "omitted the end of {} of parts, or all of it: we keep 100 fields of a part, with 200 \
             letters each",
        );
        say(
            one_sided,
            Severity::Info,
            ("pad has", "pads have"),
            "{} copper on the bottom only, because the board has one copper layer: the copper on \
             the top is omitted, and the holes are not plated",
        );
        say(
            differ,
            Severity::Warning,
            ("pad is", "pads are"),
            "{} on other sides in the drawing than in the part file: only the sides that both name \
             are read",
        );
        say(
            twice,
            Severity::Warning,
            ("part has", "parts have"),
            "{} the same name as another one",
        );
        say(
            outside,
            Severity::Warning,
            ("part lies", "parts lie"),
            "{} at least partly outside the board",
        );
    }

    fn is_on_board(&self, p: Point) -> bool {
        let (low, high) = self.corners;
        (low.x..=high.x).contains(&p.x) && (low.y..=high.y).contains(&p.y)
    }

    /// Puts a pad of a part's drawing on the board. `total` leads there from the drawing.
    fn pad(
        &mut self,
        item: &Item<'t>,
        total: &Matrix,
        part: &Part,
        pad: &Pad,
    ) -> Result<PlacedPad, &'static str> {
        let [top, bottom] = &pad.faces;
        let points = pad.faces.iter().flatten().fold(0_usize, |n, piece| {
            n.saturating_add(match piece {
                Piece::Area(points) => points.len(),
                _ => 1,
            })
        });
        if !self.budget.take(points) {
            return Err("the sketch holds too much detail");
        }
        let mut total = *total;
        if item.on_bottom {
            if !same_pieces(top, bottom) {
                return Err(
                    "its two sides differ and the part is on the bottom, and no sketch shows \
                     which side is which then",
                );
            }
            let width = part.width.ok_or("its drawing has no width")?;
            // Mirrored left to right within the drawing's width (plan.md, "Parts").
            total = total.after(&Matrix {
                a: -1.0,
                e: width,
                ..Matrix::IDENTITY
            });
        }
        let scale = total.even_scale().ok_or("the part is skewed")?;
        let lost_top = self.one_layer && !top.is_empty() && !bottom.is_empty();
        let faces: [&[Piece]; 2] = if lost_top {
            [&[], bottom]
        } else {
            [top, bottom]
        };
        Ok(PlacedPad {
            at: total.apply(pad.at()),
            hole: pad.hole.map(|(_, diameter)| diameter * scale),
            faces: faces.map(|face| face.iter().map(|p| placed(p, &total, scale)).collect()),
            lost_top,
        })
    }

    fn add_pad(&mut self, pad: PlacedPad, number: String, net: Option<String>, owner: &str) {
        let [top, bottom] = pad.faces;
        let on_both = !top.is_empty() && !bottom.is_empty();
        // A pad with copper on both sides and no hole is two pads of the model.
        let split = on_both && pad.hole.is_none();
        let plain = PlacedPad {
            faces: [Vec::new(), Vec::new()],
            ..pad
        };
        let owner = Some(owner.to_owned()).filter(|owner| !owner.is_empty());
        let mut add = |layer: usize, shapes: Vec<Placed>, other: Option<Vec<Placed>>| {
            self.board.copper.push(pad_item(
                &plain,
                layer,
                shapes,
                other,
                (Some(number.clone()), net.clone(), owner.clone()),
            ));
        };
        if split {
            add(TOP, top, None);
            add(BOTTOM, bottom, None);
            let second = self.board.copper.len().saturating_sub(1);
            self.board.further_layers.insert(second);
        } else if on_both {
            let other = (top != bottom).then_some(bottom);
            add(ALL_COPPER, top, other);
        } else if top.is_empty() {
            add(BOTTOM, bottom, None);
        } else {
            add(TOP, top, None);
        }
    }

    /// Fills, texts, pictures, and whatever we don't read.
    fn rest(&mut self, item: &Item<'t>, edge: &str) {
        let shape = item.property(self.tree, "shape");
        match item.module {
            "WireModuleID" | "ViaModuleID" | "HoleModuleID" => {}
            "GroundPlaneModuleID" => {
                match item
                    .property(self.tree, "svg")
                    .filter(|svg| is_drawing(Some(*svg)))
                {
                    Some(svg) => self.drawing(item, svg, FILL),
                    None => self
                        .notes
                        .omit(FILL, "the sketch holds no finished copper for it"),
                }
            }
            "Copper0BlockerModuleID" | "Copper1BlockerModuleID" => {
                if let Err(why) = self.blocker(item) {
                    self.notes.omit(BLOCKER, why);
                }
            }
            _ if item.layer == "board" && item.index == edge => {}
            _ => match (drawn_layer(item.layer), shape) {
                (Some(_), Some(svg)) if is_drawing(shape) => self.drawing(item, svg, SHAPE),
                _ if item.is_part() => {}
                (None, _) if is_other_view(item.layer) => {}
                // The outlines of further boards have a note of their own.
                _ if item.layer == "board" && !is_label(item.module) => {}
                _ => self
                    .notes
                    .omit(OTHER, "nothing shows what it is on the board"),
            },
        }
    }

    /// Reads an area that keeps copper fills out (plan.md, "Areas that keep copper out").
    fn blocker(&mut self, item: &Item<'t>) -> Result<(), &'static str> {
        let layer = match (item.module, item.layer) {
            ("Copper1BlockerModuleID", "copper1") => TOP,
            ("Copper0BlockerModuleID", "copper0") => BOTTOM,
            _ => return Err("its layer is unknown"),
        };
        let matrix = item.matrix(self.tree).ok_or(NO_PLACE)?;
        let corners = item
            .rectangle(self.tree, &self.to_board.after(&matrix))
            .ok_or("its size is unreadable")?;
        self.board.keepouts.push(Keepout {
            contour: contour(&corners),
            layers: vec![layer],
            pours: Some(true),
            ..Keepout::default()
        });
        Ok(())
    }

    /// Reads a fill, a text, or a picture. The kind is that of its shapes.
    fn drawing(&mut self, item: &Item<'t>, svg: &str, kind: Kind) {
        let Some(layer) = drawn_layer(item.layer) else {
            self.notes.omit(kind, "its layer is unknown");
            return;
        };
        // The drawings on the bottom are mirrored in themselves. No sketch shows one of the top
        // layer that was moved to the bottom as a whole.
        let is_low = matches!(layer, BOTTOM | BOTTOM_SILK);
        if item.on_bottom && !is_low {
            self.notes
                .omit(DRAWING, "it is on the bottom but in a layer of the top");
            return;
        }
        let Some(matrix) = item.matrix(self.tree) else {
            self.notes.omit(DRAWING, NO_PLACE);
            return;
        };
        let matrix = self.to_board.after(&matrix);
        let picture = match Picture::parse(svg.as_bytes(), &mut self.budget) {
            Ok(picture) => picture,
            Err(why) => {
                self.notes.omit(DRAWING, why);
                return;
            }
        };
        for shape in &picture.shapes {
            self.add_shape(shape, &matrix, layer, kind, None);
        }
        for label in &picture.labels {
            self.add_label(label, &matrix, layer, None);
        }
    }

    /// The silkscreen of a part on the top. `total` leads from the drawing to the board.
    fn silkscreen(&mut self, part: &Part, total: &Matrix, designator: &str) {
        // The part was just placed, so it is the last one.
        let component = self.board.components.len().checked_sub(1);
        let owner = Some(designator).filter(|name| !name.is_empty());
        for (silk, layer) in part.silkscreen.iter().zip([TOP_SILK, BOTTOM_SILK]) {
            for shape in &silk.shapes {
                self.add_shape(shape, total, layer, PART_SHAPE, owner);
            }
            for label in &silk.labels {
                if !self.budget.take(1) {
                    return;
                }
                self.add_label(label, total, layer, component);
            }
        }
    }

    fn add_shape(
        &mut self,
        shape: &Shape,
        matrix: &Matrix,
        layer: usize,
        kind: Kind,
        owner: Option<&str>,
    ) {
        if !self.budget.take(1) {
            return;
        }
        self.curved = self.curved || shape.is_curved();
        match ink(shape, matrix, &mut self.budget) {
            Ok(all) => {
                for one in all {
                    self.add_ink(layer, one, owner.map(str::to_owned));
                }
            }
            Err(why) => self.notes.omit(kind, why),
        }
    }

    fn add_label(
        &mut self,
        label: &Label,
        matrix: &Matrix,
        layer: usize,
        component: Option<usize>,
    ) {
        let total = matrix.after(&label.matrix);
        let why = label
            .flaw
            .or_else(|| label.content.is_empty().then_some("it is empty"));
        let scale = match (why, total.even_scale()) {
            (None, Some(scale)) => scale,
            (why, _) => {
                self.notes.omit(LABEL, why.unwrap_or("it is skewed"));
                return;
            }
        };
        // The board's Y points up and the drawing's down, so a text that reads normally has a
        // matrix that turns over.
        let mirrored = total.determinant() > 0.0;
        let turned = if mirrored { 180.0 } else { 0.0 };
        self.board.texts.push(Text {
            knockout: false,
            knockout_margin: None,
            knockout_shape: None,
            knockout_frame: None,
            layer,
            at: total.apply(label.at),
            content: label.content.clone(),
            height: CAPITAL * label.size * scale,
            width: None,
            rotation_deg: tidy_turn(total.b.atan2(total.a).to_degrees() + turned),
            mirrored,
            anchor: TextAnchor {
                horizontal: label.anchor,
                vertical: VerticalAnchor::Baseline,
            },
            line_pitch: None,
            wrap_width: None,
            font: TextFont::Stroke {
                width: 0.0,
                font: StrokeFont::Default,
            },
            component,
        });
    }

    fn add_ink(&mut self, layer: usize, ink: Ink, owner: Option<String>) {
        let is_copper = matches!(layer, TOP | BOTTOM);
        self.unnamed_copper = self.unnamed_copper || is_copper;
        match ink {
            Ink::Area { outer, holes } if is_copper => self.board.copper.push(CopperItem::Region {
                layer,
                contour: outer,
                holes,
                net: None,
            }),
            Ink::Area { outer, holes } => self.board.graphics.push(Graphic::Area {
                layer,
                contour: outer,
                holes,
                owner,
            }),
            Ink::Line { segments, width } if is_copper => {
                for segment in segments {
                    if let Segment::Line { from, to } = segment {
                        self.board.copper.push(CopperItem::Track {
                            layer,
                            from,
                            to,
                            width,
                            net: None,
                        });
                    }
                }
            }
            Ink::Line { segments, width } => self.board.graphics.push(Graphic::Path {
                layer,
                contour: Contour { segments },
                width,
                owner,
            }),
        }
    }

    fn closing_notes(&mut self, items: &[Item<'t>]) {
        if self.curved {
            self.notes.add(
                Severity::Info,
                "curves in the outline and in drawings are made of short straight lines",
            );
        }
        let on_top = self
            .board
            .copper
            .iter()
            .filter(|item| {
                matches!(
                    item,
                    CopperItem::Track { layer: TOP, .. }
                        | CopperItem::Pad { layer: TOP, .. }
                        | CopperItem::PolygonPad { layer: TOP, .. }
                        | CopperItem::Region { layer: TOP, .. }
                )
            })
            .count();
        if self.one_layer && on_top > 0 {
            self.notes.add(
                Severity::Warning,
                format!(
                    "{} on the top, though the sketch says that the board has copper on the bottom \
                     only: read as drawn",
                    counted(on_top, ("piece of copper lies", "pieces of copper lie"))
                ),
            );
        }
        if !self.board.keepouts.is_empty() {
            self.notes.add(
                Severity::Info,
                format!(
                    "{} copper fills out: no sketch shows whether traces, vias, or parts may be \
                     there",
                    counted(self.board.keepouts.len(), ("area keeps", "areas keep"))
                ),
            );
        }
        if !self.board.texts.is_empty() {
            self.notes.add(
                Severity::Warning,
                "the font of the texts is not in the file: they are drawn in our own letters, \
                 with capitals 0.7 times as high as the font size",
            );
        }
        if self.unnamed_copper {
            self.notes.add(
                Severity::Info,
                "the sketch does not say which net a copper fill is on, or a picture made of copper",
            );
        }
        let titles = items
            .iter()
            .filter(|item| item.is_part())
            .filter(|item| self.tree.find(item.view, &["titleGeometry"]).is_some())
            .count();
        if titles > 0 {
            self.notes.add(
                Severity::Dropped,
                format!(
                    "omitted the printed name of {}: no sketch shows where it stands",
                    counted(titles, PART)
                ),
            );
        }
        self.notes.add(
            Severity::Info,
            "the sketch states no board thickness, no solder mask, and no solder paste: 1.6 mm \
             and 0.035 mm of copper are assumed",
        );
    }
}

fn tree_children<'t>(tree: &'t Tree, node: &'t Node) -> impl Iterator<Item = &'t Node> {
    node.children.iter().filter_map(move |id| tree.node(*id))
}

/// Whether a property holds SVG. Parts may have a property `shape` with another meaning.
fn is_drawing(value: Option<&str>) -> bool {
    value.is_some_and(|text| text.trim_start().starts_with('<'))
}

/// Layers of the board view that hold things which are not on the board (plan.md, "The file").
fn is_other_view(layer: &str) -> bool {
    matches!(
        layer,
        "" | "breadboard" | "breadboardbreadboard" | "schematic" | "icon" | "pcbNote"
    )
}

fn is_label(module: &str) -> bool {
    module.ends_with("LogoTextModuleID")
}

/// A turn in degrees from 0 up to 360, without the last digits of a sine.
fn tidy_turn(deg: f64) -> f64 {
    let deg = (deg * 1e6).round() / 1e6;
    let turned = deg.rem_euclid(360.0);
    if turned >= 360.0 {
        0.0
    } else {
        turned
    }
}

/// Whether the two sides of a pad have the same copper, up to rounding.
fn same_pieces(a: &[Piece], b: &[Piece]) -> bool {
    let near = |p: &Point, q: &Point| (p.x - q.x).abs() < 1e-3 && (p.y - q.y).abs() < 1e-3;
    a.len() == b.len()
        && a.iter().zip(b).all(|pair| match pair {
            (
                Piece::Round { center, diameter },
                Piece::Round {
                    center: c,
                    diameter: d,
                },
            ) => near(center, c) && (diameter - d).abs() < 1e-3,
            (
                Piece::Rect {
                    center,
                    right,
                    up,
                    ratio,
                },
                Piece::Rect {
                    center: c,
                    right: r,
                    up: u,
                    ratio: q,
                },
            ) => near(center, c) && near(right, r) && near(up, u) && (ratio - q).abs() < 1e-3,
            (Piece::Area(p), Piece::Area(q)) => {
                p.len() == q.len() && p.iter().zip(q).all(|(p, q)| near(p, q))
            }
            _ => false,
        })
}

/// A piece of a pad on the board, in millimeters.
#[derive(Clone, Debug, PartialEq)]
enum Placed {
    Plain {
        shape: PadShape,
        at: Point,
        size: (f64, f64),
        deg: f64,
    },
    Area(Vec<Point>),
}

struct PlacedPad {
    at: Point,
    hole: Option<f64>,
    faces: [Vec<Placed>; 2],
    /// The copper on the top was left out: the board has one copper layer.
    lost_top: bool,
}

fn placed(piece: &Piece, total: &Matrix, scale: f64) -> Placed {
    match piece {
        Piece::Round { center, diameter } => Placed::Plain {
            shape: PadShape::Round,
            at: total.apply(*center),
            size: (diameter * scale, diameter * scale),
            deg: 0.0,
        },
        Piece::Rect {
            center,
            right,
            up,
            ratio,
        } => {
            let to = (
                total.a * right.x + total.c * right.y,
                total.b * right.x + total.d * right.y,
            );
            Placed::Plain {
                shape: if *ratio > 0.0 {
                    PadShape::RoundedRectangle {
                        radius_ratio: *ratio,
                    }
                } else {
                    PadShape::Rectangle
                },
                at: total.apply(*center),
                size: (
                    2.0 * right.x.hypot(right.y) * scale,
                    2.0 * up.x.hypot(up.y) * scale,
                ),
                // A rectangle looks the same after half a turn.
                deg: tidy_turn(to.1.atan2(to.0).to_degrees()).rem_euclid(180.0),
            }
        }
        Piece::Area(points) => Placed::Area(points.iter().map(|p| total.apply(*p)).collect()),
    }
}

/// The edge of a piece, as a contour.
fn edge_of(piece: &Placed) -> Contour {
    let (shape, at, size, deg) = match piece {
        Placed::Area(points) => return contour(points),
        Placed::Plain {
            shape,
            at,
            size,
            deg,
        } => (*shape, *at, *size, *deg),
    };
    let radius = match shape {
        PadShape::Round => {
            return Contour {
                segments: vec![Segment::Arc {
                    center: at,
                    radius: size.0 / 2.0,
                    start_deg: 0.0,
                    end_deg: 360.0,
                    clockwise: false,
                }],
            }
        }
        PadShape::RoundedRectangle { radius_ratio } => radius_ratio * size.0.min(size.1),
        PadShape::Rectangle | PadShape::Oval => 0.0,
    };
    let (sin, cos) = deg.to_radians().sin_cos();
    let on_board = |x: f64, y: f64| Point {
        x: at.x + cos * x - sin * y,
        y: at.y + sin * x + cos * y,
    };
    let (w, h) = (size.0 / 2.0, size.1 / 2.0);
    let corners = [(w, h, 0.0), (-w, h, 90.0), (-w, -h, 180.0), (w, -h, 270.0)];
    if radius <= 0.0 {
        return contour(&corners.map(|(x, y, _)| on_board(x, y)));
    }
    let mut segments = Vec::new();
    let mut last: Option<Point> = None;
    let mut first = None;
    for (x, y, from) in corners {
        let (cx, cy) = (x - radius.copysign(x), y - radius.copysign(y));
        let point = |deg: f64| {
            let (s, c) = deg.to_radians().sin_cos();
            on_board(cx + radius * c, cy + radius * s)
        };
        let (start, end) = (point(from), point(from + 90.0));
        if let Some(from) = last {
            segments.push(Segment::Line { from, to: start });
        }
        segments.push(Segment::Arc {
            center: on_board(cx, cy),
            radius,
            start_deg: deg + from,
            end_deg: deg + from + 90.0,
            clockwise: false,
        });
        first = first.or(Some(start));
        last = Some(end);
    }
    if let (Some(from), Some(to)) = (last, first) {
        segments.push(Segment::Line { from, to });
    }
    Contour { segments }
}

/// One pad of the model, from the pieces on its first side and, when they differ, on the other.
fn pad_item(
    pad: &PlacedPad,
    layer: usize,
    pieces: Vec<Placed>,
    other: Option<Vec<Placed>>,
    (number, net, owner): (Option<String>, Option<String>, Option<String>),
) -> CopperItem {
    let hole = pad.hole.map(|diameter| Hole::Round { diameter });
    // A plated hole joins the two sides of the board.
    let plated = hole.is_some() && layer == ALL_COPPER;
    // A plain pad is one piece with its middle on the pad's point, and the same turn on both
    // sides.
    let plain = |pieces: &[Placed]| match pieces {
        [Placed::Plain {
            shape,
            at,
            size,
            deg,
        }] if (at.x - pad.at.x).hypot(at.y - pad.at.y) <= 1e-4 => Some((*shape, *size, *deg)),
        _ => None,
    };
    let below = other.as_deref().map(plain);
    let one = plain(&pieces).filter(|(shape, _, deg)| match below {
        None => true,
        Some(None) => false,
        Some(Some((other, _, turn))) => {
            *shape == PadShape::Round || other == PadShape::Round || *deg == turn
        }
    });
    if let Some((shape, size, deg)) = one {
        let bottom = below
            .flatten()
            .map(|(shape, size, turn)| (shape, size.0, size.1, turn));
        // A round side has no turn of its own.
        let rotation_deg = match bottom {
            Some((_, _, _, turn)) if shape == PadShape::Round => turn,
            _ => deg,
        };
        return CopperItem::Pad {
            number,
            net,
            inner: Vec::new(),
            layer,
            at: pad.at,
            shape,
            size_x: size.0,
            size_y: size.1,
            bottom: bottom.map(|(shape, x, y, _)| (shape, x, y)),
            rotation_deg,
            hole,
            plated,
            owner,
            tented: [None; 2],
            mask_expansion: [None; 2],
        };
    }
    let edges = |pieces: &[Placed]| pieces.iter().map(edge_of).collect::<Vec<_>>();
    CopperItem::PolygonPad {
        number,
        net,
        inner: Vec::new(),
        layer,
        at: pad.at,
        shapes: edges(&pieces),
        bottom: other.as_deref().map(edges),
        hole,
        plated,
        owner,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }
}
