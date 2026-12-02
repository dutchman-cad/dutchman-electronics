//! Numbers from our original CC0 k10-text-box.README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Graphic, HorizontalAnchor, InputFormat};
use kicad_pcb::KiCad;

#[test]
fn boxes_keep_geometry_and_text_frames() {
    let out = KiCad
        .read(include_bytes!("boards/k10-text-box.kicad_pcb"))
        .unwrap();
    assert_eq!(out.board.texts.len(), 8);
    assert!(
        !out.notes.iter().any(|n| n.message.contains("text box")),
        "{:?}",
        out.notes
    );
    for t in &out.board.texts {
        assert!((t.wrap_width.unwrap() - 14.0).abs() < 0.001);
        assert_eq!(out.board.layers[t.layer].name, "F.SilkS");
    }
    let left = out
        .board
        .texts
        .iter()
        .find(|t| (t.at.x - 105.0).abs() < 0.001)
        .unwrap();
    assert_eq!(left.anchor.horizontal, HorizontalAnchor::Left);
    assert!((left.at.y + 113.0).abs() < 0.001);
    let right = out
        .board
        .texts
        .iter()
        .find(|t| (t.at.x - 138.0).abs() < 0.001)
        .unwrap();
    assert_eq!(right.anchor.horizontal, HorizontalAnchor::Right);
    let rotated = out
        .board
        .texts
        .iter()
        .find(|t| t.rotation_deg.abs() > 1.0)
        .unwrap();
    assert!((rotated.rotation_deg - 30.0).abs() < 0.001);
    let footprint = out
        .board
        .texts
        .iter()
        .find(|t| (t.at.x - 169.0).abs() < 0.001)
        .unwrap();
    assert!((footprint.at.y + 138.0).abs() < 0.001);
    let spaced = out
        .board
        .texts
        .iter()
        .find(|t| (t.at.x - 143.0).abs() < 0.001)
        .unwrap();
    assert!((spaced.line_pitch.unwrap() - 2.415).abs() < 0.001);
    let borders: Vec<_> = out
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line {
                width, from, to, ..
            } if (*width - 0.3).abs() < 0.001 => Some((from, to)),
            _ => None,
        })
        .collect();
    assert_eq!(borders.len(), 28);
    assert!(borders.iter().any(|(a, b)| (a.x - 104.0).abs() < 0.001
        && (a.y + 104.0).abs() < 0.001
        && (b.x - 120.0).abs() < 0.001));
    assert_eq!(
        out.board
            .graphics
            .iter()
            .filter(|g| matches!(g, Graphic::Area { .. }))
            .count(),
        1
    );
}

#[test]
fn malformed_boxes_are_reported() {
    let source = include_str!("boards/k10-text-box.kicad_pcb");
    for replacement in [
        "(margins -1 1 1 1)",
        "(margins 20 1 20 1)",
        "(margins invalid)",
    ] {
        let out = KiCad
            .read(source.replace("(margins 1 1 1 1)", replacement).as_bytes())
            .unwrap();
        assert!(out.board.texts.is_empty());
        assert!(out
            .notes
            .iter()
            .any(|n| n.message.contains("text box(es) with invalid")));
    }
}

#[test]
fn explicit_fill_uses_the_existing_area_path() {
    let source = include_str!("boards/k10-text-box.kicad_pcb");
    let source = source.replacen("(border no)", "(border no) (fill solid)", 1);
    let out = KiCad.read(source.as_bytes()).unwrap();
    assert_eq!(
        out.board
            .graphics
            .iter()
            .filter(|g| matches!(g, Graphic::Area { .. }))
            .count(),
        2
    );
}
