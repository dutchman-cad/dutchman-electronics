//! Bounded, format-neutral copper contact checks. See docs/connectivity.md.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use geo::{Coord, Intersects, Line, LineString, Polygon};
use rstar::{RTree, RTreeObject, AABB};

use crate::{
    english_list, Board, Conjunction, Contour, CopperItem, Note, Point, Segment, Severity,
};

#[cfg(test)]
mod compare;
mod drilled;
#[cfg(test)]
mod drilled_tests;
pub(crate) mod holes;
#[cfg(test)]
mod holes_tests;
mod lands;
mod layered;
#[cfg(test)]
mod layered_tests;
mod round;
#[cfg(test)]
mod sampled;

#[cfg(any(test, feature = "connectivity-reference"))]
use crate::LayerKind;

use lands::Made;
#[cfg(any(test, feature = "connectivity-reference"))]
use lands::{geometry, Placed};
use round::{Body, TOUCH};

const MAX_ITEMS: usize = 200_000;
const MAX_VERTICES: usize = 1_000_000;
const MAX_WORK: usize = 20_000_000;
const CHORD_ERROR: f64 = 0.0001;
const MAX_COORDINATE: f64 = 1e7;

/// Counts include only named nets with copper in the model, in name order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connectivity {
    /// Each net's islands that hold a pad, via, track, or arc.
    pub nets: BTreeMap<String, usize>,
    /// Each net's islands of region copper alone (pour copper joined to no pad, via, track, or
    /// arc, such as a pour's dead copper): not an open, since nothing there needs a connection.
    pub isolated: BTreeMap<String, usize>,
    /// One sorted list of net names per shorted island.
    pub shorts: Vec<Vec<String>>,
    /// False means some copper was not checked. Notes name the omitted nets or layers;
    /// findings for unaffected nets are still returned.
    pub complete: bool,
}

/// The first ten names, and how many more there are.
fn first_names(names: &[&str]) -> String {
    const NAMED: usize = 10;
    let mut list: Vec<String> = names.iter().take(NAMED).map(|n| n.to_string()).collect();
    let more = names.len().saturating_sub(NAMED);
    if more > 0 {
        list.push(format!("{more} more"));
    }
    let list: Vec<&str> = list.iter().map(String::as_str).collect();
    english_list(&list, Conjunction::And)
}

/// Whether an item is a track or a track arc of width 0, or a filled area whose outline encloses
/// nothing. Neither is copper: it joins nothing and is left out of the check, so that one odd item
/// does not keep its net from being checked.
fn no_copper(item: &CopperItem) -> bool {
    match item {
        CopperItem::Track { width, .. } | CopperItem::TrackArc { width, .. } => *width == 0.0,
        CopperItem::Region { contour, .. } => on_one_line(contour),
        _ => false,
    }
}

/// Whether a contour has sides, all straight and all on one line. Its signed area would not do:
/// a figure eight has none and still covers copper.
fn on_one_line(contour: &Contour) -> bool {
    let mut points = Vec::new();
    for segment in &contour.segments {
        let Segment::Line { from, to } = segment else {
            return false;
        };
        points.extend([*from, *to]);
    }
    let Some(&first) = points.first() else {
        return false;
    };
    let usable = |v: f64| v.is_finite() && v.abs() <= MAX_COORDINATE;
    if !points.iter().all(|p| usable(p.x) && usable(p.y)) {
        return false;
    }
    let from_first = |p: Point| (p.x - first.x, p.y - first.y);
    let (x, y) = points
        .iter()
        .map(|p| from_first(*p))
        .fold((0.0, 0.0), |a, b| {
            if b.0.hypot(b.1) > f64::hypot(a.0, a.1) {
                b
            } else {
                a
            }
        });
    let length = f64::hypot(x, y);
    length <= TOUCH
        || points.iter().all(|p| {
            let (dx, dy) = from_first(*p);
            (x * dy - y * dx).abs() / length <= TOUCH
        })
}

/// Whether an item is a track or a track arc with a negative width, or with a width, coordinate,
/// radius, or angle that is no finite number. Nobody can say where its copper is, so it is left out
/// of the check, and the rest is still checked.
fn without_place(item: &CopperItem) -> bool {
    let (width, numbers) = match item {
        CopperItem::Track {
            from, to, width, ..
        } => (*width, [from.x, from.y, to.x, to.y, 0.0]),
        CopperItem::TrackArc {
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => (*width, [center.x, center.y, *radius, *start_deg, *end_deg]),
        _ => return false,
    };
    width < 0.0 || !width.is_finite() || numbers.iter().any(|n| !n.is_finite())
}

/// Whether the check leaves an item out: it is no copper, or nobody can say where its copper is.
fn left_out(item: &CopperItem) -> bool {
    no_copper(item) || without_place(item)
}

/// Checks all copper, independent of the rendering policy. Findings are advisory.
/// Resource limits leave out affected nets with a note, keeping findings for other nets.
/// Unusable geometry or an excessive source item or layer count withholds the check.
pub fn check(board: &Board) -> (Connectivity, Vec<Note>) {
    match layered::analyze(board, MAX_VERTICES, MAX_WORK) {
        Ok((result, mut notes)) => {
            let (empty, flat): (Vec<_>, Vec<_>) = board
                .copper
                .iter()
                .filter(|c| no_copper(c))
                .partition(|c| matches!(c, CopperItem::Region { .. }));
            if !empty.is_empty() {
                notes.push(Note {
                    severity: Severity::Info,
                    message: format!(
                        "{} filled area(s) that enclose nothing are no copper; the connectivity \
                         check omitted them",
                        empty.len()
                    ),
                });
            }
            if !flat.is_empty() {
                notes.push(Note {
                    severity: Severity::Info,
                    message: format!(
                        "{} track(s) and track arc(s) of zero width are no copper; the \
                         connectivity check omitted them",
                        flat.len()
                    ),
                });
            }
            // Many nets can be open for one reason: their zones have no fill in the file.
            let unfilled = &board.zone_settings.unfilled_nets;
            let waiting: Vec<&str> = result
                .nets
                .iter()
                .filter(|(net, count)| **count > 1 && unfilled.contains(*net))
                .map(|(net, _)| net.as_str())
                .collect();
            if !waiting.is_empty() {
                notes.push(Note {
                    severity: Severity::Warning,
                    message: format!(
                        "OPEN for want of a fill: {} net(s) are in separate copper islands, and \
                         the file holds no fill for their zones ({}). Fill the zones in your \
                         design program, save, and read the file again",
                        waiting.len(),
                        first_names(&waiting)
                    ),
                });
            }
            // An item of width 0 is no copper wherever it is, so it is in the note above only.
            let lost = (board.copper.iter())
                .filter(|c| !no_copper(c) && without_place(c))
                .count();
            if lost > 0 {
                notes.push(Note {
                    severity: Severity::Warning,
                    message: format!(
                        "{lost} track(s) and track arc(s) have a negative width or a number that \
                         cannot be read; the connectivity check omitted them, so an open or a \
                         short may be missed"
                    ),
                });
            }
            for (net, count) in &result.nets {
                if *count > 1 && !unfilled.contains(net) {
                    notes.push(Note {
                        severity: Severity::Warning,
                        message: format!("OPEN: net {net} has {count} copper islands"),
                    });
                }
            }
            for (net, count) in &result.isolated {
                notes.push(Note {
                    severity: Severity::Info,
                    message: format!(
                        "net {net} has {count} copper area(s) joined to no pad, via, or track"
                    ),
                });
            }
            for nets in &result.shorts {
                notes.push(Note {
                    severity: Severity::Warning,
                    message: format!(
                        "SHORT: copper island joins nets {}",
                        english_list(nets, Conjunction::And)
                    ),
                });
            }
            (result, notes)
        }
        Err(error) => (
            Connectivity::default(),
            vec![Note {
                severity: Severity::Dropped,
                message: format!("Copper connectivity was not checked: {error}"),
            }],
        ),
    }
}

fn coord(p: Point) -> Coord<f64> {
    Coord { x: p.x, y: p.y }
}
/// Whether two points of a contour are one, but for rounding.
fn near(a: Coord<f64>, b: Coord<f64>) -> bool {
    (a.x - b.x).abs() <= TOUCH && (a.y - b.y).abs() <= TOUCH
}

struct Budget {
    point_work: bool,
    vertices: usize,
    work: usize,
    max_vertices: usize,
    max_work: usize,
}
impl Budget {
    fn work(&mut self, amount: usize) -> Result<(), &'static str> {
        self.work = self
            .work
            .checked_add(amount)
            .ok_or("more than 20,000,000 contact work units")?;
        if self.work > self.max_work {
            return Err("more than 20,000,000 contact work units");
        }
        Ok(())
    }
    fn ring(&mut self, contour: &Contour) -> Result<LineString<f64>, &'static str> {
        if contour.segments.len() > MAX_VERTICES {
            return Err("more than 1,000,000 contour segments");
        }
        let mut points: Vec<Coord<f64>> = Vec::new();
        // The ends of all segments, before the ones that two segments share are stored once.
        let mut stated = 0usize;
        for segment in &contour.segments {
            match *segment {
                Segment::Line { from, to } => {
                    stated = stated.saturating_add(2);
                    // A stated point takes the place of one worked out from an arc.
                    if points.last().is_some_and(|p| near(*p, coord(from))) {
                        points.pop();
                        self.vertices = self.vertices.saturating_sub(1);
                    }
                    self.point(&mut points, from)?;
                    if (from.x, from.y) != (to.x, to.y) {
                        self.point(&mut points, to)?;
                    }
                }
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    ..
                } => {
                    if !radius.is_finite()
                        || radius <= 0.0
                        || !start_deg.is_finite()
                        || !end_deg.is_finite()
                    {
                        return Err("an arc has an invalid radius or angle");
                    }
                    let sweep = segment
                        .sweep_deg()
                        .ok_or("an arc has an invalid sweep")?
                        .to_radians();
                    let step = (2.0 * (1.0 - (CHORD_ERROR / radius).min(1.0)).acos()).min(0.1);
                    let count = (sweep.abs() / step).ceil();
                    if !count.is_finite() || count > 100_000.0 {
                        return Err("more than 100,000 chords in one arc");
                    }
                    let count = (count as u32).max(1);
                    stated = stated.saturating_add(count as usize).saturating_add(1);
                    for i in 0..=count {
                        let angle =
                            start_deg.to_radians() + sweep * f64::from(i) / f64::from(count);
                        let p = Point {
                            x: center.x + radius * angle.cos(),
                            y: center.y + radius * angle.sin(),
                        };
                        if i > 0 || !points.last().is_some_and(|last| near(*last, coord(p))) {
                            self.point(&mut points, p)?;
                        }
                    }
                }
            }
        }
        if stated < 3 {
            return Err("a contour has fewer than three points");
        }
        let first = points.first().copied().ok_or("a contour has no points")?;
        if points.len() > 3
            && points
                .last()
                .is_some_and(|p| *p != first && near(*p, first))
        {
            points.pop();
        }
        if points.len() < 2 || points.last() != Some(&first) {
            points.push(first);
        }
        Ok(LineString::new(points))
    }
    fn point(&mut self, points: &mut Vec<Coord<f64>>, p: Point) -> Result<(), &'static str> {
        if self.point_work {
            self.work(1)?;
        }
        self.vertices = self
            .vertices
            .checked_add(1)
            .ok_or("more than 1,000,000 curve points")?;
        if self.vertices > self.max_vertices {
            return Err("more than 1,000,000 curve points");
        }
        if ![p.x, p.y]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_COORDINATE)
        {
            return Err("a coordinate is not finite or exceeds 10,000,000 mm");
        }
        points.push(coord(p));
        Ok(())
    }
    fn polygon(
        &mut self,
        contour: &Contour,
        holes: &[Contour],
    ) -> Result<Polygon<f64>, &'static str> {
        if holes.len() > MAX_VERTICES {
            return Err("more than 1,000,000 holes");
        }
        let outer = self.ring(contour)?;
        let inner = holes
            .iter()
            .map(|h| self.ring(h))
            .collect::<Result<_, _>>()?;
        Ok(Polygon::new(outer, inner))
    }
}

impl holes::Cost for Budget {
    type Stop = &'static str;
    fn charge(&mut self, amount: usize) -> Result<(), &'static str> {
        self.work(amount)
    }
}

pub(crate) struct Edge(pub(crate) Line<f64>);
impl RTreeObject for Edge {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        let Line { start, end } = self.0;
        AABB::from_corners([start.x, start.y], [end.x, end.y])
    }
}

/// A polygon with its edges indexed, so that contact tests compare only nearby edges.
struct Shape {
    polygon: Polygon<f64>,
    edges: OnceCell<RTree<Edge>>,
    bounds: AABB<[f64; 2]>,
}
impl Shape {
    fn new(polygon: Polygon<f64>) -> Self {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for c in &polygon.exterior().0 {
            lo = [lo[0].min(c.x), lo[1].min(c.y)];
            hi = [hi[0].max(c.x), hi[1].max(c.y)];
        }
        Self {
            polygon,
            edges: OnceCell::new(),
            bounds: AABB::from_corners(lo, hi),
        }
    }
    /// Index only an outline that a contact test actually reaches.
    fn edges(&self) -> &RTree<Edge> {
        self.edges.get_or_init(|| {
            RTree::bulk_load(
                std::iter::once(self.polygon.exterior())
                    .chain(self.polygon.interiors())
                    .flat_map(|ring| ring.lines())
                    .map(Edge)
                    .collect(),
            )
        })
    }
    /// Whether the two boundaries touch or cross.
    fn edges_meet(&self, other: &Self, budget: &mut Budget) -> Result<bool, &'static str> {
        let (few, many) = if self.edges().size() <= other.edges().size() {
            (self, other)
        } else {
            (other, self)
        };
        for edge in few.edges().iter() {
            budget.work(1)?;
            for near in many
                .edges()
                .locate_in_envelope_intersecting(&edge.envelope())
            {
                budget.work(1)?;
                if edge.0.intersects(&near.0) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    /// Whether `other` lies in this area. Only for boundaries that do not meet: then one point
    /// of `other` decides for all of it.
    fn holds(&self, other: &Self, budget: &mut Budget) -> Result<bool, &'static str> {
        match other.polygon.exterior().0.first() {
            Some(point) => self.holds_point(*point, budget),
            None => Ok(false),
        }
    }
    /// Whether a point that is not on the boundary lies in this area.
    fn holds_point(&self, c: Coord<f64>, budget: &mut Budget) -> Result<bool, &'static str> {
        budget.work(1)?;
        let [lo_x, lo_y] = self.bounds.lower();
        let [hi_x, hi_y] = self.bounds.upper();
        if c.x < lo_x || c.x > hi_x || c.y < lo_y || c.y > hi_y {
            return Ok(false);
        }
        // Crossing count of a ray to the nearer side over the edges whose boxes it passes: the
        // outer ring and the holes together give an odd count exactly inside the area.
        let right = hi_x - c.x <= c.x - lo_x;
        let ray = AABB::from_corners([c.x, c.y], [if right { hi_x } else { lo_x }, c.y]);
        let mut inside = false;
        for edge in self.edges().locate_in_envelope_intersecting(&ray) {
            budget.work(1)?;
            let Line { start: a, end: b } = edge.0;
            if (a.y > c.y) != (b.y > c.y) {
                let x = a.x + (c.y - a.y) * (b.x - a.x) / (b.y - a.y);
                if (right && x > c.x) || (!right && x < c.x) {
                    inside = !inside;
                }
            }
        }
        Ok(inside)
    }
    fn touches(&self, other: &Self, budget: &mut Budget) -> Result<bool, &'static str> {
        Ok(self.edges_meet(other, budget)?
            || self.holds(other, budget)?
            || other.holds(self, budget)?)
    }
}

struct Piece {
    made: Rc<Made>,
    implied: bool,
    item: usize,
    /// The copper area that this is a part of. Its parts are apart, also where they only meet in
    /// a point.
    area: Option<usize>,
    bounds: AABB<[f64; 2]>,
}
impl Piece {
    /// What of this piece touches other copper: its body, and the hole in it.
    ///
    /// An implied plane land is not copper: a plane's own holes say how it meets a hole (copper up
    /// to the barrel when connected, a clearance when not), so only the barrel counts, against
    /// copper of any net.
    fn copper(&self) -> Option<(&Body, Option<&Body>)> {
        if self.implied {
            Some((self.made.barrel.as_deref()?, None))
        } else {
            Some((self.made.solid.as_ref(), self.made.hole.as_deref()))
        }
    }
    /// Whether the copper of two pieces touches. Bodies that overlap still have no contact when
    /// one lies in the hole of the other, clear of its edge.
    fn touches(&self, other: &Self, budget: &mut Budget) -> Result<bool, &'static str> {
        let Some(((a, a_hole), (b, b_hole))) = self.copper().zip(other.copper()) else {
            return Ok(false);
        };
        if !a.touches(b, TOUCH, budget)? {
            return Ok(false);
        }
        for (body, hole) in [(b, a_hole), (a, b_hole)] {
            if let Some(hole) = hole {
                if body.lies_in(hole, -TOUCH, budget)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}
impl RTreeObject for Piece {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.bounds
    }
}

// Map-based union/find avoids indexing with input-derived values.
pub(crate) fn root(parents: &mut BTreeMap<usize, usize>, id: usize) -> usize {
    let mut current = id;
    while let Some(&next) = parents.get(&current) {
        if next == current {
            break;
        }
        current = next;
    }
    let mut path = id;
    while let Some(next) = parents.get(&path).copied() {
        if next == path {
            break;
        }
        parents.insert(path, current);
        path = next;
    }
    current
}
pub(crate) fn join(parents: &mut BTreeMap<usize, usize>, a: usize, b: usize) {
    let a = root(parents, a);
    let b = root(parents, b);
    parents.insert(a.max(b), a.min(b));
}

/// The islands of touching copper, by the same geometry [`check`] uses, whatever nets the
/// items name: each island the indexes into [`Board::copper`] of its items, islands in the order
/// of their first item. An item with no copper on any layer is in none, and an item's pieces are
/// one island. A reader uses this for a source that names no nets, so the limits on vertices and
/// work are higher than the check's: it reads a whole copper image.
pub fn islands(board: &Board) -> Result<Vec<Vec<usize>>, &'static str> {
    let mut found = layered::contacts(
        board,
        MAX_VERTICES.saturating_mul(8),
        MAX_WORK.saturating_mul(10),
    )?;
    let mut first: BTreeMap<usize, usize> = BTreeMap::new();
    for (piece, &item) in found.items.iter().enumerate() {
        match first.get(&item) {
            Some(&other) => join(&mut found.parents, other, piece),
            None => {
                first.insert(item, piece);
            }
        }
    }
    let mut islands: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (piece, &item) in found.items.iter().enumerate() {
        islands
            .entry(root(&mut found.parents, piece))
            .or_default()
            .insert(item);
    }
    let mut islands: Vec<Vec<usize>> = islands
        .into_values()
        .map(|items| items.into_iter().collect())
        .collect();
    islands.sort_by_key(|items| items.first().copied());
    Ok(islands)
}

/// Which pieces of copper touch: a union of piece numbers, with each piece's net, whether it is
/// more than region copper, and the item it came from.
struct Contacts<'a> {
    parents: BTreeMap<usize, usize>,
    labels: Vec<(Option<&'a str>, bool)>,
    items: Vec<usize>,
    /// The items that are tracks and track arcs wholly inside a drill.
    drilled: BTreeSet<usize>,
}

#[cfg(any(test, feature = "connectivity-reference"))]
fn contacts(
    board: &Board,
    max_vertices: usize,
    max_work: usize,
) -> Result<Contacts<'_>, &'static str> {
    if board.copper.len() > MAX_ITEMS {
        return Err("more than 200,000 source items");
    }
    if board.layers.len() > 256 {
        return Err("more than 256 layers");
    }
    // Bound the original contours before any point is worked out. A pad has its shapes once,
    // however many layers share them.
    let mut source_vertices = 0usize;
    for item in &board.copper {
        let mut count = |c: &Contour| -> Result<(), &'static str> {
            source_vertices = source_vertices
                .checked_add(c.segments.len().max(1))
                .ok_or("more than 1,000,000 source segments")?;
            if source_vertices > max_vertices {
                return Err("more than 1,000,000 source segments");
            }
            Ok(())
        };
        match item {
            CopperItem::Region { contour, holes, .. } => {
                if holes.len() > MAX_VERTICES {
                    return Err("more than 1,000,000 holes");
                }
                count(contour)?;
                for c in holes {
                    count(c)?;
                }
            }
            CopperItem::PolygonPad {
                shapes,
                bottom,
                inner,
                ..
            } => {
                if shapes.len() > MAX_ITEMS {
                    return Err("more than 200,000 front pad shapes");
                }
                if bottom.as_ref().is_some_and(|s| s.len() > MAX_ITEMS) {
                    return Err("more than 200,000 bottom pad shapes");
                }
                if inner.len() > 256 {
                    return Err("more than 256 inner pad layers");
                }
                for (_, shapes) in inner {
                    if shapes.len() > MAX_ITEMS {
                        return Err("more than 200,000 inner pad shapes");
                    }
                }
                for c in shapes
                    .iter()
                    .chain(bottom.iter().flatten())
                    .chain(inner.iter().flat_map(|(_, s)| s))
                {
                    count(c)?;
                }
            }
            CopperItem::Pad { inner, .. } => {
                if inner.len() > 256 {
                    return Err("more than 256 inner pad layers");
                }
                for (_, shapes) in inner {
                    if shapes.len() > MAX_ITEMS {
                        return Err("more than 200,000 inner pad shapes");
                    }
                    for c in shapes {
                        count(c)?;
                    }
                }
            }
            _ => {}
        }
    }
    let layers: Vec<_> = board
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                && (l.position.is_some() || l.side.is_some())
        })
        .map(|(i, _)| i)
        .collect();
    let mut budget = Budget {
        point_work: false,
        vertices: 0,
        work: 0,
        max_vertices,
        max_work,
    };
    let mut items = Vec::new();
    let mut parents = BTreeMap::new();
    let mut trees: BTreeMap<usize, RTree<Piece>> = BTreeMap::new();
    let mut labels = Vec::new();
    let mut barrels = BTreeMap::new();
    for (item_id, item) in board.copper.iter().enumerate() {
        if left_out(item) {
            continue;
        }
        let shapes = geometry(board, item, &layers, &mut budget)?;
        let area = matches!(item, CopperItem::Region { .. }).then_some(item_id);
        // The holes of an area may take all of it.
        if shapes.is_empty()
            && area.is_none()
            && !matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. })
        {
            return Err("an item has no copper shape");
        }
        // A custom pad is several shapes drilled as one: a shape whose edge the drill crosses is
        // sound where another shape of the pad on that layer holds the whole drill.
        let mut held = BTreeSet::new();
        let mut crossed = BTreeSet::new();
        for Placed {
            layer,
            made,
            implied,
        } in shapes
        {
            if !layers.contains(&layer) {
                return Err("an item refers to a nonphysical copper layer");
            }
            if made.held {
                held.insert(layer);
            }
            if made.crossed {
                crossed.insert(layer);
            }
            if made.gone {
                continue;
            }
            let attached = made.barrel.is_some();
            let id = labels.len();
            if id >= MAX_ITEMS {
                return Err("more than 200,000 expanded copper pieces");
            }
            labels.push((item.net(), area.is_none()));
            items.push(item_id);
            parents.insert(id, id);
            let piece = Piece {
                bounds: made.solid.bounds,
                made,
                implied,
                item: id,
                area,
            };
            let tree = trees.entry(layer).or_default();
            for other in tree.locate_in_envelope_intersecting(&piece.bounds) {
                budget.work(1)?;
                if (area.is_none() || other.area != area)
                    && root(&mut parents, id) != root(&mut parents, other.item)
                    && piece.touches(other, &mut budget)?
                {
                    join(&mut parents, id, other.item);
                }
            }
            if attached {
                if let Some(previous) = barrels.insert(item_id, id) {
                    join(&mut parents, id, previous);
                }
            }
            tree.insert(piece);
        }
        if crossed.iter().any(|layer| !held.contains(layer)) {
            return Err("a drill partly crosses its land boundary");
        }
    }
    Ok(Contacts {
        parents,
        labels,
        items,
        drilled: drilled::items(board, &mut budget)?,
    })
}

/// The previous whole-board scan, available only for differential fixture tests.
#[cfg(feature = "connectivity-reference")]
#[doc(hidden)]
pub fn reference_check(board: &Board) -> Result<Connectivity, &'static str> {
    contacts(board, MAX_VERTICES, MAX_WORK).map(findings)
}

#[cfg(test)]
fn analyze(board: &Board) -> Result<Connectivity, &'static str> {
    layered::analyze(board, MAX_VERTICES, MAX_WORK).map(|(result, _)| result)
}

/// The islands that are one part of an area cut up by its holes and touch nothing: a fill has many
/// such scraps between its clearances. An area that touches nothing with any of its parts still
/// counts once, by its first part.
fn left_over(
    parents: &mut BTreeMap<usize, usize>,
    labels: &[(Option<&str>, bool)],
    items: &[usize],
) -> BTreeSet<usize> {
    let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
    let mut areas: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (piece, ((_, joins), &item)) in labels.iter().zip(items).enumerate() {
        let size = sizes.entry(root(parents, piece)).or_default();
        *size = size.saturating_add(1);
        if !joins {
            areas.entry(item).or_default().push(piece);
        }
    }
    let mut left = BTreeSet::new();
    for parts in areas.values().filter(|parts| parts.len() > 1) {
        // A piece alone in its island is the root of it.
        let alone: Vec<usize> = parts
            .iter()
            .copied()
            .filter(|&piece| root(parents, piece) == piece && sizes.get(&piece) == Some(&1))
            .collect();
        let counted = usize::from(alone.len() == parts.len());
        left.extend(alone.into_iter().skip(counted));
    }
    left
}

/// Takes the net from each piece of drilled-away copper whose island holds nothing else, so that
/// it counts as no island of that net and shorts nothing. Returns how many items lost their net.
fn set_aside_drilled(found: &mut Contacts<'_>) -> usize {
    if found.drilled.is_empty() {
        return 0;
    }
    let mut whole = BTreeSet::new();
    for (id, item) in found.items.iter().enumerate() {
        if !found.drilled.contains(item) {
            whole.insert(root(&mut found.parents, id));
        }
    }
    let mut aside = BTreeSet::new();
    for (id, ((net, _), item)) in found.labels.iter_mut().zip(&found.items).enumerate() {
        if !whole.contains(&root(&mut found.parents, id))
            && net.take().is_some_and(|n| !n.is_empty())
        {
            aside.insert(*item);
        }
    }
    aside.len()
}

fn findings(mut found: Contacts<'_>) -> Connectivity {
    set_aside_drilled(&mut found);
    let Contacts {
        mut parents,
        labels,
        items,
        ..
    } = found;
    let left_over = left_over(&mut parents, &labels, &items);
    // Per island: its named nets, and whether it holds anything but region copper.
    let mut islands: BTreeMap<usize, (BTreeSet<String>, bool)> = BTreeMap::new();
    for (id, (net, joins)) in labels.into_iter().enumerate() {
        let island = islands.entry(root(&mut parents, id)).or_default();
        island.1 |= joins;
        if let Some(net) = net.filter(|s| !s.is_empty()) {
            island.0.insert(net.into());
        }
    }
    let mut result = Connectivity {
        complete: true,
        ..Connectivity::default()
    };
    for (id, (nets, joins)) in &islands {
        if left_over.contains(id) {
            continue;
        }
        let counts = if *joins {
            &mut result.nets
        } else {
            &mut result.isolated
        };
        for net in nets {
            *counts.entry(net.clone()).or_default() += 1;
        }
        if nets.len() > 1 {
            result.shorts.push(nets.iter().cloned().collect());
        }
    }
    result.shorts.sort();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Hole, Layer, Side};

    fn board() -> Board {
        Board {
            layers: vec![Layer {
                name: "top".into(),
                kind: LayerKind::Copper,
                side: Some(Side::Top),
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            }],
            ..Board::default()
        }
    }

    fn track(net: Option<&str>, x: f64, y: f64) -> CopperItem {
        CopperItem::Track {
            layer: 0,
            from: Point { x, y },
            to: Point { x: x + 2.0, y },
            width: 0.4,
            net: net.map(str::to_owned),
        }
    }

    /// A track and an arc without a width are left out, and the rest is still checked.
    #[test]
    fn a_track_of_zero_width_does_not_stop_the_check() {
        let mut board = board();
        board.copper = vec![
            track(Some("A"), 0.0, 0.0),
            // It would join the two others if it had a width.
            CopperItem::Track {
                layer: 0,
                from: Point { x: 1.0, y: 0.0 },
                to: Point { x: 11.0, y: 0.0 },
                width: 0.0,
                net: Some("A".into()),
            },
            CopperItem::TrackArc {
                layer: 0,
                center: Point { x: 5.0, y: 5.0 },
                radius: 2.0,
                start_deg: 0.0,
                end_deg: 90.0,
                width: 0.0,
                net: Some("B".into()),
            },
            track(Some("A"), 10.0, 0.0),
        ];
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert_eq!(result.nets.get("A"), Some(&2));
        assert_eq!(result.nets.get("B"), None);
        let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "2 track(s) and track arc(s) of zero width are no copper; the connectivity check \
                 omitted them",
                "OPEN: net A has 2 copper islands",
            ]
        );
        assert_eq!(islands(&board), Ok(vec![vec![0], vec![3]]));
    }

    /// A track of no length is a dot of its width.
    #[test]
    fn a_track_of_no_length_joins_what_it_touches() {
        let mut board = board();
        let at = Point { x: 2.3, y: 0.0 };
        let dot = CopperItem::Track {
            layer: 0,
            from: at,
            to: at,
            width: 0.4,
            net: Some("A".into()),
        };
        board.copper = vec![track(Some("A"), 0.0, 0.0), dot];
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert_eq!(result.nets.get("A"), Some(&1));
        assert!(notes.is_empty());
    }

    /// The layers are listed as top, bottom, and the one between them, as a source may do that lists
    /// its planes last. A via from the top to the inner layer does not reach the bottom.
    #[test]
    fn a_blind_via_spans_the_layers_between_its_ends_by_depth() {
        let layer = |name: &str, side, depth| Layer {
            name: name.into(),
            kind: LayerKind::Copper,
            side,
            position: Some(crate::StackPosition {
                depth,
                thickness: 0.035,
            }),
            purpose: None,
            pair: None,
            counts: None,
        };
        let mut board = board();
        board.layers = vec![
            layer("top", Some(Side::Top), 0.0),
            layer("bottom", Some(Side::Bottom), 1.5),
            layer("inner", None, 0.7),
        ];
        let via = |layers| CopperItem::Via {
            protection: crate::ViaProtection::default(),
            net: Some("A".into()),
            at: Point { x: 0.0, y: 0.0 },
            diameter: 0.8,
            drill: 0.4,
            tented: [None; 2],
            mask_expansion: [None; 2],
            layers,
        };
        let on = |layer: usize, net: &str| {
            let mut track = track(Some(net), 0.0, 0.0);
            if let CopperItem::Track { layer: own, .. } = &mut track {
                *own = layer;
            }
            track
        };
        // Net B on the bottom lies under the via of net A.
        let mut shorts = |layers| {
            board.copper = vec![via(layers), on(1, "B")];
            check(&board).0.shorts.len()
        };
        assert_eq!(shorts(Some((0, 2))), 0);
        assert_eq!(shorts(Some((0, 1))), 1);
        assert_eq!(shorts(Some((2, 1))), 1);
        assert_eq!(shorts(None), 1);
        // From the top to the bottom, the inner layer is between the two.
        board.copper = vec![via(Some((0, 1))), on(2, "B")];
        assert_eq!(check(&board).0.shorts.len(), 1);
    }

    /// Drawing layers do not count toward the work bound: only copper and plane layers are
    /// expanded. An Eagle board lists about a hundred layers.
    #[test]
    fn drawing_layers_do_not_count_toward_the_expansion_bound() {
        let mut board = board();
        for i in 0..120 {
            board.layers.push(Layer {
                name: format!("drawing {i}"),
                kind: LayerKind::Silkscreen,
                side: Some(Side::Top),
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            });
        }
        // A 20,000-vertex pour: 20,000 x 121 layers is past the bound, 20,000 x 1 is not.
        let corners = 20_000;
        let contour = Contour {
            segments: (0..corners)
                .map(|i| {
                    let at = |k: usize| {
                        let a = std::f64::consts::TAU * k as f64 / corners as f64;
                        Point {
                            x: 10.0 * a.cos(),
                            y: 10.0 * a.sin(),
                        }
                    };
                    Segment::Line {
                        from: at(i),
                        to: at((i + 1) % corners),
                    }
                })
                .collect(),
        };
        board.copper = vec![
            track(Some("A"), 0.0, 0.0),
            CopperItem::Region {
                layer: 0,
                contour,
                holes: vec![],
                net: Some("A".into()),
            },
        ];
        let (result, notes) = check(&board);
        assert!(result.complete, "{notes:?}");
        assert_eq!(result.nets.get("A"), Some(&1));
    }

    #[test]
    fn overlapping_named_tracks_short_and_split_net_opens() {
        let mut board = board();
        board.copper = vec![track(Some("A"), 0.0, 0.0), track(Some("B"), 1.0, 0.0)];
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert_eq!(result.shorts, vec![vec!["A", "B"]]);
        assert_eq!(notes.len(), 1);
        assert_eq!(
            notes.first().map(|n| n.message.as_str()),
            Some("SHORT: copper island joins nets A and B")
        );
        board.copper = vec![track(Some("A"), 0.0, 0.0), track(Some("A"), 5.0, 0.0)];
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert_eq!(result.nets.get("A"), Some(&2));
        assert_eq!(
            notes.first().map(|n| n.message.as_str()),
            Some("OPEN: net A has 2 copper islands")
        );
    }

    /// Pour copper that reaches no pad, via, or track (a pour's dead copper) is no open.
    #[test]
    fn region_copper_alone_is_counted_apart_from_opens() {
        let mut board = board();
        let region = |x: f64| CopperItem::Region {
            layer: 0,
            contour: Hole::Round { diameter: 1.0 }.outline(Point { x, y: 10.0 }, 0.0),
            holes: vec![],
            net: Some("A".into()),
        };
        board.copper = vec![track(Some("A"), 0.0, 0.0), region(0.0), region(5.0)];
        let (result, notes) = check(&board);
        assert!(result.complete, "{notes:?}");
        assert_eq!(result.nets.get("A"), Some(&1));
        assert_eq!(result.isolated.get("A"), Some(&2));
        let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
        assert_eq!(
            messages,
            ["net A has 2 copper area(s) joined to no pad, via, or track"]
        );
        assert!(notes.iter().all(|n| n.severity == Severity::Info));
    }

    /// An area whose corners are all on one line covers nothing: it joins no nets and splits
    /// none. However thin, an area that covers something still counts.
    #[test]
    fn an_area_that_encloses_nothing_is_no_copper() {
        let area = |corners: &[(f64, f64)]| {
            let points: Vec<Point> = corners.iter().map(|&(x, y)| Point { x, y }).collect();
            CopperItem::Region {
                layer: 0,
                contour: Contour {
                    segments: points
                        .iter()
                        .zip(points.iter().cycle().skip(1))
                        .map(|(from, to)| Segment::Line {
                            from: *from,
                            to: *to,
                        })
                        .collect(),
                },
                holes: vec![],
                net: Some("A".into()),
            }
        };
        let tracks = vec![track(Some("A"), 0.0, 0.0), track(Some("B"), 3.0, 0.0)];
        let mut board = board();
        for flat in [
            area(&[(0.0, 0.0), (4.0, 0.0), (2.0, 0.0)]),
            area(&[(0.0, 0.0), (4.0, 0.0)]),
            area(&[(1.0, 0.0), (1.0, 0.0), (1.0, 0.0)]),
        ] {
            board.copper = tracks.clone();
            board.copper.push(flat);
            let (result, notes) = check(&board);
            assert!(result.complete, "{notes:?}");
            assert!(result.shorts.is_empty(), "{notes:?}");
            assert_eq!(result.nets.get("A"), Some(&1));
            assert!(result.isolated.is_empty(), "{notes:?}");
            assert!(notes.iter().any(|n| n.message.contains("enclose nothing")));
        }
        for covering in [
            area(&[(0.0, 0.0), (4.0, 0.0), (4.0, 0.001)]),
            // A figure eight: its two halves have opposite signs.
            area(&[(0.0, -0.1), (4.0, 0.1), (4.0, -0.1), (0.0, 0.1)]),
        ] {
            board.copper = tracks.clone();
            board.copper.push(covering);
            let (result, notes) = check(&board);
            assert!(result.complete, "{notes:?}");
            assert_eq!(result.shorts, vec![vec!["A", "B"]], "{notes:?}");
        }
    }

    #[test]
    fn unnamed_bridge_and_layer_separation() {
        let mut board = board();
        board.copper = vec![
            track(Some("A"), 0.0, 0.0),
            track(None, 1.5, 0.0),
            track(Some("A"), 3.0, 0.0),
        ];
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert_eq!(result.nets.get("A"), Some(&1));
        assert!(notes.is_empty());
        let Some(mut back) = board.layers.first().cloned() else {
            return;
        };
        back.side = Some(Side::Bottom);
        board.layers.push(back);
        board.copper.push(CopperItem::Track {
            layer: 1,
            from: Point { x: 0.0, y: 0.0 },
            to: Point { x: 2.0, y: 0.0 },
            width: 0.4,
            net: Some("B".into()),
        });
        assert!(check(&board).0.shorts.is_empty());
    }

    /// A track with a negative width, or with a number that is none, is left out with a note.
    #[test]
    fn a_track_with_a_bad_number_does_not_stop_the_check() {
        let straight = |x: f64, width: f64| CopperItem::Track {
            layer: 0,
            // It would join the two others if its numbers were good.
            from: Point { x, y: 0.0 },
            to: Point { x: 11.0, y: 0.0 },
            width,
            net: Some("A".into()),
        };
        let arc = |radius: f64, end_deg: f64, width: f64| CopperItem::TrackArc {
            layer: 0,
            center: Point { x: 5.0, y: 5.0 },
            radius,
            start_deg: 0.0,
            end_deg,
            width,
            net: Some("B".into()),
        };
        let bad = [
            straight(1.0, -0.2),
            straight(f64::NAN, 0.2),
            straight(f64::INFINITY, 0.2),
            straight(1.0, f64::NAN),
            arc(2.0, 90.0, -0.2),
            arc(f64::NAN, 90.0, 0.2),
            arc(2.0, f64::NAN, 0.2),
        ];
        for item in &bad {
            let mut board = board();
            board.copper = vec![
                track(Some("A"), 0.0, 0.0),
                item.clone(),
                track(Some("A"), 10.0, 0.0),
            ];
            let (result, notes) = check(&board);
            assert!(result.complete, "{item:?}");
            assert_eq!(result.nets.get("A"), Some(&2), "{item:?}");
            assert_eq!(result.nets.get("B"), None);
            let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
            assert_eq!(
                messages,
                [
                    "1 track(s) and track arc(s) have a negative width or a number that cannot be \
                     read; the connectivity check omitted them, so an open or a short may be \
                     missed",
                    "OPEN: net A has 2 copper islands",
                ],
                "{item:?}"
            );
            assert_eq!(notes.first().map(|n| n.severity), Some(Severity::Warning));
            assert_eq!(islands(&board), Ok(vec![vec![0], vec![2]]));
        }
        // One of width 0 is in the note for those, wherever it lies.
        let mut board = board();
        board.copper = bad.to_vec();
        board.copper.push(straight(f64::NAN, 0.0));
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert_eq!(notes.len(), 2);
        assert!(notes.iter().any(|n| n.message.starts_with("7 track(s)")));
        assert!(notes.iter().any(|n| n.message.starts_with("1 track(s)")));
    }

    /// A track of no length is a dot of its width.
    #[test]
    fn a_track_of_no_length_joins_what_it_touches() {
        let mut board = board();
        let at = Point { x: 2.3, y: 0.0 };
        let dot = CopperItem::Track {
            layer: 0,
            from: at,
            to: at,
            width: 0.4,
            net: Some("A".into()),
        };
        board.copper = vec![track(Some("A"), 0.0, 0.0), dot];
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert_eq!(result.nets.get("A"), Some(&1));
        assert!(notes.is_empty());
    }

    #[test]
    fn invalid_geometry_and_limits_have_no_partial_findings() {
        let mut board = board();
        board.copper.push(CopperItem::Region {
            layer: 0,
            contour: Hole::Round { diameter: 1.0 }.outline(
                Point {
                    x: f64::NAN,
                    y: 0.0,
                },
                0.0,
            ),
            holes: vec![],
            net: Some("A".into()),
        });
        let (result, notes) = check(&board);
        assert!(!result.complete);
        assert!(result.nets.is_empty());
        assert_eq!(notes.first().map(|n| n.severity), Some(Severity::Dropped));
        board.copper = vec![track(None, 0.0, 0.0); MAX_ITEMS + 1];
        assert!(!check(&board).0.complete);
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod contact_tests {
    use super::*;
    use crate::{Hole, Layer, Side};

    fn layers() -> Vec<Layer> {
        [Side::Top, Side::Bottom]
            .into_iter()
            .map(|side| Layer {
                name: format!("{side:?}"),
                kind: LayerKind::Copper,
                side: Some(side),
                position: None,
                purpose: None,
                pair: None,
                counts: None,
            })
            .collect()
    }

    #[test]
    fn via_connects_layers_but_a_clearance_hole_does_not_short() {
        let rect = |x: f64, y: f64, size: f64| Contour {
            segments: [
                (Point { x, y }, Point { x: x + size, y }),
                (
                    Point { x: x + size, y },
                    Point {
                        x: x + size,
                        y: y + size,
                    },
                ),
                (
                    Point {
                        x: x + size,
                        y: y + size,
                    },
                    Point { x, y: y + size },
                ),
                (Point { x, y: y + size }, Point { x, y }),
            ]
            .into_iter()
            .map(|(from, to)| Segment::Line { from, to })
            .collect(),
        };
        let mut board = Board {
            layers: layers(),
            ..Board::default()
        };
        for layer in 0..2 {
            board.copper.push(CopperItem::Track {
                layer,
                from: Point { x: 0.0, y: 0.0 },
                to: Point { x: 2.0, y: 0.0 },
                width: 0.4,
                net: Some("SIG".into()),
            });
        }
        assert_eq!(check(&board).0.nets.get("SIG"), Some(&2));
        board.copper.push(CopperItem::Via {
            protection: Default::default(),
            at: Point { x: 1.0, y: 0.0 },
            diameter: 0.8,
            drill: 0.4,
            layers: None,
            net: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        });
        board.copper.push(CopperItem::Region {
            layer: 0,
            contour: rect(-5.0, -5.0, 10.0),
            holes: vec![rect(-1.0, -1.0, 4.0)],
            net: Some("GND".into()),
        });
        let (result, notes) = check(&board);
        assert!(result.complete, "{notes:?}");
        assert_eq!(result.nets.get("SIG"), Some(&1));
        assert!(result.shorts.is_empty(), "{notes:?}");
        // The GND pour touches no pad, via, or track, so it is counted apart.
        assert_eq!(result.isolated.get("GND"), Some(&1));
        let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
        assert_eq!(
            messages,
            ["net GND has 1 copper area(s) joined to no pad, via, or track"]
        );
    }

    #[test]
    fn sparse_copper_uses_spatial_candidates() {
        let board = Board {
            layers: layers(),
            copper: (0..500)
                .map(|i| CopperItem::Track {
                    layer: 0,
                    from: Point {
                        x: f64::from(i) * 5.0,
                        y: 0.0,
                    },
                    to: Point {
                        x: f64::from(i) * 5.0 + 1.0,
                        y: 0.0,
                    },
                    width: 0.2,
                    net: None,
                })
                .collect(),
            ..Board::default()
        };
        let (result, notes) = check(&board);
        assert!(result.complete, "{notes:?}");
        assert!(notes.is_empty());
    }

    fn via(diameter: f64, drill: f64) -> CopperItem {
        CopperItem::Via {
            protection: Default::default(),
            at: Point { x: 0.0, y: 0.0 },
            diameter,
            drill,
            layers: None,
            net: Some("A".into()),
            tented: [None; 2],
            mask_expansion: [None; 2],
        }
    }

    fn pad(shapes: Vec<Contour>, hole: Option<Hole>, plated: bool) -> CopperItem {
        CopperItem::PolygonPad {
            number: None,
            layer: 2,
            at: Point { x: 0.0, y: 0.0 },
            shapes,
            bottom: None,
            inner: vec![],
            hole,
            plated,
            net: Some("A".into()),
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        }
    }

    fn through_board() -> Board {
        let mut layers = layers();
        let mut all = layers[0].clone();
        all.side = None;
        layers.push(all);
        Board {
            layers,
            ..Board::default()
        }
    }

    fn circle(diameter: f64) -> Contour {
        Hole::Round { diameter }.outline(Point { x: 0.0, y: 0.0 }, 0.0)
    }

    /// A custom pad whose 0.8 hole lies inside its 1.6 anchor and across the edge of a second
    /// shape: one pad, one net, and nothing left unchecked. An unplated hole has no barrel to say
    /// so, and is still not judged.
    #[test]
    fn a_hole_inside_one_shape_of_a_custom_pad_may_cross_another() {
        for plated in [true, false] {
            let mut board = through_board();
            let crossing = Hole::Round { diameter: 0.8 }.outline(Point { x: 0.4, y: 0.0 }, 0.0);
            board.copper.push(pad(
                vec![circle(1.6), crossing],
                Some(Hole::Round { diameter: 0.8 }),
                plated,
            ));
            let (result, notes) = check(&board);
            assert_eq!(result.complete, plated, "{notes:?}");
            if plated {
                assert_eq!(result.nets.get("A"), Some(&1));
            }
        }
    }

    #[test]
    fn many_tracks_inside_a_large_outline_check_quickly() {
        // 100 rows of 40 tracks, joined end to end into one island per row, over one area
        // on the same layer whose boundary has 200,000 edges: asking whether the area holds a
        // track must not cost all of them.
        let mut copper = Vec::new();
        for row in 0..100 {
            for column in 0..40 {
                let (x, y) = (f64::from(column) * 2.0, f64::from(row) * 2.0);
                copper.push(CopperItem::Track {
                    layer: 0,
                    from: Point { x, y },
                    to: Point { x: x + 2.0, y },
                    width: 0.3,
                    net: Some(format!("N{row}")),
                });
            }
        }
        let corner = |i: u32| {
            let along = f64::from(i) * 0.001;
            // A saw edge below the tracks, then one point far above them on each side.
            Point {
                x: -50.0 + along,
                y: if i.is_multiple_of(2) { -5.0 } else { -5.1 },
            }
        };
        let mut points: Vec<Point> = (0..200_000).map(corner).collect();
        points.push(Point { x: 150.0, y: 300.0 });
        points.push(Point { x: -50.0, y: 300.0 });
        let segments = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(from, to)| Segment::Line {
                from: *from,
                to: *to,
            })
            .collect();
        copper.push(CopperItem::Region {
            layer: 0,
            net: None,
            contour: Contour { segments },
            holes: Vec::new(),
        });
        let board = Board {
            layers: layers(),
            copper,
            ..Board::default()
        };
        let start = std::time::Instant::now();
        let (result, notes) = check(&board);
        let elapsed = start.elapsed();
        assert!(result.complete, "{notes:?}");
        // The area joins every row, so each net is one island and all are shorted together.
        assert_eq!(result.nets.len(), 100);
        assert!(result.nets.values().all(|&n| n == 1));
        assert_eq!(result.shorts.len(), 1);
        // A build without optimizations runs about ten times slower.
        let limit = if cfg!(debug_assertions) { 20.0 } else { 2.0 };
        assert!(elapsed.as_secs_f64() < limit, "took {elapsed:?}");
    }

    #[test]
    fn implied_plane_lands_touch_nothing_but_their_barrel() {
        for use_pad in [false, true] {
            for reverse in [false, true] {
                // A's islands: the plane of net A joins the hole only when it reaches the barrel;
                // a plane it does not reach is region copper alone, counted apart.
                for (kind, explicit, net, clearance, short, a_islands) in [
                    (LayerKind::Plane, false, Some("B"), 1.4, false, 1),
                    (LayerKind::Plane, false, Some("B"), 0.6, true, 1),
                    (LayerKind::Plane, false, Some("A"), 1.4, false, 1),
                    (LayerKind::Plane, false, Some("A"), 0.6, false, 1),
                    (LayerKind::Plane, false, None, 1.4, false, 1),
                    (LayerKind::Copper, false, Some("B"), 1.4, true, 1),
                    (LayerKind::Plane, true, Some("B"), 1.4, true, 1),
                    (LayerKind::Plane, true, Some("A"), 1.4, false, 1),
                ] {
                    if explicit && !use_pad {
                        continue;
                    }
                    let mut board = through_board();
                    board.layers[0].kind = kind;
                    let mut item = if use_pad {
                        pad(vec![circle(1.6)], Some(Hole::Round { diameter: 0.8 }), true)
                    } else {
                        via(1.6, 0.8)
                    };
                    if explicit {
                        if let CopperItem::PolygonPad { inner, .. } = &mut item {
                            inner.push((0, vec![circle(1.6)]));
                        }
                    }
                    board.copper = vec![
                        item,
                        CopperItem::Region {
                            layer: 0,
                            contour: circle(6.0),
                            holes: vec![circle(clearance)],
                            net: net.map(str::to_owned),
                        },
                    ];
                    if reverse {
                        board.copper.reverse();
                    }
                    let (result, notes) = check(&board);
                    assert!(result.complete, "{notes:?}");
                    assert_eq!(!result.shorts.is_empty(), short, "{notes:?}");
                    assert_eq!(result.nets.get("A"), Some(&a_islands), "{notes:?}");
                    let apart = kind == LayerKind::Plane
                        && !explicit
                        && net == Some("A")
                        && clearance > 0.8;
                    assert_eq!(result.isolated.get("A"), apart.then_some(&1), "{notes:?}");
                }
            }
        }
    }

    /// A plane read without its net: it clears A's barrel, and B's barrel runs into it.
    #[test]
    fn an_unnamed_plane_does_not_join_the_nets_it_clears() {
        let mut board = through_board();
        board.layers[0].kind = LayerKind::Plane;
        let mut other = via(1.6, 0.8);
        if let CopperItem::Via { at, net, .. } = &mut other {
            *at = Point { x: 2.0, y: 0.0 };
            *net = Some("B".into());
        }
        board.copper = vec![
            via(1.6, 0.8),
            other,
            CopperItem::Region {
                layer: 0,
                contour: circle(10.0),
                holes: vec![circle(1.4)],
                net: None,
            },
        ];
        let (result, notes) = check(&board);
        assert!(result.complete, "{notes:?}");
        assert!(result.shorts.is_empty(), "{notes:?}");
        assert_eq!(result.nets.get("A"), Some(&1));
        assert_eq!(result.nets.get("B"), Some(&1));
    }

    #[test]
    fn empty_pad_layers_and_ringless_holes_are_known_geometry() {
        for plated in [false, true] {
            for shapes in [vec![], vec![circle(0.8)], vec![circle(0.6)]] {
                let mut board = through_board();
                board
                    .copper
                    .push(pad(shapes, Some(Hole::Round { diameter: 0.8 }), plated));
                let (result, notes) = check(&board);
                assert!(result.complete, "{notes:?}");
                assert_eq!(result.nets.get("A"), if plated { Some(&1) } else { None });
            }
        }
        let mut board = through_board();
        board.copper.push(pad(vec![], None, false));
        let (result, notes) = check(&board);
        assert!(result.complete);
        assert!(result.nets.is_empty());
        assert!(notes.is_empty());
        for diameter in [0.8, 0.6] {
            board.copper = vec![via(diameter, 0.8)];
            for layer in 0..2 {
                board.copper.push(CopperItem::Track {
                    layer,
                    from: Point { x: 0.0, y: 0.0 },
                    to: Point { x: 2.0, y: 0.0 },
                    width: 0.2,
                    net: Some("A".into()),
                });
            }
            let (result, notes) = check(&board);
            assert!(result.complete, "{notes:?}");
            assert_eq!(result.nets.get("A"), Some(&1));
        }
    }

    #[test]
    fn refusals_name_the_cause_without_file_read_errors() {
        let mut board = through_board();
        for (item, reason) in [
            (via(0.8, 0.0), "a via has an invalid hole"),
            (
                CopperItem::Region {
                    layer: 0,
                    contour: Contour { segments: vec![] },
                    holes: vec![],
                    net: Some("A".into()),
                },
                "a contour has fewer than three points",
            ),
        ] {
            board.copper = vec![item];
            let (result, notes) = check(&board);
            assert_eq!(result, Connectivity::default());
            assert_eq!(notes.len(), 1);
            assert_eq!(
                notes[0].message,
                format!("Copper connectivity was not checked: {reason}")
            );
        }
        let mut budget = Budget {
            point_work: false,
            vertices: MAX_VERTICES,
            work: MAX_WORK,
            max_vertices: MAX_VERTICES,
            max_work: MAX_WORK,
        };
        assert_eq!(
            budget.work(1),
            Err("more than 20,000,000 contact work units")
        );
        assert_eq!(
            budget.ring(&circle(1.0)),
            Err("more than 1,000,000 curve points")
        );
    }

    #[test]
    fn a_same_net_spoke_joins_a_plane_hole_only_at_its_barrel() {
        // The barrel is 0.8 across and the implied land 1.6: a spoke from 0.65 reaches only the
        // land, which is not copper; one from 0.35 reaches the barrel.
        for (start, a_islands) in [(0.65, 2), (0.35, 1)] {
            let mut board = through_board();
            board.layers[0].kind = LayerKind::Plane;
            board.copper = vec![
                via(1.6, 0.8),
                CopperItem::Region {
                    layer: 0,
                    contour: circle(6.0),
                    holes: vec![circle(2.0)],
                    net: Some("A".into()),
                },
                CopperItem::Track {
                    layer: 0,
                    from: Point { x: start, y: 0.0 },
                    to: Point { x: 1.2, y: 0.0 },
                    width: 0.1,
                    net: Some("A".into()),
                },
            ];
            let (result, notes) = check(&board);
            assert!(result.complete, "{notes:?}");
            assert_eq!(result.nets.get("A"), Some(&a_islands), "{start}");
            assert!(result.shorts.is_empty(), "{notes:?}");
        }
    }

    #[test]
    fn plain_pads_can_have_zero_size_or_only_a_barrel() {
        for plated in [false, true] {
            for size in [0.0, 0.6, 0.8] {
                let mut board = through_board();
                board.copper.push(CopperItem::Pad {
                    number: None,
                    layer: 2,
                    at: Point { x: 0.0, y: 0.0 },
                    shape: crate::PadShape::Round,
                    size_x: size,
                    size_y: size,
                    rotation_deg: 0.0,
                    bottom: None,
                    inner: vec![(1, vec![])],
                    hole: Some(Hole::Round { diameter: 0.8 }),
                    plated,
                    net: Some("A".into()),
                    owner: None,
                    tented: [None; 2],
                    mask_expansion: [None; 2],
                });
                let (result, notes) = check(&board);
                assert!(result.complete, "{notes:?}");
                assert_eq!(result.nets.get("A"), if plated { Some(&1) } else { None });
            }
        }
    }

    #[test]
    fn a_partial_drill_withholds_findings_instead_of_using_an_invalid_ring() {
        let mut board = through_board();
        board.copper.push(pad(
            vec![Hole::Round { diameter: 0.8 }.outline(Point { x: 0.3, y: 0.0 }, 0.0)],
            Some(Hole::Round { diameter: 0.8 }),
            true,
        ));
        let (result, notes) = check(&board);
        assert_eq!(result, Connectivity::default());
        assert_eq!(
            notes[0].message,
            "Copper connectivity was not checked: a drill partly crosses its land boundary"
        );
    }
}
