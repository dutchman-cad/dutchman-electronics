//! Zones without copper, and zones on the mask and silkscreen layers, with the numbers of
//! `k10-zone-unfilled.README.txt` and `k10-zone-drawn.README.txt`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use board_model::{Contour, Graphic, InputFormat, ReadOutcome, Segment, Side};
use kicad_pcb::KiCad;

const UNFILLED: &str = include_str!("boards/k10-zone-unfilled.kicad_pcb");
const DRAWN: &str = include_str!("boards/k10-zone-drawn.kicad_pcb");

fn read(text: &str) -> ReadOutcome {
    KiCad.read(text.as_bytes()).unwrap()
}

/// The area inside a contour of straight lines.
fn area(contour: &Contour) -> f64 {
    let points: Vec<_> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            other => panic!("not a line: {other:?}"),
        })
        .collect();
    let next = points.iter().cycle().skip(1);
    let twice: f64 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    (twice / 2.0).abs()
}

fn covered(contour: &Contour, holes: &[Contour]) -> f64 {
    area(contour) - holes.iter().map(area).sum::<f64>()
}

fn read_notes(out: &ReadOutcome) -> Vec<&str> {
    out.notes
        .iter()
        .map(|n| n.message.as_str())
        .filter(|m| m.contains("no filled copper"))
        .collect()
}

fn kept_notes(out: &ReadOutcome) -> Vec<&str> {
    out.board
        .pour_notes
        .iter()
        .map(|n| n.message.as_str())
        .filter(|m| m.contains("kept without copper"))
        .collect()
}

const WHICH: [&str; 3] = [
    "on net A, layer F.Cu and B.Cu, never filled",
    "on net GND, layer F.Cu, left empty by KiCad's fill",
    "on net GND, layer F.Cu, never filled",
];

#[test]
fn zones_without_copper_are_kept_and_named() {
    let out = read(UNFILLED);
    assert_eq!(out.board.pours.len(), 5);
    let empty = out
        .board
        .pours
        .iter()
        .filter(|p| p.copper.is_empty())
        .count();
    assert_eq!(empty, 3);

    let mut kept = out.clone();
    kept.keep_zone_notes(true);
    assert!(read_notes(&kept).is_empty(), "{:?}", kept.notes);
    let said = kept_notes(&kept);
    assert_eq!(said.len(), 3, "{said:?}");

    let mut lost = out.clone();
    lost.keep_zone_notes(false);
    assert!(kept_notes(&lost).is_empty(), "{:?}", lost.board.pour_notes);
    let left = read_notes(&lost);
    assert_eq!(left.len(), 3, "{left:?}");

    for which in WHICH {
        assert!(said.iter().any(|m| m.contains(which)), "{which}: {said:?}");
        assert!(left.iter().any(|m| m.contains(which)), "{which}: {left:?}");
    }
}

#[test]
fn a_zone_on_the_mask_or_the_silkscreen_is_a_drawn_area() {
    let out = read(DRAWN);
    let mut openings: Vec<(bool, f64)> = out
        .board
        .mask_openings
        .iter()
        .map(|m| (m.side == Side::Top, covered(&m.contour, &m.holes)))
        .collect();
    openings.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(openings.len(), 2, "{openings:?}");
    assert!(!openings[0].0 && (openings[0].1 - 159.99).abs() < 0.001);
    assert!(openings[1].0 && (openings[1].1 - 199.99).abs() < 0.001);

    let mut legends: Vec<(&str, f64)> = out
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area {
                layer,
                contour,
                holes,
                ..
            } => Some((
                out.board.layers[*layer].name.as_str(),
                covered(contour, holes),
            )),
            _ => None,
        })
        .collect();
    legends.sort_by(|a, b| a.0.cmp(b.0));
    let layers: Vec<&str> = legends.iter().map(|l| l.0).collect();
    assert_eq!(layers, ["B.SilkS", "F.SilkS"]);
    assert!(legends.iter().all(|l| (l.1 - 199.99).abs() < 0.001));

    // The zone that was never filled draws nothing and is named; none is copper or a pour.
    assert!(out.notes.iter().any(|n| {
        n.message == "1 zone(s) on layer F.SilkS with no filled area in the file were omitted"
    }));
    assert!(read_notes(&out).is_empty(), "{:?}", out.notes);
    assert!(out.board.pours.is_empty());
}

fn small(zone: &str) -> ReadOutcome {
    read(&format!(
        "(kicad_pcb (version 20260206) \
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user)) {zone})"
    ))
}

#[test]
fn a_zone_on_no_copper_layer_of_the_board_is_named() {
    for layer in ["(layer \"In5.Cu\")", ""] {
        let out = small(&format!(
            "(zone (net \"A\") {layer} (polygon (pts (xy 0 0) (xy 5 0) (xy 5 5))))"
        ));
        assert!(
            out.notes
                .iter()
                .any(|n| n.message == "1 zone(s) on no copper layer of the board were omitted"),
            "{layer}: {:?}",
            out.notes
        );
    }
}

#[test]
fn a_saved_fill_we_cannot_read_is_not_called_empty() {
    let out = small(
        "(zone (net \"A\") (layer \"F.Cu\") (connect_pads (clearance 0.3)) (min_thickness 0.2) \
         (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5) (island_removal_mode 0)) \
         (polygon (pts (xy 0 0) (xy 5 0) (xy 5 5))) \
         (filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy oops 0))))",
    );
    assert!(
        !out.notes
            .iter()
            .any(|n| n.message.contains("left empty") || n.message.contains("never filled")),
        "{:?}",
        out.notes
    );
    let mut lost = out.clone();
    lost.keep_zone_notes(false);
    assert!(lost.notes.iter().any(|n| n
        .message
        .starts_with("1 zone(s) whose saved fill we could not read (on net A, layer F.Cu)")));
    let mut kept = out;
    kept.keep_zone_notes(true);
    assert!(kept.board.pour_notes.iter().any(|n| n
        .message
        .starts_with("1 zone(s) on net A, layer F.Cu, saved fill not read: kept without copper")));
}
