//! `pcb_trace` and `pcb_via` of Circuit JSON to KiCad: tracks, route vias, and drill spans.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Board, CopperItem};
use serde_json::json;
use support::{all_near, near, through};

#[path = "support/circuit_json.rs"]
mod support;

/// Each track: its layer, ends in order of x, and width.
fn tracks(board: &Board) -> Vec<(String, [f64; 5])> {
    let track = |c: &CopperItem| match c {
        CopperItem::Track {
            layer,
            from,
            to,
            width,
            net,
        } => {
            assert_eq!(net.as_deref(), Some("SIG"));
            let (a, b) = if from.x <= to.x {
                (from, to)
            } else {
                (to, from)
            };
            let name = board.layers[*layer].name.clone();
            Some((name, [a.x, a.y, b.x, b.y, *width]))
        }
        _ => None,
    };
    let mut all: Vec<_> = board.copper.iter().filter_map(track).collect();
    all.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    all
}

#[test]
fn a_route_keeps_its_layers_widths_vias_and_net() {
    let out = through(
        2,
        json!([
            {"type":"source_net","source_net_id":"n","name":"SIG"},
            {"type":"source_trace","source_trace_id":"t","connected_source_port_ids":[],"connected_source_net_ids":["n"]},
            {"type":"pcb_trace","pcb_trace_id":"r","source_trace_id":"t","route":[
                {"route_type":"wire","x":-5,"y":1,"width":0.2,"layer":"top"},
                {"route_type":"wire","x":-3,"y":2,"width":0.3,"layer":"top"},
                {"route_type":"via","x":0,"y":2,"from_layer":"top","to_layer":"bottom","outer_diameter":0.8,"hole_diameter":0.4},
                {"route_type":"wire","x":4,"y":2,"width":0.3,"layer":"bottom"}
            ]}
        ]),
    );
    for (board, top, bottom) in [(&out.board, "top", "bottom"), (&out.back, "F.Cu", "B.Cu")] {
        let found = tracks(board);
        let layers: Vec<_> = found.iter().map(|t| t.0.as_str()).collect();
        assert_eq!(layers, [top, top, bottom]);
        assert!(all_near(&found[0].1, &[-5.0, 1.0, -3.0, 2.0, 0.2]));
        assert!(all_near(&found[1].1, &[-3.0, 2.0, 0.0, 2.0, 0.3]));
        assert!(all_near(&found[2].1, &[0.0, 2.0, 4.0, 2.0, 0.3]));
        let via = board.copper.iter().find_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                layers,
                net,
                ..
            } => {
                assert_eq!((*layers, net.as_deref()), (None, Some("SIG")));
                Some([at.x, at.y, *diameter, *drill])
            }
            _ => None,
        });
        assert!(all_near(&via.unwrap(), &[0.0, 2.0, 0.8, 0.4]));
    }
}

#[test]
fn a_via_keeps_its_drill_span_and_takes_the_default_sizes() {
    let out = through(
        4,
        json!([
            {"type":"pcb_via","pcb_via_id":"a","x":-3,"y":0,"topmost_drill_layer":"top","bottommost_drill_layer":"inner1","layers":["top","inner1"]},
            {"type":"pcb_via","pcb_via_id":"b","x":3,"y":0,"outer_diameter":1,"hole_diameter":0.5,"topmost_drill_layer":"bottom","bottommost_drill_layer":"top","layers":["top","bottom"]}
        ]),
    );
    for board in [&out.board, &out.back] {
        let via = |x: f64| {
            let found = board.copper.iter().find_map(|c| match c {
                CopperItem::Via {
                    at,
                    diameter,
                    drill,
                    layers,
                    ..
                } if near(at.x, x) => Some(([*diameter, *drill], *layers)),
                _ => None,
            });
            found.unwrap()
        };
        let (sizes, span) = via(-3.0);
        assert!(all_near(&sizes, &[0.6, 0.25]));
        assert!(span.is_some());
        assert_eq!(via(3.0).1, None);
    }
    assert!(out.noted("name no span on this board"));
}

#[test]
fn what_a_route_loses_is_named() {
    let out = through(
        2,
        json!([
            {"type":"pcb_trace","pcb_trace_id":"a","route":[
                {"route_type":"wire","x":0,"y":0,"width":0.2,"start_width":0.2,"end_width":0.5,"layer":"top"},
                {"route_type":"wire","x":1,"y":0,"width":0.2,"layer":"top"}
            ]},
            {"type":"pcb_trace","pcb_trace_id":"b","route":[
                {"route_type":"wire","x":0,"y":3,"layer":"top"},
                {"route_type":"wire","x":1,"y":3,"layer":"top"}
            ]}
        ]),
    );
    assert_eq!(out.back.copper.len(), 2);
    assert!(out.noted("tapered trace segment(s): drawn at their start width"));
    assert!(out.noted("without a width that can be read: drawn 0.15 mm wide"));
}
