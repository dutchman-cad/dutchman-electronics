//! Rule areas as keepouts: the outline, the layers, and the five settings of the file, from
//! k10-footprint-zone and k10-feature-sweep (see their README.txt), to 0.001 mm.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{InputFormat, Keepout, ReadOutcome, Segment, Severity};
use kicad_pcb::KiCad;

const FOOTPRINT: &[u8] = include_bytes!("boards/k10-footprint-zone.kicad_pcb");
const SWEEP: &[u8] = include_bytes!("boards/k10-feature-sweep.kicad_pcb");
const HEAD: &str = "(kicad_pcb (version 20241229) (generator \"pcbnew\")\n\
  (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (17 \"Dwgs.User\" user))\n";
const SQUARE: &str = "(polygon (pts (xy 0 0) (xy 1 0) (xy 1 1) (xy 0 1)))";

fn read(bytes: &[u8]) -> ReadOutcome {
    KiCad.read(bytes).unwrap()
}

fn check_corners(keepout: &Keepout, want: &[(f64, f64)]) {
    let got: Vec<_> = keepout
        .contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            other => panic!("not a line: {other:?}"),
        })
        .collect();
    assert_eq!(got.len(), want.len(), "{got:?}");
    for w in want {
        assert!(
            got.iter()
                .any(|g| (g.0 - w.0).abs() < 0.001 && (g.1 - w.1).abs() < 0.001),
            "{w:?} is not in {got:?}"
        );
    }
}

fn layer_names<'a>(out: &'a ReadOutcome, keepout: &Keepout) -> Vec<&'a str> {
    keepout
        .layers
        .iter()
        .map(|&l| out.board.layers[l].name.as_str())
        .collect()
}

fn settings(k: &Keepout) -> [Option<bool>; 5] {
    [k.tracks, k.vias, k.pads, k.pours, k.parts]
}

#[test]
fn a_footprints_rule_area_is_a_keepout() {
    let out = read(FOOTPRINT);
    let [keepout] = out.board.keepouts.as_slice() else {
        panic!("{:?}", out.board.keepouts);
    };
    assert_eq!(layer_names(&out, keepout), ["B.Cu"]);
    let [yes, no] = [Some(true), Some(false)];
    assert_eq!(settings(keepout), [yes, yes, yes, no, no]);
    assert_eq!(keepout.owner.as_deref(), Some("U2"));
    // (-3, 6), (3, 6), (3, 8), and (-3, 8) of U2, flipped and turned 150 degrees at (36, 15).
    check_corners(
        keepout,
        &[
            (135.598076, -121.696152),
            (130.401924, -118.696152),
            (129.401924, -120.428203),
            (134.598076, -123.428203),
        ],
    );
    assert!(!out.notes.iter().any(|n| n.message.contains("keep-out")));
}

#[test]
fn a_boards_rule_area_is_a_keepout() {
    let out = read(SWEEP);
    let [keepout] = out.board.keepouts.as_slice() else {
        panic!("{:?}", out.board.keepouts);
    };
    assert_eq!(layer_names(&out, keepout), ["B.Cu"]);
    let [yes, no] = [Some(true), Some(false)];
    assert_eq!(settings(keepout), [yes, yes, yes, yes, no]);
    assert_eq!(keepout.owner, None);
    check_corners(
        keepout,
        &[
            (144.0, -127.0),
            (150.0, -127.0),
            (150.0, -133.0),
            (144.0, -133.0),
        ],
    );
}

#[test]
fn a_package_read_has_no_keepout_and_keeps_its_note() {
    let out = kicad_pcb::read_for_step(FOOTPRINT, &Default::default()).unwrap();
    assert!(out.board.keepouts.is_empty());
    assert!(out
        .notes
        .iter()
        .any(|n| n.message == "1 keep-out zone(s) (they hold no copper)"));
}

#[test]
fn what_a_rule_area_does_not_say_is_not_stated() {
    let text = format!(
        "{HEAD}(zone (layers \"F.Cu\" \"B.Cu\") (keepout (tracks not_allowed) (vias maybe)) \
         {SQUARE}))"
    );
    let out = read(text.as_bytes());
    let [keepout] = out.board.keepouts.as_slice() else {
        panic!("{:?}", out.board.keepouts);
    };
    assert_eq!(layer_names(&out, keepout), ["F.Cu", "B.Cu"]);
    assert_eq!(settings(keepout), [Some(true), None, None, None, None]);
    assert!(out
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.contains("neither allowed nor")));
}

#[test]
fn what_a_rule_area_loses_is_named() {
    let rules = "(keepout (tracks not_allowed))";
    for (body, kept, note) in [
        (
            format!("(layer \"F.Cu\") {rules}"),
            0,
            "without one readable outline",
        ),
        (
            format!("(layer \"F.Cu\") {rules} {SQUARE} {SQUARE}"),
            0,
            "without one readable outline",
        ),
        (
            format!("(layer \"Dwgs.User\") {rules} {SQUARE}"),
            0,
            "not copper layers",
        ),
        (
            format!("(layers \"F.Cu\" \"Dwgs.User\") {rules} {SQUARE}"),
            1,
            "not copper layers",
        ),
        (
            format!("(layer \"F.Cu\") (something 1) {rules} {SQUARE}"),
            1,
            "another setting that is not kept",
        ),
        (
            format!("(layer \"F.Cu\") (placement (enabled yes)) {rules} {SQUARE}"),
            1,
            "placement setting(s)",
        ),
    ] {
        let out = read(format!("{HEAD}(zone {body}))").as_bytes());
        assert_eq!(out.board.keepouts.len(), kept, "{body}");
        assert!(
            out.notes.iter().any(|n| n.message.contains(note)),
            "{body}: {:?}",
            out.notes
        );
    }
}
