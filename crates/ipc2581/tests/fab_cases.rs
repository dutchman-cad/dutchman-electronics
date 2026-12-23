//! What a board of real size holds, on our own export (`tests/cases/k10-fab-cases.README.txt`).
#![allow(clippy::unwrap_used)]

use board_model::{CopperItem, Graphic, Hole, InputFormat, LayerKind, PadShape, Side};
use ipc2581::Ipc2581;

/// X, the pad's turn, the slot's width and length, and its turn on the board.
type Slot = (f64, f64, f64, f64, f64);

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

#[test]
fn slots_and_filled_shapes_are_read() {
    let out = Ipc2581
        .read(include_bytes!("cases/k10-fab-cases.xml"))
        .unwrap();
    let board = out.board;
    let first = board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Copper)
        .unwrap();
    let mut slots: Vec<Slot> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Pad {
                layer,
                at,
                rotation_deg,
                hole:
                    Some(Hole::Slot {
                        width,
                        length,
                        rotation_deg: turn,
                    }),
                ..
            } if *layer == first => Some((
                at.x,
                *rotation_deg,
                *width,
                *length,
                (rotation_deg + turn).rem_euclid(180.0),
            )),
            _ => None,
        })
        .collect();
    slots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let expected: [Slot; 4] = [
        (126.0, 0.0, 0.6, 1.6, 90.0),
        (130.0, 30.0, 0.6, 1.6, 120.0),
        (134.0, 90.0, 0.6, 1.6, 0.0),
        (138.0, 45.0, 0.8, 1.8, 45.0),
    ];
    assert_eq!(slots.len(), expected.len(), "{slots:?}");
    for (got, want) in slots.iter().zip(expected) {
        assert!(close(got.0, want.0) && close(got.1, want.1), "{got:?}");
        assert!(close(got.2, want.2) && close(got.3, want.3), "{got:?}");
        assert!(
            close((got.4 - want.4 + 90.0).rem_euclid(180.0), 90.0),
            "{got:?}"
        );
    }
    // The unplated slot has no copper pad in the export.
    assert!(board.copper.iter().any(|item| matches!(item,
        CopperItem::Pad { at, shape: PadShape::Oval, plated: false, .. } if close(at.x, 138.0))));

    // Filled: the pentagon, the stroked triangle and the three letters of "Ab8" in front, one
    // triangle behind. Stroked: the triangle with a 0.2 line and the outline with a 0.15 line.
    let silk = |side| {
        let layer = board
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Silkscreen && l.side == Some(side))
            .unwrap();
        let areas = board
            .graphics
            .iter()
            .filter(|g| matches!(g, Graphic::Area { layer: l, .. } if *l == layer))
            .count();
        let mut widths: Vec<f64> = board
            .graphics
            .iter()
            .filter_map(|g| match g {
                Graphic::Path {
                    layer: l, width, ..
                } if *l == layer => Some(*width),
                _ => None,
            })
            .collect();
        widths.sort_by(f64::total_cmp);
        (areas, widths)
    };
    assert_eq!(silk(Side::Top), (5, vec![0.15, 0.2]));
    assert_eq!(silk(Side::Bottom), (1, vec![]));
    assert!(!out.notes.iter().any(|n| n.message.contains("zero width")));
}
