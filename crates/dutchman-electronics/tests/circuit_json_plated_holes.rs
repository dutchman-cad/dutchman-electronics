//! `pcb_plated_hole` of Circuit JSON to KiCad: every shape with its hole.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Board, CopperItem, Hole, PadShape};
use serde_json::json;
use support::{near, numbers, through};

#[path = "support/circuit_json.rs"]
mod support;

type Found = (PadShape, f64, f64, f64, Hole);

/// The shape, size, and turn of the plated pad at `x`, and its hole turned on the board.
fn pad(board: &Board, x: f64) -> Found {
    let found = board.copper.iter().find_map(|c| match c {
        CopperItem::Pad {
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole: Some(hole),
            plated: true,
            ..
        } if near(at.x, x) => Some((
            *shape,
            *size_x,
            *size_y,
            rotation_deg.rem_euclid(180.0),
            hole.turned(*rotation_deg),
        )),
        _ => None,
    });
    found.unwrap()
}

fn is_slot(hole: Hole, across: f64, along: f64, turn: f64) -> bool {
    let near_turn = |a: f64| {
        let past = (a - turn).rem_euclid(180.0);
        near(past, 0.0) || near(past, 180.0)
    };
    matches!(hole, Hole::Slot { width, length, rotation_deg }
        if near(width, across) && near(length, along) && near_turn(rotation_deg))
}

#[test]
fn every_shape_keeps_its_pad_and_hole() {
    let out = through(
        2,
        json!([
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"a","shape":"circle","x":-8,"y":2,"outer_diameter":2,"hole_diameter":1,"layers":["top","bottom"]},
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"b","shape":"pill","x":-4,"y":2,"outer_width":3,"outer_height":2,"hole_width":2,"hole_height":1,"ccw_rotation":90,"layers":["top","bottom"]},
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"c","shape":"circular_hole_with_rect_pad","hole_shape":"circle","pad_shape":"rect","x":0,"y":2,"rect_pad_width":3,"rect_pad_height":2,"hole_diameter":1,"rect_ccw_rotation":30,"layers":["top","bottom"]},
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"d","shape":"rotated_pill_hole_with_rect_pad","hole_shape":"rotated_pill","pad_shape":"rect","x":5,"y":2,"rect_pad_width":3,"rect_pad_height":3,"hole_width":2,"hole_height":1,"hole_ccw_rotation":45,"rect_ccw_rotation":0,"layers":["top","bottom"]}
        ]),
    );
    for board in [&out.board, &out.back] {
        let (shape, w, _, _, hole) = pad(board, -8.0);
        assert_eq!(shape, PadShape::Round);
        assert!(near(w, 2.0));
        assert!(matches!(hole, Hole::Round { diameter } if near(diameter, 1.0)));
        let (shape, w, h, turn, hole) = pad(board, -4.0);
        assert_eq!(shape, PadShape::Oval);
        assert!(near(w, 3.0) && near(h, 2.0) && near(turn, 90.0));
        assert!(is_slot(hole, 1.0, 2.0, 90.0), "{hole:?}");
        let (shape, w, h, turn, _) = pad(board, 0.0);
        assert_eq!(shape, PadShape::Rectangle);
        assert!(near(w, 3.0) && near(h, 2.0) && near(turn, 30.0));
    }
    let (_, _, _, _, hole) = pad(&out.board, 5.0);
    assert!(is_slot(hole, 1.0, 2.0, 45.0), "{hole:?}");
    let pads = out.pads();
    assert_eq!(pads.len(), 4);
    assert!(pads.iter().all(|p| p.str_at(1) == Some("thru_hole")));
}

#[test]
fn a_drawn_pad_keeps_its_outline_around_the_hole() {
    let out = through(
        2,
        json!([
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"a","shape":"hole_with_polygon_pad","hole_shape":"circle","hole_diameter":1,"x":2,"y":3,"hole_offset_x":0.5,"hole_offset_y":0,"pad_outline":[{"x":-1,"y":-1},{"x":2,"y":-1},{"x":2,"y":1},{"x":-1,"y":1}],"layers":["top","bottom"]}
        ]),
    );
    let [CopperItem::PolygonPad {
        at,
        shapes,
        hole: Some(Hole::Round { diameter }),
        plated: true,
        ..
    }] = out.board.copper.as_slice()
    else {
        panic!("{:?}", out.board.copper)
    };
    assert!(near(at.x, 2.5) && near(at.y, 3.0) && near(*diameter, 1.0));
    assert_eq!(shapes[0].segments.len(), 4);
    let pads = out.pads();
    assert_eq!(pads.len(), 1);
    assert!(near(numbers(pads[0], "drill")[0], 1.0));
}

#[test]
fn a_hole_that_lists_one_outer_layer_is_on_all_and_a_note_says_so() {
    let out = through(
        2,
        json!([
            {"type":"pcb_plated_hole","pcb_plated_hole_id":"a","shape":"circle","x":0,"y":0,"outer_diameter":2,"hole_diameter":1,"layers":["top"]}
        ]),
    );
    assert_eq!(out.board.copper.len(), 1);
    assert!(out.noted("whose layers leave out an outer layer"));
}
