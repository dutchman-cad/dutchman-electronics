//! `pcb_copper_text` of Circuit JSON to KiCad: the pen strokes of its letters on copper.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Graphic, LayerKind};
use serde_json::json;
use support::{near, through};

#[path = "support/circuit_json.rs"]
mod support;

#[test]
fn a_copper_text_is_strokes_on_its_copper_layer() {
    let out = through(
        2,
        json!([
            {"type":"pcb_copper_text","pcb_copper_text_id":"a","pcb_component_id":"","layer":"top","text":"L","anchor_position":{"x":2,"y":3},"anchor_alignment":"center","font_size":1}
        ]),
    );
    let strokes: Vec<_> = out
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line {
                layer,
                from,
                to,
                width,
                ..
            } => Some((*layer, from.y.min(to.y), from.y.max(to.y), *width)),
            _ => None,
        })
        .collect();
    assert_eq!(strokes.len(), 2);
    for (layer, _, _, width) in &strokes {
        let layer = &out.board.layers[*layer];
        assert_eq!(
            (layer.kind, layer.name.as_str()),
            (LayerKind::Copper, "top")
        );
        assert!(near(*width, 0.09));
    }
    // An L is 0.678 of its size high.
    let low = strokes.iter().map(|s| s.1).fold(f64::INFINITY, f64::min);
    let high = strokes
        .iter()
        .map(|s| s.2)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(near(high - low, 0.678), "{low} {high}");
    // KiCad gets each stroke on the front copper, as a line or as its filled shape.
    let lines = out.drawn("line", "F.Cu").len() + out.drawn("poly", "F.Cu").len();
    let tracks = out.tree.children("segment").count();
    assert_eq!(lines + tracks, 2);
}

#[test]
fn a_knockout_copper_text_and_one_on_no_layer_are_told() {
    let out = through(
        2,
        json!([
            {"type":"pcb_copper_text","pcb_copper_text_id":"a","pcb_component_id":"","layer":"top","text":"L","anchor_position":{"x":2,"y":3},"font_size":1,"is_knockout":true},
            {"type":"pcb_copper_text","pcb_copper_text_id":"b","pcb_component_id":"","layer":"inner1","text":"L","anchor_position":{"x":2,"y":3},"font_size":1}
        ]),
    );
    assert!(out.board.graphics.is_empty());
    assert!(out.noted("knockout copper text(s) omitted"));
    assert!(out.noted("copper text(s) on no copper layer of the board, omitted"));
}
