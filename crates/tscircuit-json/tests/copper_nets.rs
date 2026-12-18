//! Net names come from the saved CC0 Circuit JSON, not fixture dimensions.
#![allow(clippy::unwrap_used)]
use board_model::{CopperItem, InputFormat};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

fn check(bytes: &[u8], named_items: usize) {
    let elements: Vec<Value> = serde_json::from_slice(bytes).unwrap();
    let names: Vec<_> = elements
        .iter()
        .filter_map(|e| match e["type"].as_str()? {
            "source_net" => e["name"].as_str(),
            "source_trace" => e["display_name"].as_str(),
            _ => None,
        })
        .collect();
    let out = CircuitJson.read(bytes).unwrap();
    let actual: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(CopperItem::net)
        .collect();
    assert_eq!(actual.len(), named_items);
    for item in &out.board.copper {
        // Saved traces-vias/four-layer endpoints are pcb_port_1 and pcb_port_2;
        // their x coordinates in the JSON are -11.175 and 11.175.
        let expected = match item {
            CopperItem::Track { .. } if named_items == 3 => names.first().copied(),
            CopperItem::Pad { at, .. }
                if named_items == 3 && (at.x.abs() - 11.175).abs() < 0.001 =>
            {
                names.first().copied()
            }
            CopperItem::Region { .. } if named_items == 2 => names.first().copied(),
            _ => None,
        };
        assert_eq!(item.net(), expected, "{item:?}");
    }
    for name in actual {
        assert!(names.contains(&name), "unexpected net {name}");
    }
    for name in names {
        assert!(out.board.copper.iter().any(|item| item.net() == Some(name)));
    }
}

macro_rules! board_test {
    ($name:ident, $path:literal, $count:literal) => {
        #[test]
        fn $name() {
            check(include_bytes!($path), $count);
        }
    };
}
// Counts follow the saved links: two connected pads and one track, or two pours.
board_test!(traces_vias, "boards/traces-vias.circuit.json", 3);
board_test!(four_layer, "boards/four-layer.circuit.json", 3);
board_test!(
    feature_sweep,
    "boards/feature-sweep/feature-sweep.circuit.json",
    2
);
board_test!(components, "boards/components.circuit.json", 0);
board_test!(outline_only, "boards/outline-only.circuit.json", 0);
board_test!(holes_cutout, "boards/holes-cutout.circuit.json", 0);
board_test!(shaped_outline, "boards/shaped-outline.circuit.json", 0);
board_test!(silkscreen, "boards/silkscreen.circuit.json", 0);
board_test!(panel, "boards/feature-sweep/panel.circuit.json", 0);

#[test]
fn named_source_net_reaches_pads_tracks_and_explicit_vias_in_any_order() {
    let mut elements: Vec<Value> =
        serde_json::from_slice(include_bytes!("boards/traces-vias.circuit.json")).unwrap();
    elements.push(json!({"type":"source_net", "source_net_id":"named", "name":"SIGNAL"}));
    for e in &mut elements {
        if e["type"] == "source_trace" {
            e["connected_source_net_ids"] = json!(["named"]);
        }
        if e["type"] == "pcb_via" {
            e["source_trace_id"] = json!("source_trace_0");
        }
    }
    for reverse in [false, true] {
        if reverse {
            elements.reverse();
        }
        let out = CircuitJson
            .read(&serde_json::to_vec(&elements).unwrap())
            .unwrap();
        let named: Vec<_> = out
            .board
            .copper
            .iter()
            .filter(|item| item.net().is_some())
            .collect();
        assert_eq!(named.len(), 4);
        assert!(named.iter().all(|item| item.net() == Some("SIGNAL")));
        assert!(named
            .iter()
            .any(|item| matches!(item, CopperItem::Via { .. })));
        assert!(named
            .iter()
            .any(|item| matches!(item, CopperItem::Track { .. })));
        assert_eq!(
            named
                .iter()
                .filter(|item| matches!(item, CopperItem::Pad { .. }))
                .count(),
            2
        );
    }
}

#[test]
fn routed_and_explicit_vias_share_the_trace_net() {
    let mut elements: Vec<Value> = serde_json::from_slice(include_bytes!(
        "boards/feature-sweep/feature-sweep.circuit.json"
    ))
    .unwrap();
    elements.push(json!({"type":"source_trace", "source_trace_id":"linked", "connected_source_net_ids":["source_net_0"]}));
    for e in &mut elements {
        if e["type"] == "pcb_trace" {
            e["source_trace_id"] = json!("linked");
        }
    }
    let out = CircuitJson
        .read(&serde_json::to_vec(&elements).unwrap())
        .unwrap();
    // The saved route and its explicit duplicate share (20, 0); the separate via is at (35, 0).
    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via { at, net, .. } => Some((at.x, net.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(vias, vec![(20.0, Some("GND")), (35.0, None)]);
    assert!(out
        .board
        .copper
        .iter()
        .filter(|item| matches!(item, CopperItem::Track { .. }))
        .all(|item| item.net() == Some("GND")));
}

#[test]
fn route_via_keeps_net_without_an_explicit_duplicate() {
    let mut elements: Vec<Value> = serde_json::from_slice(include_bytes!(
        "boards/feature-sweep/feature-sweep.circuit.json"
    ))
    .unwrap();
    elements.retain(|e| !(e["type"] == "pcb_via" && e["pcb_trace_id"] == "pcb_trace_0"));
    elements.push(json!({"type":"source_trace", "source_trace_id":"linked", "connected_source_net_ids":["source_net_0"]}));
    for e in &mut elements {
        if e["type"] == "pcb_trace" {
            e["source_trace_id"] = json!("linked");
        }
    }
    let out = CircuitJson
        .read(&serde_json::to_vec(&elements).unwrap())
        .unwrap();
    assert!(out.board.copper.iter().any(|item| matches!(item,
        CopperItem::Via { at, net, .. } if (at.x - 20.0).abs() < 0.001 && net.as_deref() == Some("GND"))));
}
