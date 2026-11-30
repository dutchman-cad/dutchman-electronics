//! Exact dimensions from the original CC0 rim-glyph probe READMEs.
use board_model::{InputFormat, LayerKind, Side, StrokeFont, TextFont};
use kicad_pcb::KiCad;

#[test]
fn glyph_probe_pairs_change_only_pen_width() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    for glyph in ["R", "g", "1"] {
        let mut inputs = Vec::new();
        for (suffix, pen) in [(10, 0.1), (20, 0.2)] {
            let path = dir.join(format!("rim-glyph-{glyph}-{suffix}.kicad_pcb"));
            let bytes = std::fs::read(path).unwrap();
            let board = KiCad.read(&bytes).unwrap().board;
            assert_eq!(board.texts.len(), 1);
            let text = &board.texts[0];
            assert_eq!(text.content, glyph);
            for (actual, expected) in [
                (text.at.x, 125.0),
                (text.at.y, -115.0),
                (text.height, 3.0),
                (board.thickness.unwrap(), 1.6),
            ] {
                assert!((actual - expected).abs() < 0.001);
            }
            assert_eq!(text.rotation_deg, 0.0);
            assert!(!text.mirrored && !text.knockout);
            assert_eq!(
                text.font,
                TextFont::Stroke {
                    width: pen,
                    font: StrokeFont::KiCad
                }
            );
            assert_eq!(board.layers[text.layer].kind, LayerKind::Silkscreen);
            assert_eq!(board.layers[text.layer].side, Some(Side::Top));
            inputs.push(
                String::from_utf8(bytes)
                    .unwrap()
                    .replace(&format!("(thickness {pen})"), "(thickness WIDTH)"),
            );
        }
        assert_eq!(inputs[0], inputs[1]);
    }
}
