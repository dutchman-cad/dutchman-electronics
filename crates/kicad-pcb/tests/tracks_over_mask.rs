//! A track or a copper line that also opens the solder mask, saved as
//! `(layers "F.Cu" "F.Mask")`. KiCad 10.0.9 saves this form and plots the opening as the track
//! widened by its margin on each side, else by the board's.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{CopperItem, InputFormat, Segment, Side};

/// Our own snippet (CC0-1.0).
const SOURCE: &[u8] = br#"(kicad_pcb (version 20260206)
    (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
        (25 "Edge.Cuts" user))
    (setup (pad_to_mask_clearance 0.1))
    (gr_rect (start 0 0) (end 30 30) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
    (segment (start 5 5) (end 15 5) (width 1) (layers "F.Cu" "F.Mask") (solder_mask_margin 0.2))
    (arc (start 5 10) (mid 10 12) (end 15 10) (width 1) (layers "F.Cu" "F.Mask"))
    (gr_line (start 5 20) (end 15 20) (stroke (width 1) (type solid)) (layers "F.Cu" "F.Mask")))"#;

#[test]
fn a_track_that_opens_the_mask_keeps_its_copper_and_its_opening() {
    let read = kicad_pcb::KiCad.read(SOURCE).unwrap();
    let kinds: Vec<_> = read
        .board
        .copper
        .iter()
        .map(|item| match item {
            CopperItem::Track { width, .. } => ("track", (width * 1000.0).round() as i64),
            CopperItem::TrackArc { width, .. } => ("arc", (width * 1000.0).round() as i64),
            _ => ("other", 0),
        })
        .collect();
    assert_eq!(kinds, [("track", 1000), ("arc", 1000), ("track", 1000)]);
    // The radius of each opening's round ends: half the width, plus the margin.
    let radii: Vec<_> = read
        .board
        .mask_openings
        .iter()
        .map(|o| {
            assert_eq!(o.side, Side::Top);
            let least = o
                .contour
                .segments
                .iter()
                .filter_map(|s| match *s {
                    Segment::Arc { radius, .. } => Some(radius),
                    Segment::Line { .. } => None,
                })
                .fold(f64::MAX, f64::min);
            (least * 1000.0).round() as i64
        })
        .collect();
    assert_eq!(radii, [700, 600, 600]);
}
