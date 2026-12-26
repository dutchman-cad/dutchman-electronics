#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{HorizontalAnchor as H, InputFormat, VerticalAnchor as V};
use eagle_brd::Eagle;

#[test]
fn right_angle_text_uses_total_turn_and_keeps_the_reference_point() {
    let out = Eagle
        .read(include_bytes!(
            "written-boards/text-readability/text-readability.brd"
        ))
        .unwrap();
    assert_eq!(out.board.texts.len(), 9);
    for (t, (turn, h, v, dx, dy)) in out.board.texts.iter().zip([
        (0.0, H::Left, V::Bottom, -0.05664, -0.0796),
        (90.0, H::Left, V::Bottom, 0.0796, -0.05664),
        (0.0, H::Right, V::Top, -0.14336, -0.0032),
        (90.0, H::Right, V::Top, 0.0032, -0.14336),
        (180.0, H::Left, V::Bottom, 0.05664, 0.0796),
        (0.0, H::Right, V::Top, 0.14336, -0.0032),
        (135.0, H::Left, V::Bottom, 0.09634, 0.01624),
        (0.0, H::Right, V::Top, -0.14336, -0.0032),
        (0.0, H::Right, V::Top, -0.14336, -0.0032),
    ]) {
        assert!((t.at.x - 10.0 - dx).abs() < 0.001);
        assert!((t.at.y - 20.0 - dy).abs() < 0.001);
        assert!((t.rotation_deg - turn).abs() < 0.001);
        assert_eq!(t.anchor.horizontal, h);
        assert_eq!(t.anchor.vertical, v);
    }
    assert!(out.board.texts[5].mirrored);
    assert_eq!(out.board.texts[7].component, Some(0));
    assert_eq!(out.board.texts[8].component, Some(1));
}

#[test]
fn all_alignments_reverse_together_and_spin_preserves_them() {
    for (name, h, v, rh, rv) in [
        ("bottom-left", H::Left, V::Bottom, H::Right, V::Top),
        ("bottom-center", H::Center, V::Bottom, H::Center, V::Top),
        ("bottom-right", H::Right, V::Bottom, H::Left, V::Top),
        ("center-left", H::Left, V::Center, H::Right, V::Center),
        ("center", H::Center, V::Center, H::Center, V::Center),
        ("center-right", H::Right, V::Center, H::Left, V::Center),
        ("top-left", H::Left, V::Top, H::Right, V::Bottom),
        ("top-center", H::Center, V::Top, H::Center, V::Bottom),
        ("top-right", H::Right, V::Top, H::Left, V::Bottom),
    ] {
        for spin in [false, true] {
            let rot = if spin { "SR180" } else { "R180" };
            let xml = format!(
                r#"<eagle version="9"><drawing><board><plain><text x="10" y="20" size="1" layer="21" rot="{rot}" align="{name}">A</text></plain></board></drawing></eagle>"#
            );
            let out = Eagle.read(xml.as_bytes()).unwrap();
            let t = &out.board.texts[0];
            assert_eq!(t.rotation_deg, if spin { 180.0 } else { 0.0 });
            assert_eq!(t.anchor.horizontal, if spin { h } else { rh });
            assert_eq!(t.anchor.vertical, if spin { v } else { rv });
        }
    }
}
