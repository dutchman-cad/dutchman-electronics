//! `pcb_hole` and `pcb_cutout` of Circuit JSON to KiCad: drills, and edges of the board.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Contour, CopperItem, Hole, Segment};
use serde_json::json;
use support::{all_near, bounds, near, through};

#[path = "support/circuit_json.rs"]
mod support;

/// The least and greatest x and y of a cutout.
fn extent(contour: &Contour) -> [f64; 4] {
    let mut points = Vec::new();
    for segment in &contour.segments {
        match *segment {
            Segment::Line { from, to } => points.extend([(from.x, from.y), (to.x, to.y)]),
            Segment::Arc { center, radius, .. } => points.extend([
                (center.x - radius, center.y - radius),
                (center.x + radius, center.y + radius),
            ]),
        }
    }
    bounds(&points)
}

#[test]
fn round_and_long_holes_are_drilled_and_square_ones_are_routed() {
    let out = through(
        2,
        json!([
            {"type":"pcb_hole","pcb_hole_id":"a","hole_shape":"circle","x":-6,"y":1,"hole_diameter":3},
            {"type":"pcb_hole","pcb_hole_id":"b","hole_shape":"rotated_pill","x":0,"y":1,"hole_width":3,"hole_height":1,"ccw_rotation":30},
            {"type":"pcb_hole","pcb_hole_id":"c","hole_shape":"rect","x":6,"y":1,"hole_width":2,"hole_height":1}
        ]),
    );
    for board in [&out.board, &out.back] {
        let hole = |x: f64| {
            let found = board.copper.iter().find_map(|c| match c {
                CopperItem::Pad {
                    at,
                    hole: Some(hole),
                    plated: false,
                    rotation_deg,
                    ..
                } if near(at.x, x) => Some(hole.turned(*rotation_deg)),
                CopperItem::PolygonPad {
                    at,
                    hole: Some(hole),
                    plated: false,
                    ..
                } if near(at.x, x) => Some(*hole),
                _ => None,
            });
            found.unwrap()
        };
        assert!(matches!(hole(-6.0), Hole::Round { diameter } if near(diameter, 3.0)));
        let Hole::Slot {
            width,
            length,
            rotation_deg,
        } = hole(0.0)
        else {
            panic!("{:?}", hole(0.0))
        };
        assert!(all_near(
            &[width, length, rotation_deg.rem_euclid(180.0)],
            &[1.0, 3.0, 30.0]
        ));
        let [cutout] = board.outline.cutouts.as_slice() else {
            panic!("{:?}", board.outline.cutouts)
        };
        assert!(all_near(&extent(cutout), &[5.0, 0.5, 7.0, 1.5]));
    }
    let pads = out.pads();
    assert_eq!(pads.len(), 2);
    assert!(pads.iter().all(|p| p.str_at(1) == Some("np_thru_hole")));
}

#[test]
fn cutouts_are_edges_of_the_board() {
    let out = through(
        2,
        json!([
            {"type":"pcb_cutout","pcb_cutout_id":"a","shape":"rect","center":{"x":-5,"y":5},"width":4,"height":2,"rotation":90},
            {"type":"pcb_cutout","pcb_cutout_id":"b","shape":"circle","center":{"x":5,"y":5},"radius":1.5},
            {"type":"pcb_cutout","pcb_cutout_id":"c","shape":"polygon","points":[{"x":0,"y":-5},{"x":3,"y":-5},{"x":0,"y":-2}]},
            {"type":"pcb_cutout","pcb_cutout_id":"d","shape":"path","route":[{"x":0,"y":0},{"x":1,"y":0}],"slot_width":1}
        ]),
    );
    for board in [&out.board, &out.back] {
        assert_eq!(board.outline.cutouts.len(), 3);
        for wanted in [
            [-6.0, 3.0, -4.0, 7.0],
            [3.5, 3.5, 6.5, 6.5],
            [0.0, -5.0, 3.0, -2.0],
        ] {
            let mut cutouts = board.outline.cutouts.iter();
            assert!(cutouts.any(|c| all_near(&extent(c), &wanted)), "{wanted:?}");
        }
    }
    assert!(out.noted("1 path cutout(s) omitted"));
}
