//! Items the reader does not read, or reads despite an odd number, on small boards of our own
//! written out here. Millimeters, Y down as in the file.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use board_model::{Graphic, InputFormat, ReadOutcome, Severity};
use kicad_pcb::KiCad;

/// A 30 by 20 board with these items.
fn read(items: &str) -> ReadOutcome {
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"dutchman-test\")
  (general (thickness 1.6))
  (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user))
  (gr_rect (start 0 0) (end 30 20) (stroke (width 0.05) (type default)) (fill no) (layer \"Edge.Cuts\"))
  {items})"
    );
    KiCad.read(text.as_bytes()).unwrap()
}

fn said(out: &ReadOutcome, words: &str) -> Option<Severity> {
    let found = out.notes.iter().find(|n| n.message.contains(words));
    found.map(|n| n.severity)
}

fn triangle(width: &str, fill: &str) -> String {
    format!(
        "(gr_poly (pts (xy 2 2) (xy 8 2) (xy 2 8)) (stroke (width {width}) (type solid)) \
         (fill {fill}) (layer \"F.SilkS\"))"
    )
}

#[test]
fn a_filled_shape_a_nanometer_below_no_width_is_its_area() {
    let out = read(&triangle("-0.000001", "solid"));
    assert_eq!(out.board.graphics.len(), 1);
    assert!(matches!(out.board.graphics[0], Graphic::Area { .. }));
    assert_eq!(said(&out, "unreadable numbers"), None);
}

#[test]
fn other_widths_below_zero_stay_unreadable() {
    for item in [triangle("-0.000001", "no"), triangle("-0.1", "solid")] {
        let out = read(&item);
        assert!(out.board.graphics.is_empty(), "{item}");
        assert!(said(&out, "unreadable numbers").is_some(), "{item}");
    }
}

#[test]
fn a_tuning_pattern_keeps_its_tracks() {
    let track = "(segment (start 2 10) (end 8 10) (width 0.25) (layer \"F.Cu\") (uuid \"a\"))";
    let pattern = |member: &str| {
        format!("{track} (generated (uuid \"g\") (type tuning_pattern) (members \"{member}\"))")
    };
    let out = read(&pattern("a"));
    assert_eq!(out.board.copper.len(), 1);
    assert_eq!(said(&out, "copper is kept"), Some(Severity::Info));
    // A member that is no track of the board: we do not say that its copper is kept.
    let out = read(&pattern("missing"));
    assert_eq!(said(&out, "copper is kept"), None);
    assert_eq!(said(&out, "tuning_pattern"), Some(Severity::Dropped));
    let out = read("(generated (uuid \"g\"))");
    assert_eq!(said(&out, "\"unnamed\""), Some(Severity::Dropped));
}

#[test]
fn footprint_items_that_are_not_read_are_named_in_plain_words() {
    let out = read(
        "(footprint \"test:Kinds\" (layer \"F.Cu\") (at 10 10)
    (units (unit (name \"A\") (pins \"1\" \"2\")))
    (group \"\" (uuid \"u\") (members \"v\"))
    (dimension (type center) (layer \"F.SilkS\") (pts (xy 10 10) (xy 10 9)))
    (image (at 0 0) (layer \"F.SilkS\"))
    (embedded_files (file (name \"a.pdf\") (type datasheet) (data |AA|))))
  (image (at 5 5) (layer \"F.SilkS\"))",
    );
    for (words, severity) in [
        ("unit names and pins", Severity::Info),
        ("editor group(s)", Severity::Info),
        (
            "dimension(s) of footprints are now of the board",
            Severity::Info,
        ),
        ("dimension(s) with unsupported styles", Severity::Dropped),
        ("placed in footprints", Severity::Dropped),
        ("not 3D models", Severity::Dropped),
        ("placed on the board", Severity::Dropped),
    ] {
        let words = if words == "groups" {
            "editor group(s)"
        } else {
            words
        };
        assert_eq!(said(&out, words), Some(severity), "{words}");
    }
    assert_eq!(said(&out, "of kind"), None);
}

#[test]
fn a_footprint_entry_that_only_names_the_boards_model_is_no_loss() {
    let entry = |name: &str| {
        format!(
            "(footprint \"test:Model\" (layer \"F.Cu\") (at 10 10)
    (embedded_files (file (name \"{name}\") (type model) (checksum \"0\"))))
  (embedded_files (file (name \"box.step\") (type model) (data |KLUv/SAGMQAAc29saWQK|)))"
        )
    };
    assert_eq!(said(&read(&entry("box.step")), "has no data"), None);
    assert!(said(&read(&entry("other.step")), "has no data").is_some());
}
