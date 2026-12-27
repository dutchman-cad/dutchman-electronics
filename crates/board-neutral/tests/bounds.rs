#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Non-finite geometry is left out at the object boundary, with the rest of the board intact.
use board_model::{Board, Contour, Graphic, Layer, LayerKind, Outline, Point, Segment};
use board_neutral::convert;
use dutchman_board_core::Budget;
use dutchman_board_model::validate;

fn rectangle() -> Contour {
    let corners = [
        Point { x: 0.0, y: 0.0 },
        Point { x: 10.0, y: 0.0 },
        Point { x: 10.0, y: 10.0 },
        Point { x: 0.0, y: 10.0 },
    ];
    Contour {
        segments: corners
            .iter()
            .zip(corners.iter().cycle().skip(1))
            .map(|(from, to)| Segment::Line {
                from: *from,
                to: *to,
            })
            .collect(),
    }
}

#[test]
fn a_non_finite_shape_leaves_only_that_shape_out_with_a_note() {
    for number in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let drawing = |x: f64, width: f64| Graphic::Line {
            layer: 0,
            from: Point { x, y: 1.0 },
            to: Point { x: 5.0, y: 1.0 },
            width,
            owner: None,
        };
        // The bad number is a place in one drawing, and the width in another.
        for (path, reason, bad) in [
            (
                "/boards/board/graphics/graphic-1",
                "number.not_finite",
                [drawing(1.0, 0.2), drawing(number, 0.2), drawing(2.0, 0.2)],
            ),
            (
                "/graphics/1",
                "a width that is not a number",
                [drawing(1.0, 0.2), drawing(1.5, number), drawing(2.0, 0.2)],
            ),
        ] {
            let source = Board {
                outline: Outline {
                    outer: rectangle(),
                    cutouts: Vec::new(),
                },
                layers: vec![Layer {
                    name: "drawing".into(),
                    kind: LayerKind::Other,
                    side: None,
                    position: None,
                    purpose: None,
                    pair: None,
                    counts: None,
                }],
                graphics: bad.to_vec(),
                ..Board::default()
            };
            let document = convert(&source, &[]).unwrap();
            assert!(validate(&document, &Budget::default()).unwrap().is_empty());
            let board = &document.boards["board"];
            assert_eq!(board.graphics.len(), 2);
            assert!(board.graphics.contains_key("graphic-0"));
            assert!(board.graphics.contains_key("graphic-2"));
            let notes: Vec<_> = document
                .notes
                .iter()
                .filter(|n| n.field_paths.iter().any(|p| p == path))
                .collect();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].code, "target.feature_dropped");
            assert!(notes[0].message.contains(reason));
        }
    }
}
