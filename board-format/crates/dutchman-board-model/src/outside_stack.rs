//! Inner copper layers that the stack of the board does not list.

use std::collections::{BTreeMap, BTreeSet};

use crate::common::{Id, Side};
use crate::document::Board;
use crate::layers::LayerKind;
use crate::pads::{LayerShape, Padstack};

/// The layers a padstack has a shape on.
fn drawn(stack: &Padstack) -> impl Iterator<Item = &Id> {
    let shapes = stack.layers.iter();
    shapes.filter_map(|(id, s)| matches!(s, LayerShape::Shape { .. }).then_some(id))
}

/// How many objects have copper on each inner copper layer that the stack does not list. A layer
/// without copper has the count 0. Empty when the stack lists no copper at all: such a stack
/// leaves no layer out. Layers are told apart by their ID, never by their name.
///
/// A pad counts once for each component that has it.
pub fn copper_outside_stack(board: &Board) -> BTreeMap<&str, u64> {
    let is_copper = |id: &Id| {
        let layer = board.layers.get(id);
        layer.is_some_and(|l| l.kind == LayerKind::Copper)
    };
    let strata = board.stackup.iter().flat_map(|s| &s.strata);
    let listed: BTreeSet<&Id> = strata
        .filter_map(|s| s.layer.as_ref())
        .filter(|id| is_copper(id))
        .collect();
    if listed.is_empty() {
        return BTreeMap::new();
    }
    let mut found: BTreeMap<&str, u64> = board
        .layers
        .iter()
        .filter(|(id, l)| {
            l.kind == LayerKind::Copper && l.side == Side::Internal && !listed.contains(id)
        })
        .map(|(id, _)| (id.as_str(), 0))
        .collect();
    if found.is_empty() {
        return found;
    }
    let mut add = |layer: &str, times: u64| {
        if let Some(count) = found.get_mut(layer) {
            *count = count.saturating_add(times);
        }
    };
    let routes = board.routes.values().map(|r| &r.layer);
    let regions = board.copper_regions.values().map(|r| &r.layer);
    let zones = board.zones.values().flat_map(|z| &z.layers);
    let graphics = board.graphics.values().map(|g| &g.layer);
    let texts = board.texts.values().map(|t| &t.layer);
    for layer in routes
        .chain(regions)
        .chain(zones)
        .chain(graphics)
        .chain(texts)
    {
        add(layer, 1);
    }
    for via in board.vias.values() {
        for layer in drawn(&via.padstack) {
            add(layer, 1);
        }
    }
    // Each footprint is looked at once, however many components have it.
    let mut placed: BTreeMap<&Id, u64> = BTreeMap::new();
    for component in board.components.values() {
        let times = placed.entry(&component.footprint).or_default();
        *times = times.saturating_add(1);
    }
    for (id, times) in placed {
        let Some(footprint) = board.footprints.get(id) else {
            continue;
        };
        for pad in footprint.pads.values() {
            for layer in drawn(&pad.padstack) {
                add(layer, times);
            }
        }
        let graphics = footprint.graphics.values().map(|g| &g.layer);
        for layer in graphics.chain(footprint.texts.values().map(|t| &t.layer)) {
            add(layer, times);
        }
    }
    found
}
