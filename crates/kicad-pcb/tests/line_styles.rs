//! Line patterns of drawings. The numbers are those of `boards/line-styles.README.txt`.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{Graphic, InputFormat, LineStyle, ReadOutcome};
use kicad_pcb::KiCad;

const BOARD: &str = include_str!("boards/line-styles.kicad_pcb");
const SOLID: &str = "dashed or dotted stroke were drawn solid";

fn read(text: &str) -> ReadOutcome {
    KiCad.read(text.as_bytes()).unwrap()
}

fn count(out: &ReadOutcome, style: LineStyle) -> usize {
    let styles = &out.board.appearance.line_styles;
    styles.values().filter(|s| **s == style).count()
}

#[test]
fn each_pattern_is_kept_with_its_line() {
    let out = read(BOARD);
    // One line, and the four edges of each of the two rectangles.
    assert_eq!(count(&out, LineStyle::Dashed), 9);
    // One line and one circle.
    assert_eq!(count(&out, LineStyle::Dotted), 2);
    // One line and one arc.
    assert_eq!(count(&out, LineStyle::DashDot), 2);
    // One line on the board and one in the footprint.
    assert_eq!(count(&out, LineStyle::DashDotDot), 2);
    for i in out.board.appearance.line_styles.keys() {
        assert!(!matches!(out.board.graphics[*i], Graphic::Area { .. }));
    }
    let at_2 = out.board.graphics.iter().position(|g| {
        matches!(g, Graphic::Line { from, to, .. }
            if (from.y + 2.0).abs() < 0.001 && (to.x - 14.0).abs() < 0.001)
    });
    let style = out.board.appearance.line_styles.get(&at_2.unwrap());
    assert_eq!(style, Some(&LineStyle::Dashed));
    assert!(!out.notes.iter().any(|n| n.message.contains(SOLID)));
}

#[test]
fn a_picture_read_draws_solid_and_says_so() {
    let out = kicad_pcb::read_for_step(BOARD.as_bytes(), &Default::default()).unwrap();
    assert!(out.board.appearance.line_styles.is_empty());
    assert!(out.notes.iter().any(|n| n.message.contains(SOLID)));
}

#[test]
fn copper_curves_and_unknown_words_are_solid_with_a_note() {
    let dashed = "(stroke (width 0.2) (type dash))";
    for item in [
        format!("(gr_line (start 2 12) (end 14 12) {dashed} (layer \"F.Cu\"))"),
        format!(
            "(gr_curve (pts (xy 2 12) (xy 4 14) (xy 8 14) (xy 10 12)) {dashed} (layer \"F.SilkS\"))"
        ),
        "(gr_line (start 2 12) (end 14 12) (stroke (width 0.2) (type wavy)) (layer \"F.SilkS\"))"
            .to_string(),
    ] {
        let text = BOARD.replacen("(footprint", &format!("{item}\n  (footprint"), 1);
        let out = read(&text);
        assert!(
            out.notes.iter().any(|n| n.message.contains(SOLID)),
            "{item}"
        );
        assert_eq!(out.board.appearance.line_styles.len(), 15, "{item}");
    }
}

#[test]
fn a_dashed_item_with_broken_numbers_is_left_out_without_a_pattern() {
    let text = BOARD.replacen("(start 2 2)", "(start 2 nan)", 1);
    assert_ne!(text, BOARD);
    let out = read(&text);
    assert_eq!(count(&out, LineStyle::Dashed), 8);
}
