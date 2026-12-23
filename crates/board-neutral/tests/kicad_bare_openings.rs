//! Our CC0 `k10-bare-openings` from a KiCad board through the neutral document to a KiCad board:
//! the openings of pads without copper, the position of a pad with its copper set off, the name of
//! a copper layer, and the outline's line width stay. Its README.txt has the numbers.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, Contour, CopperItem, Graphic, InputFormat, Segment};
use dutchman_board_core::Budget;

const SOURCE: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-bare-openings.kicad_pcb");

/// The box of a contour in whole thousandths of a millimeter.
fn bounds(c: &Contour) -> [i64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |x: f64, y: f64| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                add(from.x, from.y);
                add(to.x, to.y);
            }
            Segment::Arc { center, radius, .. } => {
                add(center.x - radius, center.y - radius);
                add(center.x + radius, center.y + radius);
            }
        }
    }
    b.map(|v| (v * 1000.0).round() as i64)
}

/// The layer and box of each filled area, in order of layer and place.
fn paste(board: &Board) -> Vec<(String, [i64; 4])> {
    let mut found: Vec<_> = board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { layer, contour, .. } => {
                Some((board.layers[*layer].name.clone(), bounds(contour)))
            }
            _ => None,
        })
        .collect();
    found.sort();
    found
}

fn mask(board: &Board) -> Vec<[i64; 4]> {
    let mut found: Vec<_> = board
        .mask_openings
        .iter()
        .map(|m| bounds(&m.contour))
        .collect();
    found.sort_unstable();
    found
}

#[test]
fn openings_position_name_and_width_survive_the_neutral_document() {
    let source = kicad_pcb::KiCad.read(SOURCE).unwrap();
    let doc = board_neutral::convert_read(&source).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    // The copper layer's own name is written, so no note says that it is lost.
    let lost: Vec<_> = written
        .notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .filter(|p| p.contains("/layers/") && p.ends_with("/attributes"))
        .collect();
    assert!(lost.is_empty(), "{lost:?}");
    let text = String::from_utf8(written.bytes).unwrap();
    assert!(text.contains(r#"(0 "F.Cu" signal "Top side")"#), "{text}");
    assert!(
        text.contains(r#"(stroke (width 0.4) (type default)) (layer "Edge.Cuts"))"#),
        "{text}"
    );
    assert!(text.contains("(drill (offset "), "{text}");
    let again = kicad_pcb::KiCad.read(text.as_bytes()).unwrap().board;

    assert_eq!(paste(&source.board).len(), 5);
    assert_eq!(paste(&again), paste(&source.board));
    assert_eq!(mask(&again), mask(&source.board));
    assert_eq!(again.shown_names, source.board.shown_names);
    assert_eq!(again.outline_width, Some(0.4));
    let (at, shape) = again
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::PolygonPad { at, shapes, .. } => Some((*at, bounds(&shapes[0]))),
            _ => None,
        })
        .unwrap();
    assert!((at.x - 20.0).abs() < 0.001 && (at.y + 30.0).abs() < 0.001);
    assert_eq!(shape, [19_175, -30_300, 20_425, -29_700]);
}

#[test]
fn outline_widths_far_paste_and_paste_texts_survive_the_neutral_document() {
    let text = br#"(kicad_pcb (version 20241229)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user) (15 "B.Paste" user)
            (25 "Edge.Cuts" user))
        (footprint "probe:far" (layer "F.Cu") (at 5 5)
            (property "Reference" "P1" (at 0 -3) (layer "F.SilkS") (hide yes))
            (pad "1" smd rect (at 0 0) (size 2 1) (layers "F.Cu" "B.Paste")))
        (gr_text "A" (at 1 1) (layer "F.Paste") (effects (font (size 1 1) (thickness 0.15))))
        (gr_line (start 0 0) (end 10 0) (stroke (width 0.2) (type default)) (layer "Edge.Cuts"))
        (gr_line (start 10 0) (end 10 10) (stroke (width 0.05) (type default)) (layer "Edge.Cuts"))
        (gr_line (start 10 10) (end 0 10) (stroke (width 0.1) (type default)) (layer "Edge.Cuts"))
        (gr_line (start 0 10) (end 0 0) (stroke (width 0.05) (type default)) (layer "Edge.Cuts")))"#;
    let source = kicad_pcb::KiCad.read(text).unwrap();
    let doc = board_neutral::convert_read(&source).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let again = kicad_pcb::KiCad.read(&written.bytes).unwrap().board;
    // The width of each segment, by its middle: the writer may turn or reorder the outline.
    let widths = |board: &Board| {
        let mut all: Vec<_> = board
            .outline
            .outer
            .segments
            .iter()
            .zip(&board.outline_segment_widths[0])
            .map(|(s, width)| match *s {
                Segment::Line { from, to } => (
                    ((from.x + to.x) * 500.0).round() as i64,
                    ((from.y + to.y) * 500.0).round() as i64,
                    (width * 1000.0).round() as i64,
                ),
                Segment::Arc { .. } => panic!("the outline is a rectangle"),
            })
            .collect();
        all.sort_unstable();
        all
    };
    assert_eq!(widths(&source.board).len(), 4);
    assert_eq!(widths(&again), widths(&source.board));
    assert_eq!(paste(&source.board).len(), 1);
    assert_eq!(paste(&again), paste(&source.board));
    assert!(again.texts.iter().any(|t| t.content == "A"));
}
