//! Paste on the side of a surface pad without copper, targets, texts on paste and mask layers, and
//! outline drawings of several widths. The numbers are those of our CC0 `k10-far-paste` and
//! `k10-targets` and their README.txt files, plotted with KiCad 10.0.9; Y is up here and down in
//! the file.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Contour, Graphic, InputFormat, ReadOutcome, Segment};
use kicad_pcb::{KiCad, Variables};

const FAR_PASTE: &[u8] = include_bytes!("boards/k10-far-paste.kicad_pcb");
const TARGETS: &[u8] = include_bytes!("boards/k10-targets.kicad_pcb");

/// The box of a contour, and the radius of its first arc, or 0 without one.
fn measured(c: &Contour) -> ([f64; 4], f64) {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut first = None;
    let mut add = |x: f64, y: f64| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                add(from.x, from.y);
                add(to.x, to.y);
            }
            Segment::Arc { center, radius, .. } => {
                first = first.or(Some(radius));
                add(center.x - radius, center.y - radius);
                add(center.x + radius, center.y + radius);
            }
        }
    }
    (b, first.unwrap_or(0.0))
}

fn said(o: &ReadOutcome, words: &str) -> bool {
    o.notes.iter().any(|n| n.message.contains(words))
}

/// The areas on a layer: box and corner radius.
fn areas(o: &ReadOutcome, layer: &str) -> Vec<([f64; 4], f64)> {
    o.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area {
                layer: at, contour, ..
            } if o.board.layers[*at].name == layer => Some(measured(contour)),
            _ => None,
        })
        .collect()
}

#[test]
fn paste_on_the_side_without_copper_has_the_pads_margins() {
    let o = KiCad.read(FAR_PASTE).unwrap();
    // Pad: middle, width, height, corner radius.
    let wanted = [
        (10.0, -10.0, 2.6, 1.6, 0.3),
        (15.0, -10.0, 1.6, 3.0, 0.3),
        (20.0, -10.0, 3.6, 1.2, 0.0),
        (25.0, -10.0, 2.6, 2.6, 1.3),
        (30.0, -10.0, 4.8, 1.2, 0.6),
        (35.0, -10.0, 2.8, 2.8, 0.9),
        (40.0, -10.0, 4.8, 1.2, 0.3),
        (45.0, -10.0, 3.4, 0.4, 0.0),
        (60.0, -9.5, 1.0, 2.0, 0.0),
    ];
    let found = areas(&o, "B.Paste");
    assert_eq!(found.len(), wanted.len(), "{found:?}");
    for ((b, r), (x, y, w, h, radius)) in found.into_iter().zip(wanted) {
        let want = [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0];
        for (f, w) in b.iter().zip(want) {
            assert!((f - w).abs() < 0.001, "{b:?}, expected {want:?}");
        }
        assert!((r - radius).abs() < 0.001, "{r} at {x}, expected {radius}");
    }
    assert!(areas(&o, "F.Paste").is_empty());
    // The trapezoid with a margin is the one left.
    assert!(said(&o, "that paste was omitted"));
}

#[test]
fn a_read_for_a_package_draws_no_far_paste_and_says_so() {
    let o = kicad_pcb::read_for_step(FAR_PASTE, &Variables::default()).unwrap();
    assert!(areas(&o, "B.Paste").is_empty());
    assert!(said(&o, "that paste was omitted"));
}

#[test]
fn a_target_is_read_as_the_circle_and_lines_kicad_plots() {
    let o = KiCad.read(TARGETS).unwrap();
    let on = |name: &str| {
        o.board
            .graphics
            .iter()
            .filter(|g| match g {
                Graphic::Line { layer, .. }
                | Graphic::Arc { layer, .. }
                | Graphic::Path { layer, .. }
                | Graphic::Area { layer, .. } => o.board.layers[*layer].name == name,
            })
            .count()
    };
    assert_eq!(on("F.SilkS"), 6);
    assert_eq!(on("F.Paste"), 3);
    assert_eq!(o.board.mask_openings.len(), 3);
    assert_eq!(o.board.copper.len(), 3);
    // The plus at (30, 10) of size 5: a line along X as long as the size.
    assert!(o.board.graphics.iter().any(|g| matches!(g,
        Graphic::Line { from, to, width, .. }
            if (from.x - 27.5).abs() < 0.001 && (to.x - 32.5).abs() < 0.001
                && (from.y + 10.0).abs() < 0.001 && (width - 0.2).abs() < 0.001)));
    // The one on Edge.Cuts cuts nothing.
    assert!(o.board.outline.cutouts.is_empty());
    assert_eq!(o.board.outline.outer.segments.len(), 4);
    assert!(said(&o, "target(s) on Edge.Cuts were omitted"));
}

#[test]
fn a_read_for_a_package_leaves_targets_out_as_kicad_step_does() {
    let o = kicad_pcb::read_for_step(TARGETS, &Variables::default()).unwrap();
    assert!(o.board.graphics.is_empty());
    assert!(o.board.copper.is_empty());
    assert!(said(&o, "of kind \"target\" were omitted"));
}

#[test]
fn texts_on_paste_and_mask_layers_are_read() {
    let text = br#"(kicad_pcb (version 20241229)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
            (13 "F.Paste" user) (15 "B.Paste" user) (25 "Edge.Cuts" user))
        (gr_text "A" (at 1 1) (layer "F.Paste") (effects (font (size 1 1) (thickness 0.15))))
        (gr_text "B" (at 3 1) (layer "B.Paste") (effects (font (size 1 1) (thickness 0.15))))
        (gr_text "C" (at 5 1) (layer "F.Mask") (effects (font (size 1 1) (thickness 0.15))))
        (gr_text "D" (at 7 1) (layer "B.Mask") (effects (font (size 1 1) (thickness 0.15)))))"#;
    let o = KiCad.read(text).unwrap();
    let found: Vec<_> = o
        .board
        .texts
        .iter()
        .map(|t| (t.content.as_str(), o.board.layers[t.layer].name.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("A", "F.Paste"),
            ("B", "B.Paste"),
            ("C", "F.Mask"),
            ("D", "B.Mask")
        ]
    );
}
