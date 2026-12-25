//! Copper layer names, copper pours, and unplated holes, from the vendored `layer_ref.ts`,
//! `brep.ts`, `pcb_copper_pour.ts`, and `pcb_hole.ts`.
use super::beyond::{Lost, Tally};
use super::growth::Growth;
use super::shapes::chords_within;
use super::{
    bare_graphic, extras, full_circle, loose, loss, mask, one_turn, polygon, serialized, side,
    transform, SAME_POINT,
};
use dutchman_board_core::{Disposition, Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The inner layer names the definitions list, from the top down.
pub(super) const INNER: [&str; 8] = [
    "inner1", "inner2", "inner3", "inner4", "inner5", "inner6", "inner7", "inner8",
];
/// One edge of a ring turns at most this many degrees: a quarter turn, with room for the last
/// digits. A quarter that was read back from a file would become two edges without it.
const MAX_TURN: f64 = 90.0 + 1e-6;
/// Chords for one curve when we test whether two contours cross.
const CROSSING_SAMPLES: usize = 64;
/// The most chords of one arc for that test, and how far they may lie from it in millimeters.
const MOST_SAMPLES: usize = 1024;
const CROSSING_REACH: f64 = 0.0005;
/// The most chords of one region that we join.
const MOST_CHORDS: f64 = 1_000_000.0;

/// A layer ID and its name in the target.
pub(super) type Named<'a> = (&'a str, &'static str);

/// The board's copper layers and their names in the target.
pub(super) struct Copper<'a> {
    pub(super) board: &'a Board,
    /// Layer ID and name: the top, the bottom, then the inner layers from the top down.
    names: Vec<Named<'a>>,
    /// The same names by layer ID.
    by_id: BTreeMap<&'a str, &'static str>,
    /// Every copper layer ID from the top down; empty when the strata do not give the order.
    order: Vec<&'a str>,
    /// The place of each layer in `order`.
    places: BTreeMap<&'a str, usize>,
    /// The first layer of the top and of the bottom.
    outer: [Option<&'a str>; 2],
    /// The inner copper layers of the stack below `inner8`, from the top down. The target has no
    /// name for them.
    beyond: Vec<&'a str>,
    /// The inner copper layers that the stack does not have, with the number of objects on each.
    outside: BTreeMap<&'a str, u64>,
    /// Whether the board element says that vias are plugged, which every via of the board is.
    pub(super) plugged: bool,
}

impl<'a> Copper<'a> {
    /// Outer layers are named by their side. Inner layers are named only when the strata give
    /// their order; the order of their IDs means nothing. An inner layer that the strata do not
    /// list has no name, and takes none from the others.
    pub(super) fn new(board: &'a Board) -> Self {
        let copper = |l: &&Layer| l.kind == LayerKind::Copper;
        let mut names: Vec<_> = board
            .layers
            .iter()
            .filter(|(_, l)| copper(l))
            .filter_map(|(id, l)| Some((id.as_str(), side(l.side)?)))
            .collect();
        names.sort_by_key(|(_, name)| *name == "bottom");
        let stack: Vec<(&str, Side)> = board
            .stackup
            .iter()
            .flat_map(|s| &s.strata)
            .filter_map(|s| {
                let id = s.layer.as_ref()?;
                let layer = board.layers.get(id).filter(copper)?;
                Some((id.as_str(), layer.side))
            })
            .collect();
        let mut order = Vec::new();
        let mut beyond = Vec::new();
        if let [(_, Side::Top), inner @ .., (_, Side::Bottom)] = stack.as_slice() {
            let listed: BTreeSet<&str> = inner.iter().map(|(id, _)| *id).collect();
            let internal = inner.iter().all(|(_, side)| *side == Side::Internal);
            if internal && listed.len() == inner.len() {
                names.extend(inner.iter().map(|(id, _)| *id).zip(INNER));
                order = stack.iter().map(|(id, _)| *id).collect();
                beyond = inner.iter().skip(INNER.len()).map(|(id, _)| *id).collect();
            }
        }
        let by_id = names.iter().copied().collect();
        // A pad asks for each of its layers, so none of these questions may search a list.
        let places = order.iter().enumerate().map(|(at, id)| (*id, at)).collect();
        let first = |side: &str| names.iter().find(|(_, name)| *name == side).map(|n| n.0);
        let outer = [first("top"), first("bottom")];
        let outside = if order.is_empty() {
            BTreeMap::new()
        } else {
            copper_outside_stack(board)
        };
        Copper {
            board,
            names,
            by_id,
            order,
            places,
            outer,
            beyond,
            outside,
            plugged: false,
        }
    }

    /// The name of a copper layer of the stack. Unlike [`Copper::name`] it also names a plane
    /// with negative polarity, where a rule about an area still holds.
    pub(super) fn stack_name(&self, id: &str) -> Option<&'static str> {
        self.by_id.get(id).copied()
    }

    /// Whether this copper layer has a name in the target.
    pub(super) fn is_listed(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }

    /// Whether this is an inner copper layer of the stack that the target cannot name.
    pub(super) fn is_beyond(&self, id: &str) -> bool {
        // The outer layers of the stack and `inner1` to `inner8` have a name.
        self.places.contains_key(id) && !self.by_id.contains_key(id)
    }

    /// The inner copper layers of the stack that the target cannot name, from the top down.
    pub(super) fn beyond(&self) -> &[&'a str] {
        &self.beyond
    }

    /// The board layer where the layer `id` of a part's footprint lies. A footprint is described
    /// as if it were on the top, so for a part on the bottom (`bottom`) the copper layers change
    /// places, the inner ones too. Without the order of the strata only the outer two can.
    pub(super) fn placed<'b>(&'b self, id: &'b str, bottom: bool) -> &'b str {
        if !bottom {
            return id;
        }
        if let Some(at) = self.places.get(id) {
            let mirrored = self.order.len().checked_sub(at.saturating_add(1));
            let found = mirrored.and_then(|at| self.order.get(at));
            return found.copied().unwrap_or(id);
        }
        let [top, bottom] = self.outer;
        let other = match self.by_id.get(id) {
            Some(&"top") => bottom,
            Some(&"bottom") => top,
            _ => None,
        };
        other.unwrap_or(id)
    }

    /// The name in the target of the layer where the layer `id` of a part's footprint lies.
    pub(super) fn placed_name(&self, id: &str, bottom: bool) -> Option<&'static str> {
        match self.name(id) {
            Some("top") if bottom => Some("bottom"),
            Some("bottom") if bottom => Some("top"),
            _ => self.name(self.placed(id, bottom)),
        }
    }

    /// Whether the strata give the order of the copper layers.
    pub(super) fn has_order(&self) -> bool {
        !self.order.is_empty()
    }

    /// Whether this is an inner copper layer that the stack does not have.
    pub(super) fn is_outside(&self, id: &str) -> bool {
        self.outside.contains_key(id)
    }

    /// How many copper layers one pad or via may look at.
    pub(super) fn named(&self) -> u64 {
        self.names.len().max(self.order.len()) as u64
    }

    /// How many copper layers the board has: those of the stack, or every one with a side when the
    /// strata do not give the order.
    pub(super) fn count(&self) -> usize {
        if !self.order.is_empty() {
            return self.order.len();
        }
        // A layer without a side is not known to be a layer of the stack.
        let layers = self.board.layers.values();
        layers
            .filter(|l| l.kind == LayerKind::Copper && l.side != Side::None)
            .count()
    }

    /// Notes each inner copper layer that has copper and is not in the stack, with the number of
    /// objects on it.
    pub(super) fn outside_stack(&self, path: &str, notes: &mut Vec<Note>) {
        for (&id, &count) in &self.outside {
            if count == 0 {
                continue;
            }
            let layer = self.board.layers.get(id);
            let name = layer.and_then(|l| l.name.as_deref()).unwrap_or(id);
            let mut note = Note::new(
                "target.feature_dropped",
                Stage::Encode,
                format!(
                    "The stack of the board does not have the inner copper layer {name:?}, so the \
                     copper of {count} object(s) on it is left out"
                ),
            )
            .with_path(object_path(path, "layers", id));
            note.count = count;
            notes.push(note);
        }
    }

    /// The named copper layers from `start` down to `end`, and whether that is the whole stack.
    /// `None` when the order or the name of an end is unknown, or `end` is not below `start`. A
    /// layer in between without a name is not in the list.
    pub(super) fn between(&self, start: &str, end: &str) -> Option<(Vec<Named<'a>>, bool)> {
        let (from, to) = (*self.places.get(start)?, *self.places.get(end)?);
        if from >= to || !self.is_listed(start) || !self.is_listed(end) {
            return None;
        }
        let layers: Vec<_> = self
            .order
            .get(from..=to)?
            .iter()
            .filter_map(|id| self.by_id.get_key_value(id).map(|(l, n)| (*l, *n)))
            .collect();
        let whole = from == 0 && to.checked_add(1) == Some(self.order.len());
        Some((layers, whole))
    }

    pub(super) fn is_copper(&self, id: &str) -> bool {
        self.board
            .layers
            .get(id)
            .is_some_and(|l| l.kind == LayerKind::Copper)
    }

    /// Whether a layer is copper with a known side, and not one that the stack does not have.
    pub(super) fn in_stack(&self, id: &str) -> bool {
        self.is_copper(id) && !self.outside.contains_key(id) && !self.is_unsided(id)
    }

    /// Whether a layer is copper whose side is not known. Its copper is written nowhere else.
    pub(super) fn is_unsided(&self, id: &str) -> bool {
        self.is_copper(id)
            && self
                .board
                .layers
                .get(id)
                .is_some_and(|l| l.side == Side::None)
    }

    /// Notes each layer a padstack draws that its element does not hold: a layer that is not
    /// copper, one the element does not list, and one whose shape is not `ring`. `layers` are the
    /// element's layers, and `bottom` is for a bottom-side part.
    pub(super) fn unheld(
        &self,
        padstack: &Padstack,
        ring: &Shape,
        layers: &[&str],
        bottom: bool,
        path: &str,
        notes: &mut Vec<Note>,
    ) {
        for (id, drawn) in &padstack.layers {
            // The layers the target cannot name have their own notes.
            if self.is_beyond(self.placed(id, bottom)) {
                continue;
            }
            let LayerShape::Shape {
                shape,
                offset,
                rotation,
            } = drawn
            else {
                continue;
            };
            let listed = self.is_copper(id)
                && self
                    .placed_name(id, bottom)
                    .is_some_and(|name| layers.contains(&name));
            let turned = *rotation != 0.0 && !matches!(shape, Shape::Circle { .. });
            if !listed || shape != ring || *offset != Point::default() || turned {
                loss(notes, &object_path(path, "padstack/layers", id));
            }
        }
    }

    /// Notes that a through pad or via lists an outer layer its padstack does not mention.
    pub(super) fn assumed(&self, padstack: &Padstack, path: &str, notes: &mut Vec<Note>) {
        let stated = |id: &str| padstack.layers.contains_key(id);
        let mut outer = self
            .names
            .iter()
            .filter(|(_, name)| matches!(*name, "top" | "bottom"));
        if outer.any(|(id, _)| !stated(id)) {
            let message = "An outer layer the padstack does not mention is listed with the same \
                           copper as the others";
            notes.push(
                Note::new("source.recovery_applied", Stage::Encode, message)
                    .with_disposition(Disposition::Substituted)
                    .with_path(format!("{path}/padstack/layers")),
            );
        }
    }

    /// The name of a layer whose drawn shapes are copper. On a negative plane they are gaps.
    pub(super) fn name(&self, id: &str) -> Option<&'static str> {
        if self.board.layers.get(id)?.polarity == Some(Polarity::Negative) {
            return None;
        }
        self.by_id.get(id).copied()
    }

    /// The inner copper layers that have a name, from the top down.
    pub(super) fn inner(&self) -> impl Iterator<Item = Named<'a>> + '_ {
        let names = self.names.iter().copied();
        names.filter(|(_, name)| !matches!(*name, "top" | "bottom"))
    }

    /// The layers a through pad or via has copper on. The outer ends of the barrel count unless
    /// the padstack says they have none; an inner layer counts only when the padstack says so, or
    /// when it is in `joined`: copper of the same net reaches the hole there.
    pub(super) fn through(
        &self,
        padstack: &Padstack,
        bottom: bool,
        joined: &[&str],
    ) -> Vec<&'static str> {
        let has = |shape: Option<&LayerShape>| matches!(shape, Some(LayerShape::Shape { .. }));
        let mut outer = Vec::new();
        let mut inner = Vec::new();
        for (id, name) in &self.names {
            match *name {
                "top" | "bottom" => {
                    let shape = padstack.layers.get(*id);
                    if has(shape) || shape.is_none() {
                        outer.push(match *name {
                            "top" if bottom => "bottom",
                            "bottom" if bottom => "top",
                            name => name,
                        });
                    }
                }
                name => {
                    // The padstack's layer that lies on this one.
                    let on = self.placed(id, bottom);
                    // On a negative plane, a drawn shape is a gap.
                    let drawn = has(padstack.layers.get(on)) && self.name(id).is_some();
                    if drawn || joined.contains(&name) {
                        inner.push(name);
                    }
                }
            }
        }
        outer.sort_by_key(|name| *name == "bottom");
        outer.append(&mut inner);
        outer
    }
}

/// A closed contour as ring vertices, traversed against its own direction: the target wants
/// outer rings clockwise and inner rings counterclockwise, the model has the opposite. A
/// vertex's `bulge` is the tangent of a quarter of the sweep of the edge that starts there,
/// positive when counterclockwise. `None` for any curve but lines, arcs, and circles.
fn ring(path: &[CurveUse], split: usize) -> Option<Vec<(Point, f64)>> {
    let mut vertices: Vec<(Point, f64)> = Vec::new();
    let mut end: Option<Point> = None;
    for piece in path.iter().rev() {
        let (a, b) = piece.effective_interval()?;
        let (from, to) = if piece.reversed { (a, b) } else { (b, a) };
        let turn = (to - from)
            * match piece.curve {
                Curve::Line { .. } => 0.0,
                Curve::Arc { sweep, .. } => sweep,
                Curve::Circle { .. } => 360.0,
                _ => return None,
            };
        let count = if turn == 0.0 {
            1
        } else {
            // A valid sweep is at most a full turn, so this is a handful of edges.
            ((turn.abs() / MAX_TURN).ceil().clamp(1.0, 5.0) as usize).saturating_mul(split)
        };
        let start = piece.curve.point_at(from)?;
        // Ends that only nearly meet keep both points, so no arc is pulled off its circle.
        if let Some(end) = end.filter(|end| end.distance(start) > SAME_POINT) {
            vertices.push((end, 0.0));
        }
        let bulge = (turn / count as f64 / 4.0).to_radians().tan();
        for i in 0..count {
            let t = from + (to - from) * (i as f64 / count as f64);
            vertices.push((piece.curve.point_at(t)?, bulge));
        }
        end = Some(piece.curve.point_at(to)?);
    }
    let first = vertices.first()?.0;
    if let Some(end) = end.filter(|end| end.distance(first) > SAME_POINT) {
        vertices.push((end, 0.0));
    }
    Some(vertices)
}

/// The vertices of a ring, each with the bulge of the edge that starts there.
type Ring = Vec<(Point, f64)>;

/// A ring with at least three vertices.
fn whole_ring(path: &[CurveUse], work: &mut WorkMeter) -> Result<Option<Ring>, Refusal> {
    let vertices = match ring(path, 1) {
        // An arc and its chord are two edges; half arcs make three or more.
        Some(few) if few.len() < 3 => ring(path, 2),
        other => other,
    };
    let Some(vertices) = vertices.filter(|v| v.len() >= 3) else {
        return Ok(None);
    };
    work.spend(vertices.len() as u64)?;
    Ok(Some(vertices))
}

fn vertex((p, bulge): &(Point, f64)) -> Value {
    if *bulge == 0.0 {
        json!({"x":p.x,"y":p.y})
    } else {
        json!({"x":p.x,"y":p.y,"bulge":bulge})
    }
}

/// The shape of one pour.
enum Drawn {
    Polygon(Vec<Point>),
    Brep { outer: Ring, inner: Vec<Ring> },
}

impl Drawn {
    /// The shape fields of the element that will stand at `place`. Its points are kept as text: as
    /// JSON values they would take many times that room.
    fn element(&self, place: usize, growth: &mut Growth) -> Result<Value, Refusal> {
        Ok(match self {
            Drawn::Polygon(points) => {
                growth.points(place, "points", points)?;
                json!({"type":"pcb_copper_pour","shape":"polygon","points":[]})
            }
            Drawn::Brep { outer, inner } => {
                let mut list = Vec::new();
                for v in outer {
                    growth.entry(&mut list, &vertex(v))?;
                }
                growth.keep(place, "vertices", list);
                let mut rings = Vec::new();
                for ring in inner {
                    let around = ("{\"vertices\":[", "]}");
                    growth.contour(&mut rings, around, ring.iter().map(vertex))?;
                }
                growth.keep(place, "inner_rings", rings);
                json!({"type":"pcb_copper_pour","shape":"brep","brep_shape":{"outer_ring":{"vertices":[]},"inner_rings":[]}})
            }
        })
    }
}

/// The pours of one region: the region itself, or the pieces of its copper.
struct Shapes {
    drawn: Vec<Drawn>,
    /// Whether crossing contours were joined, so the pours do not follow them one by one.
    joined: bool,
    /// The largest distance of a written chord from its arc.
    deviation: Option<f64>,
}

fn pours_of(region: &Region, work: &mut WorkMeter) -> Result<Option<Shapes>, Refusal> {
    let Some(whole) = pour(region, work)? else {
        return Ok(None);
    };
    // Rings that cross have no single meaning, so we join them first.
    if !region.holes.is_empty() && contours_cross(region, work)? {
        return joined(region, work);
    }
    Ok(Some(Shapes {
        drawn: vec![whole],
        joined: false,
        deviation: None,
    }))
}

/// The corners of a polygon, and how far its edges lie from the arcs they stand for.
type Chorded = (Vec<Point>, Option<f64>);

/// A closed contour as a polygon, and how far its chords lie from its arcs. The chords of one
/// contour change its area by less than 0.001 mm2.
fn chords(path: &[CurveUse], work: &mut WorkMeter) -> Result<Option<Chorded>, Refusal> {
    let turn = |used: &CurveUse| {
        let (a, b) = used.effective_interval()?;
        match used.curve {
            Curve::Arc { radius, sweep, .. } => Some(Some((radius, (sweep * (b - a)).abs()))),
            Curve::Circle { radius, .. } => Some(Some((radius, (360.0 * (b - a)).abs()))),
            Curve::Line { .. } => Some(None),
            _ => None,
        }
    };
    let length: f64 = path
        .iter()
        .filter_map(|used| turn(used).flatten())
        .map(|(radius, sweep)| radius * sweep.to_radians())
        .sum();
    let sagitta = (0.0012 / length.max(SAME_POINT)).clamp(1e-7, 0.0002);
    let mut points: Vec<Point> = Vec::new();
    let mut deviation: Option<f64> = None;
    for used in path {
        let Some(turn) = turn(used) else {
            return Ok(None);
        };
        let count = turn.map_or(1.0, |(radius, sweep)| {
            let step = 2.0 * (1.0 - sagitta / radius).max(0.0).acos();
            (sweep / step.to_degrees().min(45.0)).ceil().max(1.0)
        });
        if !count.is_finite() || count > MOST_CHORDS {
            return Ok(None);
        }
        work.spend(count as u64)?;
        if let Some((radius, sweep)) = turn {
            let quarter = (sweep / count / 4.0).to_radians().sin();
            let away = 2.0 * radius * quarter * quarter;
            deviation = Some(deviation.map_or(away, |d| d.max(away)));
        }
        for p in used.sample(count as usize) {
            if points.last().is_none_or(|l| l.distance(p) > SAME_POINT) {
                points.push(p);
            }
        }
    }
    if points.len() > 1
        && matches!((points.first(), points.last()), (Some(a), Some(b)) if a.distance(*b) <= SAME_POINT)
    {
        points.pop();
    }
    Ok(Some((points, deviation)))
}

/// The pieces of the copper of a region whose contours cross.
fn joined(region: &Region, work: &mut WorkMeter) -> Result<Option<Shapes>, Refusal> {
    let mut contours = Vec::with_capacity(region.holes.len() + 1);
    let mut deviation: Option<f64> = None;
    let mut total = 0usize;
    for path in std::iter::once(&region.outer).chain(&region.holes) {
        let Some((points, away)) = chords(path, work)? else {
            return Ok(None);
        };
        total = total.saturating_add(points.len());
        if total as f64 > MOST_CHORDS {
            return Ok(None);
        }
        deviation = away.map_or(deviation, |a| Some(deviation.map_or(a, |d| d.max(a))));
        contours.push(points);
    }
    let Some(pieces) = merge_contours(&contours, None, work)? else {
        return Ok(None);
    };
    let points = |ring: &MergedRing| match ring {
        MergedRing::Input(i) => contours.get(*i).cloned().unwrap_or_default(),
        MergedRing::Traced(points) => points.clone(),
    };
    let drawn: Vec<Drawn> = pieces
        .iter()
        .map(|piece| {
            let outer = points(&piece.outer);
            if piece.holes.is_empty() {
                return Drawn::Polygon(outer);
            }
            // The target wants outer rings clockwise and inner rings counterclockwise.
            let ring = |points: Vec<Point>| -> Ring {
                points.into_iter().rev().map(|p| (p, 0.0)).collect()
            };
            Drawn::Brep {
                outer: ring(outer),
                inner: piece.holes.iter().map(|h| ring(points(h))).collect(),
            }
        })
        .collect();
    Ok((!drawn.is_empty()).then_some(Shapes {
        drawn,
        joined: true,
        deviation,
    }))
}

/// The shape of a pour: a polygon for straight edges without holes, else a boundary
/// representation. `None` when the definitions have no exact form for the region.
fn pour(region: &Region, work: &mut WorkMeter) -> Result<Option<Drawn>, Refusal> {
    // The definitions name no fill rule for a contour that crosses itself.
    if region.fill_rule.is_some() {
        return Ok(None);
    }
    if region.holes.is_empty() {
        if let Some(points) = polygon(&region.outer) {
            return Ok(Some(Drawn::Polygon(points)));
        }
    }
    let Some(outer) = whole_ring(&region.outer, work)? else {
        return Ok(None);
    };
    let mut inner = Vec::new();
    for hole in &region.holes {
        let Some(hole) = whole_ring(hole, work)? else {
            return Ok(None);
        };
        inner.push(hole);
    }
    Ok(Some(Drawn::Brep { outer, inner }))
}

/// Millimeters: a hole this far past the outline is cut into it, not written as a ring of its own.
const PAST_OUTLINE: f64 = 0.001;

/// Whether two different contours of one region cross, or a hole leaves the outline or lies wholly
/// on it, tested on fine chords. Only chords that lie close together are tested against each other.
fn contours_cross(region: &Region, work: &mut WorkMeter) -> Result<bool, Refusal> {
    let mut chords: Vec<(Point, Point)> = Vec::new();
    let mut boxes: Vec<(usize, Bounds)> = Vec::new();
    let mut contours: Vec<Vec<Point>> = vec![Vec::new(); region.holes.len() + 1];
    for (i, path) in std::iter::once(&region.outer)
        .chain(&region.holes)
        .enumerate()
    {
        for used in path {
            let parts = if matches!(used.curve, Curve::Line { .. }) {
                1
            } else {
                // On a large arc, more: contours that cross by a little cross there too.
                CROSSING_SAMPLES.max(chords_within(&used.curve, CROSSING_REACH, MOST_SAMPLES))
            };
            work.spend(parts as u64)?;
            let points = used.sample(parts);
            for (a, b) in points.iter().zip(points.iter().skip(1)) {
                chords.push((*a, *b));
                if let Some(contour) = contours.get_mut(i) {
                    contour.push(*a);
                }
                boxes.push((i, Bounds::around([*a, *b])));
            }
        }
    }
    let found = contours_meet(
        &boxes,
        work,
        |i, j| matches!((chords.get(i), chords.get(j)), (Some((a, b)), Some((c, d))) if segments_cross(*a, *b, *c, *d)),
    )?;
    Ok(found || holes_leave_outline(&contours, PAST_OUTLINE, work)?)
}

pub(super) fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |o: Point, p: Point, q: Point| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let opposite = |s: f64, t: f64| (s > 0.0 && t < 0.0) || (s < 0.0 && t > 0.0);
    opposite(side(a, b, c), side(a, b, d)) && opposite(side(c, d, a), side(c, d, b))
}

/// The drawn solder mask openings that are filled areas without a stroke, by whether they are on
/// the top and by their numbers of outer edges and holes, so that each pour is compared with few.
type Openings<'a> = BTreeMap<(bool, usize, usize), Vec<(&'a str, &'a Graphic)>>;

fn openings(board: &Board) -> Openings<'_> {
    let mut found = Openings::new();
    for (id, g) in &board.graphics {
        let top = match board.layers.get(&g.layer).map(|l| (l.kind, l.side)) {
            Some((LayerKind::SolderMask, Side::Top)) => true,
            Some((LayerKind::SolderMask, Side::Bottom)) => false,
            _ => continue,
        };
        let GraphicGeometry::Area { region } = &g.geometry else {
            continue;
        };
        if g.filled == Some(true) && g.stroke.is_none() {
            let key = (top, region.outer.len(), region.holes.len());
            found.entry(key).or_default().push((id.as_str(), g));
        }
    }
    found
}

/// Writes copper regions, and the saved fills of zones that are current, as pours. A pour whose
/// outline and holes are those of a drawn solder mask opening over it is written as not covered
/// with mask. Returns the openings that are written this way.
pub(super) fn pours<'a>(
    copper: &Copper<'a>,
    bid: &str,
    tally: &mut Tally<'a>,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    (work, growth): (&mut WorkMeter, &mut Growth),
) -> Result<BTreeSet<&'a str>, Refusal> {
    let bp = board_path(bid);
    let openings = openings(copper.board);
    let mut exposed = BTreeSet::new();
    let mut write = |region: &Region,
                     (id, path): (String, &str),
                     layer: &str,
                     net: &NetRef,
                     growth: &mut Growth,
                     notes: &mut Vec<Note>|
     -> Result<bool, Refusal> {
        let Some(name) = copper.name(layer) else {
            return Ok(false);
        };
        let Some(shapes) = pours_of(region, work)? else {
            return Ok(false);
        };
        if shapes.joined {
            let message =
                "Outlines that cross are joined, and the copper becomes separate pieces. The \
             covered area is the same";
            notes
                .push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
            if let Some(deviation) = shapes.deviation {
                let message = "Circular arcs are written as chords where contours are joined";
                let mut note =
                    Note::new("geometry.approximated", Stage::Encode, message).with_path(path);
                note.method = Some("Uniform angular chords".into());
                note.error_bound = Some((deviation * 1e6).ceil() / 1e6);
                notes.push(note);
            }
        }
        for (k, drawn) in shapes.drawn.into_iter().enumerate() {
            let mut element = drawn.element(out.len(), growth)?;
            let piece = if k == 0 {
                id.clone()
            } else {
                format!("{id}/{k}")
            };
            set(&mut element, "pcb_copper_pour_id", json!(piece));
            set(&mut element, "layer", json!(name));
            // Joined pieces do not have the outline of the region.
            let key = (name == "top", region.outer.len(), region.holes.len());
            let over = openings
                .get(&key)
                .filter(|_| !shapes.joined && matches!(name, "top" | "bottom"));
            for (graphic, g) in over.into_iter().flatten() {
                work.spend(1)?;
                if !matches!(&g.geometry, GraphicGeometry::Area { region: r } if r == region) {
                    continue;
                }
                set(&mut element, "covered_with_solder_mask", json!(false));
                if exposed.insert(*graphic) {
                    let path = object_path(&bp, "graphics", graphic);
                    extras(
                        &bare_graphic(g),
                        &["layer", "geometry", "filled"],
                        &path,
                        notes,
                    );
                }
            }
            if let NetRef::Net { id } = net {
                set(
                    &mut element,
                    "source_net_id",
                    json!(format!("{bid}/nets/{id}")),
                );
            }
            out.push(element);
            growth.elements(out)?;
        }
        Ok(true)
    };
    for (id, c) in &copper.board.copper_regions {
        let path = object_path(&bp, "copper_regions", id);
        if copper.is_beyond(&c.layer) {
            tally.add(Lost::Area, path, Some(&c.net));
            continue;
        }
        for (i, region) in c.regions.iter().enumerate() {
            if !write(
                region,
                (format!("{path}/{i}"), &format!("{path}/regions/{i}")),
                &c.layer,
                &c.net,
                growth,
                notes,
            )? {
                loss(notes, &path);
                growth.report(notes)?;
            }
        }
        if matches!(c.net, NetRef::Unknown) {
            loss(notes, &format!("{path}/net"));
        }
        extras(
            &super::scan::copper_value(c),
            &["layer", "regions", "net"],
            &path,
            notes,
        );
        growth.report(notes)?;
    }
    for (id, zone) in &copper.board.zones {
        growth.report(notes)?;
        let path = object_path(&bp, "zones", id);
        let current = zone
            .fill
            .as_ref()
            .filter(|f| f.validity == FillValidity::Current);
        let mut written = false;
        if let Some(fill) = current {
            for layer in &zone.layers {
                growth.report(notes)?;
                let place = object_path(&path, "fill/regions", layer);
                if copper.is_beyond(layer) {
                    tally.add(Lost::Area, place, Some(&zone.net));
                    continue;
                }
                let Some(regions) = fill.regions.get(layer) else {
                    loss(notes, &format!("{path}/fill"));
                    continue;
                };
                for (i, region) in regions.iter().enumerate() {
                    let part = format!("{place}/{i}");
                    if write(
                        region,
                        (part.clone(), &part),
                        layer,
                        &zone.net,
                        growth,
                        notes,
                    )? {
                        written = true;
                    } else {
                        loss(notes, &part);
                        growth.report(notes)?;
                    }
                }
            }
        }
        let beyond = |layer: &String| copper.is_beyond(layer);
        if !written && current.is_some() && zone.layers.iter().all(beyond) {
            continue;
        }
        if !written {
            loss(notes, &path);
            continue;
        }
        notes.push(
            Note::new(
                "target.intent_flattened",
                Stage::Encode,
                "The zone's saved copper is kept as fixed shapes. Its outline and fill settings \
                 are missing, so you cannot fill it again",
            )
            .with_path(path.as_str()),
        );
        if matches!(zone.net, NetRef::Unknown) {
            loss(notes, &format!("{path}/net"));
        }
        extras(
            &super::scan::zone_value(zone),
            &["net", "layers", "boundary", "fill"],
            &path,
            notes,
        );
        extras(
            &zone
                .fill
                .as_ref()
                .map_or(Value::Null, super::scan::fill_value),
            &["validity", "regions"],
            &format!("{path}/fill"),
            notes,
        );
    }
    // The filled shapes of drawings on copper, which are on no net. `loose.rs` has said why a
    // shape on a layer without a name is left out.
    for (id, g) in &copper.board.graphics {
        let Some(region) = loose::filled(copper.board, g) else {
            continue;
        };
        if copper.name(&g.layer).is_none() {
            continue;
        }
        growth.report(notes)?;
        let path = object_path(&bp, "graphics", id);
        let net = NetRef::Unconnected;
        if !write(region, (path.clone(), &path), &g.layer, &net, growth, notes)? {
            loss(notes, &path);
            growth.report(notes)?;
        }
    }
    Ok(exposed)
}

/// Whether an angle is an odd number of quarter turns; `None` when it is no quarter turn.
pub(super) fn odd_quarter(angle: f64) -> Option<bool> {
    let angle = angle % 360.0;
    let quarters = (angle / 90.0).round();
    ((angle - quarters * 90.0).abs() <= SAME_POINT).then_some(quarters.rem_euclid(2.0) == 1.0)
}

/// The center, width, and height of a rectangle with sides along the axes.
pub(super) fn upright_rectangle(path: &[CurveUse]) -> Option<(Point, f64, f64)> {
    let points = polygon(path)?;
    let [a, b, c, d] = points.as_slice() else {
        return None;
    };
    let level = |p: &Point, q: &Point| (p.y - q.y).abs() <= SAME_POINT;
    let plumb = |p: &Point, q: &Point| (p.x - q.x).abs() <= SAME_POINT;
    let upright = (level(a, b) && plumb(b, c) && level(c, d) && plumb(d, a))
        || (plumb(a, b) && level(b, c) && plumb(c, d) && level(d, a));
    upright.then(|| {
        (
            Point::new((a.x + c.x) / 2.0, (a.y + c.y) / 2.0),
            (a.x - c.x).abs(),
            (a.y - c.y).abs(),
        )
    })
}

/// The center of an unplated through hole in the drill's own frame, and its element's shape
/// fields. `turn` is the frame's turn on the board; `flip` is for a bottom-side part.
fn hole(drill: &Drill, turn: f64, flip: bool) -> Option<(Point, Value)> {
    if drill.plating != Plating::Unplated
        || drill.span != DrillSpan::Through
        || drill.backdrill.is_some()
    {
        return None;
    }
    let turned = |own: f64| one_turn(turn, if flip { -own } else { own });
    let circle = |diameter: f64| json!({"hole_shape":"circle","hole_diameter":diameter});
    // The rectangle has no rotation field.
    let rectangle = |width: f64, height: f64, angle: f64| {
        let (w, h) = if odd_quarter(angle)? {
            (height, width)
        } else {
            (width, height)
        };
        Some(json!({"hole_shape":"rect","hole_width":w,"hole_height":h}))
    };
    let at_center = |shape: Value| Some((Point::default(), shape));
    match &drill.profile {
        DrillProfile::Round { diameter } => at_center(circle(*diameter)),
        DrillProfile::Slot { width, length, .. } if length - width <= SAME_POINT => {
            at_center(circle(*width))
        }
        DrillProfile::Slot {
            width,
            length,
            rotation,
        } => {
            let angle = turned(*rotation);
            at_center(if odd_quarter(angle) == Some(false) {
                json!({"hole_shape":"pill","hole_width":length,"hole_height":width})
            } else {
                json!({"hole_shape":"rotated_pill","hole_width":length,"hole_height":width,"ccw_rotation":angle})
            })
        }
        DrillProfile::Square { size, rotation } => {
            at_center(rectangle(*size, *size, turned(*rotation))?)
        }
        DrillProfile::Custom { region } if region.holes.is_empty() => {
            if let Some((center, radius)) = full_circle(&region.outer) {
                let diameter = 2.0 * radius;
                return diameter.is_finite().then(|| (center, circle(diameter)));
            }
            let (center, width, height) = upright_rectangle(&region.outer)?;
            Some((center, rectangle(width, height, turn)?))
        }
        DrillProfile::Custom { .. } => None,
    }
}

/// Sets one field of an element. Every element is a JSON object.
pub(super) fn set(element: &mut Value, field: &str, value: Value) {
    if let Some(fields) = element.as_object_mut() {
        fields.insert(field.into(), value);
    }
}

/// What a pad of a part is called where it is written as holes.
#[derive(Clone, Copy)]
pub(super) struct PadPlace<'b> {
    /// The ID of the part's element.
    pub(super) owner: &'b str,
    /// The path of the pad in the document. All parts that use the footprint share it.
    pub(super) path: &'b str,
    /// What the IDs of its holes start with: `part_pad`.
    pub(super) holes: &'b str,
}

/// What the IDs of the holes of a part's pad start with. `source` is the path of the part. Two
/// parts may use one footprint, so the path of the pad would not tell their holes apart.
pub(super) fn part_pad(source: &str, pad: &str) -> String {
    object_path(source, "pads", pad)
}

/// Completes a hole element and notes what the drill says beyond it.
fn push_hole(
    mut element: Value,
    drill: &Drill,
    at: Point,
    (id, path): (&str, &str),
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
) {
    set(&mut element, "type", json!("pcb_hole"));
    set(&mut element, "pcb_hole_id", json!(id));
    set(&mut element, "x", json!(at.x));
    set(&mut element, "y", json!(at.y));
    out.push(element);
    extras(
        &serialized(drill),
        &["id", "profile", "offset", "plating", "span"],
        path,
        notes,
    );
}

/// Writes the board's stand-alone unplated through holes.
pub(super) fn holes(
    board: &Board,
    bp: &str,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    growth: &mut Growth,
) -> Result<(), Refusal> {
    for (i, drill) in board.drills.iter().enumerate() {
        growth.check(out, notes)?;
        let path = format!("{bp}/drills/{i}");
        let Some((center, element)) = hole(drill, 0.0, false) else {
            loss(notes, &path);
            continue;
        };
        let at = Point::new(drill.offset.x + center.x, drill.offset.y + center.y);
        push_hole(element, drill, at, (&path, &path), out, notes);
    }
    Ok(())
}

/// Whether a pad has no copper left on this layer: it says so, or its one unplated hole takes away
/// the whole shape. That is a circle or an oval, in a round hole or in a slot.
pub(super) fn no_copper_left(drawn: &LayerShape, drills: &[Drill]) -> bool {
    let LayerShape::Shape {
        shape,
        offset,
        rotation: turn,
    } = drawn
    else {
        return *drawn == LayerShape::NoCopper;
    };
    let [drill] = drills else {
        return false;
    };
    let fits = |copper: f64, hole: f64| copper - hole <= SAME_POINT;
    let inside = match (&drill.profile, shape) {
        (DrillProfile::Round { diameter: hole }, Shape::Circle { diameter }) => {
            fits(*diameter, *hole)
        }
        (DrillProfile::Round { diameter: hole }, Shape::Oval { width, height }) => {
            fits(width.max(*height), *hole)
        }
        (DrillProfile::Slot { width: hole, .. }, Shape::Circle { diameter }) => {
            fits(*diameter, *hole)
        }
        (
            DrillProfile::Slot {
                width: hole,
                length,
                rotation,
            },
            Shape::Oval { width, height },
        ) => match odd_quarter(one_turn(*rotation, -*turn)) {
            Some(false) => fits(*width, *length) && fits(*height, *hole),
            Some(true) => fits(*height, *length) && fits(*width, *hole),
            None => false,
        },
        _ => false,
    };
    inside && drill.offset == *offset
}

/// Writes the holes of a pad when all of them are unplated through holes of a shape we can write.
/// Returns false, and writes nothing, otherwise.
pub(super) fn drill_holes(
    pad: &Pad,
    place: &Placement,
    pad_place: PadPlace,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
) -> bool {
    let flip = place.side == Side::Bottom;
    let turn = one_turn(
        place.rotation,
        if flip { -pad.rotation } else { pad.rotation },
    );
    let shapes: Option<Vec<_>> = pad.drills.iter().map(|d| hole(d, turn, flip)).collect();
    let Some(shapes) = shapes.filter(|s| !s.is_empty()) else {
        return false;
    };
    let (sn, cs) = (pad.rotation % 360.0).to_radians().sin_cos();
    for (i, (drill, (center, mut element))) in pad.drills.iter().zip(shapes).enumerate() {
        let (x, y) = (drill.offset.x + center.x, drill.offset.y + center.y);
        let local = Point::new(
            pad.position.x + x * cs - y * sn,
            pad.position.y + x * sn + y * cs,
        );
        set(&mut element, "pcb_component_id", json!(pad_place.owner));
        let at = transform(local, place);
        push_hole(
            element,
            drill,
            at,
            (
                &format!("{}/drills/{i}", pad_place.holes),
                &format!("{}/drills/{i}", pad_place.path),
            ),
            out,
            notes,
        );
    }
    true
}

/// Writes a pad that is only unplated through holes, with no copper left on any layer it names.
/// Returns false, and writes nothing, for any other pad.
pub(super) fn copperless_pad(
    copper: &Copper,
    pad: &Pad,
    place: &Placement,
    pad_place: PadPlace,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
) -> bool {
    let mut stated = pad
        .padstack
        .layers
        .iter()
        .filter(|(id, _)| copper.is_copper(id))
        .map(|(_, shape)| shape)
        .peekable();
    let first = out.len();
    if stated.peek().is_none()
        || !stated.all(|s| no_copper_left(s, &pad.drills))
        || !drill_holes(pad, place, pad_place, out, notes)
    {
        return false;
    }
    beside_holes(
        copper,
        pad,
        pad_place.path,
        out.get_mut(first..).unwrap_or_default(),
        notes,
    );
    true
}

/// Writes the holes of a pad none of whose copper we can write: it states copper on no layer, or
/// only shapes off the pad's middle, turned, or on a layer that we cannot name. Each copper shape
/// gets a note. Returns false, and writes nothing, when the holes cannot be written either.
pub(super) fn lost_copper_pad(
    copper: &Copper,
    pad: &Pad,
    place: &Placement,
    pad_place: PadPlace,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
) -> bool {
    let first = out.len();
    if !drill_holes(pad, place, pad_place, out, notes) {
        return false;
    }
    for (id, shape) in &pad.padstack.layers {
        if copper.is_copper(id) && *shape != LayerShape::NoCopper {
            loss(notes, &object_path(pad_place.path, "padstack/layers", id));
        }
    }
    beside_holes(
        copper,
        pad,
        pad_place.path,
        out.get_mut(first..).unwrap_or_default(),
        notes,
    );
    true
}

/// What a pad written as holes keeps of its mask, and notes about the rest of the pad.
fn beside_holes(
    copper: &Copper,
    pad: &Pad,
    path: &str,
    holes: &mut [Value],
    notes: &mut Vec<Note>,
) {
    // The copper is gone, but a shape on a mask or paste layer is not.
    for (id, shape) in &pad.padstack.layers {
        if !copper.is_copper(id) && *shape != LayerShape::NoCopper {
            loss(notes, &object_path(path, "padstack/layers", id));
        }
    }
    mask::bare_hole(copper.board, pad, path, holes, notes);
    extras(
        &serialized(&pad.padstack),
        &["layers", "margins", "tenting"],
        &format!("{path}/padstack"),
        notes,
    );
    // A hole has no number, so one that is stated to have none loses nothing.
    let mut held = vec!["position", "rotation", "padstack", "drills"];
    if pad.number.as_deref() == Some("") {
        held.push("number");
    }
    extras(&serialized(pad), &held, path, notes);
}

/// Notes every hole that is not stated to be plated and has no `pcb_hole` in the file, whatever
/// left it out: a board made from the file lacks that hole.
pub(super) fn missing_holes(board: &Board, bp: &str, out: &[Value], notes: &mut Vec<Note>) {
    let written: BTreeSet<&str> = out
        .iter()
        .filter_map(|e| e.get("pcb_hole_id")?.as_str())
        .collect();
    let mut check = |drill: &Drill, id: &str, path: &str| {
        if drill.plating != Plating::Plated && !written.contains(id) {
            let message = "A hole that is not stated to be plated is not in the file; \
                           a board made from it lacks this hole";
            let note = Note::new("target.feature_dropped", Stage::Encode, message);
            notes.push(note.with_path(path));
        }
    };
    for (i, drill) in board.drills.iter().enumerate() {
        let path = format!("{bp}/drills/{i}");
        check(drill, &path, &path);
    }
    for (id, component) in &board.components {
        let Some(footprint) = board.footprints.get(&component.footprint) else {
            continue;
        };
        let source = object_path(bp, "components", id);
        for (pad_id, pad) in &footprint.pads {
            if pad.drills.is_empty() {
                continue;
            }
            let holes = part_pad(&source, pad_id);
            let path = pad_path(bp, &component.footprint, pad_id);
            for (i, drill) in pad.drills.iter().enumerate() {
                check(
                    drill,
                    &format!("{holes}/drills/{i}"),
                    &format!("{path}/drills/{i}"),
                );
            }
        }
    }
}
