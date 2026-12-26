//! The real copper of an area whose holes overlap or reach past its outline.
//!
//! A point is copper when it lies inside the outline and in none of the holes. The contact tests
//! count crossings over all rings together, which says the same only while the holes keep apart
//! from each other and inside the outline. Readers don't promise that: a plane has one hole for
//! each clearance, and those of close vias overlap. Here such holes are merged, and what they cut
//! off becomes a polygon of its own. See docs/connectivity.md.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::panic::{catch_unwind, AssertUnwindSafe};

use geo::{Area, BooleanOps, Coord, Intersects, Line, LineString, MultiPolygon, Polygon};
use rstar::{Envelope, RTree, RTreeObject, AABB};

use super::{join, root, Edge, CHORD_ERROR, MAX_COORDINATE};

/// Parts smaller than this, in square millimeters, are left over from rounding.
const SPECK: f64 = 1e-6;
/// How many looks at edges and boxes each point of an area pays for by itself. An area with
/// separate holes stays within them, so looking for overlaps takes nothing from the work limit.
const FREE_LOOKS: usize = 16;

/// Where merging charges its work, before it does it.
pub(crate) trait Cost {
    type Stop;
    fn charge(&mut self, amount: usize) -> Result<(), Self::Stop>;
}

/// Why holes were not merged.
pub(crate) enum Unmerged<S> {
    /// The work limit was reached.
    Stopped(S),
    /// The area has coordinates that merging can't take, or merging gave no result.
    Failed,
}
impl<S> From<S> for Unmerged<S> {
    fn from(stop: S) -> Self {
        Self::Stopped(stop)
    }
}

/// The pieces of copper that an area falls into, each with holes that keep apart.
pub(crate) struct Merged {
    pub(crate) parts: Vec<Polygon<f64>>,
    /// The farthest, in mm, that rounding may have moved an edge.
    pub(crate) moved: f64,
}

/// The first looks are free, the rest are charged.
struct Looks<'a, C> {
    cost: &'a mut C,
    free: usize,
}
impl<C: Cost> Looks<'_, C> {
    fn look(&mut self, amount: usize) -> Result<(), C::Stop> {
        let paid = amount.saturating_sub(self.free);
        self.free = self.free.saturating_sub(amount);
        if paid > 0 {
            self.cost.charge(paid)?;
        }
        Ok(())
    }
}

fn bounds_of(line: &LineString<f64>) -> AABB<[f64; 2]> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for c in &line.0 {
        lo = [lo[0].min(c.x), lo[1].min(c.y)];
        hi = [hi[0].max(c.x), hi[1].max(c.y)];
    }
    AABB::from_corners(lo, hi)
}

/// A closed ring, its edges indexed once a test needs them.
struct Ring<'a> {
    line: &'a LineString<f64>,
    bounds: AABB<[f64; 2]>,
    edges: OnceCell<RTree<Edge>>,
}
impl<'a> Ring<'a> {
    fn new(line: &'a LineString<f64>) -> Self {
        Self {
            line,
            bounds: bounds_of(line),
            edges: OnceCell::new(),
        }
    }
    fn edges(&self) -> &RTree<Edge> {
        self.edges
            .get_or_init(|| RTree::bulk_load(self.line.lines().map(Edge).collect()))
    }
    /// Whether the two rings touch or cross.
    fn meets<C: Cost>(&self, other: &Self, looks: &mut Looks<C>) -> Result<bool, C::Stop> {
        let (few, many) = if self.line.0.len() <= other.line.0.len() {
            (self, other)
        } else {
            (other, self)
        };
        for edge in many.edges().locate_in_envelope_intersecting(&few.bounds) {
            looks.look(1)?;
            for near in few
                .edges()
                .locate_in_envelope_intersecting(&edge.envelope())
            {
                looks.look(1)?;
                if edge.0.intersects(&near.0) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    /// Whether `other`, which does not meet this ring, lies in it: one point decides.
    fn holds<C: Cost>(&self, other: &Self, looks: &mut Looks<C>) -> Result<bool, C::Stop> {
        match other.line.0.first() {
            Some(point) => self.holds_point(*point, looks),
            None => Ok(false),
        }
    }
    fn holds_point<C: Cost>(&self, c: Coord<f64>, looks: &mut Looks<C>) -> Result<bool, C::Stop> {
        let ([lo_x, _], [hi_x, _]) = (self.bounds.lower(), self.bounds.upper());
        if !self.bounds.contains_point(&[c.x, c.y]) {
            return Ok(false);
        }
        // Toward the nearer side, as the contact tests do.
        let right = hi_x - c.x <= c.x - lo_x;
        let ray = AABB::from_corners([c.x, c.y], [if right { hi_x } else { lo_x }, c.y]);
        let mut inside = false;
        for edge in self.edges().locate_in_envelope_intersecting(&ray) {
            looks.look(1)?;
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
}

/// The box of a ring, and the ring's place in its list.
struct Boxed {
    bounds: AABB<[f64; 2]>,
    index: usize,
}
impl RTreeObject for Boxed {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.bounds
    }
}

/// The holes of an area by what has to be done with them.
#[derive(Default)]
struct Sorted {
    /// Holes that cut nothing: outside the outline, or covered by another hole.
    idle: BTreeSet<usize>,
    /// Holes that touch or cross the outline.
    reaching: BTreeSet<usize>,
    /// Holes that touch or cross each other, by the first of them. Most groups are one hole.
    groups: BTreeMap<usize, Vec<usize>>,
    /// One hole takes the whole area.
    nothing_left: bool,
}

fn sort<C: Cost>(outline: &Ring, holes: &[Ring], looks: &mut Looks<C>) -> Result<Sorted, C::Stop> {
    let mut sorted = Sorted::default();
    let mut boxes = Vec::new();
    for (index, hole) in holes.iter().enumerate() {
        if !outline.bounds.intersects(&hole.bounds) {
            sorted.idle.insert(index);
            continue;
        }
        if outline.meets(hole, looks)? {
            sorted.reaching.insert(index);
        } else if !outline.holds(hole, looks)? {
            if hole.holds(outline, looks)? {
                sorted.nothing_left = true;
                return Ok(sorted);
            }
            sorted.idle.insert(index);
            continue;
        }
        boxes.push(Boxed {
            bounds: hole.bounds,
            index,
        });
    }
    let tree = RTree::bulk_load(boxes);
    let mut parents = BTreeMap::new();
    for (index, hole) in holes.iter().enumerate() {
        if sorted.idle.contains(&index) {
            continue;
        }
        for near in tree.locate_in_envelope_intersecting(&hole.bounds) {
            looks.look(1)?;
            let Some(other) = holes.get(near.index).filter(|_| near.index > index) else {
                continue;
            };
            if sorted.idle.contains(&near.index)
                || root(&mut parents, index) == root(&mut parents, near.index)
            {
                continue;
            }
            if hole.bounds == other.bounds && hole.line.0.len() == other.line.0.len() {
                looks.look(hole.line.0.len())?;
                if hole.line == other.line {
                    sorted.idle.insert(near.index);
                    continue;
                }
            }
            if hole.meets(other, looks)? {
                join(&mut parents, index, near.index);
            } else if hole.holds(other, looks)? {
                sorted.idle.insert(near.index);
            } else if other.holds(hole, looks)? {
                sorted.idle.insert(index);
                break;
            }
        }
    }
    for index in (0..holes.len()).filter(|i| !sorted.idle.contains(i)) {
        let first = root(&mut parents, index);
        sorted.groups.entry(first).or_default().push(index);
    }
    Ok(sorted)
}

/// Charges a boolean operation over these rings: some units for each edge, and more for each
/// place where edges cross, since the operation cuts them there. Both its time and its memory
/// follow these two counts.
fn charge<'a, C: Cost>(
    rings: impl Iterator<Item = &'a LineString<f64>>,
    cost: &mut C,
) -> Result<(), C::Stop> {
    let mut edges = Vec::new();
    for ring in rings {
        // Once for reading the ring by itself, and once for joining it to the others.
        cost.charge(ring.0.len().saturating_mul(2))?;
        edges.extend(ring.lines().map(Edge));
    }
    let tree = RTree::bulk_load(edges);
    for edge in tree.iter() {
        let mut met = 0usize;
        for near in tree.locate_in_envelope_intersecting(&edge.envelope()) {
            cost.charge(1)?;
            met = met.saturating_add(usize::from(edge.0.intersects(&near.0)));
        }
        // An edge always meets itself and its two neighbors.
        cost.charge(met.saturating_sub(3).saturating_mul(3))?;
    }
    Ok(())
}

/// Runs a boolean operation of `geo` on polygons that take up `bounds`, and notes how far it may
/// have moved an edge.
///
/// We rely on this for it not to panic or run long: every ring is closed, not empty, and of
/// finite coordinates within [`MAX_COORDINATE`] ([`copper`] checks that), and [`charge`] has
/// bounded the edges and their crossings. The operation works on whole numbers after rounding to
/// a grid, so edges that coincide, rings without an area, and rings that cross themselves are
/// ordinary input to it. Should some input make it panic all the same, the unwinding stops here,
/// and the caller says that the area could not be read.
fn guarded<S>(
    bounds: AABB<[f64; 2]>,
    moved: &mut f64,
    operation: impl FnOnce() -> MultiPolygon<f64>,
) -> Result<MultiPolygon<f64>, Unmerged<S>> {
    let ([lo_x, lo_y], [hi_x, hi_y]) = (bounds.lower(), bounds.upper());
    // The grid has at least 2^29 steps across. An edge moves by a few of them, 16 at the most here.
    let step = (hi_x - lo_x).max(hi_y - lo_y) / f64::from(1u32 << 25);
    *moved = moved.max(step.min(CHORD_ERROR));
    catch_unwind(AssertUnwindSafe(operation)).map_err(|_| Unmerged::Failed)
}

fn bounds_of_all<'a>(rings: impl Iterator<Item = &'a LineString<f64>>) -> AABB<[f64; 2]> {
    let mut all = AABB::new_empty();
    for ring in rings {
        all.merge(&bounds_of(ring));
    }
    all
}

/// The area that the holes of one group take together.
fn unite<C: Cost>(
    rings: &[&LineString<f64>],
    cost: &mut C,
    moved: &mut f64,
) -> Result<MultiPolygon<f64>, Unmerged<C::Stop>> {
    charge(rings.iter().copied(), cost)?;
    let mut level: Vec<MultiPolygon<f64>> = Vec::new();
    for ring in rings {
        // Each ring by itself first, by its own crossing count: a ring may cross itself.
        let alone = Polygon::new((*ring).clone(), Vec::new());
        let none = MultiPolygon::<f64>::new(Vec::new());
        level.push(guarded::<C::Stop>(bounds_of(ring), moved, || {
            alone.union(&none)
        })?);
    }
    // Then two at a time. `geo::unary_union` would take them all at once, but it tells inside from
    // outside by the way the rings run, and `geo` gives some inner rings of a shape that touches
    // itself the way of an outer one. The union of two counts crossings instead.
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut left = level.into_iter();
        while let Some(one) = left.next() {
            let Some(other) = left.next() else {
                next.push(one);
                break;
            };
            let both = || rings_of(&one.0).chain(rings_of(&other.0));
            charge(both(), cost)?;
            let bounds = bounds_of_all(both());
            next.push(guarded::<C::Stop>(bounds, moved, || one.union(&other))?);
        }
        level = next;
    }
    Ok(level.pop().unwrap_or_else(|| MultiPolygon::new(Vec::new())))
}

fn rings_of(polygons: &[Polygon<f64>]) -> impl Iterator<Item = &LineString<f64>> {
    polygons
        .iter()
        .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
}

type Rings = Vec<LineString<f64>>;
type Parts = Vec<Polygon<f64>>;

/// Merged holes inside the outline: the rings around them, and the copper that they enclose.
fn enclosed<C: Cost>(
    united: MultiPolygon<f64>,
    cost: &mut C,
    moved: &mut f64,
) -> Result<(Rings, Parts), Unmerged<C::Stop>> {
    if united.0.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let points = rings_of(&united.0).fold(0usize, |n, r| n.saturating_add(r.0.len()));
    cost.charge(points)?;
    // Cut the holes out of a frame around them. What is left is the frame, its holes the rings we
    // want, and the enclosed copper. Copper on both sides of a point where two holes touch comes
    // out as two polygons, just as where holes are cut from the outline.
    let bounds = bounds_of_all(rings_of(&united.0));
    let ([lo_x, lo_y], [hi_x, hi_y]) = (bounds.lower(), bounds.upper());
    let by = (hi_x - lo_x).max(hi_y - lo_y) / 64.0;
    let frame = geo::Rect::new(
        Coord {
            x: lo_x - by,
            y: lo_y - by,
        },
        Coord {
            x: hi_x + by,
            y: hi_y + by,
        },
    )
    .to_polygon();
    let mut left = guarded::<C::Stop>(bounds_of(frame.exterior()), moved, || {
        frame.difference(&united)
    })?
    .0;
    let size = |p: &Polygon<f64>| {
        let bounds = bounds_of(p.exterior());
        bounds.area()
    };
    let widest = left
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| size(a).total_cmp(&size(b)))
        .map(|(index, _)| index)
        .ok_or(Unmerged::<C::Stop>::Failed)?;
    let (_, rings) = left.swap_remove(widest).into_inner();
    Ok((rings, left))
}

/// The real copper of an area whose holes may overlap, or `None` when its holes keep apart from
/// each other and inside its outline: then the area is right as it stands. Holes that keep apart
/// stay as they are, point for point.
pub(crate) fn copper<C: Cost>(
    area: &Polygon<f64>,
    cost: &mut C,
) -> Result<Option<Merged>, Unmerged<C::Stop>> {
    if area.interiors().is_empty() {
        return Ok(None);
    }
    let points =
        rings_of(std::slice::from_ref(area)).fold(0usize, |n, r| n.saturating_add(r.0.len()));
    let outline = Ring::new(area.exterior());
    let holes: Vec<Ring> = area.interiors().iter().map(Ring::new).collect();
    let mut looks = Looks {
        cost,
        free: points.saturating_mul(FREE_LOOKS),
    };
    let sorted = sort(&outline, &holes, &mut looks)?;
    if sorted.nothing_left {
        return Ok(Some(Merged {
            parts: Vec::new(),
            moved: 0.0,
        }));
    }
    if sorted.idle.is_empty() && sorted.reaching.is_empty() && sorted.groups.len() == holes.len() {
        return Ok(None);
    }
    let usable = rings_of(std::slice::from_ref(area))
        .flat_map(|ring| &ring.0)
        .all(|c| c.x.abs() <= MAX_COORDINATE && c.y.abs() <= MAX_COORDINATE);
    if !usable {
        return Err(Unmerged::Failed);
    }
    let cost = looks.cost;
    let mut moved = 0.0;
    let mut rings: Vec<LineString<f64>> = Vec::new();
    let mut islands: Vec<Polygon<f64>> = Vec::new();
    let mut cut: Vec<Polygon<f64>> = Vec::new();
    for group in sorted.groups.values() {
        let lines: Vec<&LineString<f64>> = group
            .iter()
            .filter_map(|&index| holes.get(index))
            .map(|hole| hole.line)
            .collect();
        if group.iter().any(|index| sorted.reaching.contains(index)) {
            cut.extend(unite(&lines, cost, &mut moved)?.0);
        } else if let [line] = lines.as_slice() {
            rings.push((*line).clone());
        } else {
            let united = unite(&lines, cost, &mut moved)?;
            let (around, inside) = enclosed(united, cost, &mut moved)?;
            rings.extend(around);
            islands.extend(inside);
        }
    }
    let solid = Polygon::new(area.exterior().clone(), Vec::new());
    let as_stated = cut.is_empty();
    let mut parts = if as_stated {
        vec![solid]
    } else {
        charge(std::iter::once(area.exterior()).chain(rings_of(&cut)), cost)?;
        let cut = MultiPolygon::new(cut);
        let mut bounds = outline.bounds;
        bounds.merge(&bounds_of_all(rings_of(&cut.0)));
        guarded::<C::Stop>(bounds, &mut moved, || solid.difference(&cut))?.0
    };
    parts.extend(islands);
    let parts = with_rings(parts, rings, cost)?
        .into_iter()
        .enumerate()
        // The area of an outline that crosses itself says nothing, so a stated one always stays.
        .filter(|(index, part)| (as_stated && *index == 0) || part.unsigned_area() >= SPECK)
        .map(|(_, part)| part)
        .collect();
    Ok(Some(Merged { parts, moved }))
}

/// Gives each ring to the part that it is a hole of: the smallest one around it.
fn with_rings<C: Cost>(
    parts: Vec<Polygon<f64>>,
    rings: Vec<LineString<f64>>,
    cost: &mut C,
) -> Result<Vec<Polygon<f64>>, C::Stop> {
    let mut of: BTreeMap<usize, Vec<LineString<f64>>> = BTreeMap::new();
    if parts.len() == 1 {
        of.insert(0, rings);
    } else {
        let outlines: Vec<Ring> = parts.iter().map(|p| Ring::new(p.exterior())).collect();
        let tree = RTree::bulk_load(
            outlines
                .iter()
                .enumerate()
                .map(|(index, ring)| Boxed {
                    bounds: ring.bounds,
                    index,
                })
                .collect(),
        );
        let mut looks = Looks { cost, free: 0 };
        for ring in rings {
            let Some(&point) = ring.0.first() else {
                continue;
            };
            let mut best: Option<(f64, usize)> = None;
            let spot = AABB::from_point([point.x, point.y]);
            for near in tree.locate_in_envelope_intersecting(&spot) {
                looks.look(1)?;
                let size = near.bounds.area();
                let Some(part) = outlines.get(near.index) else {
                    continue;
                };
                if best.is_none_or(|(least, _)| size < least)
                    && part.holds_point(point, &mut looks)?
                {
                    best = Some((size, near.index));
                }
            }
            if let Some((_, index)) = best {
                of.entry(index).or_default().push(ring);
            }
        }
    }
    Ok(parts
        .into_iter()
        .enumerate()
        .map(|(index, part)| {
            let (outer, mut inner) = part.into_inner();
            inner.extend(of.remove(&index).unwrap_or_default());
            Polygon::new(outer, inner)
        })
        .collect())
}
