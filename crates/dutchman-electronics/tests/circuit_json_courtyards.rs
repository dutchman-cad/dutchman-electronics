//! The `pcb_courtyard_*` elements of Circuit JSON to the courtyard layers of KiCad.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::InputFormat;
use kicad_pcb::sexpr::Node;
use serde_json::json;
use support::{all_near, bounds, elements, numbers, through};

#[path = "support/circuit_json.rs"]
mod support;

/// The extent of some written lines, with Y up.
fn extent(lines: &[&Node]) -> [f64; 4] {
    let ends = lines.iter().flat_map(|l| {
        let (a, b) = (numbers(l, "start"), numbers(l, "end"));
        [(a[0], -a[1]), (b[0], -b[1])]
    });
    bounds(&ends.collect::<Vec<_>>())
}

#[test]
fn every_courtyard_shape_reaches_its_side() {
    let more = json!([
        {"type":"pcb_courtyard_rect","pcb_courtyard_rect_id":"a","layer":"top","center":{"x":1,"y":2},"width":4,"height":2,"ccw_rotation":90},
        {"type":"pcb_courtyard_polygon","pcb_courtyard_polygon_id":"b","layer":"bottom","points":[{"x":-6,"y":-6},{"x":-2,"y":-6},{"x":-2,"y":-3}]},
        {"type":"pcb_courtyard_circle","pcb_courtyard_circle_id":"c","layer":"bottom","center":{"x":5,"y":5},"radius":1.5}
    ]);
    let out = through(2, more.clone());
    let top = out.drawn("line", "F.CrtYd");
    assert_eq!(top.len(), 4);
    assert!(all_near(&extent(&top), &[0.0, 0.0, 2.0, 4.0]));
    let bottom = out.drawn("line", "B.CrtYd");
    assert_eq!(bottom.len(), 3);
    assert!(all_near(&extent(&bottom), &[-6.0, -6.0, -2.0, -3.0]));
    let round = out.drawn("circle", "B.CrtYd").len() + out.drawn("arc", "B.CrtYd").len();
    assert!(round > 0);
    assert!(out.noted("3 courtyard outline(s) read"));
    // A plain read is the finished board, which has no courtyards, and says so.
    let bytes = serde_json::to_vec(&elements(2, &more)).unwrap();
    let plain = tscircuit_json::CircuitJson.read(&bytes).unwrap();
    assert!(plain.board.graphics.is_empty());
    let told = |n: &board_model::Note| n.message.contains("3 courtyards");
    assert!(plain.notes.iter().any(told));
}

#[test]
fn an_outline_courtyard_belongs_to_its_part() {
    let out = through(
        2,
        json!([
            {"type":"source_component","source_component_id":"s","ftype":"simple_chip","name":"U1"},
            {"type":"pcb_component","pcb_component_id":"c","source_component_id":"s","center":{"x":3,"y":1},"rotation":0,"layer":"top","width":1,"height":1},
            {"type":"pcb_courtyard_outline","pcb_courtyard_outline_id":"o","pcb_component_id":"c","layer":"top","outline":[{"x":2,"y":0},{"x":4,"y":0},{"x":4,"y":2},{"x":2,"y":2},{"x":2,"y":0}]}
        ]),
    );
    // In the frame of the part, whose center is (3, 1).
    let lines: Vec<_> = out.footprint("U1").children("fp_line").collect();
    assert_eq!(lines.len(), 4);
    assert!(all_near(&extent(&lines), &[-1.0, -1.0, 1.0, 1.0]));
}

#[test]
fn an_unusable_courtyard_is_counted() {
    let out = through(
        2,
        json!([
            {"type":"pcb_courtyard_circle","pcb_courtyard_circle_id":"c","layer":"top","center":{"x":5,"y":5},"radius":0},
            {"type":"pcb_courtyard_pill","layer":"top","center":{"x":5,"y":5},"width":2,"height":1}
        ]),
    );
    assert!(out.noted("2 courtyard(s) with an unusable shape, layer, or size, omitted"));
}
