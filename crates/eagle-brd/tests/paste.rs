#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{Graphic, InputFormat, LayerKind, Segment, Side};
use eagle_brd::Eagle;

const BOARD: &str = include_str!("boards/fusion/f03-smd/f03-smd.brd");

fn paste(out: &board_model::ReadOutcome) -> Vec<(&board_model::Contour, Side)> {
    out.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { layer, contour, .. }
                if out.board.layers[*layer].kind == LayerKind::Paste =>
            {
                Some((contour, out.board.layers[*layer].side.unwrap()))
            }
            _ => None,
        })
        .collect()
}

/// The board's two saved SMD pads, read from its XML: local (-0.02095625, 0) and (0.02095625, 0),
/// each 0.02031875 x 0.02413125 on top; R1 places pad 1 at (19.97904375, 20). Paste openings
/// are pad-sized, with no CAM expansion.
#[test]
fn fusion_pad_paste_count_size_and_place() {
    let out = Eagle.read(BOARD.as_bytes()).unwrap();
    let openings = paste(&out);
    assert_eq!(openings.len(), 2);
    assert_eq!(openings[0].1, Side::Top);
    let points: Vec<_> = openings[0]
        .0
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some(*from),
            _ => None,
        })
        .collect();
    assert_eq!(points.len(), 4);
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    assert!((max_x - min_x - 0.02031875).abs() < 0.001);
    assert!((max_y - min_y - 0.02413125).abs() < 0.001);
    assert!(((max_x + min_x) / 2.0 - 19.97904375).abs() < 0.001);
    assert!(((max_y + min_y) / 2.0 - 20.0).abs() < 0.001);

    let disabled = BOARD.replacen("<smd name=\"1\"", "<smd cream=\"no\" name=\"1\"", 1);
    let out = Eagle.read(disabled.as_bytes()).unwrap();
    assert_eq!(paste(&out).len(), 1);
    assert!(matches!(paste(&out)[0].0.segments[0], Segment::Line { from, .. } if from.x > 20.0));
}

#[test]
fn cream_artwork_keeps_its_face_and_stays_out_of_mask() {
    let board = BOARD.replace(
        "<plain>",
        r#"<plain><rectangle x1="1" y1="2" x2="3" y2="4" layer="31"/><polygon width="0" layer="32"><vertex x="5" y="6"/><vertex x="7" y="6"/><vertex x="7" y="8"/></polygon>"#,
    );
    let out = Eagle.read(board.as_bytes()).unwrap();
    let openings = paste(&out);
    assert_eq!(openings.len(), 4);
    assert_eq!(
        openings.iter().filter(|(_, s)| *s == Side::Bottom).count(),
        1
    );
    assert_eq!(out.board.mask_openings.len(), 0);
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("rectangle on layer 31")
            || n.message.contains("polygon on layer 32")));
}

#[test]
fn mirrored_rounded_pads_keep_bottom_paste() {
    let board = BOARD
        .replace("<smd ", "<smd roundness=\"50\" ")
        .replace("<element name=\"R1\"", "<element rot=\"MR90\" name=\"R1\"");
    let out = Eagle.read(board.as_bytes()).unwrap();
    let openings = paste(&out);
    assert_eq!(openings.len(), 2);
    for (contour, side) in openings {
        assert_eq!(side, Side::Bottom);
        assert_eq!(contour.segments.len(), 8);
        assert_eq!(
            contour
                .segments
                .iter()
                .filter(|s| matches!(s, Segment::Arc { .. }))
                .count(),
            4
        );
    }
}
