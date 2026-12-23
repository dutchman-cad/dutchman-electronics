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
fn a_second_board_is_named_with_its_size_and_place() {
    let out = read(
        "(gr_rect (start 40 5) (end 52 13) (layer \"Edge.Cuts\"))
  (gr_rect (start 60 5) (end 62 7) (layer \"Edge.Cuts\"))",
    );
    let said = note(&out, "outside the outline were omitted").unwrap();
    assert!(said.starts_with("2 closed"), "{said}");
    assert!(said.contains("missing"), "{said}");
    assert!(said.contains("12.000 by 8.000 mm"), "{said}");
    assert!(said.contains("X 40.000, Y 5.000"), "{said}");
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
