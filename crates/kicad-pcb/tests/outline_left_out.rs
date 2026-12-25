//! What of `Edge.Cuts` does not make the outline, on boards of our own written out here.
//! Millimeters, Y down as in the file.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{InputFormat, ReadOutcome};
use kicad_pcb::KiCad;

/// A 30 by 20 board from (0, 0), with these items on top.
fn read(items: &str) -> ReadOutcome {
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"dutchman-test\")
  (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))
  (gr_rect (start 0 0) (end 30 20) (stroke (width 0.05) (type default)) (fill no) (layer \"Edge.Cuts\"))
  {items})"
    );
    KiCad.read(text.as_bytes()).unwrap()
}

fn note<'a>(out: &'a ReadOutcome, words: &str) -> Option<&'a str> {
    let found = out.notes.iter().find(|n| n.message.contains(words));
    found.map(|n| n.message.as_str())
}

fn line(a: &str, b: &str) -> String {
    format!("(gr_line (start {a}) (end {b}) (layer \"Edge.Cuts\"))")
}

#[test]
fn shapes_beside_the_board_are_boards_with_their_own_cutouts() {
    // The smaller board comes first in the file, and the cutout before its board.
    let out = read(
        "(gr_rect (start 60 5) (end 62 7) (layer \"Edge.Cuts\"))
  (gr_rect (start 42 7) (end 44 9) (layer \"Edge.Cuts\"))
  (gr_rect (start 3 3) (end 5 5) (layer \"Edge.Cuts\"))
  (gr_rect (start 40 5) (end 52 13) (layer \"Edge.Cuts\"))",
    );
    let said = note(&out, "outline of their own").unwrap();
    assert!(said.starts_with("2 further board(s)"), "{said}");
    assert_eq!(note(&out, "omitted"), None);
    let cutouts: Vec<usize> = out.board.outlines().map(|o| o.cutouts.len()).collect();
    assert_eq!(cutouts, [1, 1, 0]);
    let left = |o: &board_model::Outline| match o.outer.segments[0] {
        board_model::Segment::Line { from, to } => from.x.min(to.x),
        ref other => panic!("{other:?}"),
    };
    assert_eq!(left(&out.board.more_outlines[1]), 60.0);
}

#[test]
fn only_so_many_boards_are_read() {
    let items: String = (0..70)
        .map(|i| {
            let x = 40 + 3 * i;
            format!(
                "(gr_rect (start {x} 5) (end {} 7) (layer \"Edge.Cuts\"))",
                x + 2
            )
        })
        .collect();
    let out = read(&items);
    assert_eq!(out.board.outlines().count(), 64);
    let said = note(&out, "outside the outline were omitted").unwrap();
    assert!(said.starts_with("7 closed"), "{said}");
}

#[test]
fn a_shape_across_the_edge_is_named_with_its_size_and_place() {
    // The first reaches over the board's edge, the second over the first.
    let out = read(
        "(gr_rect (start 28 5) (end 40 13) (layer \"Edge.Cuts\"))
  (gr_rect (start 29 6) (end 31 8) (layer \"Edge.Cuts\"))",
    );
    let said = note(&out, "outside the outline were omitted").unwrap();
    assert!(said.starts_with("2 closed"), "{said}");
    assert!(said.contains("missing"), "{said}");
    assert!(said.contains("12.000 by 8.000 mm"), "{said}");
    assert!(said.contains("X 28.000, Y 5.000"), "{said}");
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    assert!(out.board.outline.cutouts.is_empty());
}

#[test]
fn a_line_of_no_length_is_neither_a_cutout_nor_a_missing_part() {
    // One far outside the board and one inside it.
    let items = format!("{} {}", line("55 3", "55 3"), line("10 10", "10 10"));
    let out = read(&items);
    let said = note(&out, "of no length").unwrap();
    assert!(said.starts_with("2 "), "{said}");
    assert_eq!(note(&out, "outside the outline"), None);
    assert!(out.board.outline.cutouts.is_empty());
    assert_eq!(out.board.outline.outer.segments.len(), 4);
}

#[test]
fn a_file_with_only_lines_of_no_length_has_no_outline() {
    let text = format!(
        "(kicad_pcb (version 20260206) (layers (0 \"F.Cu\" signal) (25 \"Edge.Cuts\" user)) {})",
        line("1 1", "1 1")
    );
    let out = KiCad.read(text.as_bytes()).unwrap();
    assert!(out.board.outline.outer.segments.is_empty());
    assert!(note(&out, "no closed outline").is_some());
}
