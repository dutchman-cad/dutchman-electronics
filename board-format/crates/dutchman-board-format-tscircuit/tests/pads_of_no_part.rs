//! A component that only holds pads of no part is no part of the design: its pad, port, and net
//! are written, and the component is not. The board is `examples/valid/four-layer-vias.json` with
//! one surface pad of 1 by 2 mm at (125, -120) on the net `sig`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

const VIAS: &str = include_str!("../../../examples/valid/four-layer-vias.json");

/// Encodes the board after `change` to the component that holds the pad.
fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(VIAS).unwrap();
    let board = &mut value["boards"]["b1"];
    let shape = json!({"type": "rectangle", "width": 1, "height": 2});
    board["footprints"]["holder"] = json!({"pads": {"p": {"number": "1",
        "position": {"x": 0, "y": 0},
        "padstack": {"layers": {"top_cu": {"state": "shape", "shape": shape}}}}}});
    board["components"]["holder"] = json!({"attributes": {"holds": "pads_of_no_part"},
        "footprint": "holder", "designator": "loose-pad-0", "body_mode": "unknown",
        "placement": {"position": {"x": 125, "y": -120}, "side": "top"},
        "pad_nets": {"p": {"state": "net", "id": "sig"}}});
    change(&mut board["components"]["holder"]);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn of<'a>(elements: &'a [Value], kind: &str) -> Vec<&'a Value> {
    elements.iter().filter(|e| e["type"] == kind).collect()
}

#[test]
fn the_pad_is_written_with_its_port_and_net_and_no_part() {
    let (elements, notes) = written(|_| {});
    assert!(of(&elements, "source_component").is_empty());
    assert!(of(&elements, "pcb_component").is_empty());
    assert!(of(&elements, "cad_component").is_empty());
    let [pad] = of(&elements, "pcb_smtpad")[..] else {
        panic!("{elements:?}")
    };
    let [port] = of(&elements, "pcb_port")[..] else {
        panic!("{elements:?}")
    };
    let [source] = of(&elements, "source_port")[..] else {
        panic!("{elements:?}")
    };
    for element in [pad, port, source] {
        assert!(element.get("pcb_component_id").is_none(), "{element}");
        assert!(element.get("source_component_id").is_none(), "{element}");
    }
    assert!((pad["x"].as_f64().unwrap() - 125.0).abs() < 0.001, "{pad}");
    assert!((pad["y"].as_f64().unwrap() + 120.0).abs() < 0.001, "{pad}");
    assert_eq!(pad["pcb_port_id"], port["pcb_port_id"]);
    assert_eq!(port["source_port_id"], source["source_port_id"]);
    let joined = of(&elements, "source_trace").into_iter().any(|trace| {
        let ports = trace["connected_source_port_ids"].as_array().unwrap();
        ports.contains(&source["source_port_id"])
    });
    assert!(joined, "{elements:?}");
    assert!(
        !notes.iter().any(|n| n.field_paths.iter().any(|p| {
            p.ends_with("/components/holder") || p.ends_with("/components/holder/attributes")
        })),
        "{notes:?}"
    );
}

#[test]
fn a_component_that_states_anything_of_a_part_stays_one() {
    let (elements, notes) = written(|component| component["value"] = json!("10k"));
    assert_eq!(of(&elements, "source_component").len(), 1);
    assert_eq!(of(&elements, "pcb_component").len(), 1);
    assert!(of(&elements, "pcb_smtpad")[0]["pcb_component_id"].is_string());
    let mark = "/boards/b1/components/holder/attributes";
    assert!(
        notes
            .iter()
            .any(|n| n.field_paths.iter().any(|p| p == mark)),
        "{notes:?}"
    );
}
