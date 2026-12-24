//! `pcb_port` and the source nets, ports, and traces to the nets of KiCad.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Board, CopperItem};
use serde_json::{json, Value};
use support::{near, through};

#[path = "support/circuit_json.rs"]
mod support;

/// A pad at `x` with the port `p<n>` of the source port `s<n>`.
fn port(n: u32, x: f64) -> [Value; 2] {
    [
        json!({"type":"pcb_port","pcb_port_id":format!("p{n}"),"source_port_id":format!("s{n}"),
            "x":x,"y":0,"layers":["top"]}),
        json!({"type":"pcb_smtpad","pcb_smtpad_id":format!("pad{n}"),
            "pcb_port_id":format!("p{n}"),"layer":"top","shape":"rect","x":x,"y":0,
            "width":1,"height":1}),
    ]
}

fn net(board: &Board, x: f64) -> Option<String> {
    let found = board.copper.iter().find_map(|c| match c {
        CopperItem::Pad { at, net, .. } if near(at.x, x) => Some(net.clone()),
        _ => None,
    });
    found.unwrap()
}

#[test]
fn pads_take_the_net_of_their_joined_ports() {
    let mut all = vec![
        json!({"type":"source_net","source_net_id":"g","name":"GND"}),
        json!({"type":"source_trace","source_trace_id":"a","connected_source_port_ids":["s1"],"connected_source_net_ids":["g"]}),
        json!({"type":"source_trace","source_trace_id":"b","connected_source_port_ids":["s1","s2"],"connected_source_net_ids":[]}),
        json!({"type":"source_trace","source_trace_id":"c","connected_source_port_ids":["s3","s4"],"connected_source_net_ids":[],"display_name":"LINK"}),
    ];
    for (n, x) in [(1, -8.0), (2, -4.0), (3, 0.0), (4, 4.0), (5, 8.0)] {
        all.extend(port(n, x));
    }
    let out = through(2, Value::Array(all));
    for board in [&out.board, &out.back] {
        assert_eq!(net(board, -8.0).as_deref(), Some("GND"));
        assert_eq!(net(board, -4.0).as_deref(), Some("GND"));
        assert_eq!(net(board, 0.0).as_deref(), Some("LINK"));
        assert_eq!(net(board, 4.0).as_deref(), Some("LINK"));
        assert_eq!(net(board, 8.0), None);
    }
}

#[test]
fn a_trace_that_names_a_net_the_file_lacks_leaves_the_pad_without_one() {
    let mut all = vec![json!({"type":"source_trace","source_trace_id":"a",
        "connected_source_port_ids":["s1"],"connected_source_net_ids":["gone"]})];
    all.extend(port(1, 0.0));
    let out = through(2, Value::Array(all));
    assert_eq!(net(&out.board, 0.0), None);
    assert!(
        out.noted("net link could not be resolved"),
        "{:?}",
        out.notes
    );
}
