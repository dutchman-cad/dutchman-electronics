//! Known inputs of our controlled outline-font sweep (see its CC0 README).
use board_model::{HorizontalAnchor, InputFormat, TextFont};

#[test]
fn probe_reports_the_unembedded_italic_face() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = include_bytes!("boards/embedded-font-probe.kicad_pcb");
    let outcome = kicad_pcb::KiCad.read(bytes)?;
    assert_eq!(outcome.board.outline.outer.segments.len(), 4);
    for (x, y) in [
        (100.0, -100.0),
        (220.0, -100.0),
        (220.0, -420.0),
        (100.0, -420.0),
    ] {
        assert!(outcome.board.outline.outer.segments.iter().any(|s| {
            matches!(s, board_model::Segment::Line { from, .. } if from.x == x && from.y == y)
        }));
    }
    let texts = &outcome.board.texts;
    assert_eq!(texts.len(), 105);
    // The source fonts are precisely those already embedded in our original fixture.
    let original = kicad_pcb::KiCad.read(include_bytes!("boards/embedded-font.kicad_pcb"))?;
    assert_eq!(outcome.fonts.len(), 2);
    for font in original.fonts {
        assert!(outcome.fonts.contains(&font));
    }
    for (style, bold, italic) in [(0, false, false), (1, true, false), (2, false, true)] {
        for (row, height) in [0.5, 0.75, 1.0, 1.333333, 2.0, 5.0, 10.0]
            .into_iter()
            .enumerate()
        {
            for (column, glyph) in ["l", "H", "o", "x", "."].into_iter().enumerate() {
                let x = 110.0 + column as f64 * 20.0;
                let y = -(110.0 + (style * 7 + row) as f64 * 14.0);
                let text = texts
                    .iter()
                    .find(|t| t.at.x == x && t.at.y == y)
                    .ok_or("missing controlled glyph")?;
                assert_eq!(text.content, glyph);
                assert!((text.height - height).abs() < 0.000001);
                assert_eq!(text.anchor.horizontal, HorizontalAnchor::Left);
                assert_eq!(text.rotation_deg, 0.0);
                assert!(!text.mirrored);
                // The board embeds regular and bold only. The existing reader
                // reports the missing italic style and substitutes the first embedded face.
                let expected_bold = bold || italic;
                assert!(
                    matches!(&text.font, TextFont::TrueType { name, bold: b, italic: i }
                    if name == "DejaVu Sans Mono" && *b == expected_bold && !*i),
                    "{text:?}"
                );
            }
        }
    }
    assert!(outcome
        .notes
        .iter()
        .any(|n| n.message.contains("a style the board does not embed")));
    Ok(())
}
