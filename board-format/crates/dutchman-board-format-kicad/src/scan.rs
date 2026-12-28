//! Fields inspected for loss notes, without copying the geometry we write.
use super::dropped;
use dutchman_board_core::Note;
use dutchman_board_model::{Board, Document, Footprint, Route};
use serde_json::Value;
use std::collections::BTreeMap;

/// A field of a board by name, as JSON.
type Field = (&'static str, serde_json::Result<Value>);

/// The fields of a board that we neither write nor note one by one elsewhere, in name order. We
/// serialize only these: a tree of JSON values takes many times the memory of what it holds.
pub(super) fn unwritten(board: &Board) -> [Field; 7] {
    // Every other field is written, or noted where it is looked at.
    let Board {
        name: _,
        frame: _,
        boundary: _,
        layers: _,
        stackup: _,
        appearance: _,
        nets: _,
        netclasses,
        differential_pairs,
        rules: _,
        footprints: _,
        components: _,
        variants: _,
        groups: _,
        routes: _,
        vias: _,
        zones: _,
        copper_regions: _,
        keepouts: _,
        drills: _,
        texts: _,
        graphics: _,
        frames,
        tables,
        barcodes,
        dimensions,
        bodies,
    } = board;
    [
        ("barcodes", serde_json::to_value(barcodes)),
        ("bodies", serde_json::to_value(bodies)),
        (
            "differential_pairs",
            serde_json::to_value(differential_pairs),
        ),
        ("dimensions", serde_json::to_value(dimensions)),
        ("frames", serde_json::to_value(frames)),
        ("netclasses", serde_json::to_value(netclasses)),
        ("tables", serde_json::to_value(tables)),
    ]
}

pub(super) fn document(document: &Document, notes: &mut Vec<Note>) {
    // Only the source records are looked at here, and we name every other field so that a new one
    // is not overlooked. Serializing the whole document would copy every object on the board.
    let Document {
        format: _,
        format_version: _,
        units: _,
        tolerances: _,
        project: _,
        boards: _,
        // The models account for every resource.
        resources: _,
        source_fidelity,
        extensions: _,
        notes: _,
    } = document;
    if !source_fidelity.is_empty() {
        dropped(notes, "/source_fidelity");
    }
}

pub(super) fn route(route: &Route) -> serde_json::Result<Value> {
    let Route {
        name,
        attributes,
        source_ref,
        locked,
        net,
        layer,
        path: _,
        width,
        cap,
        join,
        owner,
    } = route;
    serde_json::to_value(Route {
        name: name.clone(),
        attributes: attributes.clone(),
        source_ref: source_ref.clone(),
        locked: *locked,
        net: net.clone(),
        layer: layer.clone(),
        path: Vec::new(),
        width: width.clone(),
        cap: *cap,
        join: *join,
        owner: owner.clone(),
    })
}

pub(super) fn footprint_value(footprint: &Footprint) -> serde_json::Result<Value> {
    let Footprint {
        name,
        attributes,
        source_ref,
        locked,
        pads: _,
        graphics: _,
        texts: _,
        rule_areas,
        anchors,
        net_tie_pad_groups,
    } = footprint;
    serde_json::to_value(Footprint {
        name: name.clone(),
        attributes: attributes.clone(),
        source_ref: source_ref.clone(),
        locked: *locked,
        pads: BTreeMap::new(),
        graphics: BTreeMap::new(),
        texts: BTreeMap::new(),
        rule_areas: rule_areas.clone(),
        anchors: anchors.clone(),
        net_tie_pad_groups: net_tie_pad_groups.clone(),
    })
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
