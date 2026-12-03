//! The compact CC0 QR fixture keeps both ink faces and a mask opening.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Graphic, InputFormat, Segment};
use kicad_pcb::KiCad;

#[test]
fn small_qr_board_keeps_its_outline_mask_and_both_silkscreens() {
    let outcome = KiCad
        .read(include_bytes!("boards/k10-qr-small.kicad_pcb"))
        .unwrap();
    let board = outcome.board;
    assert!((board.thickness.unwrap() - 1.6).abs() < 0.001);
    let mut bounds = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for segment in &board.outline.outer.segments {
        if let Segment::Line { from, to } = segment {
            for p in [from, to] {
                bounds.0 = bounds.0.min(p.x);
                bounds.1 = bounds.1.min(p.y);
                bounds.2 = bounds.2.max(p.x);
                bounds.3 = bounds.3.max(p.y);
            }
        }
    }
    for (actual, expected) in [bounds.0, bounds.1, bounds.2, bounds.3]
        .into_iter()
        .zip([0.0, -30.0, 36.0, 0.0])
    {
        assert!((actual - expected).abs() < 0.001);
    }
    assert!(board.outline.cutouts.is_empty());
    assert!(!board.mask_openings.is_empty());
    for name in ["F.SilkS", "B.SilkS"] {
        let layer = board.layers.iter().position(|l| l.name == name).unwrap();
        assert!(
            board.graphics.iter().any(|g| matches!(g,
            Graphic::Area { layer: at, .. } if *at == layer)),
            "{name}"
        );
    }
    // Captions are hidden; only the knockout symbol carries an empty text
    // whose knockout shape cuts the modules out of the silkscreen.
    assert_eq!(board.texts.len(), 1);
    assert!(board.texts[0].content.is_empty());
    assert!(board.texts[0].knockout_shape.is_some());
    assert!(board.copper.is_empty());
}
