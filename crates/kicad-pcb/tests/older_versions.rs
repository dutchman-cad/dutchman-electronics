//! Original CC0 probes checked against KiCad's re-save of the same input.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unreachable
)]

use board_model::{Board, CopperItem, InputFormat};
use kicad_pcb::KiCad;
use std::path::Path;

fn read(name: &str) -> Board {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(format!("{name}.kicad_pcb"));
    KiCad.read(&std::fs::read(path).unwrap()).unwrap().board
}

fn canonical(mut board: Board) -> Board {
    // Only the KiCad 10 format says of all copper which net it is on, or that it is on none.
    board.nets_stated = false;
    // KiCad 10 gives a zone without an ID a new one when it saves.
    for pour in board.zone_settings.pours.values_mut() {
        pour.own.remove("kicad.uuid");
    }
    // Saving may reorder items; order within each contour and all field values matter.
    board.copper.sort_by_key(|v| format!("{v:?}"));
    board.graphics.sort_by_key(|v| format!("{v:?}"));
    board.texts.sort_by_key(|v| format!("{v:?}"));
    board.components.sort_by_key(|v| format!("{v:?}"));
    board
}

#[test]
fn older_probes_match_their_kicad_10_upgrades() {
    for major in 6..=9 {
        for feature in ["drawing", "footprint", "zone"] {
            let name = format!("older-k{major}-{feature}");
            let board = read(&name);
            assert!((board.thickness.unwrap() - 1.6).abs() < 0.001);
            assert_eq!(board.outline.outer.segments.len(), 4);
            match feature {
                "drawing" => {
                    assert_eq!(board.graphics.len(), 1);
                    assert_eq!(board.texts.len(), 1);
                    assert_eq!(board.texts[0].content, "HI");
                }
                "footprint" => {
                    assert_eq!(board.components.len(), 1);
                    assert_eq!(board.components[0].designator, "R1");
                    assert_eq!(board.components[0].comment, "10k");
                    assert!((board.components[0].at.x - 10.0).abs() < 0.001);
                    assert!((board.components[0].at.y + 5.0).abs() < 0.001);
                    assert_eq!(board.texts.len(), 2);
                    assert_eq!(board.copper.len(), 1);
                }
                "zone" => {
                    assert_eq!(board.copper.len(), 1);
                    let CopperItem::Region { contour, .. } = &board.copper[0] else {
                        unreachable!()
                    };
                    assert_eq!(contour.segments.len(), 4);
                }
                _ => unreachable!(),
            }
            let mut upgraded = read(&format!("{name}-upgraded"));
            // KiCad 10 saves every part with a `Datasheet` and a `Description` field, both empty,
            // which the older files do not have.
            for part in &mut upgraded.components {
                let fields = std::mem::take(&mut part.properties);
                let fields: Vec<_> = fields
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str()))
                    .collect();
                assert_eq!(fields, [("Datasheet", ""), ("Description", "")], "{name}");
            }
            assert_eq!(canonical(board), canonical(upgraded), "{name}");
        }
    }
}

/// Width and height of the outer outline's line segments, from their end points.
fn outline_size(board: &Board) -> (f64, f64) {
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for segment in &board.outline.outer.segments {
        let board_model::Segment::Line { from, to } = segment else {
            unreachable!("these boards have straight outlines")
        };
        for p in [from, to] {
            lo = (lo.0.min(p.x), lo.1.min(p.y));
            hi = (hi.0.max(p.x), hi.1.max(p.y));
        }
    }
    (hi.0 - lo.0, hi.1 - lo.1)
}

fn pad_count(board: &Board) -> usize {
    board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Pad { .. }))
        .count()
}

/// Every `(version N)` value that a test board in `tests/boards` carries, with a board
/// whose README.txt gives its outline and pad count. Sizes and counts below are the numbers
/// written in those README.txt files: the older-k* probes say outline (0,0)-(20,10) and one
/// pad only in the footprint probe; text-knockout says outline (0,0)-(30,20) and no pads.
const COVERED: [(u32, &str, (f64, f64), usize); 6] = [
    (20211014, "older-k6-footprint", (20.0, 10.0), 1),
    (20221018, "older-k7-footprint", (20.0, 10.0), 1),
    (20240108, "older-k8-footprint", (20.0, 10.0), 1),
    (20241229, "older-k9-footprint", (20.0, 10.0), 1),
    (20250826, "text-knockout", (30.0, 20.0), 0),
    (20260206, "older-k9-footprint-upgraded", (20.0, 10.0), 1),
];

#[test]
fn every_covered_version_reads_with_the_readme_outline_and_pad_count() {
    for (version, name, (width, height), pads) in COVERED {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards")
            .join(format!("{name}.kicad_pcb"));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains(&format!("(version {version})")), "{name}");
        let outcome = KiCad.read(text.as_bytes()).unwrap();
        assert!(
            outcome
                .notes
                .iter()
                .all(|n| n.severity != board_model::Severity::Dropped),
            "{name}: {:?}",
            outcome.notes
        );
        let (w, h) = outline_size(&outcome.board);
        assert!((w - width).abs() < 0.001, "{name} width {w}");
        assert!((h - height).abs() < 0.001, "{name} height {h}");
        assert_eq!(pad_count(&outcome.board), pads, "{name}");
    }
}

#[test]
fn drawing_and_zone_probes_of_every_version_have_no_pads_and_the_readme_outline() {
    for major in 6..=9 {
        for feature in ["drawing", "zone"] {
            let board = read(&format!("older-k{major}-{feature}"));
            let (w, h) = outline_size(&board);
            assert!((w - 20.0).abs() < 0.001 && (h - 10.0).abs() < 0.001);
            assert_eq!(pad_count(&board), 0);
        }
    }
}

#[test]
fn kicad_6_and_7_footprint_bookkeeping_tokens_are_not_reported_as_dropped() {
    // `tedit`, `placed`, and the auto-placer costs appear in KiCad 6 and 7 footprints.
    // They carry no geometry, so the footprint reads in full and no note says it was cut.
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/older-k6-footprint.kicad_pcb");
    let text = std::fs::read_to_string(path).unwrap();
    let marked = text.replace(
        "(layer \"F.Cu\") (at 10 5)",
        "(layer \"F.Cu\") (tedit 5F5E4B1C) (placed) (autoplace_cost90 5) (autoplace_cost180 7) (at 10 5)",
    );
    assert_ne!(marked, text);
    let outcome = KiCad.read(marked.as_bytes()).unwrap();
    assert!(
        outcome
            .notes
            .iter()
            .all(|n| n.severity != board_model::Severity::Dropped),
        "{:?}",
        outcome.notes
    );
    assert_eq!(outcome.board.components.len(), 1);
    assert_eq!(pad_count(&outcome.board), 1);
}

/// KiCad 10.0.9 plots no mask opening on the via of the first probe, and one on each side of the
/// via of the second (their README files).
#[test]
fn the_plot_setting_of_older_versions_says_whether_vias_are_tented() {
    for (name, covered) in [("older-k6-via", true), ("older-k8-via", false)] {
        let board = read(name);
        let CopperItem::Via { tented, .. } = &board.copper[0] else {
            unreachable!("the probe holds one via")
        };
        assert_eq!(*tented, [Some(covered); 2], "{name}");
    }
}
