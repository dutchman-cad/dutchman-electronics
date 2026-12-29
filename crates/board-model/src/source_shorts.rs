//! Copper of two nets that touches in the source file itself, and pads of one part that share a
//! number but not a net. A conversion keeps both as they are; these notes name them, so that
//! nobody thinks the conversion made them. See docs/connectivity.md.
//!
//! Only copper the source states is compared: [`Filled`] says which fills our readers work out.
//! Strokes, pads, and areas are compared by their exact shapes. Work is bounded, and one note
//! says when the bound was reached.
use std::collections::{BTreeMap, BTreeSet};

use geo::{Coord, Line, LineString, Polygon};
use rstar::{RTree, RTreeObject, AABB};

use crate::connectivity::holes::{self, Unmerged};
use crate::connectivity::{join, root, Edge};
use crate::{
    english_list, Board, Conjunction, Contour, CopperItem, Graphic, Hole, LayerKind, MarkedItem,
    Note, PadShape, Point, Segment, Severity, Side,
};

/// Copper closer than this, in mm, touches. It only covers rounding.
const TOUCH: f64 = 0.0001;
/// How far a chord may lie from its arc, in mm.
const CHORD_ERROR: f64 = 0.0001;
const MAX_WORK: usize = 60_000_000;
const MAX_PIECES: usize = 1_000_000;
const MAX_VERTICES: usize = 4_000_000;
/// The most pairs of nets, and the most parts, that get a note of their own.
const MOST_NAMED: usize = 20;
/// The most pieces of copper that one note points at.
const MOST_COPPER: usize = 100;
/// The longest name from the file that a note repeats, in characters.
const MOST_NAME: usize = 80;

/// Which copper of a board its reader worked out itself. Such copper is not the source's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filled {
    /// Every fill on the board is one the source file stores.
    Nothing,
    /// Every copper region: the fills of Eagle's polygons.
    Regions,
    /// What lies on plane layers: Altium's internal planes.
    Planes,
}

/// One note, and the copper it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub note: Note,
    /// Items of [`Board::copper`] and [`Board::graphics`]: of a short, the copper of both nets at
    /// every place, with the copper without a net that joins them. Empty when the note is about
    /// the board or a part.
    pub copper: Vec<MarkedItem>,
    /// How many more pieces of copper it is about than `copper` lists.
    pub more: usize,
}

/// The work limit was reached.
struct Full;

/// The notes about the source's own shorts. `y_down` gives places with Y pointing down, as a
/// source that counts it that way (KiCad) shows them.
pub fn check(board: &Board, filled: Filled, y_down: bool) -> Vec<Finding> {
    check_within(board, filled, y_down, MAX_WORK)
}

fn check_within(board: &Board, filled: Filled, y_down: bool, max_work: usize) -> Vec<Finding> {
    let mut names = board
        .copper
        .iter()
        .filter_map(|item| item.net().filter(|net| !net.is_empty()));
    let first = names.next();
    // With one net or none, nothing can be a short.
    if names.all(|net| Some(net) == first) {
        return Vec::new();
    }
    let mut found = Found::default();
    let work = Work {
        done: 0,
        most: max_work,
    };
    let mut copper = Copper::new(board, filled, work);
    let complete = copper.collect().is_ok() && {
        let nodes = (copper.owners.as_slice(), copper.items.as_slice());
        compare(copper.layers, nodes, &mut found, &mut copper.work).is_ok()
    };
    let mut notes = pair_notes(board, &found, &copper.items, y_down);
    notes.extend(pad_notes(board).into_iter().map(general));
    if !complete || copper.unreadable {
        notes.push(general(warning(
            "Shorts in the source file itself were not checked completely: the board has more \
             copper than this check compares, or copper with a shape it cannot compare"
                .into(),
        )));
    }
    notes
}

/// Where the copper of two nets touches, by the names of the nets: the layer, as an index into
/// [`Board::layers`], and the place.
pub type Touching = BTreeMap<(String, String), (usize, Point)>;

/// The pairs of nets whose copper touches on one of `layers`, or that copper without a net joins
/// there, whoever made that copper. `without` holds items of [`Board::copper`] that do not count.
/// The second value is `false` when not all of the copper was compared.
pub fn touching_nets(
    board: &Board,
    layers: &BTreeSet<usize>,
    without: &BTreeSet<usize>,
) -> (Touching, bool) {
    let mut found = Found::default();
    let work = Work {
        done: 0,
        most: MAX_WORK,
    };
    let mut copper = Copper::new(board, Filled::Nothing, work);
    copper.only = Some(layers);
    copper.without = Some(without);
    let complete = copper.collect().is_ok() && {
        let nodes = (copper.owners.as_slice(), copper.items.as_slice());
        compare(copper.layers, nodes, &mut found, &mut copper.work).is_ok()
    };
    let touching = found
        .pairs
        .iter()
        .map(|(&(a, b), short)| {
            let at = Point {
                x: short.at.x,
                y: short.at.y,
            };
            ((a.to_string(), b.to_string()), (short.layer, at))
        })
        .collect();
    (touching, complete && !copper.unreadable)
}

fn warning(message: String) -> Note {
    Note {
        severity: Severity::Warning,
        message,
    }
}

/// A note that points at no copper.
fn general(note: Note) -> Finding {
    Finding {
        note,
        copper: Vec::new(),
        more: 0,
    }
}

/// A name from the file, fit to print: a long one is cut.
pub fn printable(name: &str) -> String {
    let mut out: String = name
        .chars()
        .take(MOST_NAME)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if name.chars().nth(MOST_NAME).is_some() {
        out.push('…');
    }
    out
}

struct Work {
    done: usize,
    most: usize,
}
impl Work {
    fn spend(&mut self) -> Result<(), Full> {
        self.done = self.done.saturating_add(1);
        if self.done > self.most {
            return Err(Full);
        }
        Ok(())
    }
}
impl holes::Cost for Work {
    type Stop = Full;
    fn charge(&mut self, amount: usize) -> Result<(), Full> {
        self.done = self.done.saturating_add(amount);
        if self.done > self.most {
            return Err(Full);
        }
        Ok(())
    }
}

// ---- shapes ----------------------------------------------------------------------------

fn coord(p: Point) -> Coord<f64> {
    Coord { x: p.x, y: p.y }
}

/// Everything within `radius` of the edges and, when `filled`, inside them (even-odd, so holes
/// are not inside). A disc is one edge of no length with a radius.
struct Shape {
    edges: RTree<Edge>,
    radius: f64,
    filled: bool,
    /// A point of the first edge: inside another area when the whole shape is.
    probe: Coord<f64>,
    /// The box around the edges, without the radius.
    low: [f64; 2],
    high: [f64; 2],
}

impl Shape {
    fn new(edges: Vec<Line<f64>>, radius: f64, filled: bool) -> Option<Shape> {
        let probe = edges.first()?.start;
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for c in edges.iter().flat_map(|e| [e.start, e.end]) {
            if !c.x.is_finite() || !c.y.is_finite() {
                return None;
            }
            let [x, y] = low;
            low = [x.min(c.x), y.min(c.y)];
            let [x, y] = high;
            high = [x.max(c.x), y.max(c.y)];
        }
        if !radius.is_finite() || radius < 0.0 {
            return None;
        }
        Some(Shape {
            edges: RTree::bulk_load(edges.into_iter().map(Edge).collect()),
            radius,
            filled,
            probe,
            low,
            high,
        })
    }

    fn disc(at: Point, radius: f64) -> Option<Shape> {
        Shape::new(vec![Line::new(coord(at), coord(at))], radius, false)
    }

    /// The box around the whole shape, grown by `by`.
    fn bounds(&self, by: f64) -> AABB<[f64; 2]> {
        let grow = self.radius + by;
        let [lx, ly] = self.low;
        let [hx, hy] = self.high;
        AABB::from_corners([lx - grow, ly - grow], [hx + grow, hy + grow])
    }

    /// Whether a point lies inside the edges of a filled shape.
    fn contains(&self, c: Coord<f64>, work: &mut Work) -> Result<bool, Full> {
        let [lx, ly] = self.low;
        let [hx, hy] = self.high;
        if !self.filled || c.x < lx || c.x > hx || c.y < ly || c.y > hy {
            return Ok(false);
        }
        let ray = AABB::from_corners([c.x, c.y], [hx, c.y]);
        let mut inside = false;
        for edge in self.edges.locate_in_envelope_intersecting(&ray) {
            work.spend()?;
            let Line { start: a, end: b } = edge.0;
            if (a.y > c.y) != (b.y > c.y) && a.x + (c.y - a.y) * (b.x - a.x) / (b.y - a.y) > c.x {
                inside = !inside;
            }
        }
        Ok(inside)
    }

    /// A point of copper that both shapes have, or `None` when they do not touch.
    fn contact(&self, other: &Shape, work: &mut Work) -> Result<Option<Coord<f64>>, Full> {
        let (few, many) = if self.edges.size() <= other.edges.size() {
            (self, other)
        } else {
            (other, self)
        };
        let reach = few.radius + many.radius + TOUCH;
        for edge in few
            .edges
            .locate_in_envelope_intersecting(&many.bounds(few.radius + TOUCH))
        {
            work.spend()?;
            let Line { start, end } = edge.0;
            let around = AABB::from_corners(
                [start.x.min(end.x) - reach, start.y.min(end.y) - reach],
                [start.x.max(end.x) + reach, start.y.max(end.y) + reach],
            );
            for near in many.edges.locate_in_envelope_intersecting(&around) {
                work.spend()?;
                let (p, q) = nearest(edge.0, near.0);
                let apart = (q.x - p.x).hypot(q.y - p.y);
                if apart <= reach {
                    // Between the nearest points of the two cores, in what both cover.
                    let t = if apart > 0.0 {
                        let low = (1.0 - many.radius / apart).max(0.0);
                        let high = (few.radius / apart).min(1.0);
                        ((low + high) / 2.0).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    return Ok(Some(Coord {
                        x: p.x + (q.x - p.x) * t,
                        y: p.y + (q.y - p.y) * t,
                    }));
                }
            }
        }
        // The edges stay apart, so one point decides whether one lies inside the other.
        if many.contains(few.probe, work)? {
            return Ok(Some(few.probe));
        }
        if few.contains(many.probe, work)? {
            return Ok(Some(many.probe));
        }
        Ok(None)
    }
}

/// The point of a segment closest to `p`.
fn foot(p: Coord<f64>, line: Line<f64>) -> Coord<f64> {
    let (x, y) = (line.end.x - line.start.x, line.end.y - line.start.y);
    let square = x * x + y * y;
    let t = if square > 0.0 {
        (((p.x - line.start.x) * x + (p.y - line.start.y) * y) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Coord {
        x: line.start.x + t * x,
        y: line.start.y + t * y,
    }
}

/// A point of each segment, at their distance from each other.
fn nearest(a: Line<f64>, b: Line<f64>) -> (Coord<f64>, Coord<f64>) {
    let (dx, dy) = (a.end.x - a.start.x, a.end.y - a.start.y);
    let (ex, ey) = (b.end.x - b.start.x, b.end.y - b.start.y);
    let cross = dx * ey - dy * ex;
    if cross != 0.0 {
        let (x, y) = (b.start.x - a.start.x, b.start.y - a.start.y);
        let t = (x * ey - y * ex) / cross;
        let u = (x * dy - y * dx) / cross;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            let point = Coord {
                x: a.start.x + t * dx,
                y: a.start.y + t * dy,
            };
            return (point, point);
        }
    }
    let mut best = (a.start, foot(a.start, b));
    for pair in [
        (a.end, foot(a.end, b)),
        (foot(b.start, a), b.start),
        (foot(b.end, a), b.end),
    ] {
        let apart = |(p, q): (Coord<f64>, Coord<f64>)| (q.x - p.x).hypot(q.y - p.y);
        if apart(pair) < apart(best) {
            best = pair;
        }
    }
    best
}

// ---- the source's copper, layer by layer -----------------------------------------------

struct Piece<'a> {
    /// Pieces of one node are one piece of copper.
    node: usize,
    net: Option<&'a str>,
    shape: Shape,
    /// The ring of a via or drilled pad on an inner layer. A source may leave such a ring out
    /// where nothing joins it, so it counts only where a track of its net does.
    ring: bool,
    track: bool,
}

struct Copper<'a> {
    board: &'a Board,
    filled: Filled,
    /// The copper layers that have a place in the board: where through copper goes.
    through: Vec<usize>,
    layers: BTreeMap<usize, Vec<Piece<'a>>>,
    pieces: usize,
    vertices: usize,
    /// The part that each node belongs to. Nodes count from 1.
    owners: Vec<Option<&'a str>>,
    /// The part of the item being read.
    owner: Option<&'a str>,
    /// The item of the board that each node belongs to, as `owners`.
    items: Vec<MarkedItem>,
    /// The item being read.
    item: MarkedItem,
    /// Some copper has a shape that cannot be compared.
    unreadable: bool,
    work: Work,
    /// The only layers to collect, if not all.
    only: Option<&'a BTreeSet<usize>>,
    /// Items of [`Board::copper`] to leave out.
    without: Option<&'a BTreeSet<usize>>,
}

impl<'a> Copper<'a> {
    fn new(board: &'a Board, filled: Filled, work: Work) -> Self {
        let through = board
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                    && (l.position.is_some() || l.side.is_some())
            })
            .map(|(i, _)| i)
            .collect();
        Copper {
            board,
            filled,
            through,
            layers: BTreeMap::new(),
            pieces: 0,
            vertices: 0,
            owners: Vec::new(),
            owner: None,
            items: Vec::new(),
            item: MarkedItem::Copper(0),
            unreadable: false,
            work,
            only: None,
            without: None,
        }
    }

    /// The layers that copper named on `layer` is on: none for a layer that is no copper. A
    /// mechanical layer has no side and no position either, so its kind comes first.
    fn targets(&self, layer: usize) -> Vec<usize> {
        let copper = self
            .board
            .layers
            .get(layer)
            .is_some_and(|l| matches!(l.kind, LayerKind::Copper | LayerKind::Plane));
        if !copper {
            Vec::new()
        } else if self.board.is_all_copper(layer) {
            self.through.clone()
        } else {
            vec![layer]
        }
    }

    /// Whether the copper of a layer is not the source's.
    fn skips(&self, layer: usize) -> bool {
        self.filled == Filled::Planes
            && self
                .board
                .layers
                .get(layer)
                .is_some_and(|l| l.kind == LayerKind::Plane)
    }

    fn inner(&self, layer: usize) -> bool {
        self.board
            .layers
            .get(layer)
            .is_some_and(|l| l.side.is_none())
    }

    fn add(
        &mut self,
        layer: usize,
        node: usize,
        net: Option<&'a str>,
        shape: Option<Shape>,
        (ring, track): (bool, bool),
    ) -> Result<(), Full> {
        if self.only.is_some_and(|only| !only.contains(&layer)) {
            return Ok(());
        }
        if self.skips(layer) {
            return Ok(());
        }
        let Some(shape) = shape else {
            self.unreadable = true;
            return Ok(());
        };
        self.pieces = self.pieces.saturating_add(1);
        if self.pieces > MAX_PIECES {
            return Err(Full);
        }
        self.layers.entry(layer).or_default().push(Piece {
            node,
            net: net.filter(|n| !n.is_empty()),
            shape,
            ring,
            track,
        });
        Ok(())
    }

    fn node(&mut self) -> usize {
        self.owners.push(self.owner);
        self.items.push(self.item);
        self.owners.len()
    }

    /// The chords of a chain of segments. Arcs are cut finely enough to stay within
    /// [`CHORD_ERROR`]. `None` when an arc cannot be read.
    fn chords(&mut self, segments: &[Segment]) -> Result<Option<Vec<Line<f64>>>, Full> {
        let mut lines = Vec::new();
        for segment in segments {
            match *segment {
                Segment::Line { from, to } => {
                    self.vertices = self.vertices.saturating_add(1);
                    lines.push(Line::new(coord(from), coord(to)));
                }
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let Some(sweep) = segment.sweep_deg().map(f64::to_radians) else {
                        return Ok(None);
                    };
                    if !radius.is_finite() || radius < 0.0 || !sweep.is_finite() {
                        return Ok(None);
                    }
                    let step = if radius > CHORD_ERROR {
                        (2.0 * (1.0 - CHORD_ERROR / radius).acos()).min(0.1)
                    } else {
                        0.1
                    };
                    let count = (sweep.abs() / step).ceil();
                    if !count.is_finite() || count > 100_000.0 {
                        return Ok(None);
                    }
                    let count = (count as u32).max(1);
                    let at = |i: u32| {
                        let angle =
                            start_deg.to_radians() + sweep * f64::from(i) / f64::from(count);
                        Coord {
                            x: center.x + radius * angle.cos(),
                            y: center.y + radius * angle.sin(),
                        }
                    };
                    self.vertices = self.vertices.saturating_add(count as usize);
                    if self.vertices > MAX_VERTICES {
                        return Err(Full);
                    }
                    lines.extend((0..count).map(|i| Line::new(at(i), at(i.saturating_add(1)))));
                }
            }
            if self.vertices > MAX_VERTICES {
                return Err(Full);
            }
        }
        Ok(Some(lines))
    }

    /// A filled area without holes, closed.
    fn area(&mut self, contour: &Contour) -> Result<Option<Shape>, Full> {
        Ok(self
            .rings(contour, &[])?
            .and_then(|rings| Shape::new(rings.concat(), 0.0, true)))
    }

    /// An area's outline and holes, each closed.
    fn rings(
        &mut self,
        contour: &Contour,
        holes: &[Contour],
    ) -> Result<Option<Vec<Vec<Line<f64>>>>, Full> {
        let mut rings = Vec::new();
        for ring in std::iter::once(contour).chain(holes) {
            let Some(mut lines) = self.chords(&ring.segments)? else {
                return Ok(None);
            };
            let ends = lines
                .first()
                .zip(lines.last())
                .map(|(first, last)| Line::new(last.end, first.start));
            lines.extend(ends.filter(|line| line.start != line.end));
            rings.push(lines);
        }
        Ok(Some(rings))
    }

    /// The pieces of copper of an area whose holes may overlap; `None` when it cannot be read.
    fn parts(&mut self, contour: &Contour, holes: &[Contour]) -> Result<Option<Vec<Shape>>, Full> {
        let Some(rings) = self.rings(contour, holes)? else {
            return Ok(None);
        };
        let finite = |c: Coord<f64>| c.x.is_finite() && c.y.is_finite();
        let mut lines = rings.iter().flatten();
        if !holes.is_empty() && lines.all(|line| finite(line.start) && finite(line.end)) {
            let mut closed = rings.iter().map(|ring| {
                let mut points: Vec<Coord<f64>> = ring
                    .iter()
                    .flat_map(|line| [line.start, line.end])
                    .collect();
                points.dedup();
                LineString::new(points)
            });
            let outline = closed.next().unwrap_or_else(|| LineString::new(Vec::new()));
            let area = Polygon::new(outline, closed.collect());
            match holes::copper(&area, &mut self.work) {
                Ok(None) => {}
                Ok(Some(merged)) => {
                    return Ok(merged
                        .parts
                        .iter()
                        .map(|part| {
                            let rings = std::iter::once(part.exterior()).chain(part.interiors());
                            Shape::new(rings.flat_map(LineString::lines).collect(), 0.0, true)
                        })
                        .collect());
                }
                Err(Unmerged::Stopped(full)) => return Err(full),
                Err(Unmerged::Failed) => return Ok(None),
            }
        }
        Ok(Shape::new(rings.concat(), 0.0, true).map(|shape| vec![shape]))
    }

    /// Adds an area on each of its layers. The parts that its holes cut it into are nodes of
    /// their own: nothing joins them.
    fn add_area(
        &mut self,
        targets: &[usize],
        net: Option<&'a str>,
        (contour, holes): (&Contour, &[Contour]),
    ) -> Result<(), Full> {
        let mut nodes = vec![self.node()];
        for &target in targets {
            if self.skips(target) {
                continue;
            }
            let Some(parts) = self.parts(contour, holes)? else {
                self.unreadable = true;
                continue;
            };
            while nodes.len() < parts.len() {
                nodes.push(self.node());
            }
            for (part, &node) in parts.into_iter().zip(&nodes) {
                self.add(target, node, net, Some(part), (false, false))?;
            }
        }
        Ok(())
    }

    /// The copper of a line or arc with round ends.
    fn stroke(&mut self, segments: &[Segment], width: f64) -> Result<Option<Shape>, Full> {
        Ok(self
            .chords(segments)?
            .and_then(|lines| Shape::new(lines, width / 2.0, false)))
    }

    fn collect(&mut self) -> Result<(), Full> {
        let board = self.board;
        for (i, item) in board.copper.iter().enumerate() {
            if self.without.is_some_and(|without| without.contains(&i)) {
                continue;
            }
            self.item = MarkedItem::Copper(i);
            self.owner = match item {
                CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => {
                    owner.as_deref()
                }
                _ => None,
            };
            self.item(item)?;
        }
        for (i, graphic) in board.graphics.iter().enumerate() {
            self.item = MarkedItem::Graphic(i);
            self.owner = match graphic {
                Graphic::Path { owner, .. }
                | Graphic::Area { owner, .. }
                | Graphic::Line { owner, .. }
                | Graphic::Arc { owner, .. } => owner.as_deref(),
            };
            self.graphic(graphic)?;
        }
        Ok(())
    }

    fn graphic(&mut self, graphic: &Graphic) -> Result<(), Full> {
        let layer = match graphic {
            Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. } => *layer,
        };
        let targets = self.targets(layer);
        let empty = match graphic {
            Graphic::Area { contour, .. } | Graphic::Path { contour, .. } => {
                contour.segments.is_empty()
            }
            Graphic::Line { .. } | Graphic::Arc { .. } => false,
        };
        if targets.is_empty() || empty {
            return Ok(());
        }
        if let Graphic::Area { contour, holes, .. } = graphic {
            return self.add_area(&targets, None, (contour, holes));
        }
        let node = self.node();
        for target in targets {
            let shape = match graphic {
                Graphic::Area { .. } => continue,
                Graphic::Path { contour, width, .. } => {
                    if *width <= 0.0 {
                        continue;
                    }
                    self.stroke(&contour.segments, *width)?
                }
                Graphic::Line {
                    from, to, width, ..
                } => {
                    if *width <= 0.0 {
                        continue;
                    }
                    let line = Segment::Line {
                        from: *from,
                        to: *to,
                    };
                    self.stroke(&[line], *width)?
                }
                Graphic::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    width,
                    ..
                } => {
                    if *width <= 0.0 {
                        continue;
                    }
                    let arc = Segment::Arc {
                        center: *center,
                        radius: *radius,
                        start_deg: *start_deg,
                        end_deg: *end_deg,
                        clockwise: false,
                    };
                    self.stroke(&[arc], *width)?
                }
            };
            self.add(target, node, None, shape, (false, false))?;
        }
        Ok(())
    }

    fn item(&mut self, item: &'a CopperItem) -> Result<(), Full> {
        let net = item.net();
        match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => {
                let node = self.node();
                let line = [Segment::Line {
                    from: *from,
                    to: *to,
                }];
                for target in self.targets(*layer) {
                    let shape = self.stroke(&line, *width)?;
                    self.add(target, node, net, shape, (false, true))?;
                }
            }
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                let node = self.node();
                let arc = [Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                }];
                for target in self.targets(*layer) {
                    let shape = self.stroke(&arc, *width)?;
                    self.add(target, node, net, shape, (false, true))?;
                }
            }
            CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } => {
                if self.filled == Filled::Regions || contour.segments.is_empty() {
                    return Ok(());
                }
                self.add_area(&self.targets(*layer), net, (contour, holes))?;
            }
            CopperItem::Via {
                at,
                diameter,
                drill,
                layers,
                ..
            } => {
                let node = self.node();
                for target in self.through.clone() {
                    if layers.is_some_and(|(a, b)| target < a.min(b) || target > a.max(b)) {
                        continue;
                    }
                    // The plated hole is copper on every layer it passes.
                    self.add(
                        target,
                        node,
                        net,
                        Shape::disc(*at, drill / 2.0),
                        (false, false),
                    )?;
                    let ring = self.inner(target);
                    self.add(
                        target,
                        node,
                        net,
                        Shape::disc(*at, diameter / 2.0),
                        (ring, false),
                    )?;
                }
            }
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                bottom,
                rotation_deg,
                inner,
                hole,
                plated,
                ..
            } => {
                let shared = self.node();
                let through = hole.is_some();
                for target in self.targets(*layer) {
                    // Without plating, a hole joins nothing from one face to another.
                    let node = if through && !plated {
                        self.node()
                    } else {
                        shared
                    };
                    if let Some(hole) = hole.filter(|_| *plated) {
                        let barrel = self.hole(hole, *at, *rotation_deg)?;
                        self.add(target, node, net, barrel, (false, false))?;
                    }
                    if let Some((_, contours)) = inner.iter().find(|(l, _)| *l == target) {
                        for contour in contours.iter().filter(|c| !c.segments.is_empty()) {
                            let land = self.area(contour)?;
                            self.add(target, node, net, land, (false, false))?;
                        }
                        continue;
                    }
                    let side = self.board.layers.get(target).and_then(|l| l.side);
                    let (form, x, y) = match bottom {
                        Some(below) if side == Some(Side::Bottom) => *below,
                        _ => (*shape, *size_x, *size_y),
                    };
                    let round = matches!(form, PadShape::Round | PadShape::Oval);
                    // A hole without plating that is as large as its pad leaves no copper.
                    let drilled_away = !plated
                        && round
                        && hole.is_some_and(|h| {
                            h.width() >= x.min(y) && h.bounding_diameter() >= x.max(y)
                        });
                    if x <= 0.0 || y <= 0.0 || drilled_away {
                        continue;
                    }
                    let land = pad_land(form, x, y, *at, *rotation_deg);
                    let ring = through && self.inner(target);
                    self.add(target, node, net, land, (ring, false))?;
                }
            }
            CopperItem::PolygonPad {
                layer,
                at,
                shapes,
                bottom,
                inner,
                hole,
                plated,
                ..
            } => {
                let shared = self.node();
                for target in self.targets(*layer) {
                    let node = if hole.is_some() && !plated {
                        self.node()
                    } else {
                        shared
                    };
                    if let Some(hole) = hole.filter(|_| *plated) {
                        let barrel = self.hole(hole, *at, 0.0)?;
                        self.add(target, node, net, barrel, (false, false))?;
                    }
                    let side = self.board.layers.get(target).and_then(|l| l.side);
                    let stated = inner.iter().find(|(l, _)| *l == target).map(|(_, s)| s);
                    let contours = stated.unwrap_or(match bottom {
                        Some(below) if side == Some(Side::Bottom) => below,
                        _ => shapes,
                    });
                    let ring = stated.is_none() && hole.is_some() && self.inner(target);
                    for contour in contours.iter().filter(|c| !c.segments.is_empty()) {
                        let land = self.area(contour)?;
                        self.add(target, node, net, land, (ring, false))?;
                    }
                }
            }
        }
        Ok(())
    }

    fn hole(&mut self, hole: Hole, at: Point, turn: f64) -> Result<Option<Shape>, Full> {
        Ok(match hole {
            Hole::Round { diameter } => Shape::disc(at, diameter / 2.0),
            Hole::Square { .. } => self.area(&hole.outline(at, turn))?,
            Hole::Slot {
                width,
                length,
                rotation_deg,
            } => {
                let reach = ((length - width) / 2.0).max(0.0);
                let (sin, cos) = (turn + rotation_deg).to_radians().sin_cos();
                let end = |d: f64| Coord {
                    x: at.x + d * cos,
                    y: at.y + d * sin,
                };
                Shape::new(vec![Line::new(end(-reach), end(reach))], width / 2.0, false)
            }
        })
    }
}

/// The copper of a plain pad: its core, and the radius that rounds it.
fn pad_land(form: PadShape, x: f64, y: f64, at: Point, turn: f64) -> Option<Shape> {
    let radius = match form {
        PadShape::Round | PadShape::Oval => x.min(y) / 2.0,
        PadShape::Rectangle => 0.0,
        PadShape::RoundedRectangle { radius_ratio } => x.min(y) * radius_ratio.clamp(0.0, 0.5),
    };
    let (hx, hy) = ((x / 2.0 - radius).max(0.0), (y / 2.0 - radius).max(0.0));
    let (sin, cos) = turn.to_radians().sin_cos();
    let place = |x: f64, y: f64| Coord {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    };
    if matches!(form, PadShape::Round | PadShape::Oval) {
        // A disc, or a stroke along the longer side.
        let core = Line::new(place(-hx, -hy), place(hx, hy));
        return Shape::new(vec![core], radius, false);
    }
    let [a, b, c, d] = [
        place(-hx, -hy),
        place(hx, -hy),
        place(hx, hy),
        place(-hx, hy),
    ];
    let sides = vec![
        Line::new(a, b),
        Line::new(b, c),
        Line::new(c, d),
        Line::new(d, a),
    ];
    Shape::new(sides, radius, true)
}

// ---- comparing -------------------------------------------------------------------------

/// Where two nets short.
struct Short {
    /// Every place lies within one part, as in a net tie, a solder jumper, or an antenna.
    in_part: bool,
    /// The copper of the two touches; else only copper without a net joins them.
    direct: bool,
    layer: usize,
    at: Coord<f64>,
    /// Every place: the two nodes that touch, or the piece of copper without a net that joins.
    places: BTreeSet<(usize, usize)>,
}

type Pairs<'a> = BTreeMap<(&'a str, &'a str), Short>;
/// Where copper without a net meets a net.
struct Meets {
    layer: usize,
    at: Coord<f64>,
    /// Both are of one part, at one place at least.
    within: bool,
    /// The nodes that meet, of the net and without one.
    nodes: BTreeSet<usize>,
}

/// What comparing finds.
#[derive(Default)]
struct Found<'a> {
    pairs: Pairs<'a>,
    /// Where each group of joined copper without a net meets each net.
    joins: BTreeMap<usize, BTreeMap<&'a str, Meets>>,
}

impl Found<'_> {
    /// The nodes at every place of a short.
    fn nodes(&self, (a, b): (&str, &str), short: &Short) -> BTreeSet<usize> {
        let mut nodes = BTreeSet::new();
        for &(first, second) in &short.places {
            if first != 0 {
                nodes.extend([first, second]);
                continue;
            }
            let Some(nets) = self.joins.get(&second) else {
                continue;
            };
            for meets in [a, b].into_iter().filter_map(|net| nets.get(net)) {
                nodes.extend(&meets.nodes);
            }
        }
        nodes
    }
}

fn record<'a>(
    pairs: &mut Pairs<'a>,
    (a, b): (&'a str, &'a str),
    (direct, in_part): (bool, bool),
    layer: usize,
    at: Coord<f64>,
    place: (usize, usize),
) {
    let key = if a <= b { (a, b) } else { (b, a) };
    let short = pairs.entry(key).or_insert_with(|| Short {
        in_part: true,
        direct,
        layer,
        at,
        places: BTreeSet::new(),
    });
    // A place where the two touch is named rather than one where other copper joins them.
    if direct && !short.direct {
        (short.direct, short.layer, short.at) = (true, layer, at);
    }
    short.in_part &= in_part;
    short.places.insert(place);
}

struct Placed {
    bounds: AABB<[f64; 2]>,
    piece: usize,
}
impl RTreeObject for Placed {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.bounds
    }
}

/// Copper without a net that meets copper with one: their two nodes in that order, the net, the
/// layer, the place, and whether both are in one part.
type Met<'a> = ([usize; 2], &'a str, usize, Coord<f64>, bool);

fn compare<'a>(
    layers: BTreeMap<usize, Vec<Piece<'a>>>,
    (owners, items): (&[Option<&str>], &[MarkedItem]),
    found: &mut Found<'a>,
    work: &mut Work,
) -> Result<(), Full> {
    let Found { pairs, joins } = found;
    // Which pieces of copper without a net touch each other, and which nets each of them meets.
    let mut joined = BTreeMap::new();
    let mut met: Vec<Met<'a>> = Vec::new();
    // Copper without a net that touches such copper of another part, or of none.
    let mut mixed: Vec<usize> = Vec::new();
    let same_part = |a: usize, b: usize| {
        let part = |node: usize| owners.get(node.saturating_sub(1)).copied().flatten();
        part(a).is_some_and(|name| !name.is_empty() && part(b) == Some(name))
    };
    // On one layer, only the parts of an area are nodes of one item.
    let one_area = |a: usize, b: usize| {
        let item = |node: usize| items.get(node.saturating_sub(1));
        item(a).is_some() && item(a) == item(b)
    };
    let mut full = false;
    for (layer, mut pieces) in layers {
        if joined_rings(&mut pieces, work).is_err() {
            full = true;
            break;
        }
        let mut tree: RTree<Placed> = RTree::new();
        let mut compare_layer = || -> Result<(), Full> {
            for (index, piece) in pieces.iter().enumerate() {
                if piece.net.is_none() {
                    joined.entry(piece.node).or_insert(piece.node);
                }
                for near in tree.locate_in_envelope_intersecting(&piece.shape.bounds(TOUCH)) {
                    work.spend()?;
                    let Some(other) = pieces.get(near.piece) else {
                        continue;
                    };
                    if other.node == piece.node || one_area(piece.node, other.node) {
                        continue;
                    }
                    if piece.net.is_some() && other.net == piece.net {
                        continue;
                    }
                    if piece.net.is_none()
                        && other.net.is_none()
                        && root(&mut joined, piece.node) == root(&mut joined, other.node)
                    {
                        continue;
                    }
                    let Some(at) = piece.shape.contact(&other.shape, work)? else {
                        continue;
                    };
                    let within = same_part(piece.node, other.node);
                    match (other.net, piece.net) {
                        (Some(a), Some(b)) => {
                            let (first, second) = (piece.node, other.node);
                            let place = (first.min(second), first.max(second));
                            record(pairs, (a, b), (true, within), layer, at, place);
                        }
                        (Some(net), None) => {
                            met.push(([piece.node, other.node], net, layer, at, within));
                        }
                        (None, Some(net)) => {
                            met.push(([other.node, piece.node], net, layer, at, within));
                        }
                        (None, None) => {
                            if !within {
                                mixed.push(piece.node);
                            }
                            join(&mut joined, piece.node, other.node);
                        }
                    }
                }
                tree.insert(Placed {
                    bounds: piece.shape.bounds(0.0),
                    piece: index,
                });
            }
            Ok(())
        };
        if compare_layer().is_err() {
            full = true;
            break;
        }
    }
    // What was found counts, also when the rest was not compared.
    for ([node, with], net, layer, at, within) in met {
        let meets = joins
            .entry(root(&mut joined, node))
            .or_default()
            .entry(net)
            .or_insert_with(|| Meets {
                layer,
                at,
                within,
                nodes: BTreeSet::new(),
            });
        // A track that ends on a pad of the part may reach its drawing too.
        meets.within |= within;
        meets.nodes.extend([node, with]);
    }
    let mixed: BTreeSet<usize> = mixed
        .into_iter()
        .map(|node| root(&mut joined, node))
        .collect();
    for (&group, nets) in joins.iter() {
        for (i, (&first, one)) in nets.iter().enumerate() {
            for (&second, two) in nets.iter().skip(i.saturating_add(1)) {
                work.spend()?;
                // Nodes count from 1, so 0 marks a place of this kind.
                let within = one.within && two.within && !mixed.contains(&group);
                let kind = (false, within);
                record(pairs, (first, second), kind, two.layer, two.at, (0, group));
            }
        }
    }
    if full {
        return Err(Full);
    }
    Ok(())
}

/// Takes out the inner rings that no track of their net joins.
fn joined_rings(pieces: &mut Vec<Piece<'_>>, work: &mut Work) -> Result<(), Full> {
    if !pieces.iter().any(|p| p.ring) {
        return Ok(());
    }
    let tracks = RTree::bulk_load(
        pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| p.track && p.net.is_some())
            .map(|(i, p)| Placed {
                bounds: p.shape.bounds(0.0),
                piece: i,
            })
            .collect(),
    );
    let mut keep = Vec::with_capacity(pieces.len());
    for piece in pieces.iter() {
        let mut stays = !piece.ring;
        if piece.ring {
            for near in tracks.locate_in_envelope_intersecting(&piece.shape.bounds(TOUCH)) {
                work.spend()?;
                let Some(track) = pieces.get(near.piece).filter(|t| t.net == piece.net) else {
                    continue;
                };
                if piece.shape.contact(&track.shape, work)?.is_some() {
                    stays = true;
                    break;
                }
            }
        }
        keep.push(stays);
    }
    let mut keep = keep.into_iter();
    pieces.retain(|_| keep.next().unwrap_or(true));
    Ok(())
}

// ---- notes -----------------------------------------------------------------------------

/// One note for each pair of nets. `items` gives the item of each node, which count from 1.
fn pair_notes(
    board: &Board,
    found: &Found<'_>,
    items: &[MarkedItem],
    y_down: bool,
) -> Vec<Finding> {
    let pairs = &found.pairs;
    let mut notes: Vec<Finding> = pairs
        .iter()
        .take(MOST_NAMED)
        .map(|(&(a, b), short)| {
            // The faces of an unplated pad are nodes of one item.
            let copper: BTreeSet<MarkedItem> = found
                .nodes((a, b), short)
                .into_iter()
                .filter_map(|node| items.get(node.checked_sub(1)?).copied())
                .collect();
            let more = copper.len().saturating_sub(MOST_COPPER);
            let about = |note| Finding {
                note,
                copper: copper.iter().copied().take(MOST_COPPER).collect(),
                more,
            };
            let (a, b) = (printable(a), printable(b));
            let what = if short.direct {
                format!("Nets {a} and {b} touch")
            } else {
                format!("Copper without a net joins nets {a} and {b}")
            };
            let layer = board
                .layers
                .get(short.layer)
                .map_or("", |l| l.name.as_str());
            let layer = printable(board.shown_names.get(layer).map_or(layer, String::as_str));
            let y = if y_down { 0.0 - short.at.y } else { short.at.y };
            let x = short.at.x;
            let more = short.places.len().saturating_sub(1);
            let (more, these) = match more {
                0 => (String::new(), "this place"),
                1 => (" and at 1 more place".into(), "these places"),
                n => (format!(" and at {n} more places"), "these places"),
            };
            let place = format!("on {layer} at ({x:.3}, {y:.3}) mm{more}");
            if short.in_part {
                return about(warning(format!(
                    "The source file joins nets {a} and {b} within one part {place}, as net \
                     ties, solder jumpers, and antennas do by design; kept as it is"
                )));
            }
            about(warning(format!(
                "{what} {place} in the source file itself; kept as it is. Please check {these} \
                 before making the board"
            )))
        })
        .collect();
    let rest = pairs.len().saturating_sub(MOST_NAMED);
    if rest > 0 {
        notes.push(general(warning(format!(
            "{rest} more pair(s) of nets touch or are joined in the source file itself and are \
             not named here"
        ))));
    }
    notes
}

/// Pads of one part with one number and more than one net, or with a net and without one.
fn pad_notes(board: &Board) -> Vec<Note> {
    let mut named: BTreeMap<&str, usize> = BTreeMap::new();
    for part in &board.components {
        let count = named.entry(part.designator.as_str()).or_default();
        *count = count.saturating_add(1);
    }
    let mut pads: BTreeMap<(&str, &str), (usize, BTreeSet<&str>)> = BTreeMap::new();
    for item in &board.copper {
        let (CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. }) = item else {
            continue;
        };
        let (Some(owner), Some(number)) = (owner.as_deref(), item.pad_number()) else {
            continue;
        };
        // Parts that share a name cannot be told apart.
        if owner.is_empty() || number.is_empty() || named.get(owner).is_some_and(|n| *n > 1) {
            continue;
        }
        let (count, nets) = pads.entry((owner, number)).or_default();
        *count = count.saturating_add(1);
        nets.insert(item.net().unwrap_or_default());
    }
    // An empty name marks a pad without a net: KiCad reports it beside one with a net too.
    pads.retain(|_, (_, nets)| nets.len() > 1);
    let mut notes: Vec<Note> = pads
        .iter()
        .take(MOST_NAMED)
        .map(|(&(owner, number), (count, nets))| {
            let more = nets.len() > MOST_NAMED;
            let mut nets: Vec<String> = nets
                .iter()
                .take(MOST_NAMED)
                .map(|n| match *n {
                    "" => "no net".into(),
                    net => printable(net),
                })
                .collect();
            if more {
                nets.push("others".into());
            }
            warning(format!(
                "Part {} has {count} pads numbered {} on different nets ({}) in the source file; \
                 KiCad reports them as a short",
                printable(owner),
                printable(number),
                english_list(&nets, Conjunction::And)
            ))
        })
        .collect();
    let rest = pads.len().saturating_sub(MOST_NAMED);
    if rest > 0 {
        notes.push(warning(format!(
            "{rest} more pad number(s) are on different nets within one part in the source file \
             and are not named here"
        )));
    }
    notes
}

#[cfg(test)]
mod tests;
