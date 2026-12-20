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
