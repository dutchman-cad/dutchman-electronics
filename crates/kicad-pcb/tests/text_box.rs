//! Numbers from our original CC0 k10-text-box.README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Graphic, HorizontalAnchor, InputFormat};
use kicad_pcb::KiCad;

#[test]
fn boxes_keep_geometry_and_text_frames() {
    let out = KiCad
        .read(include_bytes!("boards/k10-text-box.kicad_pcb"))
        .unwrap();
    assert_eq!(out.board.texts.len(), 9);
    assert!(
        !out.notes.iter().any(|n| n.message.contains("text box")),
        "{:?}",
        out.notes
    );
    for t in &out.board.texts {
        assert!((t.wrap_width.unwrap() - 14.0).abs() < 0.001);
        assert!(matches!(
            out.board.layers[t.layer].name.as_str(),
            "F.SilkS" | "F.Cu"
        ));
    }
    let left = out
        .board
        .texts
        .iter()
        .find(|t| (t.at.x - 104.85).abs() < 0.001)
        .unwrap();
    assert_eq!(left.anchor.horizontal, HorizontalAnchor::Left);
    assert!((left.at.y + 113.0).abs() < 0.001);
    let right = out
        .board
        .texts
        .iter()
        .find(|t| (t.at.x - 138.15).abs() < 0.001)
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
        .find(|t| (t.at.x - 142.85).abs() < 0.001)
        .unwrap();
    assert!((spaced.line_pitch.unwrap() - 2.415).abs() < 0.001);
    let borders: Vec<_> = out
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { contour, holes, .. } if !holes.is_empty() => Some((contour, holes)),
            _ => None,
        })
        .collect();
    assert_eq!(borders.len(), 7);
    assert!(borders.iter().all(|(contour, _)| {
        contour.segments.iter().filter(|s| {
            matches!(s, board_model::Segment::Arc { radius, .. } if (*radius - 0.15).abs() < 0.001)
        }).count() == 4
    }));
    // The measured inner border is a rectangle inset by the full half-pen.
    assert!(borders
        .iter()
        .any(|(_, holes)| holes[0].segments.iter().any(|s| {
            matches!(s, board_model::Segment::Line { from, .. }
            if (from.x - 104.15).abs() < 0.001 && (from.y + 104.15).abs() < 0.001)
        })));
    assert_eq!(
        out.board
            .graphics
            .iter()
            .filter(|g| matches!(g, Graphic::Area { .. }))
            .count(),
        7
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
fn native_background_uses_the_full_frame_on_silk_and_copper() {
    let out = KiCad
        .read(include_bytes!("boards/k10-text-box.kicad_pcb"))
        .unwrap();
    let filled: Vec<_> = out.board.texts.iter().filter(|t| t.knockout).collect();
    assert_eq!(filled.len(), 2);
    for (layer, x, y, height) in [
        ("F.SilkS", 142.0, -104.0, 18.0),
        ("F.Cu", 104.0, -150.0, 8.0),
    ] {
        let t = filled
            .iter()
            .find(|t| out.board.layers[t.layer].name == layer)
            .unwrap();
        let frame = t.knockout_frame.as_ref().unwrap();
        assert_eq!(frame.segments.len(), 4);
        assert!(frame
            .segments
            .iter()
            .any(|s| matches!(s, board_model::Segment::Line { from, to }
            if (from.x-x).abs() < 0.001 && (from.y-y).abs() < 0.001
            && (to.x-x-16.0).abs() < 0.001 && (to.y-y).abs() < 0.001)));
        assert!(frame
            .segments
            .iter()
            .any(|s| matches!(s, board_model::Segment::Line { from, .. }
            if (from.y-y+height).abs() < 0.001)));
    }
}

#[test]
fn unsupported_fill_token_is_reported() {
    let source = include_str!("boards/k10-text-box.kicad_pcb").replacen(
        "(border no)",
        "(border no) (fill solid)",
        1,
    );
    let out = KiCad.read(source.as_bytes()).unwrap();
    assert!(out.notes.iter().any(|n| n.message.contains("fill token")));
}

#[test]
fn border_width_offsets_only_start_end_side_justification() {
    // Derivation and exported ink bounds are recorded in the board README.
    let source = include_str!("boards/k10-text-box.kicad_pcb");
    for width in [0.0, 0.3, 0.6] {
        for border in ["yes", "no"] {
            let source = source
                .replace("(width 0.3)", &format!("(width {width})"))
                .replace("(border yes)", &format!("(border {border})"));
            let out = KiCad.read(source.as_bytes()).unwrap();
            let at = |x: f64, y: f64| {
                out.board
                    .texts
                    .iter()
                    .any(|t| (t.at.x - x).abs() < 0.001 && (t.at.y - y).abs() < 0.001)
            };
            assert!(at(105.0 - width / 2.0, -113.0));
            assert!(at(138.0 + width / 2.0, -138.0));
            assert!(at(143.0 - width / 2.0, -138.0));
            assert!(at(131.0, -113.0));
            assert!(at(112.0, -138.0));
            assert!(at(169.0, -138.0));
            // (161,-114) + 1*(cos30,sin30) + 9*(sin30,-cos30).
            assert!(at(166.366025, -121.294229));
            assert!(out
                .board
                .texts
                .iter()
                .all(|t| { (t.wrap_width.unwrap() - 14.0).abs() < 0.001 }));
        }
    }
}
