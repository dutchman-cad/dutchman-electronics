//! The check as it was with every round shape sampled into a ring of points. Tests compare the
//! check with it; nothing else uses it. It takes the holes of an area as they are, so only boards
//! whose holes keep apart from each other and inside their outline are compared with it;
//! `holes_tests.rs` has a reference of its own for the others.
use super::*;
use crate::{Hole, MaskOpening, Side};
use geo::Contains;

struct Budget {
    vertices: usize,
    work: usize,
    max_vertices: usize,
    max_work: usize,
    /// How far a chord may lie inside its arc.
    chord: f64,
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
        let mut points = Vec::new();
        for segment in &contour.segments {
            let samples = match *segment {
                Segment::Line { from, to } => vec![from, to],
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
                    let step = (2.0 * (1.0 - (self.chord / radius).min(1.0)).acos()).min(0.1);
                    let count = (sweep.abs() / step).ceil();
                    if !count.is_finite() || count > 100_000.0 {
                        return Err("more than 100,000 chords in one arc");
                    }
                    let count = (count as u32).max(1);
                    (0..=count)
                        .map(|i| {
                            let angle =
                                start_deg.to_radians() + sweep * f64::from(i) / f64::from(count);
                            Point {
                                x: center.x + radius * angle.cos(),
                                y: center.y + radius * angle.sin(),
                            }
                        })
                        .collect()
                }
            };
            for p in samples {
                self.vertices = self
                    .vertices
                    .checked_add(1)
                    .ok_or("more than 1,000,000 curve points")?;
                if self.vertices > self.max_vertices {
                    return Err("more than 1,000,000 curve points");
                }
                if !p.x.is_finite() || !p.y.is_finite() || p.x.abs() > 1e7 || p.y.abs() > 1e7 {
                    return Err("a coordinate is not finite or exceeds 10,000,000 mm");
                }
                points.push(Coord { x: p.x, y: p.y });
            }
        }
        if points.len() < 3 {
            return Err("a contour has fewer than three points");
        }
        let first = points.first().copied().ok_or("a contour has no points")?;
        if points.last() != Some(&first) {
            points.push(first);
        }
        Ok(LineString::new(points))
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

/// A polygon with its edges indexed, so that contact tests compare only nearby edges.
struct Shape {
    polygon: Polygon<f64>,
    edges: RTree<Edge>,
    bounds: AABB<[f64; 2]>,
}
impl Shape {
    fn new(polygon: Polygon<f64>) -> Self {
        let edges = std::iter::once(polygon.exterior())
            .chain(polygon.interiors())
            .flat_map(|ring| ring.lines())
            .map(Edge)
            .collect();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for c in &polygon.exterior().0 {
            lo = [lo[0].min(c.x), lo[1].min(c.y)];
            hi = [hi[0].max(c.x), hi[1].max(c.y)];
        }
        Self {
            polygon,
            edges: RTree::bulk_load(edges),
            bounds: AABB::from_corners(lo, hi),
        }
    }
    /// Whether the two boundaries touch or cross.
    fn edges_meet(&self, other: &Self, budget: &mut Budget) -> Result<bool, &'static str> {
        let (few, many) = if self.edges.size() <= other.edges.size() {
            (self, other)
        } else {
            (other, self)
        };
        for edge in few.edges.iter() {
            budget.work(1)?;
            for near in many.edges.locate_in_envelope_intersecting(&edge.envelope()) {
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
        budget.work(1)?;
        let Some(c) = other.polygon.exterior().0.first() else {
            return Ok(false);
        };
        let [lo_x, lo_y] = self.bounds.lower();
        let [hi_x, hi_y] = self.bounds.upper();
        if c.x < lo_x || c.x > hi_x || c.y < lo_y || c.y > hi_y {
            return Ok(false);
        }
        // Crossing count of a ray toward +x over the edges whose boxes it passes: the outer
        // ring and the holes together give an odd count exactly inside the area.
        let ray = AABB::from_corners([c.x, c.y], [hi_x, c.y]);
        let mut inside = false;
        for edge in self.edges.locate_in_envelope_intersecting(&ray) {
            budget.work(1)?;
            let Line { start: a, end: b } = edge.0;
            if (a.y > c.y) != (b.y > c.y) {
                let x = a.x + (c.y - a.y) * (b.x - a.x) / (b.y - a.y);
                if x > c.x {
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
    shape: Shape,
    barrel: Option<Shape>,
    implied: bool,
    item: usize,
    bounds: AABB<[f64; 2]>,
}
impl RTreeObject for Piece {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.bounds
    }
}

pub(super) fn contacts(
    board: &Board,
    max_vertices: usize,
    max_work: usize,
    chord: f64,
) -> Result<Contacts<'_>, &'static str> {
    if board.copper.len() > MAX_ITEMS {
        return Err("more than 200,000 source items");
    }
    if board.layers.len() > 256 {
        return Err("more than 256 layers");
    }
    // Bound the original contours before any shape is cloned or expanded by layer.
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
    // Items are expanded onto copper and plane layers only, so only those multiply the work;
    // an Eagle board lists about a hundred layers, nearly all of them drawings.
    if source_vertices
        .checked_mul(layers.len().max(1))
        .is_none_or(|n| n > max_vertices)
    {
        return Err("more than 1,000,000 source segments expanded by layer");
    }
    let mut budget = Budget {
        vertices: 0,
        work: 0,
        max_vertices,
        max_work,
        chord,
    };
    let mut items = Vec::new();
    let mut parents = BTreeMap::new();
    let mut trees: BTreeMap<usize, RTree<Piece>> = BTreeMap::new();
    let mut labels = Vec::new();
    let mut barrels = BTreeMap::new();
    for (item_id, item) in board.copper.iter().enumerate() {
        let shapes = geometry(board, item, &layers)?;
        if shapes.is_empty()
            && !matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. })
        {
            return Err("an item has no copper shape");
        }
        // A custom pad is several shapes drilled as one: a shape whose edge the drill crosses is
        // sound where another shape of the pad on that layer holds the whole drill.
        let mut held = BTreeSet::new();
        let mut crossed = BTreeSet::new();
        for (layer, contour, holes, plated, implied) in shapes {
            if !layers.contains(&layer) {
                return Err("an item refers to a nonphysical copper layer");
            }
            let mut polygon = budget.polygon(&contour, &holes)?;
            let mut barrel = None;
            let drilled = matches!(
                item,
                CopperItem::Pad { .. } | CopperItem::PolygonPad { .. } | CopperItem::Via { .. }
            );
            if let Some(ring) = polygon.interiors().first().filter(|_| drilled).cloned() {
                let solid = Shape::new(Polygon::new(polygon.exterior().clone(), vec![]));
                let drill = Shape::new(Polygon::new(ring, vec![]));
                let equal = solid.polygon == drill.polygon;
                let meets = !equal && solid.edges_meet(&drill, &mut budget)?;
                let (in_land, over_land) = if equal {
                    (true, true)
                } else if meets {
                    let pairs = solid.edges.size().checked_mul(drill.edges.size());
                    budget.work(
                        pairs
                            .and_then(|n| n.checked_mul(2))
                            .ok_or("contact work count overflow")?,
                    )?;
                    (
                        solid.polygon.contains(&drill.polygon),
                        drill.polygon.contains(&solid.polygon),
                    )
                } else {
                    (
                        solid.holds(&drill, &mut budget)?,
                        drill.holds(&solid, &mut budget)?,
                    )
                };
                if in_land || over_land {
                    held.insert(layer);
                }
                if over_land {
                    if !plated {
                        continue;
                    }
                    polygon = drill.polygon.clone();
                } else if !in_land {
                    if meets {
                        if !plated {
                            return Err("a drill partly crosses its land boundary");
                        }
                        crossed.insert(layer);
                    }
                    // The hole is elsewhere, or another shape has it: nothing is cut from this one.
                    polygon = solid.polygon;
                }
                // A detached custom-pad shape does not touch its pad's barrel.
                if plated && (in_land || over_land || meets) {
                    barrel = Some(drill);
                }
            }
            let attached = barrel.is_some();
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for c in &polygon.exterior().0 {
                let [x, y] = lo;
                lo = [x.min(c.x), y.min(c.y)];
                let [x, y] = hi;
                hi = [x.max(c.x), y.max(c.y)];
            }
            let id = labels.len();
            if id >= MAX_ITEMS {
                return Err("more than 200,000 expanded copper pieces");
            }
            labels.push((item.net(), !matches!(item, CopperItem::Region { .. })));
            items.push(item_id);
            parents.insert(id, id);
            let piece = Piece {
                shape: Shape::new(polygon),
                barrel,
                implied,
                item: id,
                bounds: AABB::from_corners(lo, hi),
            };
            let tree = trees.entry(layer).or_default();
            for other in tree.locate_in_envelope_intersecting(&piece.bounds) {
                budget.work(1)?;
                if root(&mut parents, id) == root(&mut parents, other.item) {
                    continue;
                }
                // An implied plane land is not copper: a plane's own holes say how it meets a
                // hole (copper up to the barrel when connected, a clearance when not), so only the
                // barrel counts, against copper of any net.
                let a = if piece.implied {
                    piece.barrel.as_ref()
                } else {
                    Some(&piece.shape)
                };
                let b = if other.implied {
                    other.barrel.as_ref()
                } else {
                    Some(&other.shape)
                };
                if let Some((a, b)) = a.zip(b) {
                    if a.touches(b, &mut budget)? {
                        join(&mut parents, id, other.item);
                    }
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
        // Which tracks a drill takes is exact, the same for both checks.
        drilled: drilled::items(
            board,
            &mut super::Budget {
                point_work: false,
                vertices: 0,
                work: 0,
                max_vertices,
                max_work: usize::MAX,
            },
        )?,
    })
}

type Geometry = Vec<(usize, Contour, Vec<Contour>, bool, bool)>;
fn geometry(board: &Board, item: &CopperItem, layers: &[usize]) -> Result<Geometry, &'static str> {
    let single = |layer, contour, holes| Ok(vec![(layer, contour, holes, false, false)]);
    let stroke = |layer, segment, width| -> Result<Geometry, &'static str> {
        Ok(MaskOpening::stroke(Side::Top, segment, width)
            .map_err(|_| "a track has an invalid width, coordinate, or arc")?
            .into_iter()
            .map(|s| (layer, s.contour, s.holes, false, false))
            .collect())
    };
    let (layer, front, bottom, inner, hole, plated) = match item {
        CopperItem::Track {
            layer,
            from,
            to,
            width,
            ..
        } => {
            return stroke(
                *layer,
                Segment::Line {
                    from: *from,
                    to: *to,
                },
                *width,
            )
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
            return stroke(
                *layer,
                Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                },
                *width,
            )
        }
        CopperItem::Region {
            layer,
            contour,
            holes,
            ..
        } => {
            if holes.len() > MAX_VERTICES || contour.segments.len() > MAX_VERTICES {
                return Err("more than 1,000,000 region segments or holes");
            }
            return single(*layer, contour.clone(), holes.clone());
        }
        CopperItem::Via {
            at,
            diameter,
            drill,
            layers: span,
            ..
        } => {
            if !diameter.is_finite() || *diameter <= 0.0 {
                return Err("a via has an invalid diameter");
            }
            if !drill.is_finite() || *drill <= 0.0 {
                return Err("a via has an invalid hole");
            }
            if span.is_some_and(|(a, b)| !layers.contains(&a) || !layers.contains(&b)) {
                return Err("a via span refers to a nonphysical copper layer");
            }
            // A reader may list the layers in another order than the stack, so the depths count where
            // the layers have them.
            let depth = |l: usize| Some(board.layers.get(l)?.position?.depth);
            let within = |l: usize, a: usize, b: usize| match (depth(l), depth(a), depth(b)) {
                (Some(l), Some(a), Some(b)) if a != b => a.min(b) <= l && l <= a.max(b),
                _ => a.min(b) <= l && l <= a.max(b),
            };
            return Ok(layers
                .iter()
                .filter(|&&l| span.is_none_or(|(a, b)| within(l, a, b)))
                .map(|&l| {
                    (
                        l,
                        Hole::Round {
                            diameter: diameter.max(*drill),
                        }
                        .outline(*at, 0.0),
                        vec![Hole::Round { diameter: *drill }.outline(*at, 0.0)],
                        true,
                        board
                            .layers
                            .get(l)
                            .is_some_and(|l| l.kind == LayerKind::Plane),
                    )
                })
                .collect());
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
            if !size_x.is_finite()
                || !size_y.is_finite()
                || *size_x < 0.0
                || *size_y < 0.0
                || !rotation_deg.is_finite()
            {
                return Err("a pad has invalid dimensions or rotation");
            }
            (
                *layer,
                if *size_x == 0.0
                    || *size_y == 0.0
                    || matches!(
                        (shape, hole),
                        (crate::PadShape::Round, Some(Hole::Round { diameter }))
                            if diameter >= size_x && diameter >= size_y
                    )
                {
                    vec![]
                } else {
                    vec![crate::pad_mapping::outline(
                        *shape,
                        *size_x,
                        *size_y,
                        *at,
                        *rotation_deg,
                    )]
                },
                bottom.map(|(s, x, y)| {
                    if x == 0.0 || y == 0.0 {
                        vec![]
                    } else {
                        vec![crate::pad_mapping::outline(s, x, y, *at, *rotation_deg)]
                    }
                }),
                inner,
                hole.map(|h| h.outline(*at, *rotation_deg)),
                *plated,
            )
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
        } => (
            *layer,
            shapes.clone(),
            bottom.clone(),
            inner,
            hole.map(|h| h.outline(*at, 0.0)),
            *plated,
        ),
    };
    if let CopperItem::Pad {
        bottom: Some((_, x, y)),
        ..
    } = item
    {
        if !x.is_finite() || !y.is_finite() || *x < 0.0 || *y < 0.0 {
            return Err("a pad has invalid bottom dimensions");
        }
    }
    if layer >= board.layers.len() {
        return Err("a pad refers to a missing layer");
    }
    let all = board.is_all_copper(layer);
    let targets = if all { layers.to_vec() } else { vec![layer] };
    let mut result = Vec::new();
    for target in targets {
        let side = board.layers.get(target).and_then(|l| l.side);
        let shapes = inner
            .iter()
            .find(|(l, _)| *l == target)
            .map(|(_, s)| s)
            .unwrap_or_else(|| {
                if side == Some(Side::Bottom) {
                    bottom.as_ref().unwrap_or(&front)
                } else {
                    &front
                }
            });
        if shapes.len() > MAX_ITEMS {
            return Err("more than 200,000 pad shapes");
        }
        let barrel_only;
        let shapes = if shapes.is_empty() && plated && hole.is_some() {
            barrel_only = hole.iter().cloned().collect::<Vec<_>>();
            &barrel_only
        } else {
            shapes
        };
        for contour in shapes {
            result.push((
                target,
                contour.clone(),
                hole.iter().cloned().collect(),
                plated && hole.is_some(),
                board
                    .layers
                    .get(target)
                    .is_some_and(|l| l.kind == LayerKind::Plane)
                    && !inner.iter().any(|(l, _)| *l == target),
            ));
        }
    }
    Ok(result)
}
