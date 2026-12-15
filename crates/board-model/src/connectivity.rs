//! Bounded, format-neutral copper contact checks. See docs/connectivity.md.
use std::collections::{BTreeMap, BTreeSet};

use geo::{Contains, Coord, Intersects, LineString, Polygon};
use rstar::{RTree, RTreeObject, AABB};

use crate::{
    english_list, Board, Conjunction, Contour, CopperItem, Hole, LayerKind, MaskOpening, Note,
    Point, Segment, Severity, Side,
};

const MAX_ITEMS: usize = 200_000;
const MAX_VERTICES: usize = 1_000_000;
const MAX_WORK: usize = 20_000_000;
const CHORD_ERROR: f64 = 0.0001;

/// Counts include only named nets with copper in the model, in name order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connectivity {
    pub nets: BTreeMap<String, usize>,
    /// One sorted list of net names per shorted island.
    pub shorts: Vec<Vec<String>>,
    /// False means no findings were emitted because the check could not finish.
    pub complete: bool,
}

/// Checks all copper, independent of the rendering policy. Findings are advisory.
/// A failed check adds a note and returns no partial counts or findings.
pub fn check(board: &Board) -> (Connectivity, Vec<Note>) {
    match analyze(board) {
        Ok(result) => {
            let mut notes = Vec::new();
            for (net, count) in &result.nets {
                if *count > 1 {
                    notes.push(Note {
                        severity: Severity::Warning,
                        message: format!("OPEN: net {net} has {count} copper islands"),
                    });
                }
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

struct Budget {
    vertices: usize,
    work: usize,
}
impl Budget {
    fn work(&mut self, amount: usize) -> Result<(), &'static str> {
        self.work = self
            .work
            .checked_add(amount)
            .ok_or("more than 20,000,000 contact work units")?;
        if self.work > MAX_WORK {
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
                    let step = (2.0 * (1.0 - (CHORD_ERROR / radius).min(1.0)).acos()).min(0.1);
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
                if self.vertices > MAX_VERTICES {
                    return Err("more than 1,000,000 curve points");
                }
                if !p.x.is_finite()
                    || !p.y.is_finite()
                    || p.x.abs() > 1e7
                    || p.y.abs() > 1e7
                {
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

struct Piece {
    polygon: Polygon<f64>,
    barrel: Option<Polygon<f64>>,
    implied: bool,
    net: Option<String>,
    item: usize,
    layer: usize,
    vertices: usize,
    bounds: AABB<[f64; 2]>,
}
impl RTreeObject for Piece {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.bounds
    }
}

// Map-based union/find avoids indexing with input-derived values.
fn root(parents: &mut BTreeMap<usize, usize>, id: usize) -> usize {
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
fn join(parents: &mut BTreeMap<usize, usize>, a: usize, b: usize) {
    let a = root(parents, a);
    let b = root(parents, b);
    parents.insert(a.max(b), a.min(b));
}

fn analyze(board: &Board) -> Result<Connectivity, &'static str> {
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
            if source_vertices > MAX_VERTICES {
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
    if source_vertices
        .checked_mul(board.layers.len().max(1))
        .is_none_or(|n| n > MAX_VERTICES)
    {
        return Err("more than 1,000,000 source segments expanded by layer");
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
        vertices: 0,
        work: 0,
    };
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
        for (layer, contour, holes, plated, implied) in shapes {
            if !layers.contains(&layer) {
                return Err("an item refers to a nonphysical copper layer");
            }
            let mut polygon = budget.polygon(&contour, &holes)?;
            let solid = Polygon::new(polygon.exterior().clone(), vec![]);
            let drill = polygon
                .interiors()
                .first()
                .cloned()
                .map(|ring| Polygon::new(ring, vec![]));
            let mut attached = false;
            if let Some(drill) = &drill {
                if matches!(
                    item,
                    CopperItem::Pad { .. } | CopperItem::PolygonPad { .. } | CopperItem::Via { .. }
                ) {
                    budget.work(
                        solid
                            .exterior()
                            .0
                            .len()
                            .checked_mul(drill.exterior().0.len())
                            .and_then(|n| n.checked_mul(4))
                            .ok_or("contact work count overflow")?,
                    )?;
                    attached = plated && solid.intersects(drill);
                    if drill.contains(&solid) || drill == &solid {
                        if !plated {
                            continue;
                        }
                        polygon = drill.clone();
                    } else if solid.intersects(drill) && !solid.contains(drill) {
                        return Err("a drill partly crosses its land boundary");
                    }
                }
            }
            let barrel = if attached { drill } else { None };
            let vertices = polygon.exterior().0.len()
                + polygon.interiors().iter().map(|r| r.0.len()).sum::<usize>();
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
            labels.push(item.net());
            parents.insert(id, id);
            let piece = Piece {
                polygon,
                barrel,
                implied,
                net: item.net().filter(|n| !n.is_empty()).map(str::to_owned),
                item: id,
                layer,
                vertices,
                bounds: AABB::from_corners(lo, hi),
            };
            let tree = trees.entry(layer).or_default();
            for other in tree.locate_in_envelope_intersecting(&piece.bounds) {
                budget.work(1)?;
                if root(&mut parents, id) == root(&mut parents, other.item) {
                    continue;
                }
                budget.work(
                    vertices
                        .checked_mul(other.vertices)
                        .ok_or("contact work count overflow")?,
                )?;
                // Only implied plane lands defer to the barrel for another named net.
                let different =
                    piece.net.is_some() && other.net.is_some() && piece.net != other.net;
                let a = if different && piece.implied {
                    piece.barrel.as_ref()
                } else {
                    Some(&piece.polygon)
                };
                let b = if different && other.implied {
                    other.barrel.as_ref()
                } else {
                    Some(&other.polygon)
                };
                if piece.layer == other.layer && a.zip(b).is_some_and(|(a, b)| a.intersects(b)) {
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
    }
    let mut islands: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (id, net) in labels.into_iter().enumerate() {
        if let Some(net) = net.filter(|s| !s.is_empty()) {
            islands
                .entry(root(&mut parents, id))
                .or_default()
                .insert(net.into());
        }
    }
    let mut result = Connectivity {
        complete: true,
        ..Connectivity::default()
    };
    for nets in islands.values() {
        for net in nets {
            *result.nets.entry(net.clone()).or_default() += 1;
        }
        if nets.len() > 1 {
            result.shorts.push(nets.iter().cloned().collect());
        }
    }
    result.shorts.sort();
    Ok(result)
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
            return Ok(layers
                .iter()
                .filter(|&&l| span.is_none_or(|(a, b)| l >= a.min(b) && l <= a.max(b)))
                .map(|&l| {
                    (
                        l,
                        Hole::Round {
                            diameter: diameter.max(*drill),
                        }
                        .outline(*at, 0.0),
                        vec![Hole::Round { diameter: *drill }.outline(*at, 0.0)],
                        true,
                        board.layers.get(l).is_some_and(|l| l.kind == LayerKind::Plane),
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
                if *size_x == 0.0 || *size_y == 0.0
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
    let source = board
        .layers
        .get(layer)
        .ok_or("a pad refers to a missing layer")?;
    let all = source.side.is_none() && source.position.is_none();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Layer;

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

    #[test]
    fn invalid_geometry_and_limits_have_no_partial_findings() {
        let mut board = board();
        board.copper.push(track(Some("A"), f64::NAN, 0.0));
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
    use crate::Layer;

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
        assert!(notes.is_empty());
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

    #[test]
    fn implied_plane_lands_use_barrels_only_for_other_named_nets() {
        for use_pad in [false, true] {
            for reverse in [false, true] {
                for (kind, explicit, net, clearance, short) in [
                    (LayerKind::Plane, false, Some("B"), 1.4, false),
                    (LayerKind::Plane, false, Some("B"), 0.6, true),
                    (LayerKind::Plane, false, Some("A"), 1.4, false),
                    (LayerKind::Plane, false, None, 1.4, false),
                    (LayerKind::Copper, false, Some("B"), 1.4, true),
                    (LayerKind::Plane, true, Some("B"), 1.4, true),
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
                    assert_eq!(result.nets.get("A"), Some(&1), "{notes:?}");
                }
            }
        }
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
            vertices: MAX_VERTICES,
            work: MAX_WORK,
        };
        assert_eq!(budget.work(1), Err("more than 20,000,000 contact work units"));
        assert_eq!(
            budget.ring(&circle(1.0)),
            Err("more than 1,000,000 curve points")
        );
    }

    #[test]
    fn same_net_thermal_spoke_reaches_only_the_implied_land() {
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
                from: Point { x: 0.65, y: 0.0 },
                to: Point { x: 1.2, y: 0.0 },
                width: 0.1,
                net: Some("A".into()),
            },
        ];
        let (result, notes) = check(&board);
        assert!(result.complete, "{notes:?}");
        assert_eq!(result.nets.get("A"), Some(&1));
        assert!(notes.is_empty());
    }

    #[test]
    fn plain_pads_can_have_zero_size_or_only_a_barrel() {
        for plated in [false, true] {
            for size in [0.0, 0.6, 0.8] {
                let mut board = through_board();
                board.copper.push(CopperItem::Pad {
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
