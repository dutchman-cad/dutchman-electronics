#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{InputFormat, StrokeFont, TextFont};
use eagle_brd::Eagle;

#[test]
fn stroke_and_centerline_height_fit_the_saved_size() {
    let out = Eagle
        .read(include_bytes!(
            "written-boards/text-metrics/text-metrics.brd"
        ))
        .unwrap();
    assert_eq!(out.board.texts.len(), 4);
    for (t, (height, pen, x, y)) in out.board.texts.iter().zip([
        (1.8, 0.2, 9.8824, 19.866),
        (2.4, 0.6, 9.7912, 19.988),
        (1.8, 0.2, 10.134, 19.8824),
        (1.8, 0.2, 10.1176, 19.866),
    ]) {
        assert!((t.height - height).abs() < 0.001);
        assert!((t.at.x - x).abs() < 0.001);
        assert!((t.at.y - y).abs() < 0.001);
        assert_eq!(
            t.font,
            TextFont::Stroke {
                width: pen,
                font: StrokeFont::Default,
            }
        );
    }
    assert!(out.board.texts[3].mirrored);
    assert!(out.notes.iter().any(|n| n.message.contains("glyph widths")));
}

#[test]
fn a_stroke_without_drawable_centerlines_is_reported() {
    for ratio in ["0", "100", "101", "-1", "NaN", "inf"] {
        let xml = format!(
            r#"<eagle version="9"><drawing><board><plain><text x="0" y="0" size="2" ratio="{ratio}" font="vector" layer="21">A</text></plain></board></drawing></eagle>"#
        );
        let out = Eagle.read(xml.as_bytes()).unwrap();
        assert!(out.board.texts.is_empty());
        assert!(out.notes.iter().any(|n| n.message.contains("size, stroke")));
    }
}
