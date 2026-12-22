//! Vias and plated pads without copper on some layers of their span, in the form KiCad 10.0.9
//! saves: `remove_unused_layers`, `keep_end_layers`, and `zone_layer_connections`. The evidence is
//! our CC0 board `tests/data/k10-unused-layers.kicad_pcb`.
//!
//! The first two tokens remove a ring by connection, not by layer. The third names the layers
//! that keep their ring until KiCad fills zones, so we name every ring that the first two do not
//! keep on their own.
use super::quoted;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{Board, NetRef};
use std::collections::BTreeSet;

/// The nets that have a route or a zone on each layer, by layer ID and net ID. KiCad puts a ring
/// back where one of them joins the hole.
pub(super) struct Joins<'a>(BTreeSet<(&'a str, &'a str)>);

impl<'a> Joins<'a> {
    pub(super) fn new(board: &'a Board) -> Joins<'a> {
        let mut joins = BTreeSet::new();
        for route in board.routes.values() {
            if let NetRef::Net { id } = &route.net {
                joins.insert((route.layer.as_str(), id.as_str()));
            }
        }
        for zone in board.zones.values() {
            if let NetRef::Net { id } = &zone.net {
                joins.extend(zone.layers.iter().map(|l| (l.as_str(), id.as_str())));
            }
        }
        Joins(joins)
    }

    fn on(&self, layer: &str, net: Option<&NetRef>) -> bool {
        matches!(net, Some(NetRef::Net { id }) if self.0.contains(&(layer, id.as_str())))
    }
}

/// One copper layer that a hole goes through.
pub(super) struct Place<'a> {
    /// The neutral layer and its KiCad name.
    pub(super) id: &'a str,
    pub(super) name: &'a str,
    pub(super) ring: bool,
}

/// The tokens for a hole through these layers, from the top down. Empty when every layer has a
/// ring, which is what KiCad draws without them.
pub(super) fn tokens(
    places: &[Place],
    joins: &Joins,
    net: Option<&NetRef>,
    notes: &mut Vec<Note>,
    path: &str,
) -> String {
    if places.iter().all(|p| p.ring) {
        return String::new();
    }
    let ends = [places.first(), places.last()];
    let keep_ends = ends.into_iter().flatten().all(|p| p.ring);
    let last = places.len().saturating_sub(1);
    let named: Vec<String> = places
        .iter()
        .enumerate()
        .filter(|(i, p)| p.ring && !(keep_ends && (*i == 0 || *i == last)))
        .map(|(_, p)| format!(" {}", quoted(p.name)))
        .collect();
    let mut note = |message: &str| {
        notes.push(Note::new("target.intent_flattened", Stage::Encode, message).with_path(path));
    };
    if !named.is_empty() {
        note(
            "KiCad keeps the named rings until it fills zones, then only those that a track or \
             zone joins; its connection check does not count copper that touches only such a ring",
        );
    }
    if places.iter().any(|p| !p.ring && joins.on(p.id, net)) {
        note(
            "KiCad removes rings by connection, so it draws one on a layer that has none in the \
             document where a track or zone of the same net joins the hole",
        );
    }
    format!(
        " (remove_unused_layers yes) (keep_end_layers {}) (zone_layer_connections{})",
        if keep_ends { "yes" } else { "no" },
        named.concat()
    )
}
