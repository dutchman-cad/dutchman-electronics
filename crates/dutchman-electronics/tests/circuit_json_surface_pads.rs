//! `pcb_smtpad` of Circuit JSON to KiCad: every shape, with its size, turn, and mask.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Board, CopperItem, PadShape};
use serde_json::json;
use support::{near, through};

#[path = "support/circuit_json.rs"]
mod support;

/// The shape, size, turn, and layer name of the pad at `x`.
fn pad(board: &Board, x: f64) -> (PadShape, f64, f64, f64, String) {
    let found = board.copper.iter().find_map(|c| match c {
        CopperItem::Pad {
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            layer,
            ..
        } if near(at.x, x) => Some((
            *shape,
            *size_x,
            *size_y,
            rotation_deg.rem_euclid(180.0),
            board.layers[*layer].name.clone(),
        )),
        _ => None,
    });
    found.unwrap()
}

#[test]
fn every_shape_keeps_its_size_and_turn() {
    let out = through(
        2,
        json!([
            {"type":"pcb_smtpad","pcb_smtpad_id":"a","layer":"top","shape":"circle","x":-8,"y":1,"radius":0.75},
            {"type":"pcb_smtpad","pcb_smtpad_id":"b","layer":"bottom","shape":"rect","x":-4,"y":1,"width":2,"height":1},
            {"type":"pcb_smtpad","pcb_smtpad_id":"c","layer":"top","shape":"rotated_rect","x":0,"y":1,"width":2,"height":1,"ccw_rotation":30,"corner_radius":0.25},
            {"type":"pcb_smtpad","pcb_smtpad_id":"d","layer":"top","shape":"rotated_pill","x":4,"y":1,"width":3,"height":1,"radius":0.5,"ccw_rotation":45},
            {"type":"pcb_smtpad","pcb_smtpad_id":"e","layer":"top","shape":"polygon","points":[{"x":7,"y":0},{"x":9,"y":0},{"x":8,"y":2}]}
        ]),
    );
    for (board, bottom) in [(&out.board, "bottom"), (&out.back, "B.Cu")] {
        let (shape, w, h, _, _) = pad(board, -8.0);
        assert_eq!(shape, PadShape::Round);
        assert!(near(w, 1.5) && near(h, 1.5));
        let (shape, w, h, turn, layer) = pad(board, -4.0);
        assert_eq!((shape, layer.as_str()), (PadShape::Rectangle, bottom));
        assert!(near(w, 2.0) && near(h, 1.0) && near(turn, 0.0));
        let (shape, w, h, turn, _) = pad(board, 0.0);
        let PadShape::RoundedRectangle { radius_ratio } = shape else {
            panic!("{shape:?}")
        };
        assert!(near(radius_ratio, 0.25) && near(w, 2.0) && near(h, 1.0) && near(turn, 30.0));
        let (shape, w, h, turn, _) = pad(board, 4.0);
        assert_eq!(shape, PadShape::Oval);
        assert!(near(w, 3.0) && near(h, 1.0) && near(turn, 45.0));
        let drawn = board.copper.iter().find_map(|c| match c {
            CopperItem::PolygonPad { shapes, .. } => Some(shapes),
            _ => None,
        });
        assert!(drawn.is_some());
    }
    assert_eq!(out.pads().len(), 5);
}

#[test]
fn the_mask_covers_or_opens_a_pad_as_the_element_says() {
    let out = through(
        2,
        json!([
            {"type":"pcb_smtpad","pcb_smtpad_id":"a","layer":"top","shape":"circle","x":-4,"y":0,"radius":1,"is_covered_with_solder_mask":true},
            {"type":"pcb_smtpad","pcb_smtpad_id":"b","layer":"top","shape":"circle","x":0,"y":0,"radius":1,"is_covered_with_solder_mask":true,"soldermask_margin":0.1},
            {"type":"pcb_smtpad","pcb_smtpad_id":"c","layer":"top","shape":"rect","x":4,"y":0,"width":2,"height":1,"is_covered_with_solder_mask":true,"soldermask_margin_left":0.1,"soldermask_margin_right":0.3,"soldermask_margin_top":0,"soldermask_margin_bottom":0}
        ]),
    );
    let mask = |x: f64| {
        let found = out.board.copper.iter().find_map(|c| match c {
            CopperItem::Pad {
                at,
                tented,
                mask_expansion,
                ..
            } if near(at.x, x) => Some((tented[0], mask_expansion[0])),
            _ => None,
        });
        found.unwrap()
    };
    assert_eq!(mask(-4.0), (Some(true), None));
    assert_eq!(mask(0.0), (Some(false), Some(0.1)));
    // Uneven margins are an opening of their own.
    assert_eq!(mask(4.0).0, Some(true));
    assert_eq!(out.board.mask_openings.len(), 1);
    assert_eq!(out.drawn("poly", "F.Mask").len(), 1);
}

#[test]
fn an_unusable_pad_is_counted() {
    let out = through(
        2,
        json!([
            {"type":"pcb_smtpad","pcb_smtpad_id":"a","layer":"top","shape":"circle","x":0,"y":0},
            {"type":"pcb_smtpad","pcb_smtpad_id":"b","layer":"inner9","shape":"circle","x":0,"y":0,"radius":1}
        ]),
    );
    assert!(out.board.copper.is_empty());
    assert!(out.noted("2 pcb_smtpad element(s) with a missing or unusable field were omitted"));
}
