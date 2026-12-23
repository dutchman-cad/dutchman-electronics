//! A text box or table cell turned by a quarter keeps `(start)` and `(end)` as its box and turns
//! the text in it. KiCad 10.0.9, exporting our own boards to Gerber, draws it so.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{InputFormat, Text};

/// A board of our own (CC0-1.0) around `items`.
fn texts(items: &str) -> Vec<Text> {
    let source = format!(
        r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 80 80) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        {items})"#
    );
    kicad_pcb::KiCad
        .read(source.as_bytes())
        .unwrap()
        .board
        .texts
}

#[test]
fn a_turned_box_turns_its_text_and_margins() {
    // A box 10 mm wide and 20 mm high, margins left 0.5, top 1, right 2, bottom 3, the text at
    // the left top. Turned by 90 degrees its left is at the bottom and its top at the left.
    let read = texts(
        r#"(gr_text_box "H" (start 40 10) (end 50 30) (margins 0.5 1 2 3) (angle 90)
            (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15)) (justify left top))
            (border no) (stroke (width 0) (type solid)))"#,
    );
    let text = &read[0];
    assert!((text.rotation_deg - 90.0).abs() < 1e-6);
    assert!((text.at.x - 41.0).abs() < 1e-6 && (text.at.y + 29.5).abs() < 1e-6);
    assert_eq!(text.wrap_width, Some(20.0 - 0.5 - 2.0));
}

/// The angle of a box in a footprint adds to the footprint's own, unlike that of a plain text.
/// KiCad 10.0.9 draws the letters of this board from x 55.2 to 49.4 and y 48.5 to 49.5.
#[test]
fn a_box_in_a_turned_footprint_turns_on_from_it() {
    let read = |angle: &str| {
        texts(&format!(
            r#"(footprint "x:y" (layer "F.Cu") (at 50 50 90)
                (fp_text_box "HHHHHH" (start 0 0) (end 20 6) (margins 0.5 0.5 0.5 0.5) {angle}
                    (layer "F.SilkS") (effects (font (size 1 1) (thickness 0.15))
                    (justify left top)) (border no) (stroke (width 0) (type solid))))"#
        ))
    };
    for (angle, turn, x, y, wrap) in [
        ("", 90.0, 50.5, -49.5, 19.0),
        ("(angle 90)", 180.0, 55.5, -49.5, 5.0),
    ] {
        let found = read(angle);
        let text = &found[0];
        let off = (text.rotation_deg - turn).rem_euclid(360.0);
        assert!(
            off.min(360.0 - off) < 1e-6,
            "{angle}: {}",
            text.rotation_deg
        );
        assert!((text.at.x - x).abs() < 1e-6 && (text.at.y - y).abs() < 1e-6);
        assert!(text.wrap_width.is_some_and(|w| (w - wrap).abs() < 1e-6));
    }
}

#[test]
fn a_table_cell_wraps_and_turns() {
    let read = texts(
        r#"(table (column_count 1) (layer "F.SilkS")
            (border (external no) (header no) (stroke (width 0.1) (type solid)))
            (separators (rows no) (cols no) (stroke (width 0.1) (type solid)))
            (column_widths 30) (row_heights 8)
            (cells (table_cell "AAAA BBBB CCCC" (start 40 50) (end 70 58)
                (margins 0.5 0.5 0.5 0.5) (span 1 1) (angle 90)
                (effects (font (size 1 1) (thickness 0.15))))))"#,
    );
    let text = &read[0];
    assert!((text.rotation_deg - 90.0).abs() < 1e-6);
    assert!((text.at.x - 55.0).abs() < 1e-6 && (text.at.y + 54.0).abs() < 1e-6);
    assert_eq!(text.wrap_width, Some(7.0));
}

#[test]
fn no_line_is_drawn_round_a_covered_cell() {
    let cell = |text: &str, x: u32, to: u32, span: &str| {
        format!(
            r#"(table_cell "{text}" (start {x} 20) (end {to} 30) (margins 0.5 0.5 0.5 0.5)
                (span {span}) (effects (font (size 1 1) (thickness 0.15))))"#
        )
    };
    let table = format!(
        r#"(table (column_count 2) (layer "F.SilkS")
            (border (external yes) (header no) (stroke (width 0.1) (type solid)))
            (separators (rows yes) (cols yes) (stroke (width 0.1) (type solid)))
            (column_widths 20 20) (row_heights 10)
            (cells {} {}))"#,
        cell("A", 20, 60, "2 1"),
        cell("B", 40, 60, "0 0")
    );
    let source = format!(
        r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 80 80) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        {table})"#
    );
    let board = kicad_pcb::KiCad.read(source.as_bytes()).unwrap().board;
    assert_eq!(board.graphics.len(), 4);
}
