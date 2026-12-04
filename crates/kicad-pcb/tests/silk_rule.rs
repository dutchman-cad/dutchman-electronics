//! Original CC0 probe dimensions, as recorded in each board's README.txt.
use board_model::{Graphic, InputFormat};
use kicad_pcb::KiCad;
use std::path::Path;

#[test]
fn controlled_ink_widths_and_radii_survive_reading() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    for width in [
        0.1, 0.125, 0.15, 0.175, 0.2, 0.225, 0.25, 0.3, 0.35, 0.4, 0.5,
    ] {
        let name = format!("silk-rule-width-{width}");
        let board = KiCad
            .read(&std::fs::read(dir.join(format!("{name}.kicad_pcb"))).unwrap())
            .unwrap()
            .board;
        let line = board
            .graphics
            .iter()
            .find_map(|g| match g {
                Graphic::Line {
                    from, to, width, ..
                } => Some((from, to, width)),
                _ => None,
            })
            .unwrap();
        assert!((line.0.x - 110.0).abs() < 0.001);
        assert!((line.0.y + 110.0).abs() < 0.001);
        assert!((line.1.x - 115.0).abs() < 0.001);
        assert!((line.1.y + 110.0).abs() < 0.001);
        assert!((line.2 - width).abs() < 0.001);
        assert!(
            std::fs::read_to_string(dir.join(format!("{name}.README.txt")))
                .unwrap()
                .contains("CC0 1.0")
        );
    }
    for radius in [0.5, 1.0, 2.0, 5.0, 10.0] {
        let name = format!("silk-rule-radius-{radius}");
        let board = KiCad
            .read(&std::fs::read(dir.join(format!("{name}.kicad_pcb"))).unwrap())
            .unwrap()
            .board;
        let arc = board
            .graphics
            .iter()
            .find_map(|g| match g {
                Graphic::Arc {
                    center,
                    radius,
                    width,
                    ..
                } => Some((center, radius, width)),
                _ => None,
            })
            .unwrap();
        assert!((arc.0.x - 110.0).abs() < 0.001);
        assert!((arc.0.y + 110.0).abs() < 0.001);
        assert!((arc.1 - radius).abs() < 0.001);
        assert!((arc.2 - 0.2).abs() < 0.001);
    }
}

#[test]
fn step_text_display_keeps_board_properties_literal() {
    let bytes = include_bytes!("boards/silk-property-present.kicad_pcb");
    let editor = kicad_pcb::read_with(bytes, &kicad_pcb::Variables::default()).unwrap();
    let step = kicad_pcb::read_for_step(bytes, &kicad_pcb::Variables::default()).unwrap();
    assert_eq!(
        editor.board.texts.first().unwrap().content,
        "board property"
    );
    assert_eq!(step.board.texts.first().unwrap().content, "${BOARD_NOTE}");
    assert!(step.notes.iter().any(|n| n.message.contains("BOARD_NOTE")));
}

#[test]
fn silk_probes_without_mask_layers_have_the_measured_core_height() {
    // KiCad 10.0.8 exports our CC0 radius-10 board with a 1.53 mm core
    // and a flat ink face at 1.605 mm, not the 1.585 mm of a masked stack.
    let board = KiCad
        .read(include_bytes!("boards/silk-rule-radius-10.kicad_pcb"))
        .unwrap()
        .board;
    assert!((board.thickness.unwrap() - 1.6).abs() < 0.001);
    assert!((board.stack.unwrap().body_top - 1.53).abs() < 0.001);
}
