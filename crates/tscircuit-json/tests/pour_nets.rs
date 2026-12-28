//! Pour nets read from our tscircuit test boards and small edits of them.
#![allow(clippy::unwrap_used)]
use board_model::{CopperItem, InputFormat, LayerMap, Severity};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

const BOARD: &[u8] = include_bytes!("boards/feature-sweep/feature-sweep.circuit.json");

fn region_nets(bytes: &[u8]) -> Vec<Option<String>> {
    CircuitJson
        .read(bytes)
        .unwrap()
        .board
        .copper
        .into_iter()
        .filter_map(|item| match item {
            CopperItem::Region { net, .. } => Some(net),
            _ => None,
        })
        .collect()
}

#[test]
fn saved_pours_on_both_layers_carry_ground() {
    assert_eq!(region_nets(BOARD), vec![Some("GND".into()); 2]);
}

// Controlled changes to our CC0 board keep its saved geometry unchanged.
fn linked_board(link: Value, source: Value) -> Vec<u8> {
    let mut elements: Vec<Value> = serde_json::from_slice(BOARD).unwrap();
    for e in &mut elements {
        if e["type"] == "pcb_copper_pour" {
            e.as_object_mut().unwrap().remove("source_net_id");
            e.as_object_mut()
                .unwrap()
                .extend(link.as_object().unwrap().clone());
        }
    }
    elements.push(source);
    serde_json::to_vec(&elements).unwrap()
}

#[test]
fn source_trace_resolves_to_the_same_net_name_regardless_of_element_order() {
    let bytes = linked_board(
        json!({"source_trace_id": "trace"}),
        json!({"type": "source_trace", "source_trace_id": "trace",
            "connected_source_net_ids": ["source_net_0"]}),
    );
    assert_eq!(region_nets(&bytes), vec![Some("GND".into()); 2]);
    let mut elements: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    elements.reverse();
    assert_eq!(
        region_nets(&serde_json::to_vec(&elements).unwrap()),
        region_nets(&bytes)
    );
}

#[test]
fn absent_links_leave_nets_unset_without_a_loss_note() {
    let bytes = linked_board(json!({}), json!({"type": "source_trace"}));
    assert_eq!(region_nets(&bytes), vec![None; 2]);
    assert!(!CircuitJson
        .read(&bytes)
        .unwrap()
        .notes
        .iter()
        .any(|note| { note.severity == Severity::Dropped && note.message.contains("net link") }));
}

#[test]
fn unresolved_or_ambiguous_links_are_noted() {
    for link in [
        json!({"source_net_id": "missing"}),
        json!({"source_net_id": 42}),
        json!({"source_trace_id": "missing"}),
        json!({"source_trace_id": "trace"}),
    ] {
        let bytes = linked_board(
            link,
            json!({"type": "source_trace", "source_trace_id": "trace",
                "connected_source_net_ids": ["source_net_0", "missing"]}),
        );
        assert_eq!(region_nets(&bytes), vec![None; 2]);
        // One note says how many there are.
        let read = CircuitJson.read(&bytes).unwrap();
        let said: Vec<_> = read
            .notes
            .iter()
            .filter(|note| note.severity == Severity::Dropped && note.message.contains("net link"))
            .collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said.iter().all(|note| note.message.starts_with("2 ")),
            "{said:?}"
        );
    }
}

#[test]
fn trace_with_two_named_nets_is_ambiguous_and_an_unnamed_net_is_unresolved() {
    for ids in [
        json!(["source_net_0", "power"]),
        json!(["unnamed"]),
        json!([]),
    ] {
        let bytes = linked_board(
            json!({"source_trace_id": "trace"}),
            json!({"type": "source_trace", "source_trace_id": "trace",
                "connected_source_net_ids": ids}),
        );
        let mut elements: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
        elements.push(json!({"type": "source_net", "source_net_id": "power", "name": "VCC"}));
        elements.push(json!({"type": "source_net", "source_net_id": "unnamed"}));
        let bytes = serde_json::to_vec(&elements).unwrap();
        assert_eq!(region_nets(&bytes), vec![None; 2]);
        assert!(CircuitJson.read(&bytes).unwrap().notes.iter().any(|note| {
            note.severity == Severity::Dropped && note.message.contains("net link")
        }));
    }
}

#[test]
fn a_direct_net_link_takes_precedence_over_a_trace_link() {
    let bytes = linked_board(
        json!({"source_net_id": "source_net_0", "source_trace_id": "trace"}),
        json!({"type": "source_trace", "source_trace_id": "trace",
            "connected_source_net_ids": []}),
    );
    assert_eq!(region_nets(&bytes), vec![Some("GND".into()); 2]);
}

#[test]
fn remapping_a_named_pour_keeps_its_artwork_and_notes_the_lost_net() {
    let out = CircuitJson
        .read_mapped(BOARD, &LayerMap::parse("inner1=silkscreen-bottom").unwrap())
        .unwrap();
    assert!(out.board.graphics.iter().any(|g| matches!(g,
        board_model::Graphic::Area { layer, .. } if out.board.layers[*layer].name == "inner1")));
    assert!(out.notes.iter().any(|note| {
        note.severity == Severity::Dropped
            && note
                .message
                .contains("the nets of 1 track(s) and filled area(s) were omitted")
    }));
}
