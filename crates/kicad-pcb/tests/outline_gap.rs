#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Original inline CC0 geometry probes, in millimeters, with Y down in the file.
//! We use the same documented tokens as the existing inline outline tests.

use board_model::{InputFormat, ReadOutcome, Severity};
use kicad_pcb::KiCad;

fn read(items: &str) -> ReadOutcome {
    KiCad
        .read(
            format!(
                "(kicad_pcb (version 20260206)
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))
        {items})"
            )
            .as_bytes(),
        )
        .unwrap()
}

fn edge(x: f64, gap: f64) -> String {
    let right = x + 20.0;
    format!(
        "(gr_line (start {x} 0) (end {right} 0) (stroke (width 0.05)) (layer \"Edge.Cuts\"))
         (gr_line (start {right} {gap}) (end {right} 10) (stroke (width 0.05)) (layer \"Edge.Cuts\"))
         (gr_line (start {right} 10) (end {x} 10) (stroke (width 0.05)) (layer \"Edge.Cuts\"))
         (gr_line (start {x} 10) (end {x} 0) (stroke (width 0.05)) (layer \"Edge.Cuts\"))"
    )
}

// Adding a source drawing changes the layer's source counts, even when it stays out of the
// outline. Every other field of the board must stay the same.
fn without_source_counts(mut board: board_model::Board) -> board_model::Board {
    for layer in &mut board.layers {
        layer.counts = None;
    }
    board
}

fn pad(x: f64, kind: &str) -> String {
    let (size, drill, layers) = match kind {
        "thru_hole" => (1.5, "(drill 0.8)", "\"*.Cu\""),
        "np_thru_hole" => (1.0, "(drill 1.0)", "\"*.Mask\""),
        _ => (1.0, "", "\"F.Cu\""),
    };
    format!(
        "(footprint \"probe\" (layer \"F.Cu\") (at {x} 2)
        (pad \"1\" {kind} circle (at 0 0) (size {size} {size}) {drill} (layers {layers})))"
    )
}

const ROUND: &str =
    "(gr_circle (center 10 5) (end 11 5) (stroke (width 0.1)) (layer \"Edge.Cuts\"))";
const SLOT: &str = "(gr_line (start 9 4) (end 11 4) (stroke (width 0.1)) (layer \"Edge.Cuts\"))
    (gr_arc (start 11 4) (mid 12 5) (end 11 6) (stroke (width 0.1)) (layer \"Edge.Cuts\"))
    (gr_line (start 11 6) (end 9 6) (stroke (width 0.1)) (layer \"Edge.Cuts\"))
    (gr_arc (start 9 6) (mid 8 5) (end 9 4) (stroke (width 0.1)) (layer \"Edge.Cuts\"))";

#[test]
fn the_reader_repairs_an_outer_edge_beside_a_round_hole_or_slot() {
    for cutout in [ROUND, SLOT] {
        for kind in ["smd", "thru_hole"] {
            let out = read(&format!("{} {cutout} {}", edge(0.0, 0.02), pad(3.0, kind)));
            assert_eq!(out.board.outline.outer.segments.len(), 4);
            assert_eq!(out.board.outline.cutouts.len(), 1);
            assert_eq!(out.board.outline_segment_widths[0], [0.05; 4]);
            assert!(out.notes.iter().any(|n| n.severity == Severity::Warning
                && n.message.contains("closed gaps of up to 0.020 mm")));
            assert!(out
                .notes
                .iter()
                .any(|n| n.message.contains("X 20.000, Y 0.000 in KiCad")));
            assert!(!out
                .notes
                .iter()
                .any(|n| n.message.contains("do not close were omitted")));
        }
    }
}

#[test]
fn a_closed_board_keeps_its_geometry_and_its_open_piece_note() {
    let intact = format!("{} {ROUND} {}", edge(0.0, 0.0), pad(3.0, "smd"));
    let before = read(&intact);
    let after = read(&format!(
        "{intact} (gr_line (start 3 3) (end 6 3) (layer \"Edge.Cuts\"))"
    ));
    assert_eq!(
        without_source_counts(before.board),
        without_source_counts(after.board.clone())
    );
    let mut notes = before.notes;
    notes.extend(
        after
            .notes
            .iter()
            .filter(|n| n.message.contains("chain(s) of Edge.Cuts"))
            .cloned(),
    );
    notes.sort_by(|a, b| a.message.cmp(&b.message));
    let mut after_notes = after.notes;
    after_notes.sort_by(|a, b| a.message.cmp(&b.message));
    assert_eq!(notes, after_notes);
    assert!(after_notes.iter().any(|n| n.message
        == "1 chain(s) of Edge.Cuts lines that do not close were omitted from the outline"));
}

#[test]
fn an_outer_gapped_drawing_cannot_turn_an_intact_board_into_a_cutout() {
    let intact = format!(
        "(gr_rect (start 2 1) (end 18 9) (layer \"Edge.Cuts\")) {}",
        pad(3.0, "smd")
    );
    let before = read(&format!("{intact} {}", edge(0.0, 0.11)));
    let after = read(&format!("{intact} {}", edge(0.0, 0.02)));
    assert_eq!(before, after);
}

#[test]
fn both_boards_keep_their_own_contours_and_pads() {
    let out = read(&format!(
        "{} {} {ROUND} {} {}",
        edge(0.0, 0.02),
        edge(30.0, 0.0),
        pad(3.0, "smd"),
        pad(33.0, "thru_hole")
    ));
    let outlines: Vec<_> = out.board.outlines().collect();
    assert_eq!(outlines.len(), 2);
    assert!(outlines.iter().all(|o| o.outer.segments.len() == 4));
    assert_eq!(outlines.iter().map(|o| o.cutouts.len()).sum::<usize>(), 1);
    let before = read(&format!(
        "{} {} {} {}",
        edge(0.0, 0.0),
        edge(30.0, 0.0),
        pad(3.0, "smd"),
        pad(33.0, "smd")
    ));
    let after = read(&format!(
        "{} {} {} {} (gr_line (start 21 5) (end 29 5) (layer \"Edge.Cuts\"))",
        edge(0.0, 0.0),
        edge(30.0, 0.0),
        pad(3.0, "smd"),
        pad(33.0, "smd")
    ));
    assert_eq!(
        without_source_counts(before.board),
        without_source_counts(after.board.clone())
    );
    assert_eq!(after.board.outlines().count(), 2);
}

#[test]
fn no_copper_pads_need_enclosure_and_wide_gaps_stay_open() {
    // Unplated drill-only pads are not evidence of a board's copper.
    let with_hole = read(&format!(
        "{} {ROUND} {}",
        edge(0.0, 0.02),
        pad(40.0, "np_thru_hole")
    ));
    assert_eq!(with_hole.board.outline.outer.segments.len(), 4);
    assert_eq!(with_hole.board.outline.cutouts.len(), 1);
    let open = read(&format!("{} {ROUND} {}", edge(0.0, 0.11), pad(3.0, "smd")));
    assert_eq!(open.board.outline.outer.segments.len(), 1);
    assert!(open
        .notes
        .iter()
        .any(|n| n.message.contains("do not close were omitted")));
    assert!(!open.notes.iter().any(|n| n.message.contains("closed gaps")));
}

#[test]
fn a_crossing_edge_is_not_repaired() {
    let crossing = "(gr_line (start 0 0) (end 20 10) (layer \"Edge.Cuts\"))
        (gr_line (start 20 10) (end 0 10) (layer \"Edge.Cuts\"))
        (gr_line (start 0 10) (end 20 0) (layer \"Edge.Cuts\"))
        (gr_line (start 20 0) (end 0.02 0) (layer \"Edge.Cuts\"))";
    let out = read(&format!("{crossing} {ROUND} {}", pad(3.0, "smd")));
    assert_eq!(out.board.outline.outer.segments.len(), 1);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("do not close were omitted")));
    assert!(!out.notes.iter().any(|n| n.message.contains("closed gaps")));
}

#[test]
fn the_existing_repair_without_closed_contours_keeps_its_warning() {
    let out = read(&edge(0.0, 0.02));
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    let warnings: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.message.contains("closed gaps"))
        .collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].message, "1 board outline(s) on Edge.Cuts with ends that do not meet: we closed gaps of up to 0.020 mm, because nothing on that layer closes without that. Check the outline in KiCad");
}

#[test]
fn a_stray_line_across_the_only_edge_does_not_cost_the_board_its_outline() {
    // The checks for pads and crossings are for boards that have another closed contour.
    let stray = "(gr_line (start 19 3) (end 21 3) (layer \"Edge.Cuts\"))";
    let out = read(&format!("{} {stray} {}", edge(0.0, 0.02), pad(40.0, "smd")));
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    assert!(out.notes.iter().any(|n| n.message.contains("closed gaps")));
}
