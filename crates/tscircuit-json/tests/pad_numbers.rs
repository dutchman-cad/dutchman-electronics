//! Pad numbers of the `components` board: tests/boards/README.txt places J1, a header of four
//! pins 2.54 apart, at (15, -10), and R1, a 0603, at (-20, 10).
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

const PADS: [(f64, f64, &str); 6] = [
    (11.19, -10.0, "1"),
    (13.73, -10.0, "2"),
    (16.27, -10.0, "3"),
    (18.81, -10.0, "4"),
    (-20.825, 10.0, "1"),
    (-19.175, 10.0, "2"),
];

fn elements() -> Vec<Value> {
    serde_json::from_slice(include_bytes!("boards/components.circuit.json")).unwrap()
}

fn number_at(elements: &[Value], x: f64, y: f64) -> Option<String> {
    let out = CircuitJson
        .read(&serde_json::to_vec(elements).unwrap())
        .unwrap();
    let found: Vec<_> = out
        .board
        .copper
        .iter()
        .filter(|c| {
            matches!(c, CopperItem::Pad { at, .. }
                if (at.x - x).abs() <= 0.001 && (at.y - y).abs() <= 0.001)
        })
        .collect();
    assert_eq!(found.len(), 1, "({x}, {y})");
    found[0].pad_number().map(str::to_string)
}

#[test]
fn a_port_gives_the_pin_number() {
    let elements = elements();
    for (x, y, number) in PADS {
        assert_eq!(number_at(&elements, x, y).as_deref(), Some(number));
    }
}

#[test]
fn port_hints_give_it_without_a_port() {
    let mut elements = elements();
    elements.retain(|e| e["type"] != "source_port");
    // J1's hints are a generated word and then the number.
    for (x, y, number) in PADS {
        assert_eq!(number_at(&elements, x, y).as_deref(), Some(number));
    }
}

#[test]
fn a_port_name_is_the_last_choice() {
    let mut elements = elements();
    for e in &mut elements {
        let fields = e.as_object_mut().unwrap();
        fields.remove("port_hints");
        if fields.get("type") == Some(&json!("source_port")) {
            fields.remove("pin_number");
            fields.insert("name".into(), json!("A7"));
        }
    }
    let (x, y, _) = PADS[0];
    assert_eq!(number_at(&elements, x, y).as_deref(), Some("A7"));
    elements.retain(|e| e["type"] != "source_port");
    assert_eq!(number_at(&elements, x, y), None);
}

#[test]
fn the_one_empty_hint_states_that_there_is_no_number() {
    let mut elements = elements();
    for e in &mut elements {
        let fields = e.as_object_mut().unwrap();
        if fields.contains_key("port_hints") {
            fields.insert("port_hints".into(), json!([""]));
        }
        if fields.get("type") == Some(&json!("source_port")) {
            fields.remove("pin_number");
            fields.insert("name".into(), json!("unnumbered-p"));
        }
    }
    for (x, y, _) in PADS {
        assert_eq!(number_at(&elements, x, y).as_deref(), Some(""));
    }
}
