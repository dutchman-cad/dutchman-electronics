//! Inner copper layers that the stack of the board does not list.

use std::collections::{BTreeMap, BTreeSet};

use dutchman_board_core::Listed;

use crate::common::{Id, Side};
use crate::document::Board;
use crate::layers::{Layer, LayerKind};
use crate::pads::{LayerShape, Padstack};
use crate::paths::{object_path, pad_path};

/// The layers a padstack has a shape on.
fn drawn(stack: &Padstack) -> impl Iterator<Item = &Id> {
    let shapes = stack.layers.iter();
    shapes.filter_map(|(id, s)| matches!(s, LayerShape::Shape { .. }).then_some(id))
}

/// The inner copper layers that the stack does not list. Empty when the stack lists no copper at
/// all: such a stack leaves no layer out. Layers are told apart by their ID, never by their name.
pub fn layers_outside_stack(board: &Board) -> BTreeSet<&str> {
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
        return BTreeSet::new();
    }
    let inner = |l: &Layer| l.kind == LayerKind::Copper && l.side == Side::Internal;
    let layers = board.layers.iter();
    layers
        .filter(|(id, l)| inner(l) && !listed.contains(id))
        .map(|(id, _)| id.as_str())
        .collect()
}

/// What has copper on each layer of [`layers_outside_stack`]: tracks, areas, drawings, and texts by
/// their own path, and a zone, a via, or a pad by the path of its copper there. A layer without
/// copper is not in the list. `path` is the path of the board.
///
/// A pad, a drawing, or a text of a footprint counts once for each component that has it, and is
/// listed once, in its footprint.
pub fn copper_outside_stack<'a>(board: &'a Board, path: &str) -> BTreeMap<&'a str, Listed> {
    let outside = layers_outside_stack(board);
    let mut found: BTreeMap<&str, Listed> = BTreeMap::new();
    if outside.is_empty() {
        return found;
    }
    let mut add = |layer: &str, times: u64, path: &dyn Fn() -> String| {
        if let Some(&layer) = outside.get(layer) {
            found.entry(layer).or_default().add_times(path(), times);
        }
    };
    let ring = |object: &str, layer: &str| object_path(object, "padstack/layers", layer);
    for (id, route) in &board.routes {
        add(&route.layer, 1, &|| object_path(path, "routes", id));
    }
    for (id, region) in &board.copper_regions {
        add(&region.layer, 1, &|| {
            object_path(path, "copper_regions", id)
        });
    }
    for (id, zone) in &board.zones {
        for layer in &zone.layers {
            add(layer, 1, &|| object_path(path, "zones", id) + "/layers");
        }
    }
    for (id, graphic) in &board.graphics {
        add(&graphic.layer, 1, &|| object_path(path, "graphics", id));
    }
    for (id, text) in &board.texts {
        add(&text.layer, 1, &|| object_path(path, "texts", id));
    }
    for (id, via) in &board.vias {
        for layer in drawn(&via.padstack) {
            add(layer, 1, &|| ring(&object_path(path, "vias", id), layer));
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
        for (pad_id, pad) in &footprint.pads {
            for layer in drawn(&pad.padstack) {
                add(layer, times, &|| ring(&pad_path(path, id, pad_id), layer));
            }
        }
        let own =
            |list: &str, item: &str| object_path(&object_path(path, "footprints", id), list, item);
        for (item, graphic) in &footprint.graphics {
            add(&graphic.layer, times, &|| own("graphics", item));
        }
        for (item, text) in &footprint.texts {
            add(&text.layer, times, &|| own("texts", item));
        }
    }
    found
}
