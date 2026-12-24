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

/// The corners of the one polygon pad, as contour pieces.
fn pad_pieces(read: &ReadOutcome) -> Vec<Vec<board_model::Segment>> {
    read.board
        .copper
        .iter()
        .filter_map(|item| match item {
            board_model::CopperItem::PolygonPad { shapes, .. } => Some(shapes),
            _ => None,
        })
        .flatten()
        .map(|c| c.segments.clone())
        .collect()
}

fn custom_pad(primitive: &str) -> ReadOutcome {
    read(&format!(
        r#"(footprint "x:y" (layer "F.Cu") (at 20 20)
            (pad "1" smd custom (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask")
                (options (clearance outline) (anchor circle)) (primitives {primitive})))"#
    ))
}

#[test]
fn a_custom_pad_keeps_its_shape_or_says_that_it_is_lost() {
    let broken = custom_pad(
        "(gr_poly (pts (xy -2 -2) (xy 2 -2) (xy 2 oops) (xy -2 2)) (width 0) (fill yes))",
    );
    assert!(noted(&broken, "(omitted from the pad)"));
    // Only the round anchor is left: no triangle of the points that could be read.
    assert_eq!(pad_pieces(&broken).len(), 1);

    let rounded = custom_pad("(gr_rect (start -2 -1) (end 2 1) (radius 0.8) (width 0) (fill yes))");
    let arcs = pad_pieces(&rounded)
        .iter()
        .flatten()
        .filter(|s| matches!(s, board_model::Segment::Arc { radius, .. } if (radius - 0.8).abs() < 1e-9))
        .count();
    assert_eq!(arcs, 4);
}

#[test]
fn a_text_that_cannot_be_read_is_named() {
    for item in [
        r#"(gr_text "HELLO" (at 10 abc) (layer "F.SilkS"))"#,
        r#"(gr_text "NOPLACE" (layer "F.SilkS"))"#,
        r#"(footprint "x:y" (layer "F.Cu") (at 20 20)
            (fp_text user "PIN1" (at abc 0) (layer "F.SilkS")))"#,
        r#"(footprint "x:y" (layer "F.Cu") (at 20 20)
            (property "Reference" "R1" (at abc 0) (layer "F.SilkS")))"#,
    ] {
        let read = read(item);
        assert!(read.board.texts.is_empty(), "{item}");
        assert!(noted(&read, "unreadable position or content"), "{item}");
    }
    let sized = read(
        r#"(gr_text "A" (at 1 1) (layer "F.SilkS") (effects (font (size abc 1) (thickness 0.1))))"#,
    );
    assert!(noted(&sized, "unreadable size"));
}

#[test]
fn a_text_without_a_layer_is_named() {
    for item in [
        r#"(gr_text "HELLO" (at 10 10))"#,
        r#"(footprint "x:y" (layer "F.Cu") (at 20 20) (fp_text user "PIN1" (at 0 0)))"#,
    ] {
        let read = read(item);
        assert!(read.board.texts.is_empty(), "{item}");
        assert!(noted(&read, "text(s) without a layer"), "{item}");
    }
}

#[test]
fn a_negative_mask_setting_stays_and_the_smallest_web_is_named() {
    let read = read("(setup (pad_to_mask_clearance -0.05) (solder_mask_min_width 0.2))");
    assert_eq!(read.board.solder_mask_expansion, Some(-0.05));
    assert!(noted(&read, "solder_mask_min_width"));
}

#[test]
fn smaller_settings_that_are_not_kept_are_named() {
    let read = read(
        r#"(title_block (title "T") (rev "B") (date "2026-01-01") (company "C") (comment 1 "c"))
        (footprint "x:y" (layer "F.Cu") (at 20 20)
            (pad "1" connect rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask"))
            (pad "2" smd rect (at 3 0) (size 1 1) (property pad_prop_castellated)
                (layers "F.Cu" "F.Mask")))
        (via (at 10 10) (size 0.8) (drill 0.3) (layers "F.Cu" "B.Cu")
            (backdrill (size 0.5) (layers "F.Cu" "B.Cu"))
            (front_post_machining counterbore (size 1) (depth 0.2)))"#,
    );
    for words in [
        "title block revision",
        "title block date",
        "title block company",
        "title block comment",
        "type `connect`",
        "pad mark(s)",
        "`backdrill`",
        "`front_post_machining`",
    ] {
        assert!(noted(&read, words), "{words}: {:?}", read.notes);
    }
    let source = br#"(kicad_pcb (version 20260206)
        (layers (0 "F.Cu" power) (2 "B.Cu" mixed) (25 "Edge.Cuts" user))
        (gr_rect (start 0 0) (end 40 40) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts")))"#;
    let typed = kicad_pcb::KiCad.read(source).unwrap();
    assert!(noted(&typed, "another type than signal"));
}

#[test]
fn a_footprint_that_embeds_its_model_is_not_said_to_lose_it() {
    let read = read(
        r#"(footprint "x:y" (layer "F.Cu") (at 20 20)
            (embedded_files (file (name "box.step") (type model))))"#,
    );
    assert!(
        !noted(&read, "of kind \"embedded_files\""),
        "{:?}",
        read.notes
    );
}

#[test]
fn a_pads_other_layers_and_stack_offsets_are_named() {
    let read = read(
        r#"(footprint "x:y" (layer "F.Cu") (at 20 20)
            (pad "" smd rect (at 0 0) (size 1 1) (layers "F.Paste" "F.SilkS"))
            (pad "2" thru_hole circle (at 3 0) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask")
                (padstack (mode front_inner_back) (layer "B.Cu" (size 2 2) (offset 0.5 0)))))"#,
    );
    assert!(noted(&read, "other than copper, mask, and paste"));
    assert!(noted(&read, "offset in one layer"));
}

#[test]
fn unused_rings_that_kicad_removes_are_named() {
    let read = read(
        r#"(via (at 10 10) (size 0.8) (drill 0.3) (layers "F.Cu" "B.Cu")
            (remove_unused_layers yes) (keep_end_layers yes) (zone_layer_connections))"#,
    );
    assert!(noted(&read, "remove unused copper rings"));
}
