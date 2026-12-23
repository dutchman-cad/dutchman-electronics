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
