//! A board's differential pairs in the document: each with its name and its two nets.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{
    Board, Contour, DifferentialPair, Layer, LayerKind, Outline, Point, Segment, Side,
};
use board_neutral::convert;
use dutchman_board_core::Budget;
use dutchman_board_model::validate;

#[test]
fn a_pair_names_its_two_nets_also_when_no_copper_is_on_them() {
    let p = |x, y| Point { x, y };
    let corners = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0), p(0.0, 10.0)];
    let board = Board {
        name: "pairs".into(),
        layers: vec![Layer {
            name: "Top".into(),
            kind: LayerKind::Copper,
            side: Some(Side::Top),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        }],
        outline: Outline {
            outer: Contour {
                segments: (0..4)
                    .map(|i| Segment::Line {
                        from: corners[i],
                        to: corners[(i + 1) % 4],
                    })
                    .collect(),
            },
            cutouts: Vec::new(),
        },
        differential_pairs: vec![DifferentialPair {
            name: "USB".into(),
            positive: "USB_P".into(),
            negative: "USB_N".into(),
        }],
        ..Board::default()
    };
    let doc = convert(&board, &[]).unwrap();
    assert!(validate(&doc, &Budget::default()).unwrap().is_empty());
    let board = &doc.boards["board"];
    let pair = &board.differential_pairs["diffpair-0"];
    assert_eq!(pair.name.as_deref(), Some("USB"));
    assert_eq!(board.nets[&pair.positive].net_name, "USB_P");
    assert_eq!(board.nets[&pair.negative].net_name, "USB_N");
}
