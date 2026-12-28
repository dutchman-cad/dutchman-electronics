//! Fields inspected for loss notes, without copying the geometry we write.
use super::{envelope, loss, serialized};
use dutchman_board_core::Note;
use dutchman_board_model::*;
use serde_json::Value;
use std::collections::BTreeMap;

/// Notes the parts of a document that we do not write. Every field is named, so that a new one
/// is not overlooked, and nothing is serialized to find them. With models, the resources get their
/// notes once we know which files go with the array.
pub(super) fn unheld_document(doc: &Document, with_models: bool, notes: &mut Vec<Note>) {
    let Document {
        format: _,
        format_version: _,
        units: _,
        tolerances: _,
        project: _,
        boards: _,
        resources,
        source_fidelity,
        extensions: _,
        notes: _,
    } = doc;
    let pictures = envelope::picture_files(doc);
    let other_resources = resources.keys().any(|id| !pictures.contains(id.as_str()));
    for (key, present) in [
        ("resources", !with_models && other_resources),
        ("source_fidelity", !source_fidelity.is_empty()),
    ] {
        if present {
            loss(notes, &format!("/{key}"));
        }
    }
}
/// The same for the collections of a board that we do not write, in name order.
/// [`envelope::component_classes`] has said what becomes of the groups that are classes.
pub(super) fn unheld_board(board: &Board, path: &str, notes: &mut Vec<Note>) {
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
        groups,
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
    for (key, present) in [
        ("barcodes", !barcodes.is_empty()),
        ("bodies", !bodies.is_empty()),
        ("differential_pairs", !differential_pairs.is_empty()),
        ("dimensions", !dimensions.is_empty()),
        ("frames", !frames.is_empty()),
        (
            "groups",
            groups.values().any(|g| g.component_class().is_none()),
        ),
        ("netclasses", !netclasses.is_empty()),
        ("tables", !tables.is_empty()),
    ] {
        if present {
            loss(notes, &format!("{path}/{key}"));
        }
    }
}
/// A drawing without its geometry, for [`super::extras`]: what we write of it includes the geometry, so
/// there is no need to copy it.
pub(super) fn bare_graphic(g: &Graphic) -> Value {
    let Graphic {
        name,
        attributes,
        source_ref,
        locked,
        layer,
        geometry: _,
        stroke,
        filled,
        owner,
    } = g;
    serialized(&Graphic {
        name: name.clone(),
        attributes: attributes.clone(),
        source_ref: source_ref.clone(),
        locked: *locked,
        layer: layer.clone(),
        geometry: GraphicGeometry::Path { path: Vec::new() },
        stroke: stroke.clone(),
        filled: *filled,
        owner: owner.clone(),
    })
}

pub(super) fn copper_value(c: &CopperRegion) -> Value {
    let CopperRegion {
        name,
        attributes,
        source_ref,
        locked,
        net,
        layer,
        regions: _,
        owner,
    } = c;
    serialized(&CopperRegion {
        name: name.clone(),
        attributes: attributes.clone(),
        source_ref: source_ref.clone(),
        locked: *locked,
        net: net.clone(),
        layer: layer.clone(),
        regions: Vec::new(),
        owner: owner.clone(),
    })
}

pub(super) fn zone_value(zone: &Zone) -> Value {
    let Zone {
        name,
        attributes,
        source_ref,
        locked,
        net,
        layers,
        boundary: _,
        priority,
        tie,
        clearance,
        min_width,
        thermal,
        island_removal,
        hatch,
        fill_style,
        fill: _,
    } = zone;
    serialized(&Zone {
        name: name.clone(),
        attributes: attributes.clone(),
        source_ref: source_ref.clone(),
        locked: *locked,
        net: net.clone(),
        layers: layers.clone(),
        boundary: Vec::new(),
        priority: *priority,
        tie: *tie,
        clearance: *clearance,
        min_width: *min_width,
        thermal: thermal.clone(),
        island_removal: island_removal.clone(),
        hatch: hatch.clone(),
        fill_style: *fill_style,
        fill: None,
    })
}

pub(super) fn fill_value(fill: &FilledResult) -> Value {
    let FilledResult {
        validity,
        engine,
        engine_version,
        input_digest,
        regions: _,
    } = fill;
    serialized(&FilledResult {
        validity: *validity,
        engine: engine.clone(),
        engine_version: engine_version.clone(),
        input_digest: input_digest.clone(),
        regions: BTreeMap::new(),
    })
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
