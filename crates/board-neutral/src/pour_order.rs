//! The order of overlapping pours, worked out from their saved copper and not read from the board.
//!
//! Where the outlines of two pours on one layer overlap, the pour that was filled first holds the
//! copper there, and the other was kept out of it. So when the saved copper of exactly one of the
//! two lies in the overlap, away from its edges, that pour ranks above the other.
//!
//! Copper around a pad, via, or track of its own net can lie in the other pour's area whatever the
//! order was. So when both pours have copper in the overlap, we look again and pass over the
//! copper at those objects.
//!
//! The overlap is sampled: copper outlines at steps of the edge margin, and a grid for copper that
//! covers the overlap whole.
//!
//! Two pours of one net whose outlines touch or overlap need no evidence: KiCad refuses equal
//! priorities there, and fills the same area whichever of the two is higher. The smaller outline
//! goes above the larger one, and of two equal ones the later pour.
use board_model as b;
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use std::collections::{BTreeMap, BTreeSet};

/// The width of the edge zone when neither pour states a clearance, millimeters.
const DEFAULT_MARGIN: f64 = 0.25;
/// The least and most an edge zone is, so that the number of samples stays bounded.
const MARGIN_RANGE: (f64, f64) = (0.05, 5.0);
/// Grid points along each side of the box where two pours overlap.
const GRID: u32 = 32;
/// The most samples along one edge.
const MAX_EDGE_SAMPLES: u32 = 10_000;
/// The most chords for one arc.
const MAX_CHORDS: u32 = 72;
/// The most work we spend on the order of one board's pours. Pairs beyond it get no order.
const MAX_STEPS: u64 = 20_000_000;
/// What keeping one pair costs beyond looking at it, so that [`MAX_STEPS`] bounds the memory of the
/// pairs too: at most about two million of them. Comparing a pair takes far more steps than this.
const KEEP_PAIR: usize = 8;
/// Outlines of one net this close to each other count as touching, millimeters.
const TOUCH: f64 = 0.001;

type Xy = (f64, f64);

/// The order of the pours of a board.
#[derive(Default)]
pub(crate) struct Order {
    /// The priority of each pour that is above or below another one, by pour index. Higher is
    /// filled first, and the lowest is 0.
    pub(crate) ranks: BTreeMap<usize, i32>,
    /// The pours whose priority the saved copper shows.
    pub(crate) derived: BTreeSet<usize>,
    /// The other pours with a priority: theirs follows the size of the outlines of one net.
    pub(crate) sized: BTreeSet<usize>,
    /// Pairs of overlapping pours whose order the saved copper does not show.
    pub(crate) unknown: usize,
    /// Whether the work limit stopped us before every pair was compared.
    pub(crate) stopped: bool,
}

#[derive(Clone, Copy)]
struct Bounds {
    min: Xy,
    max: Xy,
}

impl Bounds {
    fn of(points: &[Xy]) -> Option<Bounds> {
        let first = *points.first()?;
        let start = Bounds {
            min: first,
            max: first,
        };
        Some(points.iter().fold(start, |a, &(x, y)| Bounds {
            min: (a.min.0.min(x), a.min.1.min(y)),
            max: (a.max.0.max(x), a.max.1.max(y)),
        }))
    }

    fn common(&self, other: &Bounds) -> Option<Bounds> {
        let min = (self.min.0.max(other.min.0), self.min.1.max(other.min.1));
        let max = (self.max.0.min(other.max.0), self.max.1.min(other.max.1));
        (min.0 < max.0 && min.1 < max.1).then_some(Bounds { min, max })
    }

    /// Whether the two boxes overlap or lie within [`TOUCH`] of each other.
    fn reaches(&self, other: &Bounds) -> bool {
        self.min.0 <= other.max.0 + TOUCH
            && other.min.0 <= self.max.0 + TOUCH
            && self.min.1 <= other.max.1 + TOUCH
            && other.min.1 <= self.max.1 + TOUCH
    }
}

/// A pad, via, or track: all points within `radius` of the segment from `from` to `to`.
#[derive(Clone, Copy)]
struct Object {
    layers: (usize, usize),
    from: Xy,
    to: Xy,
    radius: f64,
}

/// One saved area of copper: its outline and holes as corners.
struct Area {
    layer: usize,
    rings: Vec<Vec<Xy>>,
    bounds: Bounds,
}

struct Shape {
    pour: usize,
    outline: Vec<Xy>,
    areas: Vec<Area>,
    /// The pads, vias, and tracks of the pour's net near it.
    objects: Vec<Object>,
}

/// The work left for the order, which is also counted against the caller's budget.
struct Steps<'a> {
    left: u64,
    work: &'a mut WorkMeter,
}

/// Why a comparison ended early.
enum Stop {
    Limit,
    Budget(BudgetExceeded),
}

impl Steps<'_> {
    fn spend(&mut self, units: usize) -> Result<(), Stop> {
        let units = units as u64;
        self.left = self.left.checked_sub(units).ok_or(Stop::Limit)?;
        self.work.spend(units).map_err(Stop::Budget)
    }
}

/// Orders the pours `pours` of the board, given by index.
pub(crate) fn order(
    board: &b::Board,
    pours: &[usize],
    work: &mut WorkMeter,
) -> Result<Order, BudgetExceeded> {
    let mut steps = Steps {
        left: MAX_STEPS,
        work,
    };
    let mut found = Order::default();
    let mut above = Vec::new();
    let mut same = Vec::new();
    match compare(
        board,
        pours,
        &mut steps,
        &mut above,
        &mut same,
        &mut found.unknown,
    ) {
        Ok(()) => {}
        Err(Stop::Limit) => found.stopped = true,
        Err(Stop::Budget(e)) => return Err(e),
    }
    // Pairs on a cycle give no order.
    let (part, _) = components(&above);
    let compared = above.len();
    above.retain(|(higher, lower)| part.get(higher) != part.get(lower));
    let cyclic = compared.saturating_sub(above.len());
    found.derived = above.iter().flat_map(|&(h, l)| [h, l]).collect();
    match add_sizes(&mut above, &same, &mut steps) {
        Ok(()) => {}
        Err(Stop::Limit) => found.stopped = true,
        Err(Stop::Budget(e)) => return Err(e),
    }
    let (ranks, _) = rank(&above);
    found.sized = ranks
        .keys()
        .filter(|&k| !found.derived.contains(k))
        .copied()
        .collect();
    found.ranks = ranks;
    found.unknown = found.unknown.saturating_add(cyclic);
    Ok(found)
}

/// Adds each pair of `same` to `above`, unless `above` already puts one of the two higher, so that
/// no cycle arises.
fn add_sizes(
    above: &mut Vec<(usize, usize)>,
    same: &[(usize, usize)],
    steps: &mut Steps<'_>,
) -> Result<(), Stop> {
    let mut down = BTreeMap::<usize, Vec<usize>>::new();
    for &(higher, lower) in above.iter() {
        down.entry(higher).or_default().push(lower);
    }
    for &(higher, lower) in same {
        if !leads(&down, higher, lower, steps)? && !leads(&down, lower, higher, steps)? {
            down.entry(higher).or_default().push(lower);
            above.push((higher, lower));
        }
    }
    Ok(())
}

/// Whether `from` is above `to`, directly or through others.
fn leads(
    down: &BTreeMap<usize, Vec<usize>>,
    from: usize,
    to: usize,
    steps: &mut Steps<'_>,
) -> Result<bool, Stop> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from];
    while let Some(node) = stack.pop() {
        let next = down.get(&node).map_or(&[][..], Vec::as_slice);
        steps.spend(next.len().saturating_add(1))?;
        for &lower in next {
            if lower == to {
                return Ok(true);
            }
            if seen.insert(lower) {
                stack.push(lower);
            }
        }
    }
    Ok(false)
}

/// Compares every pair of pours that can overlap. Each `(a, b)` in `above` says that pour `a` was
/// filled before pour `b`. Each `(a, b)` in `same` is a pair of one net that touches or overlaps,
/// where `a` should be the higher one.
fn compare(
    board: &b::Board,
    pours: &[usize],
    steps: &mut Steps<'_>,
    above: &mut Vec<(usize, usize)>,
    same: &mut Vec<(usize, usize)>,
    unknown: &mut usize,
) -> Result<(), Stop> {
    if pours.len() < 2 {
        return Ok(());
    }
    let mut boxes = Vec::with_capacity(pours.len());
    let mut outlines = BTreeMap::new();
    for &k in pours {
        let Some(pour) = board.pours.get(k) else {
            continue;
        };
        let outline = corners(&pour.outline);
        steps.spend(outline.len())?;
        if let Some(bounds) = Bounds::of(&outline) {
            boxes.push((bounds, k));
            outlines.insert(k, outline);
        }
    }
    boxes.sort_by(|a, b| a.0.min.0.total_cmp(&b.0.min.0).then(a.1.cmp(&b.1)));

    // The pairs on a shared layer whose boxes overlap.
    let mut pairs = Vec::new();
    let mut one_net = Vec::new();
    for (i, &(first, a)) in boxes.iter().enumerate() {
        for &(second, c) in boxes.iter().skip(i.saturating_add(1)) {
            if second.min.0 > first.max.0 + TOUCH {
                break;
            }
            steps.spend(1)?;
            let Some((one, other)) = board.pours.get(a).zip(board.pours.get(c)) else {
                continue;
            };
            let Some(&layer) = one.layers.intersection(&other.layers).next() else {
                continue;
            };
            if one.net == other.net {
                if first.reaches(&second) {
                    steps.spend(KEEP_PAIR)?;
                    one_net.push((a.min(c), a.max(c)));
                }
            } else if let Some(window) = first.common(&second) {
                steps.spend(KEEP_PAIR)?;
                pairs.push((a.min(c), a.max(c), layer, window));
            }
        }
    }
    one_net.sort_unstable();
    for (a, c) in one_net {
        let Some((first, second)) = outlines.get(&a).zip(outlines.get(&c)) else {
            continue;
        };
        if meet(first, second, steps)? {
            // `a` is the earlier pour: it goes above only when its outline is the smaller one.
            same.push(if size(first) < size(second) {
                (a, c)
            } else {
                (c, a)
            });
        }
    }
    pairs.sort_by_key(|p| (p.0, p.1));
    if pairs.is_empty() {
        return Ok(());
    }

    let objects = objects_by_net(board);
    let mut shapes = BTreeMap::<usize, Shape>::new();
    for (a, c, layer, window) in pairs {
        for k in [a, c] {
            if let std::collections::btree_map::Entry::Vacant(slot) = shapes.entry(k) {
                if let Some(shape) = shape(board, k, &objects, steps)? {
                    slot.insert(shape);
                }
            }
        }
        let (Some(first), Some(second)) = (shapes.get(&a), shapes.get(&c)) else {
            continue;
        };
        let clearance = |k: usize| board.pours.get(k).and_then(|p| p.clearance);
        let margin = clearance(a)
            .into_iter()
            .chain(clearance(c))
            .reduce(f64::max)
            .unwrap_or(DEFAULT_MARGIN)
            .clamp(MARGIN_RANGE.0, MARGIN_RANGE.1);
        let pair = Pair {
            a: first,
            b: second,
            layer,
            window,
            margin,
        };
        let seen = pair.look(steps)?;
        if !seen.overlap {
            continue;
        }
        // All copper first; the copper away from the pour's own objects when both have some.
        let shown = match (seen.a.any, seen.b.any) {
            (true, true) => (seen.a.clear, seen.b.clear),
            any => any,
        };
        match shown {
            (true, false) => above.push((first.pour, second.pour)),
            (false, true) => above.push((second.pour, first.pour)),
            _ => *unknown = unknown.saturating_add(1),
        }
    }
    Ok(())
}

/// The area inside a closed polygon.
fn size(ring: &[Xy]) -> f64 {
    let ends = ring.iter().skip(1).chain(ring.first());
    let twice: f64 = ring
        .iter()
        .zip(ends)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    twice.abs() / 2.0
}

/// Whether two closed polygons overlap, touch, or lie one inside the other.
fn meet(a: &[Xy], b: &[Xy], steps: &mut Steps<'_>) -> Result<bool, Stop> {
    let Some(bounds) = Bounds::of(b) else {
        return Ok(false);
    };
    let ends = a.iter().skip(1).chain(a.first());
    for (&from, &to) in a.iter().zip(ends) {
        steps.spend(1)?;
        if !Bounds::of(&[from, to]).is_some_and(|edge| edge.reaches(&bounds)) {
            continue;
        }
        steps.spend(b.len())?;
        let others = b.iter().skip(1).chain(b.first());
        let met = b.iter().zip(others).any(|(&start, &end)| {
            crosses(from, to, start, end)
                || distance(from, start, end) <= TOUCH
                || distance(start, from, to) <= TOUCH
        });
        if met {
            return Ok(true);
        }
    }
    steps.spend(a.len().saturating_add(b.len()))?;
    let within = |ring: &[Xy], p: Option<&Xy>| p.is_some_and(|&p| inside(ring, p));
    Ok(within(a, b.first()) || within(b, a.first()))
}

/// Whether the segments from `a` to `b` and from `c` to `d` cross at a point inside both.
fn crosses(a: Xy, b: Xy, c: Xy, d: Xy) -> bool {
    let side = |p: Xy, q: Xy, r: Xy| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// What one pour has in the overlap.
#[derive(Clone, Copy, Default)]
struct Copper {
    any: bool,
    /// Copper that is not at a pad, via, or track of its net.
    clear: bool,
}

struct Seen {
    overlap: bool,
    a: Copper,
    b: Copper,
}

struct Pair<'a> {
    a: &'a Shape,
    b: &'a Shape,
    layer: usize,
    window: Bounds,
    margin: f64,
}

impl Pair<'_> {
    /// Whether `p` is inside both outlines, farther than the margin from their edges.
    fn deep(&self, p: Xy, steps: &mut Steps<'_>) -> Result<bool, Stop> {
        for shape in [self.a, self.b] {
            steps.spend(shape.outline.len())?;
            if !inside(&shape.outline, p) || near_edge(&shape.outline, p, self.margin) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The objects of the pour's net that reach into the window, so that each sample looks only
    /// at those.
    fn local_objects(&self, shape: &Shape, steps: &mut Steps<'_>) -> Result<Vec<Object>, Stop> {
        steps.spend(shape.objects.len())?;
        let near = shape.objects.iter().filter(|o| {
            let reach = o.radius + self.margin;
            o.layers.0 <= self.layer
                && self.layer <= o.layers.1
                && o.from.0.min(o.to.0) - reach <= self.window.max.0
                && o.from.0.max(o.to.0) + reach >= self.window.min.0
                && o.from.1.min(o.to.1) - reach <= self.window.max.1
                && o.from.1.max(o.to.1) + reach >= self.window.min.1
        });
        Ok(near.copied().collect())
    }

    fn mark(
        &self,
        objects: &[Object],
        p: Xy,
        copper: &mut Copper,
        steps: &mut Steps<'_>,
    ) -> Result<(), Stop> {
        copper.any = true;
        if !copper.clear {
            steps.spend(objects.len())?;
            copper.clear = !objects
                .iter()
                .any(|o| distance(p, o.from, o.to) <= o.radius + self.margin);
        }
        Ok(())
    }

    /// Samples the copper outlines of one pour inside the window.
    fn edges(
        &self,
        shape: &Shape,
        objects: &[Object],
        steps: &mut Steps<'_>,
    ) -> Result<Copper, Stop> {
        let mut copper = Copper::default();
        for area in shape.areas.iter().filter(|a| a.layer == self.layer) {
            steps.spend(1)?;
            if area.bounds.common(&self.window).is_none() {
                continue;
            }
            for ring in &area.rings {
                let ends = ring.iter().skip(1).chain(ring.first());
                for (&from, &to) in ring.iter().zip(ends) {
                    steps.spend(1)?;
                    let Some((from, to)) = clip(from, to, &self.window) else {
                        continue;
                    };
                    let length = (to.0 - from.0).hypot(to.1 - from.1);
                    // A float to integer conversion saturates.
                    let count = ((length / self.margin).ceil() as u32).clamp(1, MAX_EDGE_SAMPLES);
                    for i in 0..=count {
                        let t = f64::from(i) / f64::from(count);
                        let p = (from.0 + t * (to.0 - from.0), from.1 + t * (to.1 - from.1));
                        if self.deep(p, steps)? {
                            self.mark(objects, p, &mut copper, steps)?;
                            if copper.clear {
                                return Ok(copper);
                            }
                        }
                    }
                }
            }
        }
        Ok(copper)
    }

    /// For each area that reaches into the window, the edges that a ray to the right from a point
    /// of the window can cross.
    fn crossable(&self, shape: &Shape, steps: &mut Steps<'_>) -> Result<Vec<Vec<(Xy, Xy)>>, Stop> {
        let mut areas = Vec::new();
        for area in shape.areas.iter().filter(|a| a.layer == self.layer) {
            steps.spend(1)?;
            if area.bounds.common(&self.window).is_none() {
                continue;
            }
            let mut edges = Vec::new();
            for ring in &area.rings {
                steps.spend(ring.len())?;
                let ends = ring.iter().skip(1).chain(ring.first());
                edges.extend(
                    ring.iter()
                        .zip(ends)
                        .map(|(&a, &b)| (a, b))
                        .filter(|(a, b)| {
                            a.1.max(b.1) >= self.window.min.1
                                && a.1.min(b.1) <= self.window.max.1
                                && a.0.max(b.0) >= self.window.min.0
                        }),
                );
            }
            areas.push(edges);
        }
        Ok(areas)
    }

    fn look(&self, steps: &mut Steps<'_>) -> Result<Seen, Stop> {
        let objects_a = self.local_objects(self.a, steps)?;
        let objects_b = self.local_objects(self.b, steps)?;
        let mut a = self.edges(self.a, &objects_a, steps)?;
        let mut b = self.edges(self.b, &objects_b, steps)?;
        let mut overlap = a.any || b.any;
        let areas_a = self.crossable(self.a, steps)?;
        let areas_b = self.crossable(self.b, steps)?;
        let width = self.window.max.0 - self.window.min.0;
        let height = self.window.max.1 - self.window.min.1;
        let at = |i: u32| (f64::from(i) + 0.5) / f64::from(GRID);
        for row in 0..GRID {
            if a.clear && b.clear {
                break;
            }
            // Where the outlines and holes of each area cross this row of the grid.
            let y = self.window.min.1 + height * at(row);
            let crossed_a = crossings(&areas_a, y, steps)?;
            let crossed_b = crossings(&areas_b, y, steps)?;
            for column in 0..GRID {
                let p = (self.window.min.0 + width * at(column), y);
                if !self.deep(p, steps)? {
                    continue;
                }
                overlap = true;
                for (crossed, objects, copper) in [
                    (&crossed_a, &objects_a, &mut a),
                    (&crossed_b, &objects_b, &mut b),
                ] {
                    if !copper.clear && covers(crossed, p.0, steps)? {
                        self.mark(objects, p, copper, steps)?;
                    }
                }
            }
        }
        Ok(Seen { overlap, a, b })
    }
}

/// The places where the edges of each area cross the line at height `y`.
fn crossings(
    areas: &[Vec<(Xy, Xy)>],
    y: f64,
    steps: &mut Steps<'_>,
) -> Result<Vec<Vec<f64>>, Stop> {
    let mut out = Vec::new();
    for edges in areas {
        steps.spend(edges.len().saturating_add(1))?;
        let crossed: Vec<f64> = edges
            .iter()
            .filter(|(a, b)| (a.1 > y) != (b.1 > y))
            .map(|(a, b)| a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0))
            .collect();
        if !crossed.is_empty() {
            out.push(crossed);
        }
    }
    Ok(out)
}

/// Whether one of the areas holds the point at `x` of the row, by the even-odd rule over its
/// outline and holes.
fn covers(crossed: &[Vec<f64>], x: f64, steps: &mut Steps<'_>) -> Result<bool, Stop> {
    for places in crossed {
        steps.spend(places.len())?;
        if places.iter().filter(|&&at| x < at).count() % 2 == 1 {
            return Ok(true);
        }
    }
    Ok(false)
}

fn shape(
    board: &b::Board,
    k: usize,
    objects: &BTreeMap<&str, Vec<Object>>,
    steps: &mut Steps<'_>,
) -> Result<Option<Shape>, Stop> {
    let Some(pour) = board.pours.get(k) else {
        return Ok(None);
    };
    let outline = corners(&pour.outline);
    let Some(bounds) = Bounds::of(&outline) else {
        return Ok(None);
    };
    let mut areas = Vec::new();
    for &i in &pour.copper {
        let Some(b::CopperItem::Region {
            layer,
            contour,
            holes,
            ..
        }) = board.copper.get(i)
        else {
            continue;
        };
        let rings: Vec<Vec<Xy>> = std::iter::once(contour).chain(holes).map(corners).collect();
        steps.spend(rings.iter().map(Vec::len).sum())?;
        let Some(bounds) = rings.first().and_then(|r| Bounds::of(r)) else {
            continue;
        };
        areas.push(Area {
            layer: *layer,
            rings,
            bounds,
        });
    }
    let of_net = pour.net.as_deref().and_then(|net| objects.get(net));
    let of_net = of_net.map_or(&[][..], Vec::as_slice);
    steps.spend(of_net.len())?;
    let near = of_net.iter().copied().filter(|o| {
        let reach = o.radius + MARGIN_RANGE.1;
        let ends = Bounds::of(&[o.from, o.to]);
        ends.is_some_and(|e| {
            e.min.0 - reach <= bounds.max.0
                && e.max.0 + reach >= bounds.min.0
                && e.min.1 - reach <= bounds.max.1
                && e.max.1 + reach >= bounds.min.1
        })
    });
    Ok(Some(Shape {
        pour: k,
        objects: near.collect(),
        outline,
        areas,
    }))
}

fn objects_by_net(board: &b::Board) -> BTreeMap<&str, Vec<Object>> {
    let mut out = BTreeMap::<&str, Vec<Object>>::new();
    let at = |p: &b::Point| (p.x, p.y);
    let every = (0, usize::MAX);
    for item in &board.copper {
        let Some(net) = item.net() else { continue };
        let found = out.entry(net).or_default();
        match item {
            b::CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => found.push(Object {
                layers: (*layer, *layer),
                from: at(from),
                to: at(to),
                radius: width / 2.0,
            }),
            b::CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                let arc = b::Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                };
                let mut points = Vec::new();
                push_points(&arc, &mut points);
                let end = end_deg.to_radians();
                points.push((center.x + radius * end.cos(), center.y + radius * end.sin()));
                let ends = points.iter().skip(1);
                found.extend(points.iter().zip(ends).map(|(&from, &to)| Object {
                    layers: (*layer, *layer),
                    from,
                    to,
                    radius: width / 2.0,
                }));
            }
            b::CopperItem::Via {
                at: center,
                diameter,
                layers,
                ..
            } => found.push(Object {
                layers: layers.map_or(every, |(a, z)| (a.min(z), a.max(z))),
                from: at(center),
                to: at(center),
                radius: diameter / 2.0,
            }),
            b::CopperItem::Pad {
                at: center,
                layer,
                size_x,
                size_y,
                hole,
                ..
            } => found.push(Object {
                layers: if hole.is_some() {
                    every
                } else {
                    (*layer, *layer)
                },
                from: at(center),
                to: at(center),
                radius: size_x.hypot(*size_y) / 2.0,
            }),
            b::CopperItem::PolygonPad {
                at: center,
                layer,
                shapes,
                hole,
                ..
            } => {
                let reach = shapes
                    .iter()
                    .flat_map(corners)
                    .map(|p| (p.0 - center.x).hypot(p.1 - center.y))
                    .fold(0.0, f64::max);
                found.push(Object {
                    layers: if hole.is_some() {
                        every
                    } else {
                        (*layer, *layer)
                    },
                    from: at(center),
                    to: at(center),
                    radius: reach,
                });
            }
            b::CopperItem::Region { .. } => {}
        }
    }
    out
}

/// The corners of a contour, with chords for its arcs.
fn corners(contour: &b::Contour) -> Vec<Xy> {
    let mut points = Vec::with_capacity(contour.segments.len());
    for segment in &contour.segments {
        push_points(segment, &mut points);
    }
    points
}

/// Adds the start of a segment, and the corners of the chords of an arc.
fn push_points(segment: &b::Segment, points: &mut Vec<Xy>) {
    match *segment {
        b::Segment::Line { from, .. } => points.push((from.x, from.y)),
        b::Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => {
            let sweep = segment.sweep_deg().unwrap_or(0.0);
            // Chords of at most 5 degrees. A float to integer conversion saturates.
            let count = ((sweep.abs() / 5.0).ceil() as u32).clamp(1, MAX_CHORDS);
            for i in 0..count {
                let angle = start_deg + sweep * f64::from(i) / f64::from(count);
                let (sin, cos) = angle.to_radians().sin_cos();
                points.push((center.x + radius * cos, center.y + radius * sin));
            }
        }
    }
}

/// Whether `p` is inside the closed polygon `ring`, by the even-odd rule.
fn inside(ring: &[Xy], p: Xy) -> bool {
    let ends = ring.iter().skip(1).chain(ring.first());
    ring.iter().zip(ends).fold(false, |within, (a, b)| {
        let crosses =
            (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
        within ^ crosses
    })
}

fn near_edge(ring: &[Xy], p: Xy, margin: f64) -> bool {
    let ends = ring.iter().skip(1).chain(ring.first());
    ring.iter()
        .zip(ends)
        .any(|(&a, &b)| distance(p, a, b) <= margin)
}

/// The distance from `p` to the segment from `a` to `b`.
fn distance(p: Xy, a: Xy, b: Xy) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = dx * dx + dy * dy;
    let t = if square > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.0 + t * dx - p.0).hypot(a.1 + t * dy - p.1)
}

/// The part of the segment from `a` to `b` inside the box.
fn clip(a: Xy, b: Xy, window: &Bounds) -> Option<(Xy, Xy)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for (step, room) in [
        (-dx, a.0 - window.min.0),
        (dx, window.max.0 - a.0),
        (-dy, a.1 - window.min.1),
        (dy, window.max.1 - a.1),
    ] {
        if step == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if step < 0.0 {
            start = start.max(room / step);
        } else {
            end = end.min(room / step);
        }
    }
    let at = |t: f64| (a.0 + t * dx, a.1 + t * dy);
    (start <= end).then(|| (at(start), at(end)))
}

/// The ranks that the pairs `(higher, lower)` give, as low as they can be, and the number of
/// pairs that lie on a cycle, which give no order.
fn rank(above: &[(usize, usize)]) -> (BTreeMap<usize, i32>, usize) {
    let (part, parts) = components(above);
    let mut down = BTreeMap::<usize, Vec<usize>>::new();
    for &(higher, lower) in above {
        down.entry(higher).or_default().push(lower);
    }

    let cyclic = above
        .iter()
        .filter(|(h, l)| part.get(h) == part.get(l))
        .count();
    // The parts were found from the top down, so go through them from the bottom up.
    let mut ranks = BTreeMap::<usize, i32>::new();
    let mut ordered = BTreeSet::new();
    for members in parts.iter().rev() {
        for &node in members {
            let mut own = 0_i32;
            for &lower in down.get(&node).into_iter().flatten() {
                if part.get(&node) != part.get(&lower) {
                    ordered.extend([node, lower]);
                    let under = ranks.get(&lower).copied().unwrap_or(0);
                    own = own.max(under.saturating_add(1));
                }
            }
            ranks.insert(node, own);
        }
    }
    ranks.retain(|node, _| ordered.contains(node));
    (ranks, cyclic)
}

/// The strongly connected parts of the graph of the pairs `(higher, lower)`: the part of each
/// pour, and the members of each part, from the top down.
fn components(above: &[(usize, usize)]) -> (BTreeMap<usize, usize>, Vec<Vec<usize>>) {
    let mut down = BTreeMap::<usize, Vec<usize>>::new();
    let mut up = BTreeMap::<usize, Vec<usize>>::new();
    let mut nodes = BTreeSet::new();
    for &(higher, lower) in above {
        down.entry(higher).or_default().push(lower);
        up.entry(lower).or_default().push(higher);
        nodes.extend([higher, lower]);
    }

    // The strongly connected parts (Kosaraju), without recursion.
    let mut finished = Vec::with_capacity(nodes.len());
    let mut seen = BTreeSet::new();
    for &start in &nodes {
        let mut stack = vec![(start, false)];
        while let Some((node, done)) = stack.pop() {
            if done {
                finished.push(node);
            } else if seen.insert(node) {
                stack.push((node, true));
                stack.extend(down.get(&node).into_iter().flatten().map(|&n| (n, false)));
            }
        }
    }
    let mut part = BTreeMap::<usize, usize>::new();
    let mut parts = Vec::<Vec<usize>>::new();
    for &start in finished.iter().rev() {
        let mut members = Vec::new();
        let mut stack = vec![start];
        while let Some(node) = stack.pop() {
            if let std::collections::btree_map::Entry::Vacant(slot) = part.entry(node) {
                slot.insert(parts.len());
                members.push(node);
                stack.extend(up.get(&node).into_iter().flatten());
            }
        }
        if !members.is_empty() {
            parts.push(members);
        }
    }
    (part, parts)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_costs_what_keeping_it_takes() {
        let square = || {
            let at = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)];
            let point = |i: usize| b::Point {
                x: at[i % 4].0,
                y: at[i % 4].1,
            };
            b::Contour {
                segments: (0..4)
                    .map(|i| b::Segment::Line {
                        from: point(i),
                        to: point(i + 1),
                    })
                    .collect(),
            }
        };
        let pour = |net: usize| b::Pour {
            outline: square(),
            layers: BTreeSet::from([0]),
            net: Some(format!("N{net}")),
            fill: b::PourFill::Solid,
            copper: Vec::new(),
            clearance: None,
            thermal: None,
            min_width: None,
            islands: None,
            priority: None,
        };
        let board = b::Board {
            pours: (0..20).map(pour).collect(),
            ..b::Board::default()
        };
        let pours: Vec<usize> = (0..20).collect();
        // The 20 outlines of 4 corners, and the 190 pairs of them, but nothing to compare them.
        let list = 20 * 4 + 190 * (1 + KEEP_PAIR as u64);
        for (left, kept) in [(list, true), (list - 1, false)] {
            let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
            let mut steps = Steps {
                left,
                work: &mut work,
            };
            let (mut above, mut same, mut unknown) = (Vec::new(), Vec::new(), 0);
            let result = compare(
                &board,
                &pours,
                &mut steps,
                &mut above,
                &mut same,
                &mut unknown,
            );
            assert!(matches!(result, Err(Stop::Limit)));
            // Without the last pair, the list itself is what stops it.
            assert!(steps.left < 1 + KEEP_PAIR as u64);
            assert_eq!(steps.left == 0, kept);
        }
    }

    #[test]
    fn ranks_are_the_lowest_that_keep_the_order_and_a_cycle_gives_none() {
        let (ranks, cyclic) = rank(&[(2, 1), (1, 0), (2, 0), (3, 0)]);
        assert_eq!(ranks, BTreeMap::from([(0, 0), (1, 1), (2, 2), (3, 1)]));
        assert_eq!(cyclic, 0);

        let (ranks, cyclic) = rank(&[(0, 1), (1, 2), (2, 0)]);
        assert!(ranks.is_empty());
        assert_eq!(cyclic, 3);

        // The pair below the cycle keeps its order.
        let (ranks, cyclic) = rank(&[(0, 1), (1, 0), (1, 2)]);
        assert_eq!(ranks, BTreeMap::from([(1, 1), (2, 0)]));
        assert_eq!(cyclic, 2);
    }
}
