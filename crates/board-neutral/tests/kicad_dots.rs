//! A KiCad board keeps its lines and tracks of no length as dots. The numbers are in the README.txt
//! of `k10-dots`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Contour, CopperItem, Graphic, InputFormat, Segment};
use board_neutral::convert_read;
use dutchman_board_core::Budget;
use dutchman_board_model::validate;

const DOTS: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-dots.kicad_pcb");

/// The center and radius of a contour that goes round one circle.
fn circle(contour: &Contour) -> Option<(f64, f64, f64)> {
    let mut found = None;
    for segment in &contour.segments {
        let Segment::Arc { center, radius, .. } = segment else {
            return None;
        };
        let this = (center.x, center.y, *radius);
        if found.replace(this).is_some_and(|other| other != this) {
            return None;
        }
    }
    found
}

#[test]
fn every_dot_of_ink_and_copper_reaches_the_new_board() {
    // The read of the `convert` command, which alone keeps the drawings on F.Fab.
    let source = kicad_pcb::read_for_design(DOTS, &Default::default()).unwrap();
    let doc = convert_read(&source).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let back = kicad_pcb::KiCad.read(&written.bytes).unwrap().board;

    let areas = back.graphics.iter().filter_map(|g| match g {
        Graphic::Area { contour, .. } => circle(contour),
        _ => None,
    });
    let openings = back.mask_openings.iter().filter_map(|m| circle(&m.contour));
    let copper = back.copper.iter().filter_map(|item| match item {
        CopperItem::Region { contour, .. } => circle(contour),
        _ => None,
    });
    let dots: Vec<_> = areas.chain(openings).chain(copper).collect();
    // Y points up in the board model.
    for (x, y, r) in [
        (109.0, -105.0, 0.15),
        (104.0, -104.0, 0.2),
        (106.0, -104.0, 0.2),
        (107.0, -104.0, 0.2),
        (110.4, -105.0, 0.25),
    ] {
        let same = |d: &&(f64, f64, f64)| {
            (d.0 - x).abs() < 0.001 && (d.1 - y).abs() < 0.001 && (d.2 - r).abs() < 0.001
        };
        assert_eq!(dots.iter().filter(same).count(), 1, "{x} {y}: {dots:?}");
    }
    // Fab drawings are not read back, so the dot there is looked for in the file.
    let text = String::from_utf8(written.bytes).unwrap();
    let fab = text
        .lines()
        .filter(|line| line.contains("_circle") && line.contains("\"F.Fab\""));
    assert_eq!(fab.count(), 1, "{text}");
}
