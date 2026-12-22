//! The part of each pad on the `components` board: tests/boards/README.txt places R1, a 0603,
//! at (-20, 10) on the top and R2, a 0603, at (0, -12) on the bottom.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{CopperItem, InputFormat};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

fn elements() -> Vec<Value> {
    serde_json::from_slice(include_bytes!("boards/components.circuit.json")).unwrap()
}

/// The copper of the board after a change.
fn copper(elements: &[Value]) -> Vec<CopperItem> {
    CircuitJson
        .read(&serde_json::to_vec(elements).unwrap())
        .unwrap()
        .board
        .copper
}

/// The first surface pad of the part with this name.
fn pad_of<'a>(elements: &'a mut [Value], name: &str) -> &'a mut Value {
    let id = |elements: &[Value], kind: &str, key: &str, value: &Value, wanted: &str| {
        let found = elements
            .iter()
            .find(|e| e["type"] == kind && e[key] == *value);
        found.unwrap()[wanted].clone()
    };
    let source = id(
        elements,
        "source_component",
        "name",
        &json!(name),
        "source_component_id",
    );
    let part = id(
        elements,
        "pcb_component",
        "source_component_id",
        &source,
        "pcb_component_id",
    );
    elements
        .iter_mut()
        .find(|e| e["type"] == "pcb_smtpad" && e["pcb_component_id"] == part)
        .unwrap()
}

#[test]
fn a_polygon_pad_belongs_to_its_part() {
    let mut elements = elements();
    let pad = pad_of(&mut elements, "R1").as_object_mut().unwrap();
    // The definitions give a polygon pad no x and y.
    pad.remove("x");
    pad.remove("y");
    pad.insert("shape".into(), json!("polygon"));
    pad.insert(
        "points".into(),
        json!([{"x":-21,"y":9.5},{"x":-20.5,"y":9.5},{"x":-20.5,"y":10.5}]),
    );
    let owners: Vec<_> = copper(&elements)
        .into_iter()
        .filter_map(|c| match c {
            CopperItem::PolygonPad { owner, .. } => Some(owner),
            _ => None,
        })
        .collect();
    assert_eq!(owners, [Some("R1".to_string())]);
}

#[test]
fn two_pads_in_one_place_keep_their_own_parts() {
    let mut elements = elements();
    let (x, y) = {
        let pad = pad_of(&mut elements, "R1");
        (pad["x"].clone(), pad["y"].clone())
    };
    let other = pad_of(&mut elements, "R2");
    other["x"] = x.clone();
    other["y"] = y.clone();
    let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
    let mut owners: Vec<_> = copper(&elements)
        .into_iter()
        .filter_map(|c| match c {
            CopperItem::Pad { at, owner, .. }
                if (at.x - x).abs() <= 0.001 && (at.y - y).abs() <= 0.001 =>
            {
                owner
            }
            _ => None,
        })
        .collect();
    owners.sort();
    assert_eq!(owners, ["R1", "R2"]);
}
