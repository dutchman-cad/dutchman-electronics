//! Layers and disjoint groups of source boxes own geometry only while we check them.
//! Only piece labels, union/find links, and barrel links survive a group.
use std::collections::{BTreeMap, BTreeSet};

use rstar::{RTree, RTreeObject, AABB};

use super::lands::geometry_on;
use super::{
    drilled, findings, first_names, join, root, set_aside_drilled, without_width, Budget,
    Connectivity, Contacts, Piece, MAX_ITEMS,
};
use crate::{Board, CopperItem, LayerKind, Note, Severity};

mod extent;

struct Source {
    item: usize,
    bounds: AABB<[f64; 2]>,
}
impl RTreeObject for Source {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.bounds
    }
}

pub(super) fn layers(board: &Board) -> Result<Vec<usize>, &'static str> {
    if board.copper.len() > MAX_ITEMS {
        return Err("more than 200,000 source items");
    }
    if board.layers.len() > 256 {
        return Err("more than 256 layers");
    }
    Ok(board
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            matches!(l.kind, LayerKind::Copper | LayerKind::Plane)
                && (l.position.is_some() || l.side.is_some())
        })
        .map(|(id, _)| id)
        .collect())
}

pub(super) fn targets(
    board: &Board,
    item: &CopperItem,
    layers: &[usize],
) -> Result<Vec<usize>, &'static str> {
    let single = match item {
        CopperItem::Track { layer, .. }
        | CopperItem::TrackArc { layer, .. }
        | CopperItem::Region { layer, .. } => Some(*layer),
        CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. } => {
            if *layer >= board.layers.len() {
                return Err("a pad refers to a missing layer");
            }
            (!board.is_all_copper(*layer)).then_some(*layer)
        }
        CopperItem::Via { layers: span, .. } => {
            if let Some((a, b)) = span {
                if !layers.contains(a) || !layers.contains(b) {
                    return Err("a via span refers to a nonphysical copper layer");
                }
                let depth = |l: usize| Some(board.layers.get(l)?.position?.depth);
                return Ok(layers
                    .iter()
                    .copied()
                    .filter(|&l| match (depth(l), depth(*a), depth(*b)) {
                        (Some(l), Some(a), Some(b)) if a != b => a.min(b) <= l && l <= a.max(b),
                        _ => (*a).min(*b) <= l && l <= (*a).max(*b),
                    })
                    .collect());
            }
            None
        }
    };
    if let Some(layer) = single {
        if !layers.contains(&layer) {
            return Err("an item refers to a nonphysical copper layer");
        }
        Ok(vec![layer])
    } else {
        Ok(layers.to_vec())
    }
}

/// Connected components of conservative source boxes. A failed component can have no contact
/// with the other components on this layer. Order is the first source item in each component.
fn groups(sources: &[Source], budget: &mut Budget) -> Result<Vec<Vec<usize>>, &'static str> {
    let mut tree: RTree<Source> = RTree::new();
    let mut parents = BTreeMap::new();
    for source in sources {
        budget.work(1)?;
        parents.insert(source.item, source.item);
        for other in tree.locate_in_envelope_intersecting(&source.bounds) {
            budget.work(1)?;
            join(&mut parents, source.item, other.item);
        }
        tree.insert(Source {
            item: source.item,
            bounds: source.bounds,
        });
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for source in sources {
        groups
            .entry(root(&mut parents, source.item))
            .or_default()
            .push(source.item);
    }
    Ok(groups.into_values().collect())
}

struct Scan<'a> {
    found: Contacts<'a>,
    barrels: BTreeMap<usize, usize>,
    omitted: BTreeSet<usize>,
    reasons: BTreeSet<(usize, &'static str)>,
}
impl<'a> Scan<'a> {
    fn new() -> Self {
        Self {
            found: Contacts {
                parents: BTreeMap::new(),
                labels: Vec::new(),
                items: Vec::new(),
                drilled: BTreeSet::new(),
            },
            barrels: BTreeMap::new(),
            omitted: BTreeSet::new(),
            reasons: BTreeSet::new(),
        }
    }
    fn group(
        &mut self,
        board: &'a Board,
        layers: &[usize],
        layer: usize,
        group: &[usize],
        budget: &mut Budget,
    ) -> Result<(), &'static str> {
        // The previous group's geometry and all edge indexes have been dropped.
        budget.vertices = 0;
        let mut tree: RTree<Piece> = RTree::new();
        for &item_id in group {
            budget.work(1)?;
            let item = board
                .copper
                .get(item_id)
                .ok_or("a copper item is missing")?;
            let shapes = geometry_on(board, item, layers, Some(layer), budget)?;
            let area = matches!(item, CopperItem::Region { .. }).then_some(item_id);
            if shapes.is_empty()
                && area.is_none()
                && !matches!(item, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. })
            {
                return Err("an item has no copper shape");
            }
            let mut held = false;
            let mut crossed = false;
            for placed in shapes {
                budget.work(1)?;
                held |= placed.made.held;
                crossed |= placed.made.crossed;
                if placed.made.gone {
                    continue;
                }
                let id = self.found.labels.len();
                if id >= MAX_ITEMS {
                    return Err("more than 200,000 expanded copper pieces");
                }
                let attached = placed.made.barrel.is_some();
                self.found.labels.push((item.net(), area.is_none()));
                self.found.items.push(item_id);
                self.found.parents.insert(id, id);
                let piece = Piece {
                    bounds: placed.made.solid.bounds,
                    made: placed.made,
                    implied: placed.implied,
                    item: id,
                    area,
                };
                for other in tree.locate_in_envelope_intersecting(&piece.bounds) {
                    budget.work(1)?;
                    if (area.is_none() || other.area != area)
                        && root(&mut self.found.parents, id)
                            != root(&mut self.found.parents, other.item)
                        && piece.touches(other, budget)?
                    {
                        join(&mut self.found.parents, id, other.item);
                    }
                }
                if attached {
                    if let Some(previous) = self.barrels.insert(item_id, id) {
                        join(&mut self.found.parents, id, previous);
                    }
                }
                tree.insert(piece);
            }
            if crossed && !held {
                return Err("a drill partly crosses its land boundary");
            }
        }
        Ok(())
    }
}

fn run(board: &Board, max_vertices: usize, max_work: usize) -> Result<Scan<'_>, &'static str> {
    let layers = layers(board)?;
    let mut budget = Budget {
        point_work: true,
        vertices: 0,
        work: 0,
        max_vertices,
        max_work,
    };
    let mut planned = Vec::new();
    let mut scan = Scan::new();
    for (item_id, item) in board.copper.iter().enumerate() {
        if without_width(item) {
            continue;
        }
        let targets = targets(board, item, &layers)?;
        if targets.is_empty()
            && !matches!(
                item,
                CopperItem::Region { .. } | CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }
            )
        {
            return Err("an item has no copper shape");
        }
        let bounds = match extent::bounds(item, &mut budget) {
            Ok(bounds) => bounds,
            Err(reason) if reason.starts_with("more than ") => {
                scan.omitted.insert(item_id);
                for &layer in &targets {
                    scan.reasons.insert((layer, reason));
                }
                extent::world()
            }
            // Geometry supplies the original, specific diagnostic for invalid input.
            Err(_) => extent::world(),
        };
        let mut mask = [0u64; 4];
        for layer in targets {
            if let Some(bits) = mask.get_mut(layer / 64) {
                *bits |= 1u64 << (layer % 64);
            }
        }
        planned.push((
            Source {
                item: item_id,
                bounds,
            },
            mask,
        ));
    }
    for &layer in &layers {
        let sources: Vec<_> = planned
            .iter()
            .filter(|(_, mask)| {
                mask.get(layer / 64)
                    .is_some_and(|bits| bits & (1u64 << (layer % 64)) != 0)
            })
            .map(|(s, _)| Source {
                item: s.item,
                bounds: s.bounds,
            })
            .collect();
        let groups = match groups(&sources, &mut budget) {
            Ok(groups) => groups,
            Err(reason) => {
                scan.omitted.extend(sources.iter().map(|s| s.item));
                scan.reasons.insert((layer, reason));
                continue;
            }
        };
        for group in groups {
            if group.iter().any(|id| scan.omitted.contains(id)) {
                scan.omitted.extend(group);
                continue;
            }
            if let Err(reason) = scan.group(board, &layers, layer, &group, &mut budget) {
                if !reason.starts_with("more than ") {
                    return Err(reason);
                }
                scan.omitted.extend(group);
                scan.reasons.insert((layer, reason));
            }
        }
    }
    Ok(scan)
}

/// Readers assigning nets from an unnamed image require a complete answer.
pub(super) fn contacts(
    board: &Board,
    max_vertices: usize,
    max_work: usize,
) -> Result<Contacts<'_>, &'static str> {
    let scan = run(board, max_vertices, max_work)?;
    if let Some((_, reason)) = scan.reasons.first() {
        return Err(reason);
    }
    Ok(scan.found)
}

pub(super) fn analyze(
    board: &Board,
    max_vertices: usize,
    max_work: usize,
) -> Result<(Connectivity, Vec<Note>), &'static str> {
    let mut scan = run(board, max_vertices, max_work)?;
    // Omitted unnamed barrels can reach a named net on another layer. Follow their actual
    // islands first, then propagate through every short involving an affected named net.
    let mut bad_roots = BTreeSet::new();
    let mut omitted_nets = BTreeSet::new();
    for &item in &scan.omitted {
        if let Some(net) = board
            .copper
            .get(item)
            .and_then(CopperItem::net)
            .filter(|s| !s.is_empty())
        {
            omitted_nets.insert(net.to_owned());
        }
    }
    for (id, item) in scan.found.items.iter().enumerate() {
        if scan.omitted.contains(item) {
            bad_roots.insert(root(&mut scan.found.parents, id));
        }
    }
    for (id, (net, _)) in scan.found.labels.iter().enumerate() {
        if bad_roots.contains(&root(&mut scan.found.parents, id)) {
            if let Some(net) = net.filter(|s| !s.is_empty()) {
                omitted_nets.insert(net.to_owned());
            }
        }
    }
    // Past a limit here, the drilled tracks stay counted, as copper.
    let mut budget = Budget {
        point_work: false,
        vertices: 0,
        work: 0,
        max_vertices,
        max_work,
    };
    scan.found.drilled = drilled::items(board, &mut budget).unwrap_or_default();
    let aside = set_aside_drilled(&mut scan.found);
    let mut result = findings(scan.found);
    let mut net_ids = BTreeMap::new();
    let mut net_parents = BTreeMap::new();
    for short in &result.shorts {
        let mut first = None;
        for net in short {
            let next = net_ids.len();
            let id = *net_ids.entry(net.as_str()).or_insert(next);
            if let Some(first) = first {
                join(&mut net_parents, first, id);
            } else {
                first = Some(id);
            }
        }
    }
    let bad: BTreeSet<_> = omitted_nets
        .iter()
        .filter_map(|n| net_ids.get(n.as_str()))
        .map(|&id| root(&mut net_parents, id))
        .collect();
    for (net, id) in net_ids {
        if bad.contains(&root(&mut net_parents, id)) {
            omitted_nets.insert(net.to_owned());
        }
    }
    result.nets.retain(|net, _| !omitted_nets.contains(net));
    result.isolated.retain(|net, _| !omitted_nets.contains(net));
    result
        .shorts
        .retain(|nets| !nets.iter().any(|n| omitted_nets.contains(n)));
    result.complete = scan.reasons.is_empty();
    let mut notes = Vec::new();
    if aside > 0 {
        notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{aside} track(s) and track arc(s) lie wholly inside a drilled hole, where the \
                 drill leaves no copper; the connectivity check did not count them as islands"
            ),
        });
    }
    for (layer, reason) in scan.reasons {
        let name = board
            .layers
            .get(layer)
            .map(|l| l.name.as_str())
            .unwrap_or("unknown");
        notes.push(Note { severity: Severity::Dropped, message: format!("Copper connectivity was not checked completely on layer {name} (index {layer}): {reason}") });
    }
    if !omitted_nets.is_empty() {
        let names: Vec<_> = omitted_nets.iter().map(String::as_str).collect();
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "Copper connectivity findings withheld for {} affected net(s): {}",
                names.len(),
                first_names(&names)
            ),
        });
    }
    Ok((result, notes))
}
