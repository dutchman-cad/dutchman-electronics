//! Copper areas whose holes touch: the same copper as separate contours.
//!
//! A reader lists what it cuts from an area one cut at a time. Altium's plane clearances and
//! thermal reliefs overlap where vias lie close together, and a pour or plane may be cut at its
//! own edge. A list of overlapping holes has no single meaning to a program that fills by
//! counting contours, so we join them. Lines and arcs stay exact: we only cut them where they
//! meet and leave out the parts that do not border copper.
use board_model::{Contour, Point, Segment};
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use dutchman_board_model::{self as n, BoxIndex};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

mod course;
mod untangle;
use course::Course;
pub(crate) use untangle::{contour_of, untangle, Untangled, SLIVER};

/// Millimeters: points and edges this close are the same.
const SAME: f64 = 1e-6;
/// Millimeters: the pieces that meet at one crossing were cut at points this close.
const MEET: f64 = 1e-5;
/// The most pairs of edges compared for one area. Beyond it the area stays as it was read.
const MAX_PAIRS: usize = 20_000_000;

/// One area: its outer contour and the holes in it.
pub(crate) type Area = (Contour, Vec<Contour>);

/// A line, or an arc of at most half a turn with angles in degrees.
#[derive(Clone, Copy, Debug)]
enum Edge {
    Line {
        from: Point,
        to: Point,
    },
    Arc {
        center: Point,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

/// Smallest x, smallest y, largest x, and largest y.
type Bounds = (f64, f64, f64, f64);

fn gap(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn on_circle(center: Point, radius: f64, deg: f64) -> Point {
    let (sin, cos) = deg.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

impl Edge {
    fn at(&self, t: f64) -> Point {
        match *self {
            Edge::Line { from, to } => Point {
                x: from.x + (to.x - from.x) * t,
                y: from.y + (to.y - from.y) * t,
            },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => on_circle(center, radius, start + sweep * t),
        }
    }

    fn part(&self, a: f64, b: f64) -> Edge {
        match *self {
            Edge::Line { .. } => Edge::Line {
                from: self.at(a),
                to: self.at(b),
            },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => Edge::Arc {
                center,
                radius,
                start: start + sweep * a,
                sweep: sweep * (b - a),
            },
        }
    }

    fn reversed(&self) -> Edge {
        match *self {
            Edge::Line { from, to } => Edge::Line { from: to, to: from },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => Edge::Arc {
                center,
                radius,
                start: start + sweep,
                sweep: -sweep,
            },
        }
    }

    fn length(&self) -> f64 {
        match *self {
            Edge::Line { from, to } => gap(from, to),
            Edge::Arc { radius, sweep, .. } => radius * sweep.to_radians().abs(),
        }
    }

    /// The direction of travel at `t`; its length has no meaning.
    fn direction(&self, t: f64) -> (f64, f64) {
        match *self {
            Edge::Line { from, to } => (to.x - from.x, to.y - from.y),
            Edge::Arc { start, sweep, .. } => {
                let (sin, cos) = (start + sweep * t).to_radians().sin_cos();
                (-sin * sweep.signum(), cos * sweep.signum())
            }
        }
    }

    fn bounds(&self) -> Bounds {
        match *self {
            Edge::Line { from, to } => (
                from.x.min(to.x),
                from.y.min(to.y),
                from.x.max(to.x),
                from.y.max(to.y),
            ),
            // The whole circle: a wider box only costs a comparison.
            Edge::Arc { center, radius, .. } => (
                center.x - radius,
                center.y - radius,
                center.x + radius,
                center.y + radius,
            ),
        }
    }

    /// Where `p` lies on this edge, from 0 to 1; `None` when it does not.
    fn locate(&self, p: Point) -> Option<f64> {
        if gap(self.at(0.0), p) <= SAME {
            return Some(0.0);
        }
        if gap(self.at(1.0), p) <= SAME {
            return Some(1.0);
        }
        match *self {
            Edge::Line { from, to } => {
                let (dx, dy) = (to.x - from.x, to.y - from.y);
                let t = ((p.x - from.x) * dx + (p.y - from.y) * dy) / (dx * dx + dy * dy);
                ((0.0..=1.0).contains(&t) && gap(self.at(t), p) <= SAME).then_some(t)
            }
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                if (gap(center, p) - radius).abs() > SAME {
                    return None;
                }
                let angle = (p.y - center.y).atan2(p.x - center.x).to_degrees();
                let along = ((angle - start) * sweep.signum()).rem_euclid(360.0);
                (along <= sweep.abs()).then(|| along / sweep.abs())
            }
        }
    }

    /// The signed angle this edge covers seen from `p`, in radians.
    fn angle_from(&self, p: Point) -> f64 {
        let (a, b) = (self.at(0.0), self.at(1.0));
        let (ax, ay, bx, by) = (a.x - p.x, a.y - p.y, b.x - p.x, b.y - p.y);
        let cross = ax * by - ay * bx;
        let dot = ax * bx + ay * by;
        let chord = cross.atan2(dot);
        match *self {
            Edge::Line { .. } => chord,
            Edge::Arc {
                center,
                radius,
                sweep,
                ..
            } => {
                let turn = sweep.signum();
                if cross == 0.0 && dot < 0.0 {
                    // On the chord itself: the arc passes on its own side.
                    turn * PI
                } else if turn * cross < 0.0 && gap(center, p) < radius {
                    // Between the chord and the arc.
                    chord + turn * TAU
                } else {
                    chord
                }
            }
        }
    }

    /// Twice the area between this edge and the origin, counterclockwise positive.
    fn twice_area(&self) -> f64 {
        self.twice_area_from(Point { x: 0.0, y: 0.0 })
    }

    /// Twice the area between this edge and `o`, counterclockwise positive.
    fn twice_area_from(&self, o: Point) -> f64 {
        let (a, b) = (self.at(0.0), self.at(1.0));
        let chord = (a.x - o.x) * (b.y - o.y) - (b.x - o.x) * (a.y - o.y);
        match *self {
            Edge::Line { .. } => chord,
            Edge::Arc { radius, sweep, .. } => {
                let turn = sweep.to_radians();
                chord + radius * radius * (turn - turn.sin())
            }
        }
    }

    fn segment(&self) -> Segment {
        match *self {
            Edge::Line { from, to } => Segment::Line { from, to },
            Edge::Arc {
                center,
                radius,
                start,
                sweep,
            } => Segment::Arc {
                center,
                radius,
                start_deg: start,
                end_deg: start + sweep,
                clockwise: sweep < 0.0,
            },
        }
    }
}

/// The points two edges share. Where they run along each other, the ends of the shared part.
fn meeting_points(a: &Edge, b: &Edge) -> Vec<Point> {
    let mut found = vec![a.at(0.0), a.at(1.0), b.at(0.0), b.at(1.0)];
    match (*a, *b) {
        (Edge::Line { from, to }, Edge::Line { from: c, to: d }) => {
            let (ux, uy, vx, vy) = (to.x - from.x, to.y - from.y, d.x - c.x, d.y - c.y);
            let cross = ux * vy - uy * vx;
            if cross != 0.0 {
                let t = ((c.x - from.x) * vy - (c.y - from.y) * vx) / cross;
                found.push(a.at(t));
            }
        }
        (Edge::Line { from, to }, Edge::Arc { center, radius, .. })
        | (Edge::Arc { center, radius, .. }, Edge::Line { from, to }) => {
            let length = gap(from, to);
            let (ux, uy) = ((to.x - from.x) / length, (to.y - from.y) / length);
            let along = (center.x - from.x) * ux + (center.y - from.y) * uy;
            let off = (center.x - from.x) * uy - (center.y - from.y) * ux;
            // A line that only touches the circle may miss it by rounding.
            let half = (radius * radius - off * off).max(0.0).sqrt();
            found.extend([along - half, along + half].map(|s| Point {
                x: from.x + ux * s,
                y: from.y + uy * s,
            }));
        }
        (
            Edge::Arc { center, radius, .. },
            Edge::Arc {
                center: other,
                radius: r,
                ..
            },
        ) => {
            let apart = gap(center, other);
            if apart > SAME {
                let (ux, uy) = ((other.x - center.x) / apart, (other.y - center.y) / apart);
                let along = (apart * apart + radius * radius - r * r) / (2.0 * apart);
                let half = (radius * radius - along * along).max(0.0).sqrt();
                found.extend([-half, half].map(|h| Point {
                    x: center.x + ux * along - uy * h,
                    y: center.y + uy * along + ux * h,
                }));
            }
        }
    }
    found.retain(|p| a.locate(*p).is_some() && b.locate(*p).is_some());
    found
}

fn twice_area(edges: &[Edge]) -> f64 {
    edges.iter().map(Edge::twice_area).sum()
}

/// The cell of a place, in a grid of cells twice as wide as [`MEET`]: points no farther apart than
/// that lie in one cell or in neighbors.
fn cell(p: Point) -> (i64, i64) {
    let size = 2.0 * MEET;
    ((p.x / size).floor() as i64, (p.y / size).floor() as i64)
}

/// The cell of a place and its eight neighbors.
fn cells_near(p: Point) -> impl Iterator<Item = (i64, i64)> {
    let (x, y) = cell(p);
    let rows = y.saturating_sub(1)..=y.saturating_add(1);
    (x.saturating_sub(1)..=x.saturating_add(1)).flat_map(move |x| rows.clone().map(move |y| (x, y)))
}

/// Whether a closed contour goes around `p`. [`Course::goes_around`] tells the same quicker.
fn goes_around(edges: &[Edge], p: Point) -> bool {
    edges.iter().map(|e| e.angle_from(p)).sum::<f64>().abs() > PI
}

/// The bounds as a box to search for or in, a little larger so that rounding hides nothing.
fn boxed(b: Bounds) -> n::Bounds {
    n::Bounds {
        left: b.0,
        bottom: b.1,
        right: b.2,
        top: b.3,
    }
    .grown(SAME)
}

/// The smallest bounds around all edges.
fn bounds_of(edges: &[Edge]) -> Bounds {
    edges.iter().map(Edge::bounds).fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
    )
}

fn overlap(a: Bounds, b: Bounds) -> bool {
    a.0 <= b.2 + SAME && b.0 <= a.2 + SAME && a.1 <= b.3 + SAME && b.1 <= a.3 + SAME
}

/// A contour that keeps the copper on its left: the outer one runs counterclockwise, and a hole
/// clockwise.
struct Ring {
    edges: Vec<Edge>,
    /// Finds the edges near a place.
    index: BoxIndex,
    /// Tells quickly whether the contour goes around a place.
    course: Course,
    bounds: Bounds,
    hole: bool,
}

impl Ring {
    fn new(contour: &Contour, hole: bool) -> Option<Ring> {
        let mut edges = Vec::new();
        for segment in &contour.segments {
            match *segment {
                Segment::Line { from, to } => edges.push(Edge::Line { from, to }),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let sweep = segment.sweep_deg()?;
                    let whole = Edge::Arc {
                        center,
                        radius,
                        start: start_deg,
                        sweep,
                    };
                    if sweep.abs() > crate::HALF_TURN {
                        edges.extend([whole.part(0.0, 0.5), whole.part(0.5, 1.0)]);
                    } else {
                        edges.push(whole);
                    }
                }
            }
        }
        edges.retain(|e| e.length() > SAME);
        let area = twice_area(&edges);
        if !area.is_finite() || area == 0.0 {
            return None;
        }
        if (area > 0.0) == hole {
            edges.reverse();
            for edge in &mut edges {
                *edge = edge.reversed();
            }
        }
        let bounds = bounds_of(&edges);
        Some(Ring {
            index: BoxIndex::new(edges.iter().map(|e| boxed(e.bounds()))),
            course: Course::new(&edges),
            edges,
            bounds,
            hole,
        })
    }
}

/// The outer ring, which comes first, and the holes of one area, with an index of their bounds.
struct Rings {
    all: Vec<Ring>,
    index: BoxIndex,
}

impl Rings {
    /// The rings before ring `own`, which is `ring`, whose bounds overlap its bounds.
    fn before(
        &self,
        own: usize,
        ring: &Ring,
        work: &mut WorkMeter,
    ) -> Result<Vec<usize>, BudgetExceeded> {
        let mut near = self.index.near(&boxed(ring.bounds), work)?;
        near.retain(|i| {
            let other = self.all.get(*i).filter(|_| *i < own);
            other.is_some_and(|r| overlap(r.bounds, ring.bounds))
        });
        Ok(near)
    }
}

/// Whether `edge`, a piece of ring `own` that no other ring crosses, borders copper.
fn borders_copper(
    rings: &Rings,
    own: usize,
    edge: &Edge,
    work: &mut WorkMeter,
) -> Result<bool, BudgetExceeded> {
    let middle = edge.at(0.5);
    let (dx, dy) = edge.direction(0.5);
    let place = (middle.x, middle.y, middle.x, middle.y);
    // Far from the outer ring there is no copper. A hole that is far away changes nothing.
    let outer = rings.all.first();
    if own != 0 && outer.is_none_or(|r| !overlap(r.bounds, place)) {
        return Ok(false);
    }
    for i in rings.index.near(&boxed(place), work)? {
        let ring = match rings.all.get(i) {
            Some(ring) if i != own && overlap(ring.bounds, place) => ring,
            _ => continue,
        };
        // The first edge that runs here. One that does has a box that touches this place.
        let mut near = ring.index.near(&boxed(place), work)?;
        near.sort_unstable();
        let along = near
            .iter()
            .filter_map(|k| ring.edges.get(*k))
            .find_map(|e| e.locate(middle).map(|t| e.direction(t)));
        if let Some((x, y)) = along {
            // Two contours share this edge. Running the same way they border the same copper, so
            // one of them stays; otherwise nothing is left between them.
            if dx * x + dy * y < 0.0 || i < own {
                return Ok(false);
            }
        } else if ring.course.goes_around(&ring.edges, middle, work)? == ring.hole {
            return Ok(false);
        }
    }
    Ok(true)
}

/// One piece of a cut contour, with the index of the piece that follows it there.
struct Piece {
    edge: Edge,
    next: usize,
    kept: bool,
}

/// Joins the kept pieces into closed contours. `None` when one of them has no continuation.
fn join(
    mut pieces: Vec<Piece>,
    work: &mut WorkMeter,
) -> Result<Option<Vec<Vec<Edge>>>, BudgetExceeded> {
    // The kept pieces by the place they start at.
    let mut starts: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (i, piece) in pieces.iter().enumerate().filter(|(_, p)| p.kept) {
        let start = cell(piece.edge.at(0.0));
        starts.entry(start).or_default().push(i);
    }
    let mut loops = Vec::new();
    for first in 0..pieces.len() {
        let mut edges = Vec::new();
        let mut at = first;
        while let Some(piece) = pieces.get_mut(at).filter(|p| p.kept) {
            piece.kept = false;
            let (edge, own) = (piece.edge, piece.next);
            edges.push(edge);
            let end = edge.at(1.0);
            let open = |i: usize| i == first || pieces.get(i).is_some_and(|p| p.kept);
            let next = if open(own) {
                own
            } else {
                let near: Vec<usize> = cells_near(end)
                    .filter_map(|place| starts.get(&place))
                    .flatten()
                    .copied()
                    .collect();
                work.spend(near.len() as u64)?;
                let nearest = near
                    .into_iter()
                    .filter(|i| open(*i))
                    .filter_map(|i| Some((i, gap(pieces.get(i)?.edge.at(0.0), end))))
                    .filter(|(_, d)| *d <= MEET)
                    .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
                match nearest {
                    Some((i, _)) => i,
                    None => return Ok(None),
                }
            };
            if next == first {
                break;
            }
            at = next;
        }
        if !edges.is_empty() {
            loops.push(edges);
        }
    }
    Ok(Some(loops))
}

/// The same copper as areas whose contours do not cross, overlap, or lie inside another hole.
/// Copper that the holes cut off from the rest is an area of its own; the largest comes first.
///
/// `None` when the area already is that way, or when its contours cannot be joined; the caller
/// then keeps the area as it was read. An error means that `work` is spent.
pub(crate) fn separate(
    contour: &Contour,
    holes: &[Contour],
    work: &mut WorkMeter,
) -> Result<Option<Vec<Area>>, BudgetExceeded> {
    if holes.is_empty() {
        return Ok(None);
    }
    let Some(rings) = rings(contour, holes) else {
        return Ok(None);
    };
    let Some((loops, pieces)) = cut(&rings, work)? else {
        return Ok(None);
    };
    let Some(joined) = join(pieces, work)? else {
        return Ok(None);
    };
    areas(loops.into_iter().chain(joined), work)
}

/// The contours of one area. `None` when one of them encloses nothing.
fn rings(contour: &Contour, holes: &[Contour]) -> Option<Rings> {
    let mut rings = vec![Ring::new(contour, false)?];
    for hole in holes {
        rings.push(Ring::new(hole, true)?);
    }
    Some(Rings {
        index: BoxIndex::new(rings.iter().map(|r| boxed(r.bounds))),
        all: rings,
    })
}

/// Cuts every ring where it meets another one. Returns the rings that nothing meets and that
/// border copper, and the pieces of the others. `None` when nothing has to change, or when the
/// rings have too many edges near each other.
#[allow(clippy::type_complexity)]
fn cut(
    area: &Rings,
    work: &mut WorkMeter,
) -> Result<Option<(Vec<Vec<Edge>>, Vec<Piece>)>, BudgetExceeded> {
    let rings = &area.all;
    // Where each edge of each ring meets another ring.
    let mut cuts: Vec<Vec<Vec<f64>>> = rings
        .iter()
        .map(|r| vec![Vec::new(); r.edges.len()])
        .collect();
    let mut touched = vec![false; rings.len()];
    let mut pairs = 0usize;
    for (j, b) in rings.iter().enumerate() {
        for i in area.before(j, b, work)? {
            let edges = rings.get(i).map_or(0, |a| a.edges.len());
            pairs = pairs.saturating_add(edges.saturating_mul(b.edges.len()));
            if pairs > MAX_PAIRS {
                return Ok(None);
            }
        }
    }
    for (j, b) in rings.iter().enumerate() {
        for i in area.before(j, b, work)? {
            let Some(a) = rings.get(i) else {
                continue;
            };
            for m in a.index.near(&boxed(b.bounds), work)? {
                let Some(e) = a.edges.get(m) else {
                    continue;
                };
                let box_e = e.bounds();
                for n in b.index.near(&boxed(box_e), work)? {
                    let Some(f) = b.edges.get(n).filter(|f| overlap(box_e, f.bounds())) else {
                        continue;
                    };
                    for p in meeting_points(e, f) {
                        for (ring, index, edge) in [(i, m, e), (j, n, f)] {
                            if let Some(flag) = touched.get_mut(ring) {
                                *flag = true;
                            }
                            let list = cuts.get_mut(ring).and_then(|c| c.get_mut(index));
                            if let (Some(t), Some(list)) = (edge.locate(p), list) {
                                list.push(t);
                            }
                        }
                    }
                }
            }
        }
    }

    let mut loops: Vec<Vec<Edge>> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut changed = false;
    for (i, ((ring, cuts), touched)) in rings.iter().zip(&mut cuts).zip(&touched).enumerate() {
        if !touched {
            let Some(edge) = ring.edges.first() else {
                return Ok(None);
            };
            // Nothing meets this ring, so it borders copper as a whole or not at all.
            if borders_copper(area, i, edge, work)? {
                loops.push(ring.edges.clone());
            } else {
                changed = true;
            }
            continue;
        }
        changed = true;
        let start = pieces.len();
        for (edge, cuts) in ring.edges.iter().zip(cuts) {
            for part in parts(edge, cuts) {
                pieces.push(Piece {
                    kept: borders_copper(area, i, &part, work)?,
                    edge: part,
                    next: pieces.len() + 1,
                });
            }
        }
        if let Some(last) = pieces.last_mut() {
            last.next = start;
        }
    }
    Ok(changed.then_some((loops, pieces)))
}

/// An edge cut at the given places along it, from 0 to 1.
fn parts(edge: &Edge, cuts: &mut [f64]) -> Vec<Edge> {
    cuts.sort_by(f64::total_cmp);
    let mut parts = Vec::new();
    let mut from = 0.0;
    for t in cuts.iter().copied().chain([1.0]) {
        let part = edge.part(from, t);
        let rest = edge.part(t, 1.0);
        // The last part takes whatever is left, however short.
        if t < 1.0 && (part.length() <= SAME || rest.length() <= SAME) {
            continue;
        }
        if part.length() > 0.0 {
            parts.push(part);
        }
        from = t;
    }
    parts
}

/// Closed contours as areas with their holes, the largest first. `None` when a hole has no
/// area around it, or no area is left.
fn areas(
    loops: impl Iterator<Item = Vec<Edge>>,
    work: &mut WorkMeter,
) -> Result<Option<Vec<Area>>, BudgetExceeded> {
    // Contours without an area are what is left of two holes that only touch.
    let sized = loops
        .map(|edges| (twice_area(&edges), edges))
        .filter(|(area, _)| area.abs() > SAME * SAME)
        .collect();
    let found = nested(sized, work)?.filter(|areas| !areas.is_empty());
    Ok(found.map(|areas| {
        areas
            .into_iter()
            .map(|(edges, holes)| (drawn(&edges), holes.iter().map(|h| drawn(h)).collect()))
            .collect()
    }))
}

/// The edges of one area: its outer contour and the holes in it.
type Loops = (Vec<Edge>, Vec<Vec<Edge>>);

/// Gives each hole to the area it was cut from. Each contour comes with twice its area, which is
/// negative for a hole. `None` when a hole has no area around it.
fn nested(
    mut sized: Vec<(f64, Vec<Edge>)>,
    work: &mut WorkMeter,
) -> Result<Option<Vec<Loops>>, BudgetExceeded> {
    sized.sort_by(|a, b| b.0.total_cmp(&a.0));
    let (outer, inner): (Vec<_>, Vec<_>) = sized.into_iter().partition(|(area, _)| *area > 0.0);
    let outer: Vec<Vec<Edge>> = outer.into_iter().map(|(_, edges)| edges).collect();
    let mut holes: Vec<Vec<Vec<Edge>>> = vec![Vec::new(); outer.len()];
    // Made for an area when the first hole that may lie in it asks.
    let mut courses: Vec<Option<Course>> = outer.iter().map(|_| None).collect();
    let index = BoxIndex::new(outer.iter().map(|edges| boxed(bounds_of(edges))));
    for (_, hole) in inner {
        let Some(place) = hole.first().map(|e| e.at(0.5)) else {
            return Ok(None);
        };
        // The smallest area around the hole is the one it was cut from.
        let mut around = index.near(&boxed((place.x, place.y, place.x, place.y)), work)?;
        around.sort_unstable_by(|a, b| b.cmp(a));
        let mut own = None;
        for i in around {
            let (Some(edges), Some(course)) = (outer.get(i), courses.get_mut(i)) else {
                continue;
            };
            if course.is_none() {
                work.spend(edges.len() as u64)?;
            }
            let course = course.get_or_insert_with(|| Course::new(edges));
            if course.goes_around(edges, place, work)? {
                own = Some(i);
                break;
            }
        }
        let Some(holes) = own.and_then(|i| holes.get_mut(i)) else {
            return Ok(None);
        };
        holes.push(hole);
    }
    Ok(Some(outer.into_iter().zip(holes).collect()))
}

fn drawn(edges: &[Edge]) -> Contour {
    Contour {
        segments: edges.iter().map(Edge::segment).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn separate(contour: &Contour, holes: &[Contour]) -> Option<Vec<Area>> {
        let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
        super::separate(contour, holes, &mut work).unwrap()
    }

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
        let corners = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
        let next = corners.iter().cycle().skip(1);
        Contour {
            segments: corners
                .iter()
                .zip(next)
                .map(|(&from, &to)| Segment::Line { from, to })
                .collect(),
        }
    }

    fn circle(center: Point, radius: f64) -> Contour {
        Contour {
            segments: vec![Segment::Arc {
                center,
                radius,
                start_deg: 0.0,
                end_deg: 360.0,
                clockwise: false,
            }],
        }
    }

    /// The copper of one area: its outer contour less its holes.
    fn area(area: &Area) -> f64 {
        let of = |c: &Contour| twice_area(&Ring::new(c, false).unwrap().edges) / 2.0;
        of(&area.0) - area.1.iter().map(of).sum::<f64>()
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-9, "{a} != {b}");
    }

    #[test]
    fn holes_that_are_apart_stay_as_they_were() {
        let holes = [circle(p(3.0, 5.0), 1.0), square(6.0, 4.0, 8.0, 6.0)];
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &holes).is_none());
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &[]).is_none());
    }

    #[test]
    fn two_overlapping_circles_become_one_hole_of_their_arcs() {
        let holes = [circle(p(4.0, 5.0), 1.0), circle(p(5.0, 5.0), 1.0)];
        let found = separate(&square(0.0, 0.0, 10.0, 10.0), &holes).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.len(), 1);
        // The lens two unit circles one apart share is 2 pi / 3 - sqrt(3) / 2.
        let lens = 2.0 * PI / 3.0 - 3f64.sqrt() / 2.0;
        near(area(&found[0]), 100.0 - (2.0 * PI - lens));
        for segment in &found[0].1[0].segments {
            let Segment::Arc { center, radius, .. } = segment else {
                panic!("{segment:?}")
            };
            assert!(center.y == 5.0 && (center.x == 4.0 || center.x == 5.0));
            near(*radius, 1.0);
        }
    }

    #[test]
    fn holes_that_share_an_edge_or_lie_in_each_other_join() {
        let board = square(0.0, 0.0, 10.0, 10.0);
        let side_by_side = [square(2.0, 2.0, 4.0, 4.0), square(4.0, 2.0, 6.0, 4.0)];
        let nested = [square(2.0, 2.0, 6.0, 4.0), circle(p(4.0, 3.0), 0.5)];
        let twice = [square(2.0, 2.0, 6.0, 4.0), square(2.0, 2.0, 6.0, 4.0)];
        for holes in [side_by_side, nested, twice] {
            let found = separate(&board, &holes).unwrap();
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].1.len(), 1);
            near(area(&found[0]), 92.0);
        }
    }

    #[test]
    fn a_hole_across_the_edge_becomes_a_notch() {
        let found = separate(
            &square(0.0, 0.0, 10.0, 10.0),
            &[circle(p(0.0, 5.0), 1.0), circle(p(20.0, 5.0), 1.0)],
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].1.is_empty());
        near(area(&found[0]), 100.0 - PI / 2.0);
    }

    #[test]
    fn copper_that_is_cut_off_is_an_area_of_its_own() {
        // Four bars around a 2 by 2 island, which has a hole of its own.
        let holes = [
            square(3.0, 3.0, 7.0, 4.0),
            square(3.0, 6.0, 7.0, 7.0),
            square(3.0, 3.0, 4.0, 7.0),
            square(6.0, 3.0, 7.0, 7.0),
            circle(p(5.0, 5.0), 0.5),
        ];
        let found = separate(&square(0.0, 0.0, 10.0, 10.0), &holes).unwrap();
        assert_eq!(found.len(), 2);
        near(area(&found[0]), 100.0 - 16.0);
        near(area(&found[1]), 4.0 - PI / 4.0);
        assert_eq!((found[0].1.len(), found[1].1.len()), (1, 1));
    }

    #[test]
    fn many_holes_in_a_long_outline_take_little_work() {
        // An outline of 10,000 edges, and 400 pairs of circles that overlap.
        let side = 2_500_u32;
        let at = |i: u32| {
            let along = f64::from(i % side) / f64::from(side) * 100.0;
            match i / side {
                0 => p(along, 0.0),
                1 => p(100.0, along),
                2 => p(100.0 - along, 100.0),
                _ => p(0.0, 100.0 - along),
            }
        };
        let count = 4 * side;
        let outline = Contour {
            segments: (0..count)
                .map(|i| Segment::Line {
                    from: at(i),
                    to: at((i + 1) % count),
                })
                .collect(),
        };
        let holes: Vec<Contour> = (0..400_u32)
            .flat_map(|i| {
                let x = f64::from(i % 20) * 4.5 + 5.0;
                let y = f64::from(i / 20) * 4.5 + 5.0;
                [circle(p(x, y), 1.0), circle(p(x + 1.0, y), 1.0)]
            })
            .collect();
        let mut work = WorkMeter::new(&dutchman_board_core::Budget::default());
        let found = super::separate(&outline, &holes, &mut work)
            .unwrap()
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.len(), 400);
        let lens = 2.0 * PI / 3.0 - 3f64.sqrt() / 2.0;
        let left = 10_000.0 - 400.0 * (2.0 * PI - lens);
        assert!((area(&found[0]) - left).abs() < 1e-6);
        assert!(work.used() < 5_000_000, "{}", work.used());
    }

    /// An inner split of a plane as the Altium reader cuts it out: four lines 0.5 wide along
    /// (20, 10) to (30, 20), the inner outline 0.002 inside them, and a stroke 0.02 wide along
    /// that outline. Together they are one hole, 10.5 square with its corners rounded by 0.25.
    #[test]
    fn a_split_with_the_lines_around_it_becomes_one_hole() {
        let slot = |a: Point, b: Point, width: f64| {
            board_model::Hole::Slot {
                width,
                length: gap(a, b) + width,
                rotation_deg: (b.y - a.y).atan2(b.x - a.x).to_degrees(),
            }
            .outline(p((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), 0.0)
        };
        let around = |c: &Contour, width: f64| -> Vec<Contour> {
            c.segments
                .iter()
                .map(|s| match *s {
                    Segment::Line { from, to } => slot(from, to, width),
                    Segment::Arc { .. } => panic!("{s:?}"),
                })
                .collect()
        };
        let inner = square(20.252, 10.252, 29.748, 19.748);
        let mut holes = around(&square(20.0, 10.0, 30.0, 20.0), 0.5);
        holes.extend(around(&inner, 0.02));
        holes.push(inner);
        let found = separate(&square(0.0, 0.0, 50.0, 30.0), &holes).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.len(), 1);
        let hole = 10.5 * 10.5 - (4.0 - PI) * 0.25 * 0.25;
        assert!((area(&found[0]) - (1500.0 - hole)).abs() < 1e-6);
    }

    #[test]
    fn contours_without_an_area_are_left_as_read() {
        let flat = square(2.0, 2.0, 2.0, 4.0);
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &[flat]).is_none());
        let holes = [circle(p(2.0, 2.0), f64::NAN), circle(p(2.0, 2.0), 1.0)];
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &holes).is_none());
        // Nothing is left of an area that one hole covers.
        let all = [square(-1.0, -1.0, 11.0, 11.0)];
        assert!(separate(&square(0.0, 0.0, 10.0, 10.0), &all).is_none());
    }
}
