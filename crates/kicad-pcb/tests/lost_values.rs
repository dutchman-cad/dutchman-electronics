//! What a KiCad board says and we cannot read is named in a note.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{InputFormat, ReadOutcome};

/// A board of our own (CC0-1.0) around `items`.
fn read(items: &str) -> ReadOutcome {
    let source = format!(
        r#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
            (5 "F.SilkS" user) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 40) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        {items})"#
    );
    kicad_pcb::KiCad.read(source.as_bytes()).unwrap()
}

/// Whether a note has these words.
fn noted(read: &ReadOutcome, words: &str) -> bool {
    read.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn a_drilled_pad_without_a_usable_drill_says_that_its_hole_is_lost() {
    for drill in ["(drill 0)", "(drill abc)", ""] {
        let read = read(&format!(
            r#"(footprint "x:y" (layer "F.Cu") (at 20 20)
                (pad "1" thru_hole circle (at 0 0) (size 2 2) {drill} (layers "*.Cu" "*.Mask")))"#
        ));
        assert!(noted(&read, "their holes are omitted"), "{drill:?}");
    }
}
