//! `pcb_copper_pour` of Circuit JSON to KiCad: fixed copper with its holes, net, and mask.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Contour, CopperItem, Segment};
use serde_json::json;
use support::{all_near, bounds, through};

#[path = "support/circuit_json.rs"]
mod support;

fn corners(contour: &Contour) -> Vec<(f64, f64)> {
    let from = |s: &Segment| match *s {
        Segment::Line { from, .. } => (from.x, from.y),
        Segment::Arc { .. } => panic!("{s:?}"),
    };
    contour.segments.iter().map(from).collect()
}

#[test]
fn rectangles_and_polygons_stay_fixed_copper_on_their_net() {
    let out = through(
        2,
        json!([
            {"type":"source_net","source_net_id":"g","name":"GND"},
            {"type":"pcb_copper_pour","pcb_copper_pour_id":"a","shape":"rect","layer":"top","source_net_id":"g","center":{"x":-4,"y":1},"width":4,"height":2,"rotation":90},
            {"type":"pcb_copper_pour","pcb_copper_pour_id":"b","shape":"polygon","layer":"bottom","source_net_id":"g","points":[{"x":2,"y":0},{"x":6,"y":0},{"x":6,"y":3}],"covered_with_solder_mask":false}
        ]),
    );
    for (board, top, bottom) in [(&out.board, "top", "bottom"), (&out.back, "F.Cu", "B.Cu")] {
        let regions: Vec<_> = board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer,
                    contour,
                    net,
                    ..
                } => Some((
                    board.layers[*layer].name.as_str(),
                    bounds(&corners(contour)),
                    net.as_deref(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(regions.len(), 2);
        let on = |layer: &str| regions.iter().find(|r| r.0 == layer).unwrap();
        assert!(all_near(&on(top).1, &[-5.0, -1.0, -3.0, 3.0]));
        assert!(all_near(&on(bottom).1, &[2.0, 0.0, 6.0, 3.0]));
        assert!(regions.iter().all(|r| r.2 == Some("GND")));
    }
    assert!(out.noted("2 copper pour(s) are fixed copper"));
    // The pour that no mask covers opens it.
    assert_eq!(out.drawn("poly", "B.Mask").len(), 1);
    assert_eq!(out.drawn("poly", "F.Mask").len(), 0);
}

#[test]
fn a_ring_with_a_bulge_and_a_hole_keeps_both() {
    let out = through(
        2,
        json!([
            {"type":"pcb_copper_pour","pcb_copper_pour_id":"a","shape":"brep","layer":"top","brep_shape":{
                "outer_ring":{"vertices":[{"x":-5,"y":-5},{"x":5,"y":-5,"bulge":1},{"x":5,"y":5},{"x":-5,"y":5}]},
                "inner_rings":[{"vertices":[{"x":-1,"y":-1},{"x":1,"y":-1},{"x":1,"y":1},{"x":-1,"y":1}]}]}}
        ]),
    );
    let [CopperItem::Region { contour, holes, .. }] = out.board.copper.as_slice() else {
        panic!("{:?}", out.board.copper)
    };
    // A bulge of 1 is a half circle, here about (5, 0).
    let arc = contour.segments.iter().find_map(|s| match *s {
        Segment::Arc { center, radius, .. } => Some([center.x, center.y, radius]),
        Segment::Line { .. } => None,
    });
    assert!(all_near(&arc.unwrap(), &[5.0, 0.0, 5.0]));
    assert_eq!(holes.len(), 1);
    assert!(all_near(
        &bounds(&corners(&holes[0])),
        &[-1.0, -1.0, 1.0, 1.0]
    ));
    // KiCad gets the same copper: a square, half a circle, less the hole.
    let area: f64 = out.back.copper.iter().map(region_area).sum();
    let wanted = 100.0 + std::f64::consts::PI * 12.5 - 4.0;
    assert!((area - wanted).abs() < 0.05, "{area} {wanted}");
}

/// The area of a region of lines and small arcs, less its holes.
fn region_area(item: &CopperItem) -> f64 {
    let CopperItem::Region { contour, holes, .. } = item else {
        return 0.0;
    };
    let ring = |contour: &Contour| {
        let mut points = Vec::new();
        for segment in &contour.segments {
            match *segment {
                Segment::Line { from, .. } => points.push((from.x, from.y)),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => points.extend((0..256).map(|i| {
                    let sweep = segment.sweep_deg().unwrap();
                    let turn = start_deg + sweep * f64::from(i) / 256.0;
                    let (sin, cos) = turn.to_radians().sin_cos();
                    (center.x + radius * cos, center.y + radius * sin)
                })),
            }
        }
        let next = points.iter().cycle().skip(1);
        let twice = points.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1);
        (twice.sum::<f64>() / 2.0).abs()
    };
    ring(contour) - holes.iter().map(ring).sum::<f64>()
}
