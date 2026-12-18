//! Saved pour geometry and controlled changes to our CC0 feature-sweep board.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{Contour, CopperItem, InputFormat, Segment};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

const BOARD: &[u8] = include_bytes!("boards/feature-sweep/feature-sweep.circuit.json");

fn read_pours(replacement: Option<Value>) -> Vec<(Contour, Vec<Contour>)> {
    let mut elements: Vec<Value> = serde_json::from_slice(BOARD).unwrap();
    if let Some(pour) = replacement {
        elements.retain(|e| e["type"] != "pcb_copper_pour");
        elements.push(pour);
    }
    let outcome = CircuitJson
        .read(&serde_json::to_vec(&elements).unwrap())
        .unwrap();
    assert!(!outcome
        .notes
        .iter()
        .any(|n| n.message.contains("pcb_copper_pour")));
    outcome
        .board
        .copper
        .into_iter()
        .filter_map(|c| match c {
            CopperItem::Region { contour, holes, .. } => Some((contour, holes)),
            _ => None,
        })
        .collect()
}

fn vertices(contour: &Contour, expected: &[(f64, f64)]) {
    assert_eq!(contour.segments.len(), expected.len());
    for (i, (segment, &(x, y))) in contour.segments.iter().zip(expected).enumerate() {
        let Segment::Line { from, to } = segment else {
            panic!("expected a line")
        };
        assert!(
            (from.x - x).abs() < 0.001 && (from.y - y).abs() < 0.001,
            "{from:?}"
        );
        let next = expected[(i + 1) % expected.len()];
        assert!(
            (to.x - next.0).abs() < 0.001 && (to.y - next.1).abs() < 0.001,
            "{to:?}"
        );
    }
}

#[test]
fn saved_brep_pours_keep_exported_clearance_without_refilling() {
    let pours = read_pours(None);
    assert_eq!(pours.len(), 2);
    // feature-sweep.circuit.json, pcb_copper_pour_0 and _1, outer_ring.vertices.
    // These are the saved edges after clearance, rather than the TSX request bounds.
    vertices(
        &pours[0].0,
        &[(24.8, -24.8), (5.2, -24.8), (5.2, -15.2), (24.8, -15.2)],
    );
    vertices(
        &pours[1].0,
        &[(42.8, -24.8), (28.2, -24.8), (28.2, -15.2), (42.8, -15.2)],
    );
    assert!(pours.iter().all(|(_, holes)| holes.is_empty()));
}

#[test]
fn rect_pour_keeps_corners() {
    // Controlled replacement: express the first saved BREP's bounds as a rectangle.
    // Source: feature-sweep.circuit.json pcb_copper_pour_0 outer_ring.vertices.
    let pours = read_pours(Some(json!({"type":"pcb_copper_pour", "shape":"rect",
        "layer":"inner1", "center":{"x":15,"y":-20}, "width":19.6,"height":9.6})));
    assert_eq!(pours.len(), 1);
    vertices(
        &pours[0].0,
        &[(5.2, -24.8), (24.8, -24.8), (24.8, -15.2), (5.2, -15.2)],
    );
    assert!(pours[0].1.is_empty());
}

#[test]
fn polygon_pour_keeps_vertices() {
    // Controlled replacement using the exact first saved BREP vertices, with no new fill.
    // Source: feature-sweep.circuit.json pcb_copper_pour_0 outer_ring.vertices.
    let pours = read_pours(Some(json!({"type":"pcb_copper_pour", "shape":"polygon",
        "layer":"inner1", "points":[{"x":24.8,"y":-24.8},{"x":5.2,"y":-24.8},
        {"x":5.2,"y":-15.2},{"x":24.8,"y":-15.2}]})));
    assert_eq!(pours.len(), 1);
    vertices(
        &pours[0].0,
        &[(24.8, -24.8), (5.2, -24.8), (5.2, -15.2), (24.8, -15.2)],
    );
    assert!(pours[0].1.is_empty());
}

#[test]
fn brep_pour_preserves_a_hole_instead_of_filling_it() {
    let elements: Vec<Value> = serde_json::from_slice(BOARD).unwrap();
    let mut pour = elements
        .iter()
        .find(|e| e["type"] == "pcb_copper_pour")
        .unwrap()
        .clone();
    // Controlled addition of a hole: coordinates chosen here, not claimed as an export.
    pour["brep_shape"]["inner_rings"] = json!([{"vertices":[
        {"x":10,"y":-22},{"x":10,"y":-18},{"x":20,"y":-18},{"x":20,"y":-22}]}]);
    let pours = read_pours(Some(pour));
    assert_eq!(pours.len(), 1);
    vertices(
        &pours[0].0,
        &[(24.8, -24.8), (5.2, -24.8), (5.2, -15.2), (24.8, -15.2)],
    );
    assert_eq!(pours[0].1.len(), 1);
    vertices(
        &pours[0].1[0],
        &[(10., -22.), (10., -18.), (20., -18.), (20., -22.)],
    );
}

#[test]
fn absent_saved_pours_do_not_generate_copper() {
    let mut elements: Vec<Value> = serde_json::from_slice(BOARD).unwrap();
    elements.retain(|e| e["type"] != "pcb_copper_pour");
    let outcome = CircuitJson
        .read(&serde_json::to_vec(&elements).unwrap())
        .unwrap();
    assert!(!outcome
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Region { .. })));
}
