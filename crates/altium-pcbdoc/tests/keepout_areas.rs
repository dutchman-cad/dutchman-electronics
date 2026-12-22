//! keepouts (tests/boards/README.txt, "Feature gaps, first batch") read as a design: each of the
//! seven keepouts is an area, with the numbers of the README to 0.001 mm.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use altium_pcbdoc::Altium;
use board_model::{Contour, InputFormat, Keepout, Segment, Severity};

const BOARD: &[u8] = include_bytes!("boards/keepouts.PcbDoc");

/// The box of a contour: low x, low y, high x, high y. Each segment is walked in 720 steps, which
/// lands on every multiple of 90 degrees of the arcs here.
fn bounds(contour: &Contour) -> [f64; 4] {
    let mut found = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for segment in &contour.segments {
        for step in 0..=720 {
            let part = f64::from(step) / 720.0;
            let (x, y) = match *segment {
                Segment::Line { from, to } => (
                    from.x + (to.x - from.x) * part,
                    from.y + (to.y - from.y) * part,
                ),
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    ..
                } => {
                    let turn = start_deg + segment.sweep_deg().unwrap() * part;
                    let (sin, cos) = turn.to_radians().sin_cos();
                    (center.x + radius * cos, center.y + radius * sin)
                }
            };
            found = [
                found[0].min(x),
                found[1].min(y),
                found[2].max(x),
                found[3].max(y),
            ];
        }
    }
    found
}

fn at(keepouts: &[Keepout], want: [f64; 4]) -> &Keepout {
    let near = |k: &&Keepout| {
        bounds(&k.contour)
            .iter()
            .zip(want)
            .all(|(a, b)| (a - b).abs() <= 0.001)
    };
    let found: Vec<_> = keepouts.iter().filter(near).collect();
    assert_eq!(found.len(), 1, "{want:?}: {keepouts:?}");
    found[0]
}

#[test]
fn a_design_read_keeps_each_keepout_as_an_area() {
    let out = Altium.read_with_mechanical(BOARD).unwrap();
    let keepouts = &out.board.keepouts;
    assert_eq!(keepouts.len(), 7, "{keepouts:?}");
    // On the Keep-Out layer, which names no copper layer: the track (5, 24) to (15, 24) and the
    // arc round (22, 24) of radius 2 from 0 to 180 degrees, both 0.300 wide, the fill, and the
    // region.
    for want in [
        [4.85, 23.85, 15.15, 24.15],
        [19.85, 23.85, 24.15, 26.15],
        [30.0, 22.0, 36.0, 26.0],
        [40.0, 22.0, 46.0, 26.0],
    ] {
        assert!(at(keepouts, want).layers.is_empty(), "{want:?}");
    }
    // On Top Layer with the Keepout box ticked.
    for want in [
        [4.85, 7.85, 15.15, 8.15],
        [30.0, 6.0, 36.0, 10.0],
        [40.0, 6.0, 46.0, 10.0],
    ] {
        let layers = &at(keepouts, want).layers;
        assert_eq!(layers.len(), 1, "{want:?}");
        assert_eq!(out.board.layers[layers[0]].name, "Top Layer");
    }
    for k in keepouts {
        let settings = [k.tracks, k.vias, k.pads, k.pours, k.parts];
        assert_eq!(settings, [None; 5]);
        assert!(k.holes.is_empty());
    }
    // The plain Top Layer track stays the only copper.
    assert_eq!(out.board.copper.len(), 1);
    let kept: Vec<_> = out
        .notes
        .iter()
        .filter(|n| n.message.contains("keepout"))
        .collect();
    // One note for each kind of object, with its count: the seven keepouts.
    assert_eq!(kept.len(), 4, "{kept:?}");
    for start in ["2 track(s)", "1 arc(s)", "2 fill(s)", "2 region(s)"] {
        assert!(
            kept.iter()
                .any(|n| n.severity == Severity::Info && n.message.starts_with(start)),
            "{start}: {kept:?}"
        );
    }
    assert!(kept
        .iter()
        .all(|n| n.message.contains("read as keepout areas")));
}

/// A package and a picture show a finished board.
#[test]
fn an_ordinary_read_has_no_keepout() {
    let out = Altium.read(BOARD).unwrap();
    assert!(out.board.keepouts.is_empty());
}
