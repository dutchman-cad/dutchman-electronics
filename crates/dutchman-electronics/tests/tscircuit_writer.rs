//! Written Circuit JSON is read back with board, pad, via, and route coordinates intact.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "tscircuit")]
use board_model::{CopperItem, InputFormat};
#[test]
fn neutral_geometry_round_trip() {
    let budget = dutchman_board_core::Budget::default();
    let decoded = dutchman_board_format_neutral::decode(
        include_bytes!("../../../board-format/examples/valid/tscircuit-envelope.json"),
        &budget,
    )
    .unwrap();
    let encoded =
        dutchman_board_format_tscircuit::encode(&decoded.document, &budget, false).unwrap();
    let board = tscircuit_json::CircuitJson
        .read(&encoded.bytes)
        .unwrap()
        .board;
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for s in &board.outline.outer.segments {
        if let board_model::Segment::Line { from, to } = s {
            xs.extend([from.x, to.x]);
            ys.extend([from.y, to.y]);
        }
    }
    assert!(
        (xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - xs.iter().copied().fold(f64::INFINITY, f64::min)
            - 50.0)
            .abs()
            < 0.001
    );
    assert!(
        (ys.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - ys.iter().copied().fold(f64::INFINITY, f64::min)
            - 30.0)
            .abs()
            < 0.001
    );
    assert!((board.thickness.unwrap() - 1.6).abs() < 0.001);
    assert!(board.copper.iter().any(
        |c| matches!(c,CopperItem::Pad{at,..} if (at.x+11.0).abs()<0.001 && at.y.abs()<0.001)
    ));
    assert!(board.copper.iter().any(|c|matches!(c,CopperItem::Via{at,drill,..} if at.x.abs()<0.001 && (at.y-8.0).abs()<0.001 && (drill-0.3).abs()<0.001)));
    assert!(board.copper.iter().any(|c|matches!(c,CopperItem::Track{from,to,width,..} if (from.x+11.0).abs()<0.001 && (to.x-11.0).abs()<0.001 && (width-0.15).abs()<0.001)));
}

#[test]
fn extended_shapes_round_trip() {
    let budget = dutchman_board_core::Budget::default();
    let decoded = dutchman_board_format_neutral::decode(
        include_bytes!("../../../board-format/examples/valid/tscircuit-shapes.json"),
        &budget,
    )
    .unwrap();
    let encoded =
        dutchman_board_format_tscircuit::encode(&decoded.document, &budget, false).unwrap();
    let board = tscircuit_json::CircuitJson
        .read(&encoded.bytes)
        .unwrap()
        .board;
    for x in [-4.0, 0.0, 2.0] {
        assert!(board.copper.iter().any(|c| matches!(c, CopperItem::Pad {at,..} if (at.x-x).abs()<0.001 && (at.y-3.0).abs()<0.001)));
    }
    assert!(board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::PolygonPad { .. })));
    let tracks: Vec<_> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Track {
                from, to, width, ..
            } if (*width - 0.2).abs() < 0.001 => Some((from, to)),
            _ => None,
        })
        .collect();
    assert!(tracks.len() > 100);
    for (a, b) in tracks {
        assert!((a.x.hypot(a.y) - 5.0).abs() < 0.001);
        assert!((b.x.hypot(b.y) - 5.0).abs() < 0.001);
        assert!((((a.x + b.x) / 2.0).hypot((a.y + b.y) / 2.0) - 5.0).abs() < 0.001);
    }
    assert!(encoded
        .notes
        .iter()
        .any(|n| n.code == "geometry.approximated"));
}

#[test]
fn named_connectivity_and_annotations_round_trip() {
    let budget = dutchman_board_core::Budget::default();
    let decoded = dutchman_board_format_neutral::decode(
        include_bytes!("../../../board-format/examples/valid/tscircuit-connectivity.json"),
        &budget,
    )
    .unwrap();
    let encoded =
        dutchman_board_format_tscircuit::encode(&decoded.document, &budget, false).unwrap();
    let elements: serde_json::Value = serde_json::from_slice(&encoded.bytes).unwrap();
    let elements = elements.as_array().unwrap();
    for kind in [
        "source_net",
        "source_trace",
        "source_port",
        "pcb_port",
        "pcb_silkscreen_text",
        "pcb_copper_text",
        "pcb_silkscreen_path",
        "pcb_silkscreen_rect",
        "pcb_silkscreen_circle",
    ] {
        assert!(elements.iter().any(|e| e["type"] == kind), "missing {kind}");
    }
    for (i, anchor) in [
        "top_left",
        "top_center",
        "top_right",
        "center_left",
        "center",
        "center_right",
        "bottom_left",
        "bottom_center",
        "bottom_right",
    ]
    .iter()
    .enumerate()
    {
        let e = elements
            .iter()
            .find(|e| e["text"] == format!("Label{i}"))
            .unwrap();
        assert_eq!(e["anchor_alignment"], *anchor);
    }
    let board = tscircuit_json::CircuitJson
        .read(&encoded.bytes)
        .unwrap()
        .board;
    for kind in ["pad", "via", "track"] {
        assert!(
            board.copper.iter().any(|c| match (kind, c) {
                ("pad", CopperItem::Pad { net, .. })
                | ("via", CopperItem::Via { net, .. })
                | ("track", CopperItem::Track { net, .. }) => net.as_deref() == Some("SIGNAL"),
                _ => false,
            }),
            "missing named {kind}"
        );
    }
    assert!(board.graphics.iter().any(|g| matches!(g, board_model::Graphic::Line {from,to,..} if (from.x+25.0).abs()<0.001 && (from.y+15.0).abs()<0.001 && (to.x-25.0).abs()<0.001 && (to.y+15.0).abs()<0.001)));
    assert!(board.graphics.iter().any(|g| matches!(g, board_model::Graphic::Arc {center,radius,..} if (center.x-3.0).abs()<0.001 && (center.y-6.0).abs()<0.001 && (radius-2.0).abs()<0.001)));
    for i in 0..9 {
        let e = elements
            .iter()
            .find(|e| e["text"] == format!("Label{i}"))
            .unwrap();
        assert!((e["anchor_position"]["x"].as_f64().unwrap() - f64::from(i)).abs() < 0.001);
        assert!((e["anchor_position"]["y"].as_f64().unwrap() - 4.0).abs() < 0.001);
        assert!((e["font_size"].as_f64().unwrap() - 1.0).abs() < 0.001);
    }
    assert!(encoded
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/font"))));
    assert!(dutchman_board_format_tscircuit::encode(&decoded.document, &budget, true).is_err());
}
